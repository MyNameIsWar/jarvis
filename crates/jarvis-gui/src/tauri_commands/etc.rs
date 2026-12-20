use jarvis_core::{config, APP_LOG_DIR};

// Learn more about Tauri commands at https://tauri.app/v1/guides/features/command

#[tauri::command]
pub fn get_app_version() -> String {
    if let Some(res) = config::APP_VERSION {
        res.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_author_name() -> String {
    if let Some(res) = config::AUTHOR_NAME {
        res.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_repository_link() -> String {
    if let Some(res) = config::REPOSITORY_LINK {
        res.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_tg_official_link() -> String {
    if let Some(ver) = config::TG_OFFICIAL_LINK {
        ver.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_boosty_link() -> String {
    if let Some(ver) = config::SUPPORT_BOOSTY_LINK {
        ver.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_patreon_link() -> String {
    if let Some(ver) = config::SUPPORT_PATREON_LINK {
        ver.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_feedback_link() -> String {
    if let Some(res) = config::FEEDBACK_LINK {
        res.to_string()
    } else {
        String::from("error")
    }
}

#[tauri::command]
pub fn get_log_file_path() -> String {
    APP_LOG_DIR.get()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}
/// The Windows accent color ("#rrggbb") from Settings → Personalization → Colors.
#[tauri::command]
pub fn get_accent_color() -> Option<String> {
    accent_color()
}

#[cfg(windows)]
fn accent_color() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let key = wide(r"Software\Microsoft\Windows\DWM");
    let mut read = |name: &str| -> Option<u32> {
        let name = wide(name);
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut value as *mut u32 as *mut _,
                &mut size,
            )
        };
        (status == 0).then_some(value)
    };
    // AccentColor is 0xAABBGGRR; ColorizationColor (0xAARRGGBB) is the older fallback
    if let Some(v) = read("AccentColor") {
        let (r, g, b) = (v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff);
        return Some(format!("#{:02x}{:02x}{:02x}", r, g, b));
    }
    read("ColorizationColor").map(|v| format!("#{:06x}", v & 0x00ff_ffff))
}

#[cfg(not(windows))]
fn accent_color() -> Option<String> {
    None
}

/// Open a terminal window that follows the assistant's log file.
#[tauri::command]
pub fn open_log_terminal() -> Result<(), String> {
    let path = APP_LOG_DIR
        .get()
        .ok_or("log directory is not initialized")?
        .join(config::LOG_FILE_NAME);
    let script = format!(
        "$Host.UI.RawUI.WindowTitle = 'Jarvis log'; [Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Content -LiteralPath '{}' -Encoding UTF8 -Tail 200 -Wait",
        path.display().to_string().replace('\'', "''")
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NoExit", "-Command", &script])
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        std::process::Command::new("xdg-open").arg(&path).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Resize the window to `width` (logical px) and the height of the screen's work area
/// (the screen without the taskbar) minus a small margin, and center it there.
pub fn fit_to_work_area(window: &tauri::WebviewWindow, width: f64) -> Result<(), String> {
    let monitor = window
        .current_monitor()
        .map_err(|e| e.to_string())?
        .or(window.primary_monitor().map_err(|e| e.to_string())?)
        .ok_or("no monitor")?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
    let (ax, ay) = (area.position.x as f64 / scale, area.position.y as f64 / scale);

    // 3% of the free height is kept as a margin above and below the window
    let height = (ah * 0.97).floor().max(400.0);
    let width = width.min(aw * 0.97).floor();
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|e| e.to_string())?;
    window
        .set_position(tauri::LogicalPosition::new(ax + (aw - width) / 2.0, ay + (ah - height) / 2.0))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn fit_window(window: tauri::WebviewWindow, width: f64) -> Result<(), String> {
    fit_to_work_area(&window, width)
}

// the tray starts the GUI with --settings to open the settings page; true only once
static OPEN_SETTINGS_TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn take_open_settings() -> bool {
    std::env::args().any(|a| a == "--settings")
        && !OPEN_SETTINGS_TAKEN.swap(true, std::sync::atomic::Ordering::SeqCst)
}
