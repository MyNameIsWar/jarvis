use sysinfo::{System, Pid, ProcessRefreshKind, RefreshKind, CpuRefreshKind, Components};
use peak_alloc::PeakAlloc;
use std::sync::Mutex;
use once_cell::sync::Lazy;
use std::process::Command;
use std::env;

#[global_allocator]
static PEAK_ALLOC: PeakAlloc = PeakAlloc;

static SYS: Lazy<Mutex<System>> = Lazy::new(|| {
    Mutex::new(System::new_with_specifics(
        RefreshKind::nothing()
            .with_processes(
                ProcessRefreshKind::nothing()
                    .with_memory()
                    .with_cpu()
                    .with_cmd(sysinfo::UpdateKind::OnlyIfNotSet),
            )
            .with_cpu(CpuRefreshKind::everything())
    ))
});

static COMPONENTS: Lazy<Mutex<Components>> = Lazy::new(|| {
    Mutex::new(Components::new_with_refreshed_list())
});

const JARVIS_APP_NAME: &str = "jarvis-app";

/// The assistant itself, not a copy that a browser started as the extension's
/// native messaging relay (`jarvis-app.exe chrome-extension://...`).
fn is_assistant(process: &sysinfo::Process) -> bool {
    let name = process.name().to_string_lossy().to_lowercase();
    name.contains(JARVIS_APP_NAME)
        && !process.cmd().iter().any(|a| a.to_string_lossy().starts_with("chrome-extension://"))
}

/// Find jarvis-app process and return its PID
fn find_jarvis_app_pid(sys: &System) -> Option<Pid> {
    sys.processes().iter().find(|(_, p)| is_assistant(p)).map(|(pid, _)| *pid)
}

/// Stop every assistant process (also a hung one) and start it again.
#[tauri::command]
pub async fn restart_jarvis_app() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(restart_blocking).await.map_err(|e| e.to_string())?
}

fn restart_blocking() -> Result<(), String> {
    {
        let mut sys = SYS.lock().unwrap();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        for process in sys.processes().values().filter(|p| is_assistant(p)) {
            process.kill();
        }
    }
    // wait until they are gone, so the new one can take the ports and the microphone
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let running = {
            let mut sys = SYS.lock().unwrap();
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            find_jarvis_app_pid(&sys).is_some()
        };
        if !running {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err("the old assistant process did not stop".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    run_jarvis_app()
}

#[derive(serde::Serialize)]
pub struct JarvisAppStats {
    pub running: bool,
    pub ram_mb: u64,
    pub cpu_usage: f32,
}

#[tauri::command]
pub fn get_jarvis_app_stats() -> JarvisAppStats {
    let mut sys = SYS.lock().unwrap();
    
    // refresh all processes to find jarvis-app
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    
    if let Some(pid) = find_jarvis_app_pid(&sys) {
        if let Some(proc) = sys.process(pid) {
            return JarvisAppStats {
                running: true,
                ram_mb: proc.memory() / 1024 / 1024,
                cpu_usage: proc.cpu_usage(),
            };
        }
    }
    
    JarvisAppStats {
        running: false,
        ram_mb: 0,
        cpu_usage: 0.0,
    }
}

#[tauri::command]
pub fn get_current_ram_usage() -> u64 {
    let mut sys = SYS.lock().unwrap();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    
    if let Some(pid) = find_jarvis_app_pid(&sys) {
        if let Some(proc) = sys.process(pid) {
            return proc.memory() / 1024 / 1024;
        }
    }
    
    0
}

#[tauri::command]
pub fn is_jarvis_app_running() -> bool {
    let mut sys = SYS.lock().unwrap();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    find_jarvis_app_pid(&sys).is_some()
}

#[tauri::command]
pub fn get_cpu_temp() -> String {
    let mut components = COMPONENTS.lock().unwrap();
    components.refresh(true);
    
    for component in components.iter() {
        let label = component.label().to_lowercase();
        if label.contains("cpu") || label.contains("core") || label.contains("package") {
            if let Some(temp) = component.temperature() {
                return format!("{:.1}", temp);
            }
        }
    }
    
    if let Some(component) = components.iter().next() {
        if let Some(temp) = component.temperature() {
            return format!("{:.1}", temp);
        }
    }
    
    String::from("N/A")
}

#[tauri::command]
pub fn get_cpu_usage() -> f32 {
    let mut sys = SYS.lock().unwrap();
    
    sys.refresh_cpu_all();
    std::thread::sleep(std::time::Duration::from_millis(200));
    sys.refresh_cpu_all();
    
    sys.global_cpu_usage()
}

#[tauri::command]
pub fn get_peak_ram_usage() -> String {
    format!("{}", PEAK_ALLOC.peak_usage_as_gb())
}

// Runs on a worker thread (`async`) because it waits to see whether the app survives startup.
#[tauri::command(async)]
pub fn run_jarvis_app() -> Result<(), String> {
    let exe_dir = std::env::current_exe()
        .map_err(|e| format!("Failed to get exe path: {}", e))?
        .parent()
        .ok_or("Failed to get exe directory")?
        .to_path_buf();
    
    #[cfg(target_os = "windows")]
    let jarvis_app_name = "jarvis-app.exe";
    
    #[cfg(not(target_os = "windows"))]
    let jarvis_app_name = "jarvis-app";
    
    let jarvis_app_path = exe_dir.join(jarvis_app_name);
    
    if !jarvis_app_path.exists() {
        return Err(format!("jarvis-app not found at: {}", jarvis_app_path.display()));
    }
    
    let mut child = std::process::Command::new(&jarvis_app_path)
        .current_dir(&exe_dir)
        .spawn()
        .map_err(|e| format!("Failed to start jarvis-app: {}", e))?;

    // jarvis-app exits right away when a required part (microphone, Vosk model,
    // wake-word engine, intent model) fails to initialize. Report why instead of
    // leaving the GUI silently showing "not running".
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while std::time::Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => {
                let errors = last_app_errors(8);
                let mut msg = format!("jarvis-app exited during startup ({})", status);
                if !errors.is_empty() {
                    msg.push_str(":\n");
                    msg.push_str(&errors.join("\n"));
                }
                return Err(msg);
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(e) => return Err(format!("Failed to check jarvis-app status: {}", e)),
        }
    }

    Ok(())
}

/// Last ERROR lines from jarvis-app's log file.
fn last_app_errors(max: usize) -> Vec<String> {
    let Some(log_dir) = jarvis_core::APP_LOG_DIR.get() else { return Vec::new() };
    let Ok(content) = std::fs::read_to_string(log_dir.join(jarvis_core::config::LOG_FILE_NAME)) else {
        return Vec::new();
    };

    // only look at the latest run
    let last_run = content.rfind("Starting Jarvis").map(|i| &content[i..]).unwrap_or(&content);

    let mut errors: Vec<String> = last_run
        .lines()
        .filter(|l| l.contains("ERROR"))
        .map(|l| l.trim().to_string())
        .collect();
    let skip = errors.len().saturating_sub(max);
    errors.drain(..skip);
    errors
}
