// "Aim cursor": a 3×3 numbered grid over the screen. Saying digits zooms into a cell and moves
// the cursor to its center; "back" undoes a step, "click"/"double"/"right" click and finish,
// "done" leaves the cursor where it is, "cancel" puts it back.

use std::time::Duration;

use super::steps::{ClickKind, MouseButton};

const PHRASE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    /// Cell 1..9, numbered left to right, top to bottom.
    pub fn cell(&self, n: u8) -> Area {
        let i = (n.clamp(1, 9) - 1) as i32;
        let (col, row) = (i % 3, i / 3);
        let x0 = self.x + self.w * col / 3;
        let x1 = self.x + self.w * (col + 1) / 3;
        let y0 = self.y + self.h * row / 3;
        let y1 = self.y + self.h * (row + 1) / 3;
        Area { x: x0, y: y0, w: (x1 - x0).max(1), h: (y1 - y0).max(1) }
    }

    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Word {
    Digit(u8),
    Back,
    Click,
    Double,
    Right,
    Done,
    Cancel,
}

fn parse(phrase: &str) -> Vec<Word> {
    let mut out = Vec::new();
    for token in phrase.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if token.chars().all(|c| c.is_ascii_digit()) {
            out.extend(token.chars().filter_map(|c| c.to_digit(10)).filter(|d| *d > 0).map(|d| Word::Digit(d as u8)));
            continue;
        }
        let w = match token {
            "один" | "одна" | "раз" | "one" => Word::Digit(1),
            "два" | "две" | "two" => Word::Digit(2),
            "три" | "three" => Word::Digit(3),
            "четыре" | "four" | "for" => Word::Digit(4),
            "пять" | "five" => Word::Digit(5),
            "шесть" | "six" => Word::Digit(6),
            "семь" | "seven" => Word::Digit(7),
            "восемь" | "eight" => Word::Digit(8),
            "девять" | "nine" => Word::Digit(9),
            "назад" | "back" | "вернись" => Word::Back,
            "клик" | "кликни" | "нажми" | "открой" | "открыть" | "click" | "open" | "press" => Word::Click,
            "двойной" | "дважды" | "double" => Word::Double,
            "правый" | "правой" | "правым" | "right" => Word::Right,
            "готово" | "хватит" | "стоп" | "done" | "stop" => Word::Done,
            "отмена" | "отмени" | "отменить" | "cancel" => Word::Cancel,
            _ => continue,
        };
        out.push(w);
    }
    out
}

enum Finish {
    Stay,
    Restore,
    Click(MouseButton, ClickKind),
}

