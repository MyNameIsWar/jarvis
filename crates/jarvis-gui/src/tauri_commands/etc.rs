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
