// no console window in release builds: the live log opens from the GUI on demand
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jarvis_core::slots;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use parking_lot::Mutex;

// include core
use jarvis_core::{
    audio, audio_processing, commands, config, db, listener, recorder, stt, intent,
    ipc::{self, IpcAction},
    i18n, voices, models,
    APP_CONFIG_DIR, APP_LOG_DIR, DB,
};

// include log
#[macro_use]
extern crate simple_log;
mod log;

// include app
mod app;
mod hotkey;

// include tray
// @TODO. macOS currently not supported for tray functionality.
#[cfg(not(target_os = "macos"))]
mod tray;

static SHOULD_STOP: AtomicBool = AtomicBool::new(false);

fn main() -> Result<(), String> {
    // started by a browser as the extension's native messaging host: only relay messages
    // (nothing may be printed to stdout in this mode)
    if let Some(origin) = commands::browser::native_origin_arg() {
        commands::browser::native_relay(&origin);
        return Ok(());
    }

    // initialize directories
    config::init_dirs()?;

    // initialize logging
    log::init_logging()?;

    // log some base info
    info!("Starting Jarvis v{} ...", config::APP_VERSION.unwrap());
    info!("Config directory is: {}", APP_CONFIG_DIR.get().unwrap().display());
    info!("Log directory is: {}", APP_LOG_DIR.get().unwrap().display());

    // initialize settings
    let settings = db::init();

    // set global DB (for core modules that read settings at init time)
    DB.set(settings.arc().clone())
            .expect("DB already initialized");

    // init voices
    let voice_id = settings.lock().voice.clone();
    let language = settings.lock().language.clone();
    if let Err(e) = voices::init(&voice_id, &language) {
        warn!("Failed to init voices: {}", e);
    }

    // init i18n
    i18n::init(&settings.lock().language);

    // init recorder
    if recorder::init().is_err() {
        app::close(1);
    }

    // init models registry (scans available AI models)
    if let Err(e) = models::init() {
        warn!("Models registry init failed: {}", e);
    }

    // init stt engine
    if stt::init().is_err() {
        // @TODO. Allow continuing even without STT, if commands is using keywords or smthng?
        app::close(1); // cannot continue without stt
    }

    // init commands
    info!("Initializing commands.");
    commands::phrases::ensure_user_file();
    let cmds = match commands::parse_commands() {
        Ok(c) => c,
        Err(e) => {
            warn!("Failed to parse commands: {}. Starting with empty command list.", e);
            Vec::new()
        }
    };
    info!("Commands initialized. Count: {}, List: {:?}", cmds.len(), commands::list_paths(&cmds));
    commands::set_list(cmds);

    // init audio
    if audio::init().is_err() {
        // @TODO. Allow continuing even without audio?
        app::close(1); // cannot continue without audio
    }

    // init wake-word engine
    if let Err(e) = listener::init() {
        error!("Wake-word engine init failed: {}", e);
        app::close(1);
    }

    // shared async runtime for intent classification, IPC, etc.
    let rt = Arc::new(
        tokio::runtime::Runtime::new().expect("Failed to create tokio runtime")
    );

    // init intent-recognition engine
    rt.block_on(async {
        if let Err(e) = intent::init(&commands::list()).await {
            error!("Failed to initialize intent classifier: {}", e);
            app::close(1);
        }
    });

    // init slots parsing engine
    slots::init().map_err(|e| error!("Slot extraction init failed: {}", e)).ok();

    // init audio processing
    info!("Initializing audio processing...");
    if let Err(e) = audio_processing::init() {
        warn!("Audio processing init failed: {}", e);
    }

    // init IPC
    info!("Initializing IPC...");
    ipc::init();

    // channel for text commands (manually written in the GUI, or run by "steps" commands)
    let (text_cmd_tx, text_cmd_rx) = mpsc::channel::<String>();

    // command builder hooks: run a phrase later, reload after a pack was toggled
    let phrase_tx = Mutex::new(text_cmd_tx.clone());
    commands::runner::set_phrase_handler(move |phrase| {
        if let Err(e) = phrase_tx.lock().send(phrase) {
            error!("Failed to queue phrase: {}", e);
        }
    });
    let reload_rt = Arc::clone(&rt);
    commands::runner::set_reload_handler(move || reload_commands(&reload_rt));
    commands::browser::start();
    if let Some(dir) = APP_CONFIG_DIR.get().cloned() {
        std::thread::spawn(move || {
            if let Err(e) = commands::browser::register_native_host(&dir) {
                warn!("Native messaging host was not registered: {}", e);
            }
        });
    }

    // pick up packs edited in the builder (or by hand) even when the GUI is not connected
    let watch_rt = Arc::clone(&rt);
    std::thread::spawn(move || {
        let mut last = commands::user_files_fingerprint();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if should_stop() {
                break;
            }
            let now = commands::user_files_fingerprint();
            if now != last {
                last = now;
                info!("Command files changed on disk, reloading");
                reload_commands(&watch_rt);
            }
        }
    });

    let ipc_action_rt = Arc::clone(&rt);
    ipc::set_action_handler(move |action| {
        match action {
            IpcAction::Stop => {
                info!("Received stop command from GUI");
                SHOULD_STOP.store(true, Ordering::SeqCst);
            }
            IpcAction::ReloadCommands => {
                info!("Received reload commands request");
                let rt = Arc::clone(&ipc_action_rt);
                // retraining can take a moment, keep the IPC thread responsive
                std::thread::spawn(move || reload_commands(&rt));
            }
            IpcAction::SetMuted { muted } => {
                info!("Received mute request: {}", muted);
                // TODO: implement mute
            }
            IpcAction::TextCommand { text } => {
                info!("Received text command: {}", text);
                if let Err(e) = text_cmd_tx.send(text) {
                    error!("Failed to send text command to app: {}", e);
                }
            }
            IpcAction::RunCommand { pack, command } => {
                info!("Received test run of command '{}' from pack '{}'", command.id, pack);
                let path = commands::scan_packs()
                    .into_iter()
                    .find(|p| p.name == pack)
                    .map(|p| p.path)
                    .unwrap_or_else(|| commands::bundled_dir().join(&pack));
                std::thread::spawn(move || {
                    match commands::execute_command(&path, &command, None, None) {
                        Ok(_) => ipc::send(ipc::IpcEvent::CommandExecuted { id: command.id.clone(), success: true }),
                        Err(e) => {
                            error!("Test run of '{}' failed: {}", command.id, e);
                            ipc::send(ipc::IpcEvent::CommandExecuted { id: command.id.clone(), success: false });
                            ipc::send(ipc::IpcEvent::Error { message: e });
                        }
                    }
                });
            }
            IpcAction::Ping => {
                // handled internally by server
            }
            _ => {}
        }
    });

    // start WebSocket server on the shared runtime
    let ipc_rt = Arc::clone(&rt);
    std::thread::spawn(move || {
        ipc_rt.block_on(ipc::start_server());
    });
    
    // microphone sensitivity and the optional activation hotkey (both follow the settings live)
    recorder::set_gain(settings.lock().mic_gain);
    hotkey::start(settings.clone());

    // start the app (in the background thread)
    let app_rt = Arc::clone(&rt);
    std::thread::spawn(move || {
        let _ = app::start(text_cmd_rx, &app_rt);
    });

    tray::init_blocking(settings);

    Ok(())
}

/// Re-read command packs from disk and retrain intent recognition.
fn reload_commands(rt: &tokio::runtime::Runtime) {
    match commands::parse_commands() {
        Ok(cmds) => {
            info!("Reloaded commands. Count: {}", cmds.iter().map(|c| c.commands.len()).sum::<usize>());
            commands::set_list(cmds);
        }
        Err(e) => {
            warn!("Failed to reload commands: {}", e);
            commands::set_list(Vec::new());
        }
    }
    let list = commands::list();
    rt.block_on(async {
        if let Err(e) = intent::reload(&list).await {
            error!("Failed to retrain intent classifier: {}", e);
        }
    });
}

pub fn should_stop() -> bool {
    SHOULD_STOP.load(Ordering::SeqCst)
}
