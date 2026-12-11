// Executes "steps" commands built in the command builder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use once_cell::sync::{Lazy, OnceCell};
use parking_lot::Mutex;
use rand::seq::SliceRandom;

use serde_json::json;

use super::browser;
use super::steps::{self, ClickKind, CompareOp, HttpMethod, MouseButton, Node, Step};
use super::{JCommand, SlotValue};
use crate::i18n;

const MAX_REPEAT: u32 = 1000;
const MAX_WHILE: u32 = 10_000;

/// Variables shared by all commands while the assistant is running.
static VARIABLES: Lazy<Mutex<HashMap<String, String>>> = Lazy::new(|| Mutex::new(HashMap::new()));

type PhraseHandler = Arc<dyn Fn(String) + Send + Sync>;
type ReloadHandler = Arc<dyn Fn() + Send + Sync>;

static PHRASE_HANDLER: OnceCell<PhraseHandler> = OnceCell::new();
static RELOAD_HANDLER: OnceCell<ReloadHandler> = OnceCell::new();

/// Called by the app: how to run a phrase as if it was spoken (queued after the current command).
pub fn set_phrase_handler(f: impl Fn(String) + Send + Sync + 'static) {
    let _ = PHRASE_HANDLER.set(Arc::new(f));
}

/// Called by the app: how to reload commands after a pack was toggled.
pub fn set_reload_handler(f: impl Fn() + Send + Sync + 'static) {
    let _ = RELOAD_HANDLER.set(Arc::new(f));
}

// ### INTERACTIVE STEPS
//
// `wait_phrase` and `aim_cursor` need the next recognized phrase. Such commands run in
// their own thread (see `run_detached`) and the app keeps listening while `needs_voice()`.

static INTERACTIVE: AtomicUsize = AtomicUsize::new(0);
static PHRASE_WAITER: Lazy<Mutex<Option<mpsc::Sender<String>>>> = Lazy::new(|| Mutex::new(None));

/// True while a running command expects more speech.
pub fn needs_voice() -> bool {
    INTERACTIVE.load(Ordering::SeqCst) > 0
}

/// Give a recognized phrase to a command waiting for it. Returns false when nobody waits.
pub fn offer_phrase(text: &str) -> bool {
    match PHRASE_WAITER.lock().take() {
        Some(tx) => tx.send(text.to_string()).is_ok(),
        None => false,
    }
}

/// Block until the next phrase (or timeout).
pub fn wait_phrase(timeout: Duration) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    *PHRASE_WAITER.lock() = Some(tx);
    let got = rx.recv_timeout(timeout).ok();
    PHRASE_WAITER.lock().take();
    got
}

/// Commands with interactive steps must not block the audio loop.
pub fn is_interactive(cmd: &JCommand) -> bool {
    cmd.steps.iter().any(|s| matches!(s, Step::WaitPhrase { .. } | Step::AimCursor))
}

/// Run an interactive command in a background thread. Errors are logged and reported over IPC.
pub fn run_detached(
    cmd_path: PathBuf,
    cmd: JCommand,
    phrase: Option<String>,
    slots: Option<HashMap<String, SlotValue>>,
) -> Result<bool, String> {
    // validate now so that block errors are reported to the caller
    steps::parse_blocks(&cmd.steps).map_err(|e| format!("{}: {}", cmd.id, e))?;
    INTERACTIVE.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let result = run(&cmd_path, &cmd, phrase.as_deref(), slots.as_ref());
        INTERACTIVE.fetch_sub(1, Ordering::SeqCst);
        if let Err(e) = result {
            error!("Command '{}' failed: {}", cmd.id, e);
            #[cfg(feature = "jarvis_app")]
            crate::ipc::send(crate::ipc::IpcEvent::Error { message: format!("{}: {}", cmd.id, e) });
        }
    });
    // keep listening: the command will ask for phrases
    Ok(true)
}

/// Read text aloud with the Windows voice (blocks until done).
pub fn speak(text: &str) -> Result<(), String> {
    crate::audio::while_speaking(|| platform::say(text))
}

pub fn get_var(name: &str) -> Option<String> {
    VARIABLES.lock().get(name).cloned()
}

pub fn set_var(name: &str, value: &str) {
    VARIABLES.lock().insert(name.to_string(), value.to_string());
}

enum Flow {
    Next,
    Break,
}

struct Ctx<'a> {
    cmd_path: &'a Path,
    phrase: String,
    locals: HashMap<String, String>,
}

impl Ctx<'_> {
    fn lookup(&self, name: &str) -> Option<String> {
        if let Some(v) = self.locals.get(name) {
            return Some(v.clone());
        }
        if matches!(name, "фраза" | "phrase") {
            return Some(self.phrase.clone());
        }
        get_var(name)
    }

    fn fill(&self, text: &str) -> String {
        steps::fill_template(text, |n| self.lookup(n))
    }
}

