// Optional global hotkey that starts listening like the wake word.
// Enabled and assigned in the GUI settings (hotkey_enabled, hotkey = "ctrl+alt+j").

use std::sync::atomic::{AtomicBool, Ordering};

use jarvis_core::SettingsManager;

static PRESSED: AtomicBool = AtomicBool::new(false);

/// True once per press of the hotkey.
pub fn take_press() -> bool {
    PRESSED.swap(false, Ordering::SeqCst)
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

/// "ctrl+alt+j" -> (modifiers, virtual-key code)
pub fn parse(combo: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut vk = None;
    for part in combo.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()) {
        match part.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            key => {
                if vk.is_some() {
                    return None; // only one main key
                }
                vk = Some(key_code(key)?);
            }
        }
    }
    Some((mods, vk?))
}

fn key_code(key: &str) -> Option<u32> {
    let code = match key {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "tab" => 0x09,
        "backspace" => 0x08,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "pause" => 0x13,
        "scrolllock" => 0x91,
        "capslock" => 0x14,
        "printscreen" | "prtsc" => 0x2C,
        "menu" | "apps" => 0x5D,
        "comma" => 0xBC,
        "plus" => 0xBB,
        k if k.starts_with("num") && k.len() == 4 && k.as_bytes()[3].is_ascii_digit() => {
            0x60 + (k.as_bytes()[3] - b'0') as u32
        }
        k if k.len() >= 2 && k.starts_with('f') && k[1..].parse::<u32>().is_ok() => {
            let n = k[1..].parse::<u32>().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            0x70 + n - 1
        }
        k if k.chars().count() == 1 => {
            // russian letters sit on the same keys as on a ЙЦУКЕН keyboard
            const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбюё";
            const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`";
            let c = k.chars().next()?;
            let c = match RU.chars().position(|r| r == c) {
                Some(i) => EN.chars().nth(i)?,
                None => c,
            };
            match c {
                'a'..='z' => c.to_ascii_uppercase() as u32,
                '0'..='9' => c as u32,
                ';' => 0xBA,
                '=' => 0xBB,
                ',' => 0xBC,
                '-' => 0xBD,
                '.' => 0xBE,
                '/' => 0xBF,
                '`' => 0xC0,
                '[' => 0xDB,
                '\\' => 0xDC,
                ']' => 0xDD,
                '\'' => 0xDE,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(code)
}

/// Watch the settings and keep the hotkey registered while it is enabled.
#[cfg(target_os = "windows")]
pub fn start(settings: SettingsManager) {
    use winapi::um::winuser::{
        PeekMessageW, RegisterHotKey, UnregisterHotKey, MSG, PM_REMOVE, WM_HOTKEY,
    };

    const ID: i32 = 0x4A41; // "JA"

    std::thread::spawn(move || {
        let mut registered: Option<String> = None;
        let mut last_check = std::time::Instant::now() - std::time::Duration::from_secs(10);

        loop {
            // the GUI saves settings from its own process: look again every second
            if last_check.elapsed() >= std::time::Duration::from_secs(1) {
                last_check = std::time::Instant::now();
                let enabled = settings.read("hotkey_enabled").as_deref() == Some("true");
                let wanted = enabled.then(|| settings.read("hotkey").unwrap_or_default());

                if wanted != registered {
                    if registered.is_some() {
                        unsafe { UnregisterHotKey(std::ptr::null_mut(), ID) };
                        info!("Hotkey unregistered");
                    }
                    if let Some(combo) = &wanted {
                        match parse(combo) {
                            Some((mods, vk)) => {
                                let ok = unsafe {
                                    RegisterHotKey(std::ptr::null_mut(), ID, mods | MOD_NOREPEAT, vk)
                                };
                                if ok != 0 {
                                    info!("Hotkey registered: {}", combo);
                                } else {
                                    warn!("Hotkey {} is taken by another program", combo);
                                }
                            }
                            None => warn!("Cannot use '{}' as a hotkey", combo),
                        }
                    }
                    registered = wanted;
                }
            }

            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0 {
                    if msg.wParam as i32 == ID {
                        info!("Hotkey pressed");
                        PRESSED.store(true, Ordering::SeqCst);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn start(_settings: SettingsManager) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combos() {
        assert_eq!(parse("ctrl+alt+j"), Some((MOD_CONTROL | MOD_ALT, 'J' as u32)));
        assert_eq!(parse("Win+Shift+F12"), Some((MOD_WIN | MOD_SHIFT, 0x7B)));
        assert_eq!(parse("ctrl+о"), Some((MOD_CONTROL, 'J' as u32)));
        assert_eq!(parse("pause"), Some((0, 0x13)));
        assert_eq!(parse("ctrl+alt"), None);
        assert_eq!(parse("ctrl+a+b"), None);
    }
}
