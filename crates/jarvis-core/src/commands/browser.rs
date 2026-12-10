// Bridge to the Jarvis browser extension (Chrome, Edge, Yandex, Opera) and plain page fetching.
//
// The extension connects to ws://127.0.0.1:9713. Requests are JSON objects
// `{ "id": 1, "action": "click", ...args }`, replies are `{ "id": 1, "ok": true, "result": ... }`
// or `{ "id": 1, "ok": false, "error": "..." }`. Messages without `id` (keep-alive) are ignored.

use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Error as WsError, Message};

pub const PORT: u16 = 9713;
const REPLY_TIMEOUT: Duration = Duration::from_secs(8);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static CONNECTION: AtomicU64 = AtomicU64::new(0);
static OUTBOX: Lazy<Mutex<Option<(u64, mpsc::Sender<String>)>>> = Lazy::new(|| Mutex::new(None));
static PENDING: Lazy<Mutex<HashMap<u64, mpsc::Sender<Value>>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// Start listening for the extension (called once by the assistant).
pub fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
                Ok(l) => l,
                Err(e) => {
                    warn!("Browser bridge: cannot listen on port {}: {}", PORT, e);
                    return;
                }
            };
            info!("Browser bridge listening on ws://127.0.0.1:{}", PORT);
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || serve(stream));
            }
        });
    });
}

pub fn is_connected() -> bool {
    OUTBOX.lock().is_some()
}

/// Only browser extensions may connect, not web pages.
fn check_origin(req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
    let origin = req.headers().get("origin").and_then(|o| o.to_str().ok()).unwrap_or("");
    if origin.starts_with("chrome-extension://") || origin.starts_with("moz-extension://")
        || origin.starts_with("extension://")
    {
        Ok(resp)
    } else {
        let mut deny = ErrorResponse::new(Some("only the Jarvis browser extension may connect".into()));
        *deny.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
        Err(deny)
    }
}

fn serve(stream: TcpStream) {
    let mut ws = match tungstenite::accept_hdr(stream, check_origin) {
        Ok(ws) => ws,
        Err(e) => {
            debug!("Browser bridge: handshake failed: {}", e);
            return;
        }
    };
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(40)));

    let conn = CONNECTION.fetch_add(1, Ordering::SeqCst) + 1;
    let (tx, rx) = mpsc::channel::<String>();
    *OUTBOX.lock() = Some((conn, tx));
    info!("Browser extension connected");

    'conn: loop {
        while let Ok(text) = rx.try_recv() {
            if ws.send(Message::text(text)).is_err() {
                break 'conn;
            }
        }
        match ws.read() {
            Ok(Message::Text(text)) => dispatch(text.as_str()),
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(WsError::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }

    let mut outbox = OUTBOX.lock();
    if matches!(&*outbox, Some((c, _)) if *c == conn) {
        *outbox = None;
    }
    info!("Browser extension disconnected");
}

fn dispatch(text: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(text) else { return };
    let Some(id) = msg["id"].as_u64() else { return };
    if let Some(tx) = PENDING.lock().remove(&id) {
        let _ = tx.send(msg);
    }
}

/// Ask the extension to do something in the active tab.
pub fn request(action: &str, args: Value) -> Result<Value, String> {
    let sender = OUTBOX.lock().as_ref().map(|(_, tx)| tx.clone()).ok_or_else(|| {
        "the Jarvis browser extension is not connected (install it from the app folder: browser-extension)".to_string()
    })?;

    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let mut msg = json!({ "id": id, "action": action });
    if let (Some(obj), Value::Object(extra)) = (msg.as_object_mut(), args) {
        obj.extend(extra);
    }

    let (tx, rx) = mpsc::channel();
    PENDING.lock().insert(id, tx);
    if sender.send(msg.to_string()).is_err() {
        PENDING.lock().remove(&id);
        return Err("the browser extension disconnected".into());
    }

    let started = Instant::now();
    let reply = rx.recv_timeout(REPLY_TIMEOUT);
    PENDING.lock().remove(&id);
    let reply = reply.map_err(|_| format!("the browser did not answer in {:?}", started.elapsed()))?;

    if reply["ok"].as_bool() == Some(true) {
        Ok(reply["result"].clone())
    } else {
        Err(format!("browser: {}", reply["error"].as_str().unwrap_or("unknown error")))
    }
}