pub fn run(
    cmd_path: &Path,
    cmd: &JCommand,
    phrase: Option<&str>,
    slots: Option<&HashMap<String, SlotValue>>,
) -> Result<bool, String> {
    let tree = steps::parse_blocks(&cmd.steps).map_err(|e| format!("{}: {}", cmd.id, e))?;
    let phrase = phrase.unwrap_or("").to_string();

    let mut locals = HashMap::new();

    // values from "{placeholder}" patterns in the command's phrases
    if !phrase.is_empty() {
        let lang = i18n::get_language();
        let mut patterns: Vec<String> = cmd.get_phrases(&lang).iter().cloned().collect();
        patterns.extend(cmd.get_all_phrases());
        for p in patterns.iter().filter(|p| p.contains('{')) {
            if let Some(values) = steps::match_pattern(p, &phrase) {
                for (name, value) in values {
                    // spoken numbers become digits ("третью" -> "3"); the words stay in {имя_текст}
                    let digits = crate::numbers::normalize(&value);
                    if digits != value {
                        locals.insert(format!("{}_текст", name), value);
                    }
                    locals.insert(name, digits);
                }
                break;
            }
        }
    }

    // slots from the slot extractor win over pattern matches
    if let Some(slots) = slots {
        for (k, v) in slots {
            let text = match v {
                SlotValue::Text(t) => t.clone(),
                SlotValue::Number(n) => n.to_string(),
            };
            locals.insert(k.clone(), text);
        }
    }

    let mut ctx = Ctx { cmd_path, phrase, locals };
    info!("Running steps command '{}' ({} steps)", cmd.id, cmd.steps.len());
    run_nodes(&tree, &mut ctx)?;
    Ok(false)
}

fn run_nodes(nodes: &[Node], ctx: &mut Ctx) -> Result<Flow, String> {
    for node in nodes {
        if let Flow::Break = run_node(node, ctx)? {
            return Ok(Flow::Break);
        }
    }
    Ok(Flow::Next)
}

fn run_node(node: &Node, ctx: &mut Ctx) -> Result<Flow, String> {
    match node {
        Node::Step(step) => run_step(step, ctx),
        Node::If { cond, then, otherwise } => {
            if check(cond, ctx)? {
                run_nodes(then, ctx)
            } else {
                run_nodes(otherwise, ctx)
            }
        }
        Node::Random(children) => match children.choose(&mut rand::thread_rng()) {
            Some(child) => run_node(child, ctx),
            None => Ok(Flow::Next),
        },
        Node::Repeat { times, body } => {
            for _ in 0..(*times).min(MAX_REPEAT) {
                if let Flow::Break = run_nodes(body, ctx)? {
                    break;
                }
            }
            Ok(Flow::Next)
        }
        Node::While { cond, body } => {
            let mut n = 0;
            while check(cond, ctx)? {
                n += 1;
                if n > MAX_WHILE {
                    return Err(format!("loop stopped after {} iterations", MAX_WHILE));
                }
                if let Flow::Break = run_nodes(body, ctx)? {
                    break;
                }
            }
            Ok(Flow::Next)
        }
    }
}

fn compare(left: &str, op: &CompareOp, right: &str) -> bool {
    let num = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok();
    match op {
        CompareOp::Eq => left.trim().to_lowercase() == right.trim().to_lowercase(),
        CompareOp::Ne => left.trim().to_lowercase() != right.trim().to_lowercase(),
        CompareOp::Contains => left.to_lowercase().contains(&right.to_lowercase()),
        CompareOp::Gt => matches!((num(left), num(right)), (Some(a), Some(b)) if a > b),
        CompareOp::Lt => matches!((num(left), num(right)), (Some(a), Some(b)) if a < b),
        CompareOp::Empty => left.trim().is_empty(),
        CompareOp::NotEmpty => !left.trim().is_empty(),
    }
}

fn check(cond: &Step, ctx: &Ctx) -> Result<bool, String> {
    match cond {
        Step::IfAppActive { apps } => {
            let active = platform::foreground_process().unwrap_or_default();
            Ok(apps.iter().any(|a| process_matches(&active, &ctx.fill(a))))
        }
        Step::IfAppRunning { apps } => {
            let running = platform::running_processes();
            Ok(apps.iter().any(|a| {
                let a = ctx.fill(a);
                running.iter().any(|p| process_matches(p, &a))
            }))
        }
        Step::IfText { text, process } => {
            super::uia::has_text(platform::window_of(&ctx.fill(process))?, &ctx.fill(text))
        }
        Step::IfVar { name, op, value } | Step::WhileVar { name, op, value } => {
            // accept both "имя" and "{имя}"
            let left = ctx.lookup(name.trim().trim_start_matches('{').trim_end_matches('}').trim()).unwrap_or_default();
            Ok(compare(&left, op, &ctx.fill(value)))
        }
        Step::IfSiteOpen { sites } => {
            let state = browser::request("state", json!({}))?;
            let url = state["url"].as_str().unwrap_or("").to_lowercase();
            Ok(sites.iter().any(|s| {
                let s = ctx.fill(s).trim().to_lowercase();
                !s.is_empty() && url.contains(&s)
            }))
        }
        Step::IfSiteSelection => {
            let state = browser::request("state", json!({}))?;
            let selection = state["selection"].as_str().unwrap_or("").trim().to_string();
            set_var("выделение", &selection);
            Ok(!selection.is_empty())
        }
        other => Err(format!("`{}` is not a condition", steps::step_name(other))),
    }
}

