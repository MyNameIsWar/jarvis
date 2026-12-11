// "Hover over element": find a control by its visible name in the active window
// (Windows UI Automation) and move the cursor to its center.

/// Score how well an element name matches what was said (0 = no match).
pub fn score(name: &str, wanted: &str) -> u32 {
    let norm = |s: &str| s.to_lowercase().replace('ё', "е").split_whitespace().collect::<Vec<_>>().join(" ");
    let (name, wanted) = (norm(name), norm(wanted));
    if name.is_empty() || wanted.is_empty() {
        return 0;
    }
    if name == wanted {
        4
    } else if name.starts_with(&wanted) {
        3
    } else if name.contains(&wanted) {
        2
    } else if wanted.chars().count() >= 3 && wanted.contains(&name) && name.chars().count() >= 3 {
        1
    } else {
        0
    }
}

#[cfg(windows)]
pub fn hover(name: &str) -> Result<(), String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetCursorPos};

    if name.trim().is_empty() {
        return Err("hover_element: the element name is empty".into());
    }

    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| -> Result<(), String> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("UI Automation: {}", e))?;
            let window = GetForegroundWindow();
            let root = uia.ElementFromHandle(window).map_err(|e| format!("active window: {}", e))?;
            let all = uia.CreateTrueCondition().map_err(|e| e.to_string())?;
            let found = root.FindAll(TreeScope_Descendants, &all).map_err(|e| e.to_string())?;

            let mut best: Option<(u32, i32, (i32, i32))> = None;
            for i in 0..found.Length().unwrap_or(0) {
                let Ok(el) = found.GetElement(i) else { continue };
                let Ok(el_name) = el.CurrentName() else { continue };
                let s = score(&el_name.to_string(), name);
                if s == 0 || el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(true) {
                    continue;
                }
                let Ok(r) = el.CurrentBoundingRectangle() else { continue };
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                if w <= 0 || h <= 0 {
                    continue;
                }
                // best score wins; on a tie prefer the smaller (more specific) element
                let area = w.saturating_mul(h);
                if best.map_or(true, |(bs, ba, _)| s > bs || (s == bs && area < ba)) {
                    best = Some((s, area, (r.left + w / 2, r.top + h / 2)));
                }
            }

            let (_, _, (x, y)) = best.ok_or_else(|| format!("no element named “{}” in the active window", name))?;
            SetCursorPos(x, y).map_err(|e| e.to_string())?;
            Ok(())
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

/// Does the window (0 = the active one) show an element whose name contains `text`?
/// Covers buttons, labels, menu items, list rows, tab titles and the window title.
#[cfg(windows)]
pub fn has_text(window: isize, text: &str) -> Result<bool, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Subtree};
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    if text.trim().is_empty() {
        return Err("the text to look for is empty".into());
    }
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| -> Result<bool, String> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("UI Automation: {}", e))?;
            let hwnd = if window == 0 { GetForegroundWindow() } else { HWND(window as *mut _) };
            let root = uia.ElementFromHandle(hwnd).map_err(|e| format!("window: {}", e))?;
            let all = uia.CreateTrueCondition().map_err(|e| e.to_string())?;
            let found = root.FindAll(TreeScope_Subtree, &all).map_err(|e| e.to_string())?;
            for i in 0..found.Length().unwrap_or(0) {
                let Ok(el) = found.GetElement(i) else { continue };
                let Ok(name) = el.CurrentName() else { continue };
                if score(&name.to_string(), text) >= 2 {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
pub fn has_text(_window: isize, _text: &str) -> Result<bool, String> {
    Err("looking for text in windows works only on Windows".into())
}

#[cfg(not(windows))]
pub fn hover(_name: &str) -> Result<(), String> {
    Err("hovering over elements works only on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn scores_names() {
        assert_eq!(score("Сохранить", "сохранить"), 4);
        assert_eq!(score("Сохранить как", "сохранить"), 3);
        assert_eq!(score("Файл: сохранить", "сохранить"), 2);
        assert_eq!(score("Файл", "меню файл"), 1);
        assert_eq!(score("Правка", "файл"), 0);
    }
}
