mod kira;
mod rodio;

use once_cell::sync::{Lazy, OnceCell};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::config::structs::AudioType;
use crate::{config, DB, SOUND_DIR};

static AUDIO_TYPE: OnceCell<AudioType> = OnceCell::new();

// ### "IS THE ASSISTANT TALKING?"
//
// The microphone hears the speakers. While a reply sound or text-to-speech is playing,
// the listening loop ignores the microphone so Jarvis does not recognize its own voice.

static SPEAKING_UNTIL: Lazy<Mutex<Instant>> = Lazy::new(|| Mutex::new(Instant::now()));
static SPEAKING_OPEN: AtomicUsize = AtomicUsize::new(0);
/// echo/room tail after a sound ends
const SPEECH_TAIL: Duration = Duration::from_millis(250);

pub fn is_speaking() -> bool {
    SPEAKING_OPEN.load(Ordering::SeqCst) > 0 || Instant::now() < *SPEAKING_UNTIL.lock()
}

fn mark_speaking_for(d: Duration) {
    let until = Instant::now() + d + SPEECH_TAIL;
    let mut cur = SPEAKING_UNTIL.lock();
    if until > *cur {
        *cur = until;
    }
}

/// Mark the assistant as talking while `f` runs (for text-to-speech of unknown length).
pub fn while_speaking<T>(f: impl FnOnce() -> T) -> T {
    SPEAKING_OPEN.fetch_add(1, Ordering::SeqCst);
    let out = f();
    SPEAKING_OPEN.fetch_sub(1, Ordering::SeqCst);
    mark_speaking_for(Duration::ZERO);
    out
}

// ### INTERRUPTING A REPLY
//
// Saying the wake word while Jarvis reads a long answer stops the speech.
// Text-to-speech runs in a child process; its PID is kept here so it can be killed.

static TTS_PID: Lazy<Mutex<Option<u32>>> = Lazy::new(|| Mutex::new(None));

/// Text-to-speech is running (not just a short reply sound), so the reply can be interrupted.
pub fn is_reading_aloud() -> bool {
    SPEAKING_OPEN.load(Ordering::SeqCst) > 0 && TTS_PID.lock().is_some()
}

pub fn set_tts_process(pid: Option<u32>) {
    *TTS_PID.lock() = pid;
}

/// Stop the text that is being read aloud right now.
pub fn interrupt_speech() {
    if let Some(pid) = TTS_PID.lock().take() {
        info!("Interrupting speech (pid {})", pid);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
        #[cfg(unix)]
        {
            let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
        }
    }
    *SPEAKING_UNTIL.lock() = Instant::now();
}

/// Length of a PCM WAV file from its header; other formats get a safe guess.
fn sound_duration(path: &PathBuf) -> Duration {
    use std::io::Read;
    let guess = Duration::from_millis(1500);
    let Ok(mut f) = std::fs::File::open(path) else { return guess };
    let mut header = [0u8; 44];
    if f.read_exact(&mut header).is_err() || &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        return guess;
    }
    let byte_rate = u32::from_le_bytes([header[28], header[29], header[30], header[31]]) as u64;
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0).saturating_sub(44);
    if byte_rate == 0 {
        return guess;
    }
    Duration::from_millis(size * 1000 / byte_rate).min(Duration::from_secs(30))
}

pub fn init() -> Result<(), ()> {
    if AUDIO_TYPE.get().is_some() {
        return Ok(());
    } // already initialized

    // set default audio type
    // @TODO. Make it configurable?
    AUDIO_TYPE.set(config::DEFAULT_AUDIO_TYPE).unwrap();

    // load given audio backend
    match AUDIO_TYPE.get().unwrap() {
        AudioType::Rodio => {
            // Init Rodio
            info!("Initializing Rodio audio backend.");

            match rodio::init() {
                Ok(_) => {
                    info!("Successfully initialized Rodio audio backend.");
                }
                Err(()) => {
                    error!("Failed to initialize Rodio audio backend.");

                    return Err(());
                }
            }
        }
        AudioType::Kira => {
            // Init Kira
            info!("Initializing Kira audio backend.");

            match kira::init() {
                Ok(_) => {
                    info!("Successfully initialized Kira audio backend.");
                }
                Err(_msg) => {
                    error!("Failed to initialize Kira audio backend.");

                    return Err(());
                }
            }
        }
    }

    Ok(())
}

pub fn play_sound(filename: &PathBuf) {
    let audio_type = match AUDIO_TYPE.get() {
        Some(t) => t,
        None => {
            warn!("Audio not initialized, cannot play: {}", filename.display());
            return;
        }
    };
    
    info!("Playing {}", filename.display());
    mark_speaking_for(sound_duration(filename));

    match audio_type {
        AudioType::Rodio => {
            rodio::play_sound(filename, true);
        }
        AudioType::Kira => kira::play_sound(filename),
    }
}

pub fn get_sound_directory() -> Option<PathBuf> {
    let db = DB.get()?;

    let voice_path = {
        let s = db.read();
        SOUND_DIR.join(&s.voice)
    };

    match voice_path.exists() {
        true => Some(voice_path),
        _ => {
            error!("No sounds folder found. Search path - {:?}", voice_path);
            None
        }
    }
}