fn process_matches(process: &str, wanted: &str) -> bool {
    let strip = |s: &str| s.trim().trim_end_matches(".exe").trim_end_matches(".EXE").to_lowercase();
    !wanted.trim().is_empty() && strip(process) == strip(wanted)
}

fn run_step(step: &Step, ctx: &mut Ctx) -> Result<Flow, String> {
    info!("  step `{}`", steps::step_name(step));
    debug!("step: {:?}", step);
    match step {
        Step::Break => return Ok(Flow::Break),
        Step::Comment { .. } => {}

        Step::Open { target, args } => {
            let target = ctx.fill(target);
            let target = if looks_like_site(&target) { as_url(&target) } else { resolve_local(ctx.cmd_path, &target) };
            let args: Vec<String> = args.iter().map(|a| ctx.fill(a)).collect();
            platform::open(&target, &args).map_err(|e| format!("open {}: {}", target, e))?;
        }
        Step::Close { process } => platform::close(&ctx.fill(process))?,
        Step::ShowWindow { process } => platform::show_window(&ctx.fill(process))?,

        Step::Http { method, url, body, save_to } => {
            let url = ctx.fill(url);
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .map_err(|e| e.to_string())?;
            let req = match method {
                HttpMethod::Get => client.get(&url),
                HttpMethod::Post => client.post(&url),
                HttpMethod::Put => client.put(&url),
                HttpMethod::Delete => client.delete(&url),
            };
            let req = if body.is_empty() { req } else { req.body(ctx.fill(body)) };
            let text = req.send().and_then(|r| r.text()).map_err(|e| format!("HTTP {}: {}", url, e))?;
            if !save_to.is_empty() {
                set_var(save_to, &text);
            }
        }

        Step::Bat { script, wait } => platform::run_bat(&ctx.fill(script), *wait)?,
        Step::Say { text } => speak(&ctx.fill(text))?,
        Step::Play { sound } => {
            let sound = ctx.fill(sound);
            let as_path = resolve_local(ctx.cmd_path, &sound);
            if Path::new(&as_path).is_file() {
                crate::audio::play_sound(&PathBuf::from(as_path));
            } else {
                crate::voices::play_random_from(&[sound]);
            }
        }
        Step::RunPhrase { phrase } => {
            let phrase = ctx.fill(phrase);
            match PHRASE_HANDLER.get() {
                Some(h) => h(phrase),
                None => return Err("running phrases is not available here".into()),
            }
        }

        Step::Wait { ms } => std::thread::sleep(Duration::from_millis(*ms)),
        Step::Schedule { phrase, delay_ms } => {
            let phrase = ctx.fill(phrase);
            let handler = PHRASE_HANDLER.get().cloned()
                .ok_or("running phrases is not available here")?;
            let delay = Duration::from_millis(*delay_ms);
            std::thread::spawn(move || {
                std::thread::sleep(delay);
                handler(phrase);
            });
        }
        Step::SetVar { name, value } => {
            let value = ctx.fill(value);
            ctx.locals.remove(name);
            set_var(name, &value);
        }
        Step::TogglePack { pack, enabled } => {
            let pack = ctx.fill(pack);
            let now = enabled.unwrap_or_else(|| !super::is_pack_enabled(&pack));
            super::set_pack_enabled(&pack, now)?;
            if let Some(reload) = RELOAD_HANDLER.get() {
                reload();
            }
        }
        Step::Notify { title, text } => {
            let title = if title.is_empty() { "Jarvis".to_string() } else { ctx.fill(title) };
            platform::notify(&title, &ctx.fill(text));
        }

        Step::AskAi { prompt, save_to, say } => {
            let answer = crate::ai::ask(&ctx.fill(prompt))?;
            ctx.locals.remove(save_to);
            set_var(save_to, &answer);
            if *say {
                speak(&crate::ai::for_speech(&answer))?;
            }
        }

        Step::Keys { combo, mode } => input::keys(&ctx.fill(combo), mode)?,
        Step::MoveCursor { x, y, relative } => input::move_cursor(*x, *y, *relative)?,
        Step::Mouse { button, kind } => input::mouse(button, kind)?,
        Step::Scroll { amount, horizontal } => input::scroll(*amount, *horizontal)?,
        Step::TypeText { text } => input::type_text(&ctx.fill(text))?,

        Step::WaitPhrase { save_to, timeout_ms } => {
            let heard = wait_phrase(Duration::from_millis(*timeout_ms)).unwrap_or_default();
            ctx.locals.remove(save_to);
            let digits = crate::numbers::normalize(&heard);
            if digits != heard {
                set_var(&format!("{}_текст", save_to), &heard);
            }
            set_var(save_to, &digits);
        }
        Step::AimCursor => super::aim::run(|t| wait_phrase(t))?,
        Step::HoverElement { name } => super::uia::hover(&ctx.fill(name))?,
        Step::Clock { action, value, text } => clock_step(action, &ctx.fill(value), &ctx.fill(text))?,
        Step::WaitText { text, process, timeout_ms } => {
            let (text, process) = (ctx.fill(text), ctx.fill(process));
            let deadline = std::time::Instant::now() + Duration::from_millis(*timeout_ms);
            loop {
                // the window may appear later, so look it up on every try
                let found = match platform::window_of(&process) {
                    Ok(window) => super::uia::has_text(window, &text).unwrap_or(false),
                    Err(_) => false,
                };
                if found {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    let place = if process.is_empty() { "the active window".to_string() } else { process.clone() };
                    return Err(format!("“{}” did not appear in {} within {} ms", text, place, timeout_ms));
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }

        Step::WebOpen { url } => {
            let url = as_url(&ctx.fill(url));
            if browser::request("open", json!({ "url": url })).is_err() {
                platform::open(&url, &[]).map_err(|e| format!("open {}: {}", url, e))?;
            }
        }
        Step::WebPopup { url } => {
            let url = as_url(&ctx.fill(url));
            if browser::request("popup", json!({ "url": url })).is_err() {
                platform::open_popup(&url)?;
            }
        }
        Step::WebJs { code } => {
            let out = browser::request("js", json!({ "code": ctx.fill(code) }))?;
            set_var("результат", &value_text(&out));
        }
        Step::WebClick { selector } => { browser::request("click", json!({ "selector": ctx.fill(selector) }))?; }
        Step::WebFocus { selector } => { browser::request("focus", json!({ "selector": ctx.fill(selector) }))?; }
        Step::WebOpenSelect { selector } => { browser::request("open_select", json!({ "selector": ctx.fill(selector) }))?; }
        Step::WebSelect { selector, value } => {
            browser::request("select", json!({ "selector": ctx.fill(selector), "value": ctx.fill(value) }))?;
        }
        Step::WebGetText { selector, save_to } => {
            let out = browser::request("get_text", json!({ "selector": ctx.fill(selector) }))?;
            ctx.locals.remove(save_to);
            set_var(save_to, &value_text(&out));
        }
        Step::WebFetchText { url, selector, save_to, max_chars } => {
            let text = browser::fetch_text(&as_url(&ctx.fill(url)), &ctx.fill(selector), *max_chars)?;
            ctx.locals.remove(save_to);
            set_var(save_to, &text);
        }

        // blocks never reach here: parse_blocks turns them into nodes
        Step::IfAppActive { .. } | Step::IfAppRunning { .. } | Step::IfSiteOpen { .. }
        | Step::IfSiteSelection | Step::IfText { .. } | Step::IfVar { .. } | Step::Random | Step::Repeat { .. }
        | Step::WhileVar { .. } | Step::Else | Step::End => {
            return Err(format!("unexpected `{}`", steps::step_name(step)));
        }
    }
    Ok(Flow::Next)
}

/// "youtube.com" or "www.site.ru/page": a web address typed without https://
fn looks_like_site(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.contains(char::is_whitespace) || t.contains('\\') || t.contains(':') {
        return false;
    }
    let host = t.split('/').next().unwrap_or("");
    let Some((name, tld)) = host.rsplit_once('.') else { return false };
    const FILE_TYPES: [&str; 12] = ["exe", "bat", "cmd", "lnk", "msi", "txt", "ahk", "ps1", "lua", "png", "jpg", "mp3"];
    !name.is_empty()
        && (2..=6).contains(&tld.len())
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && !FILE_TYPES.contains(&tld.to_ascii_lowercase().as_str())
}

/// Add https:// to addresses typed without a scheme.
fn as_url(text: &str) -> String {
    let t = text.trim();
    if t.contains("://") || t.starts_with("mailto:") || !looks_like_site(t) {
        t.to_string()
    } else {
        format!("https://{}", t)
    }
}

fn value_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Paths without a folder are looked up next to command.toml first.
fn resolve_local(cmd_path: &Path, target: &str) -> String {
    let local = cmd_path.join(target);
    if !target.contains("://") && local.exists() {
        local.to_string_lossy().to_string()
    } else {
        target.to_string()
    }
}

pub(crate) mod input {
    use super::{ClickKind, MouseButton};
    use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};

    fn enigo() -> Result<Enigo, String> {
        Enigo::new(&Settings::default()).map_err(|e| format!("input: {}", e))
    }

    fn parse_key(name: &str) -> Result<Key, String> {
        let n = name.trim().to_lowercase();
        let key = match n.as_str() {
            "ctrl" | "control" | "ктрл" => Key::Control,
            "shift" | "шифт" => Key::Shift,
            "alt" | "альт" => Key::Alt,
            "win" | "meta" | "super" | "вин" => Key::Meta,
            "enter" | "return" | "ввод" => Key::Return,
            "esc" | "escape" => Key::Escape,
            "tab" => Key::Tab,
            "space" | "пробел" => Key::Space,
            "backspace" => Key::Backspace,
            "delete" | "del" => Key::Delete,
            "up" => Key::UpArrow,
            "down" => Key::DownArrow,
            "left" => Key::LeftArrow,
            "right" => Key::RightArrow,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" | "pgup" => Key::PageUp,
            "pagedown" | "pgdn" => Key::PageDown,
            "printscreen" | "prtsc" => Key::PrintScr,
            "volumeup" => Key::VolumeUp,
            "volumedown" => Key::VolumeDown,
            "volumemute" | "mute" => Key::VolumeMute,
            "playpause" => Key::MediaPlayPause,
            "next" => Key::MediaNextTrack,
            "prev" | "previous" => Key::MediaPrevTrack,
            f if f.len() >= 2 && f.starts_with('f') && f[1..].parse::<u8>().is_ok() => {
                match f[1..].parse::<u8>().unwrap() {
                    1 => Key::F1, 2 => Key::F2, 3 => Key::F3, 4 => Key::F4, 5 => Key::F5, 6 => Key::F6,
                    7 => Key::F7, 8 => Key::F8, 9 => Key::F9, 10 => Key::F10, 11 => Key::F11, 12 => Key::F12,
                    _ => return Err(format!("unknown key `{}`", name)),
                }
            }
            "insert" | "ins" => Key::Other(0x2D),
            "capslock" => Key::CapsLock,
            "menu" | "apps" | "contextmenu" => Key::Other(0x5D),
            "pause" => Key::Other(0x13),
            "scrolllock" => Key::Other(0x91),
            "numlock" => Key::Other(0x90),
            "stop" | "mediastop" => Key::Other(0xB2),
            n if n.starts_with("num") && n.len() == 4 && n.as_bytes()[3].is_ascii_digit() => {
                Key::Other(0x60 + (n.as_bytes()[3] - b'0') as u32)
            }
            "num*" | "multiply" => Key::Other(0x6A),
            "num+" | "add" => Key::Other(0x6B),
            "num-" | "subtract" => Key::Other(0x6D),
            "num." | "decimal" => Key::Other(0x6E),
            "num/" | "divide" => Key::Other(0x6F),
            "plus" => Key::Other(0xBB),
            "comma" => Key::Other(0xBC),
            s if s.chars().count() == 1 => {
                let c = s.chars().next().unwrap();
                match virtual_key(c) {
                    Some(vk) => Key::Other(vk),
                    None => Key::Unicode(c),
                }
            }
            _ => return Err(format!("unknown key `{}`", name)),
        };
        Ok(key)
    }

    /// Windows virtual-key code for a key on the main block, so that shortcuts like
    /// ctrl+w work in any keyboard layout (typing the letter as text does not trigger shortcuts).
    /// Russian letters map to the same physical keys as on a ЙЦУКЕН keyboard.
    fn virtual_key(c: char) -> Option<u32> {
        if !cfg!(windows) {
            return None;
        }
        const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбюё";
        const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`";
        let c = match RU.chars().position(|r| r == c) {
            Some(i) => EN.chars().nth(i)?,
            None => c,
        };
        let vk = match c {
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
        };
        Some(vk)
    }

    pub fn keys(combo: &str, mode: &str) -> Result<(), String> {
        let mut e = enigo()?;
        let mut first = true;
        for part in combo.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let keys: Vec<Key> = part.split('+').map(parse_key).collect::<Result<_, _>>()?;
            if !first {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            first = false;
            if mode != "up" {
                for k in &keys {
                    e.key(*k, Direction::Press).map_err(|e| e.to_string())?;
                }
            }
            if mode != "down" {
                for k in keys.iter().rev() {
                    e.key(*k, Direction::Release).map_err(|e| e.to_string())?;
                }
            }
        }
        if first {
            return Err("empty key combination".into());
        }
        Ok(())
    }

    pub fn type_text(text: &str) -> Result<(), String> {
        enigo()?.text(text).map_err(|e| e.to_string())
    }

    pub fn move_cursor(x: i32, y: i32, relative: bool) -> Result<(), String> {
        let coord = if relative { Coordinate::Rel } else { Coordinate::Abs };
        enigo()?.move_mouse(x, y, coord).map_err(|e| e.to_string())
    }

    pub fn mouse(button: &MouseButton, kind: &ClickKind) -> Result<(), String> {
        let b = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
        };
        let mut e = enigo()?;
        let r = match kind {
            ClickKind::Click => e.button(b, Direction::Click),
            ClickKind::Double => e.button(b, Direction::Click).and_then(|_| e.button(b, Direction::Click)),
            ClickKind::Down => e.button(b, Direction::Press),
            ClickKind::Up => e.button(b, Direction::Release),
        };
        r.map_err(|e| e.to_string())
    }

    pub fn scroll(amount: i32, horizontal: bool) -> Result<(), String> {
        let axis = if horizontal { Axis::Horizontal } else { Axis::Vertical };
        enigo()?.scroll(amount, axis).map_err(|e| e.to_string())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn parses_key_names() {
            for k in ["ctrl", "Shift", "alt", "win", "esc", "f5", "f12", "d", "1", "pageup"] {
                assert!(super::parse_key(k).is_ok(), "{}", k);
            }
            assert!(super::parse_key("f13").is_err());
            assert!(super::parse_key("nope").is_err());
        }
    }
}

// ### TIME, TIMERS, ALARMS, STOPWATCH

struct Timer {
    id: u64,
    at: chrono::NaiveDateTime,
    label: String,
}

static TIMERS: Lazy<Mutex<Vec<Timer>>> = Lazy::new(|| Mutex::new(Vec::new()));
static NEXT_TIMER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static STOPWATCH: Lazy<Mutex<Option<std::time::Instant>>> = Lazy::new(|| Mutex::new(None));

fn tr(ru: &str, en: &str) -> String {
    if i18n::get_language() == "en" { en.to_string() } else { ru.to_string() }
}

/// Run `message` at `at` in the background (spoken and shown as a notification).
fn schedule_alert(at: chrono::NaiveDateTime, label: String, message: String) {
    let id = NEXT_TIMER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    TIMERS.lock().push(Timer { id, at, label });
    std::thread::spawn(move || {
        loop {
            if !TIMERS.lock().iter().any(|t| t.id == id) {
                return; // cancelled
            }
            if crate::clock::now() >= at {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        TIMERS.lock().retain(|t| t.id != id);
        info!("Timer {} went off: {}", id, message);
        platform::notify("Jarvis", &message);
        if let Err(e) = speak(&message) {
            warn!("Timer speech failed: {}", e);
        }
    });
}

fn clock_step(action: &str, value: &str, text: &str) -> Result<(), String> {
    use crate::clock::*;
    let lang = i18n::get_language();
    let now = now();
    match action {
        "say_time" => speak(&format!("{} {}", tr("Сейчас", "It is"), spoken_time(now.time(), &lang)))?,
        "say_date" => speak(&format!("{} {}", tr("Сегодня", "Today is"), spoken_date(now.date(), &lang)))?,
        "timer" => {
            let Some(secs) = parse_duration(value) else {
                speak(&tr("Не понял, на сколько поставить таймер.", "I did not catch how long the timer should be."))?;
                return Err(format!("timer: cannot read a duration from “{}”", value));
            };
            let label = spoken_duration(secs, &lang);
            let message = if text.trim().is_empty() {
                format!("{} {}", tr("Время вышло. Таймер на", "Time is up. The timer for"), label)
            } else {
                text.to_string()
            };
            schedule_alert(now + chrono::Duration::seconds(secs), format!("{} {}", tr("таймер на", "timer for"), label), message);
            speak(&format!("{} {}", tr("Таймер на", "Timer set for"), label))?;
        }
        "alarm" => {
            let Some(time) = parse_clock_time(value) else {
                speak(&tr("Не понял, на какое время ставить будильник.", "I did not catch the alarm time."))?;
                return Err(format!("alarm: cannot read a time from “{}”", value));
            };
            let at = next_occurrence(time, now);
            let spoken = spoken_time(time, &lang);
            let message = if text.trim().is_empty() {
                format!("{} {}", tr("Подъём, сэр. Сейчас", "Wake up, sir. It is"), spoken)
            } else {
                text.to_string()
            };
            schedule_alert(at, format!("{} {}", tr("будильник на", "alarm at"), spoken), message);
            speak(&format!("{} {}", tr("Будильник на", "Alarm set for"), spoken))?;
        }
        "remind" => {
            let Some((at, what)) = parse_reminder(value, now) else {
                speak(&tr("Не понял, когда напомнить.", "I did not catch when to remind you."))?;
                return Err(format!("remind: cannot read a time from “{}”", value));
            };
            let what = if what.is_empty() { text.to_string() } else { what };
            let message = if what.is_empty() {
                tr("Вы просили напомнить.", "You asked me to remind you.")
            } else {
                format!("{} {}", tr("Напоминаю:", "Reminder:"), what)
            };
            let when = if at.date() == now.date() {
                format!("{} {}", tr("в", "at"), spoken_time(at.time(), &lang))
            } else {
                format!("{} {}", tr("завтра в", "tomorrow at"), spoken_time(at.time(), &lang))
            };
            schedule_alert(at, format!("{} {}", tr("напоминание", "reminder"), when), message);
            speak(&format!("{} {}", tr("Хорошо, напомню", "OK, I will remind you"), when))?;
        }
        "timers_list" => {
            let timers = TIMERS.lock();
            if timers.is_empty() {
                drop(timers);
                speak(&tr("Таймеров и будильников нет.", "There are no timers or alarms."))?;
            } else {
                let mut list: Vec<String> = timers
                    .iter()
                    .map(|t| {
                        let left = (t.at - now).num_seconds().max(0);
                        format!("{}, {} {}", t.label, tr("осталось", "left"), spoken_duration(left, &lang))
                    })
                    .collect();
                list.sort();
                drop(timers);
                speak(&list.join(". "))?;
            }
        }
        "timers_cancel" => {
            let n = { let mut t = TIMERS.lock(); let n = t.len(); t.clear(); n };
            speak(&if n == 0 { tr("Отменять нечего.", "Nothing to cancel.") } else { tr("Все таймеры и напоминания отменены.", "All timers and reminders are cancelled.") })?;
        }
        "stopwatch_start" => {
            *STOPWATCH.lock() = Some(std::time::Instant::now());
            speak(&tr("Секундомер запущен.", "Stopwatch started."))?;
        }
        "stopwatch_say" | "stopwatch_stop" => {
            let started = if action == "stopwatch_stop" { STOPWATCH.lock().take() } else { *STOPWATCH.lock() };
            match started {
                Some(t) => {
                    let secs = t.elapsed().as_secs() as i64;
                    let lead = if action == "stopwatch_stop" { tr("Секундомер остановлен:", "Stopwatch stopped at") } else { tr("На секундомере", "The stopwatch shows") };
                    set_var("секундомер", &secs.to_string());
                    speak(&format!("{} {}", lead, spoken_duration(secs, &lang)))?;
                }
                None => speak(&tr("Секундомер не запущен.", "The stopwatch is not running."))?,
            }
        }
        other => return Err(format!("clock: unknown action `{}`", other)),
    }
    Ok(())
}

mod platform {
    use super::*;
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

    fn system() -> System {
        let mut sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys
    }

    pub fn running_processes() -> Vec<String> {
        system().processes().values().map(|p| p.name().to_string_lossy().to_string()).collect()
    }

    fn pids_of(process: &str) -> Vec<u32> {
        system().processes().iter()
            .filter(|(_, p)| process_matches(&p.name().to_string_lossy(), process))
            .map(|(pid, _)| pid.as_u32())
            .collect()
    }

    pub fn open(target: &str, args: &[String]) -> std::io::Result<()> {
        #[cfg(windows)]
        {
            if target.contains("://") && args.is_empty() {
                // cmd would split URLs at `&`
                Command::new("rundll32").args(["url.dll,FileProtocolHandler", target]).spawn()?;
            } else {
                // `start` resolves programs from PATH/App Paths, files, folders and URLs
                Command::new("cmd").args(["/C", "start", ""]).arg(target).args(args).spawn()?;
            }
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(target).args(args).spawn()?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if args.is_empty() && (target.contains("://") || Path::new(target).exists()) {
                Command::new("xdg-open").arg(target).spawn()?;
            } else {
                Command::new(target).args(args).spawn()?;
            }
        }
        Ok(())
    }

    /// A small browser window without tabs (Edge app mode), or a normal tab as a fallback.
    pub fn open_popup(url: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            let candidates = ["ProgramFiles(x86)", "ProgramFiles"].iter()
                .filter_map(|v| std::env::var(v).ok())
                .map(|dir| PathBuf::from(dir).join(r"Microsoft\Edge\Application\msedge.exe"));
            for edge in candidates {
                if edge.is_file() {
                    return Command::new(edge)
                        .arg(format!("--app={}", url))
                        .arg("--window-size=900,700")
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("msedge: {}", e));
                }
            }
        }
        open(url, &[]).map_err(|e| format!("open {}: {}", url, e))
    }

    pub fn close(process: &str) -> Result<(), String> {
        let pids = pids_of(process);
        if pids.is_empty() {
            return Ok(()); // nothing to close
        }
        let sys = system();
        for pid in pids {
            if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
                p.kill();
            }
        }
        Ok(())
    }

    pub fn run_bat(script: &str, wait: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            use std::io::Write;
            let mut file = tempfile::Builder::new()
                .prefix("jarvis-")
                .suffix(".bat")
                .tempfile()
                .map_err(|e| e.to_string())?;
            // UTF-8 so Cyrillic paths and text survive
            writeln!(file, "@chcp 65001 >nul").map_err(|e| e.to_string())?;
            file.write_all(script.replace('\n', "\r\n").as_bytes()).map_err(|e| e.to_string())?;
            let path = file.into_temp_path();
            let mut child = Command::new("cmd").arg("/C").arg(&*path).spawn().map_err(|e| e.to_string())?;
            if wait {
                child.wait().map_err(|e| e.to_string())?;
            } else {
                // the script must outlive this call; Windows cleans the temp folder
                let _ = path.keep();
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let mut child = Command::new("sh").arg("-c").arg(script).spawn().map_err(|e| e.to_string())?;
            if wait {
                child.wait().map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }

    pub fn say(text: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            use std::io::Write;
            use std::process::Stdio;
            // offline Windows speech (System.Speech); text goes through stdin, never the command line
            let script = "Add-Type -AssemblyName System.Speech; \
                $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                [Console]::InputEncoding = [Text.Encoding]::UTF8; \
                $s.Speak([Console]::In.ReadToEnd())";
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut child = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .stdin(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
            // saying the wake word kills this process (see audio::interrupt_speech)
            crate::audio::set_tts_process(Some(child.id()));
            let written = child.stdin.take().unwrap().write_all(text.as_bytes());
            let waited = child.wait();
            crate::audio::set_tts_process(None);
            written.map_err(|e| e.to_string())?;
            waited.map_err(|e| e.to_string())?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            info!("say: {}", text);
            Ok(())
        }
    }

    pub fn notify(title: &str, text: &str) {
        info!("notify: {} - {}", title, text);
        #[cfg(windows)]
        {
            use winrt_notification::{Duration as ToastDuration, Toast};
            if let Err(e) = Toast::new(Toast::POWERSHELL_APP_ID)
                .title(title)
                .text1(text)
                .duration(ToastDuration::Short)
                .show()
            {
                warn!("Failed to show notification: {}", e);
            }
        }
    }

    #[cfg(windows)]
    pub fn foreground_process() -> Option<String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let pid = unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid
        };
        system().process(sysinfo::Pid::from_u32(pid)).map(|p| p.name().to_string_lossy().to_string())
    }

    #[cfg(not(windows))]
    pub fn foreground_process() -> Option<String> {
        None
    }

    #[cfg(windows)]
    /// Main visible window of a process (0 = the active window when `process` is empty).
    pub fn window_of(process: &str) -> Result<isize, String> {
        use windows_sys::core::BOOL;
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
        };

        if process.trim().is_empty() {
            return Ok(unsafe { GetForegroundWindow() } as isize);
        }

        struct Search {
            pids: Vec<u32>,
            found: HWND,
        }

        unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
            let search = &mut *(data as *mut Search);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            // top-level, visible, not owned by another window (skips tool windows and popups)
            if search.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
                search.found = hwnd;
                return 0; // stop
            }
            1
        }

        let mut search = Search { pids: pids_of(process), found: std::ptr::null_mut() };
        if search.pids.is_empty() {
            return Err(format!("{} is not running", process));
        }
        unsafe {
            EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
        }
        if search.found.is_null() {
            return Err(format!("{} has no visible window", process));
        }
        Ok(search.found as isize)
    }

    #[cfg(windows)]
    pub fn show_window(process: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
        };

        if process.trim().is_empty() {
            return Err("show_window: the program is not set".into());
        }
        let hwnd = window_of(process)? as HWND;
        unsafe {
            ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
            // Windows only lets the foreground app hand focus over; a tap of Alt lifts that lock
            keybd_event(VK_MENU as u8, 0, 0, 0);
            keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        }
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn window_of(process: &str) -> Result<isize, String> {
        Err(format!("window_of({}) is only supported on Windows", process))
    }

    #[cfg(not(windows))]
    pub fn show_window(process: &str) -> Result<(), String> {
        Err(format!("show_window({}) is only supported on Windows", process))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_sites_without_scheme() {
        assert_eq!(as_url("youtube.com"), "https://youtube.com");
        assert_eq!(as_url("www.youtube.com/feed"), "https://www.youtube.com/feed");
        assert_eq!(as_url("https://vk.com"), "https://vk.com");
        assert_eq!(as_url("notepad"), "notepad");
        assert_eq!(as_url("setup.exe"), "setup.exe");
        assert_eq!(as_url(r"C:\Games\game.exe"), r"C:\Games\game.exe");
    }

    #[test]
    fn compares_values() {
        assert!(compare("Привет", &CompareOp::Eq, "привет "));
        assert!(compare("10", &CompareOp::Gt, "9,5"));
        assert!(!compare("abc", &CompareOp::Lt, "1"));
        assert!(compare("hello world", &CompareOp::Contains, "WORLD"));
        assert!(compare(" ", &CompareOp::Empty, ""));
    }

    #[test]
    fn matches_process_names() {
        assert!(process_matches("chrome.exe", "Chrome"));
        assert!(process_matches("CalculatorApp.exe", "calculatorapp.exe"));
        assert!(!process_matches("chrome.exe", ""));
    }

    fn cmd(steps_toml: &str) -> JCommand {
        toml::from_str(&format!("id = \"t\"\ntype = \"steps\"\nphrases.ru = [\"запомни {{слово}}\"]\n{}", steps_toml)).unwrap()
    }

    #[test]
    fn runs_variables_loops_and_conditions() {
        let c = cmd(r#"steps = [
            { do = "set_var", name = "t_count", value = "0" },
            { do = "repeat", times = 3 },
              { do = "if_var", name = "t_count", op = "eq", value = "0" },
                { do = "set_var", name = "t_count", value = "1" },
              { do = "else" },
                { do = "set_var", name = "t_count", value = "{t_count}1" },
              { do = "end" },
            { do = "end" },
            { do = "set_var", name = "t_word", value = "{слово}" },
            { do = "while_var", name = "t_word", op = "not_empty" },
              { do = "set_var", name = "t_word", value = "" },
              { do = "break" },
            { do = "end" },
            { do = "set_var", name = "t_after", value = "yes" },
        ]"#);
        run(Path::new("."), &c, Some("запомни яблоко"), None).unwrap();
        assert_eq!(get_var("t_count").as_deref(), Some("111"));
        assert_eq!(get_var("t_word").as_deref(), Some(""));
        assert_eq!(get_var("t_after").as_deref(), Some("yes"));
    }

    #[test]
    fn break_outside_loop_stops_command() {
        let c = cmd(r#"steps = [
            { do = "set_var", name = "t_stop", value = "before" },
            { do = "break" },
            { do = "set_var", name = "t_stop", value = "after" },
        ]"#);
        run(Path::new("."), &c, None, None).unwrap();
        assert_eq!(get_var("t_stop").as_deref(), Some("before"));
    }
}