pub fn run(wait: impl Fn(Duration) -> Option<String>) -> Result<(), String> {
    let start = overlay::cursor_pos();
    let screen = overlay::screen_at(start);
    let window = overlay::Overlay::show(screen)?;
    let mut stack = vec![screen];
    window.update(screen);

    let finish = loop {
        let Some(phrase) = wait(PHRASE_TIMEOUT) else { break Finish::Stay };
        debug!("aim cursor heard: {}", phrase);
        let mut finish = None;
        for word in parse(&phrase) {
            match word {
                Word::Digit(n) => {
                    let current = *stack.last().unwrap();
                    if current.w > 3 || current.h > 3 {
                        stack.push(current.cell(n));
                    }
                }
                Word::Back => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                Word::Click => finish = Some(Finish::Click(MouseButton::Left, ClickKind::Click)),
                Word::Double => finish = Some(Finish::Click(MouseButton::Left, ClickKind::Double)),
                Word::Right => finish = Some(Finish::Click(MouseButton::Right, ClickKind::Click)),
                Word::Done => finish = Some(Finish::Stay),
                Word::Cancel => finish = Some(Finish::Restore),
            }
            if finish.is_some() {
                break;
            }
        }
        let area = *stack.last().unwrap();
        overlay::set_cursor(area.center());
        match finish {
            Some(f) => break f,
            None => window.update(area),
        }
    };

    window.close();
    match finish {
        Finish::Stay => {}
        Finish::Restore => overlay::set_cursor(start),
        Finish::Click(button, kind) => {
            std::thread::sleep(Duration::from_millis(120));
            super::runner::input::mouse(&button, &kind)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
mod overlay {
    use super::Area;
    use once_cell::sync::Lazy;
    use parking_lot::Mutex;
    use std::sync::mpsc;
    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static AREA: Lazy<Mutex<(Area, Area)>> = Lazy::new(|| {
        let a = Area { x: 0, y: 0, w: 1, h: 1 };
        Mutex::new((a, a))
    });

    const KEY: COLORREF = 0x000000; // painted black = transparent
    const LINE: COLORREF = 0x00FEFE52; // BGR of #52fefe

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn cursor_pos() -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn set_cursor((x, y): (i32, i32)) {
        unsafe { SetCursorPos(x, y) };
    }

    pub fn screen_at((x, y): (i32, i32)) -> Area {
        unsafe {
            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut info) != 0 {
                let r = info.rcMonitor;
                return Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
            }
            Area { x: 0, y: 0, w: GetSystemMetrics(SM_CXSCREEN), h: GetSystemMetrics(SM_CYSCREEN) }
        }
    }

    pub struct Overlay {
        hwnd: isize,
    }

    impl Overlay {
        pub fn show(screen: Area) -> Result<Overlay, String> {
            AREA.lock().0 = screen;
            AREA.lock().1 = screen;
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || unsafe {
                let class = wide("JarvisAimOverlay");
                let hinst = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class.as_ptr(),
                };
                RegisterClassW(&wc); // fails harmlessly when already registered
                let hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    screen.x, screen.y, screen.w, screen.h,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    let _ = tx.send(0isize);
                    return;
                }
                SetLayeredWindowAttributes(hwnd, KEY, 230, LWA_COLORKEY | LWA_ALPHA);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = tx.send(hwnd as isize);

                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
            match rx.recv() {
                Ok(h) if h != 0 => Ok(Overlay { hwnd: h }),
                _ => Err("cannot create the aiming overlay".into()),
            }
        }

        pub fn update(&self, area: Area) {
            AREA.lock().1 = area;
            unsafe { PostMessageW(self.hwnd as HWND, WM_APP, 0, 0) };
        }

        pub fn close(&self) {
            unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_APP => {
                InvalidateRect(hwnd, std::ptr::null(), 1);
                0
            }
            WM_PAINT => {
                paint(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    unsafe fn paint(hwnd: HWND) {
        let (screen, area) = *AREA.lock();
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);

        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        let black = CreateSolidBrush(KEY);
        FillRect(dc, &client, black);
        DeleteObject(black as _);

        // area relative to the window
        let (ax, ay) = (area.x - screen.x, area.y - screen.y);
        let pen = CreatePen(PS_SOLID, 2, LINE);
        let old_pen = SelectObject(dc, pen as _);

        let line = |x0: i32, y0: i32, x1: i32, y1: i32| {
            MoveToEx(dc, x0, y0, std::ptr::null_mut());
            LineTo(dc, x1, y1);
        };
        for i in 0..=3 {
            let x = ax + area.w * i / 3;
            let y = ay + area.h * i / 3;
            line(x.min(ax + area.w - 1), ay, x.min(ax + area.w - 1), ay + area.h);
            line(ax, y.min(ay + area.h - 1), ax + area.w, y.min(ay + area.h - 1));
        }

        let size = (area.h / 3 * 6 / 10).clamp(10, 56);
        let face = wide("Segoe UI");
        let font = CreateFontW(size, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, NONANTIALIASED_QUALITY as u32, 0, face.as_ptr());
        let old_font = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, LINE);
        for n in 1..=9u8 {
            let c = area.cell(n);
            let mut r = RECT { left: c.x - screen.x, top: c.y - screen.y, right: c.x - screen.x + c.w, bottom: c.y - screen.y + c.h };
            let mut text = wide(&n.to_string());
            DrawTextW(dc, text.as_mut_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        SelectObject(dc, old_font);
        DeleteObject(font as _);
        SelectObject(dc, old_pen);
        DeleteObject(pen as _);
        EndPaint(hwnd, &ps);
    }
}

#[cfg(not(windows))]
mod overlay {
    use super::Area;

    pub fn cursor_pos() -> (i32, i32) {
        (0, 0)
    }
    pub fn set_cursor(_: (i32, i32)) {}
    pub fn screen_at(_: (i32, i32)) -> Area {
        Area { x: 0, y: 0, w: 1920, h: 1080 }
    }

    pub struct Overlay;
    impl Overlay {
        pub fn show(_: Area) -> Result<Overlay, String> {
            Err("aiming the cursor works only on Windows".into())
        }
        pub fn update(&self, _: Area) {}
        pub fn close(&self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_split_the_area() {
        let a = Area { x: 0, y: 0, w: 900, h: 600 };
        assert_eq!(a.cell(1), Area { x: 0, y: 0, w: 300, h: 200 });
        assert_eq!(a.cell(5).center(), (450, 300));
        assert_eq!(a.cell(9), Area { x: 600, y: 400, w: 300, h: 200 });
    }

    #[test]
    fn parses_spoken_words() {
        assert_eq!(parse("пять три"), vec![Word::Digit(5), Word::Digit(3)]);
        assert_eq!(parse("назад, 7 клик"), vec![Word::Back, Word::Digit(7), Word::Click]);
        assert_eq!(parse("double click"), vec![Word::Double, Word::Click]);
        assert!(parse("что-то другое").is_empty());
    }
}