// ### FETCHING PAGES WITHOUT A BROWSER

/// Download a page and return its visible text, optionally only the elements matching `selector`.
pub fn fetch_text(url: &str, selector: &str, max_chars: i32) -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;
    let html = client.get(url).send().and_then(|r| r.text()).map_err(|e| format!("{}: {}", url, e))?;
    let text = html_text(&html, selector)?;
    Ok(truncate(&text, max_chars))
}

pub fn html_text(html: &str, selector: &str) -> Result<String, String> {
    use scraper::{Html, Selector};
    let doc = Html::parse_document(html);
    let css = if selector.trim().is_empty() { "body" } else { selector.trim() };
    let sel = Selector::parse(css).map_err(|e| format!("bad selector `{}`: {}", css, e))?;
    let skip = Selector::parse("script, style, noscript, template").unwrap();

    let mut parts = Vec::new();
    for el in doc.select(&sel) {
        let hidden: Vec<_> = el.select(&skip).map(|e| e.id()).collect();
        let mut text = String::new();
        for node in el.descendants() {
            if let Some(t) = node.value().as_text() {
                if node.ancestors().any(|a| hidden.contains(&a.id())) {
                    continue;
                }
                text.push_str(t);
                text.push(' ');
            }
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if parts.is_empty() {
        return Err(format!("nothing matches `{}`", css));
    }
    Ok(parts.join("\n"))
}

fn truncate(text: &str, max_chars: i32) -> String {
    if max_chars <= 0 || text.chars().count() <= max_chars as usize {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars as usize).collect();
    out.push('…');
    out
}

// ### NATIVE MESSAGING
//
// The browser starts `jarvis-app.exe chrome-extension://<id>/` and talks to it over
// stdin/stdout (4-byte little-endian length + JSON). That process only relays the
// messages to the running assistant's WebSocket above, so the extension does not
// need its own socket, keeps its service worker alive, and the host is registered
// for the extension ID below only.

pub const NATIVE_HOST: &str = "io.github.mynameiswar.jarvis";
/// ID of the bundled unpacked extension (fixed by the "key" in its manifest.json).
pub const EXTENSION_ID: &str = "hcgcghngomiecoepfldffimhjloflpbh";

/// Is this process started by a browser as a native messaging host?
pub fn native_origin_arg() -> Option<String> {
    std::env::args().skip(1).find(|a| a.starts_with("chrome-extension://"))
}

/// Register the native messaging host for Chrome, Edge, Yandex Browser and Opera
/// (current user only). Safe to call on every start.
pub fn register_native_host(config_dir: &std::path::Path) -> Result<(), String> {
    if !cfg!(windows) {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let manifest = json!({
        "name": NATIVE_HOST,
        "description": "Jarvis voice assistant",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{}/", EXTENSION_ID)],
    });
    let path = config_dir.join("native-messaging-host.json");
    std::fs::write(&path, serde_json::to_string_pretty(&manifest).unwrap()).map_err(|e| e.to_string())?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Opera and most Chromium browsers read the Chrome key
        for browser in ["Google\\Chrome", "Chromium", "Microsoft\\Edge", "Yandex\\YandexBrowser"] {
            let key = format!("HKCU\\Software\\{}\\NativeMessagingHosts\\{}", browser, NATIVE_HOST);
            let ok = std::process::Command::new("reg")
                .args(["add", &key, "/ve", "/t", "REG_SZ", "/d"])
                .arg(&path)
                .arg("/f")
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                warn!("Native messaging: could not register for {}", browser);
            }
        }
    }
    Ok(())
}

/// Run as a native messaging host: relay stdin/stdout to the assistant's WebSocket.
/// Returns when the browser closes the connection.
pub fn native_relay(origin: &str) {
    use std::io::{Read, Write};
    use tungstenite::client::IntoClientRequest;

    // browser -> relay: read frames on a separate thread
    let (from_browser, inbox) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        loop {
            let mut len = [0u8; 4];
            if stdin.read_exact(&mut len).is_err() {
                break;
            }
            let len = u32::from_le_bytes(len) as usize;
            if len > 64 * 1024 * 1024 {
                break;
            }
            let mut buf = vec![0u8; len];
            if stdin.read_exact(&mut buf).is_err() {
                break;
            }
            if from_browser.send(String::from_utf8_lossy(&buf).into_owned()).is_err() {
                break;
            }
        }
    });

    let send_to_browser = |text: &str| -> bool {
        let mut out = std::io::stdout().lock();
        let bytes = text.as_bytes();
        out.write_all(&(bytes.len() as u32).to_le_bytes()).is_ok()
            && out.write_all(bytes).is_ok()
            && out.flush().is_ok()
    };
    let status = |connected: bool| json!({ "type": "native-status", "connected": connected }).to_string();

    loop {
        // connect to the assistant (it may not be running yet)
        let mut req = format!("ws://127.0.0.1:{}", PORT).into_client_request().unwrap();
        if let Ok(v) = origin.trim_end_matches('/').parse() {
            req.headers_mut().insert("Origin", v);
        }
        let ws = TcpStream::connect(("127.0.0.1", PORT))
            .ok()
            .and_then(|s| tungstenite::client(req, s).ok().map(|(ws, _)| ws));
        let Some(mut ws) = ws else {
            // still drain the browser side so we notice when it goes away
            loop {
                match inbox.recv_timeout(Duration::from_secs(2)) {
                    Ok(_) => continue,
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            if !send_to_browser(&status(false)) {
                return;
            }
            continue;
        };
        let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(40)));
        if !send_to_browser(&status(true)) {
            return;
        }

        'conn: loop {
            loop {
                match inbox.try_recv() {
                    Ok(text) => {
                        if ws.send(Message::text(text)).is_err() {
                            break 'conn;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            match ws.read() {
                Ok(Message::Text(text)) => {
                    if !send_to_browser(text.as_str()) {
                        return;
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(WsError::Io(e))
                    if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => break,
            }
        }
        if !send_to_browser(&status(false)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_text_by_selector() {
        let html = r#"<html><body><h1>Погода</h1><script>var x = 1;</script>
            <div class="t">+5 <b>°C</b></div><div class="t">ветер</div></body></html>"#;
        assert_eq!(html_text(html, ".t").unwrap(), "+5 °C\nветер");
        assert_eq!(html_text(html, "").unwrap(), "Погода +5 °C ветер");
        assert!(html_text(html, ".none").is_err());
        assert_eq!(truncate("абвгд", 3), "абв…");
    }

    #[test]
    fn talks_to_an_extension() {
        use tungstenite::client::IntoClientRequest;

        assert!(request("state", json!({})).unwrap_err().contains("not connected"));
        start();

        // web pages are refused
        let mut page = format!("ws://127.0.0.1:{}", PORT).into_client_request().unwrap();
        page.headers_mut().insert("Origin", "https://evil.example".parse().unwrap());
        for _ in 0..100 {
            if TcpStream::connect(("127.0.0.1", PORT)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(tungstenite::connect(page).is_err());

        // a fake extension answers one request
        let mut ext = format!("ws://127.0.0.1:{}", PORT).into_client_request().unwrap();
        ext.headers_mut().insert("Origin", "chrome-extension://abc".parse().unwrap());
        let (mut ws, _) = tungstenite::connect(ext).unwrap();
        let fake = std::thread::spawn(move || loop {
            if let Ok(Message::Text(t)) = ws.read() {
                let req: Value = serde_json::from_str(t.as_str()).unwrap();
                let reply = json!({ "id": req["id"], "ok": true, "result": { "url": "https://youtube.com/", "echo": req["selector"] } });
                ws.send(Message::text(reply.to_string())).unwrap();
                ws.flush().ok();
                return;
            }
        });
        let start = Instant::now();
        while !is_connected() && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = request("click", json!({ "selector": "#play" })).unwrap();
        assert_eq!(out["echo"], "#play");
        fake.join().unwrap();
    }
}
