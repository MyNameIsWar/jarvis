// Answers from ChatGPT or any OpenAI-compatible server (chat completions API).
//
// Settings are re-read from the settings file on every request, so changes made in the
// GUI apply without restarting the assistant.

use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};

use crate::db::structs::Settings;
use crate::{config, i18n, APP_CONFIG_DIR};

const TIMEOUT: Duration = Duration::from_secs(60);
/// a conversation is forgotten after this much silence
const MEMORY: Duration = Duration::from_secs(5 * 60);
const MAX_HISTORY: usize = 10;

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub key: String,
    pub base_url: String,
    pub model: String,
    pub fallback: bool,
    pub system_prompt: String,
}

impl AiConfig {
    pub fn from_settings(s: &Settings) -> AiConfig {
        AiConfig {
            key: s.api_keys.openai.trim().to_string(),
            base_url: if s.ai.base_url.trim().is_empty() {
                config::DEFAULT_AI_BASE_URL.to_string()
            } else {
                s.ai.base_url.trim().trim_end_matches('/').to_string()
            },
            // "gpt-5.4-mini" with no server was the old default (OpenAI); the default server is now OpenRouter
            model: if s.ai.model.trim().is_empty()
                || (s.ai.base_url.trim().is_empty() && s.ai.model.trim() == "gpt-5.4-mini")
            {
                config::DEFAULT_AI_MODEL.to_string()
            } else {
                s.ai.model.trim().to_string()
            },
            fallback: s.ai.fallback,
            system_prompt: s.ai.system_prompt.trim().to_string(),
        }
    }

    /// OpenRouter needs a key; a custom (e.g. local) server may not.
    pub fn is_configured(&self) -> bool {
        !self.key.is_empty() || self.base_url != config::DEFAULT_AI_BASE_URL
    }
}

fn read_settings() -> Settings {
    APP_CONFIG_DIR
        .get()
        .map(|dir| dir.join(config::DB_FILE_NAME))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn current_config() -> AiConfig {
    AiConfig::from_settings(&read_settings())
}

/// Should unknown phrases go to the AI?
pub fn fallback_enabled() -> bool {
    let c = current_config();
    c.fallback && c.is_configured()
}

fn default_prompt() -> String {
    if i18n::get_language() == "en" {
        "You are Jarvis, a voice assistant. Your answer will be read aloud: reply briefly, \
         in one to three sentences, in plain text without markdown, lists or links, \
         in the language of the question."
            .to_string()
    } else {
        "Ты Джарвис, голосовой ассистент. Твой ответ зачитают вслух: отвечай кратко, \
         одним–тремя предложениями, простым текстом без markdown, списков и ссылок, \
         на языке вопроса."
            .to_string()
    }
}

struct History {
    last: Instant,
    messages: Vec<Value>,
}

static HISTORY: Lazy<Mutex<History>> =
    Lazy::new(|| Mutex::new(History { last: Instant::now(), messages: Vec::new() }));

/// Ask with the recent conversation as context (for voice dialogs).
pub fn chat(question: &str) -> Result<String, String> {
    let past = {
        let mut h = HISTORY.lock();
        if h.last.elapsed() > MEMORY {
            h.messages.clear();
        }
        h.messages.clone()
    };
    let answer = request(&current_config(), &past, question)?;
    let mut h = HISTORY.lock();
    h.last = Instant::now();
    h.messages.push(json!({ "role": "user", "content": question }));
    h.messages.push(json!({ "role": "assistant", "content": answer }));
    let extra = h.messages.len().saturating_sub(MAX_HISTORY);
    h.messages.drain(..extra);
    Ok(answer)
}

/// One-off question without conversation history (builder step).
pub fn ask(question: &str) -> Result<String, String> {
    request(&current_config(), &[], question)
}

pub fn request(cfg: &AiConfig, history: &[Value], question: &str) -> Result<String, String> {
    if !cfg.is_configured() {
        return Err("AI is not set up: add an OpenAI key in Settings".into());
    }
    let system = if cfg.system_prompt.is_empty() { default_prompt() } else { cfg.system_prompt.clone() };

    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(history.iter().cloned());
    messages.push(json!({ "role": "user", "content": question }));
    let body = json!({ "model": cfg.model, "messages": messages });

    let client = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.post(format!("{}/chat/completions", cfg.base_url)).json(&body);
    if !cfg.key.is_empty() {
        req = req.bearer_auth(&cfg.key);
    }

    info!("Asking AI ({} at {})", cfg.model, cfg.base_url);
    let resp = req.send().map_err(|e| format!("AI request failed: {}", e))?;
    let status = resp.status();
    let reply: Value = resp.json().map_err(|e| format!("AI answer is not JSON ({}): {}", status, e))?;
    parse_reply(status.as_u16(), &reply)
}

fn parse_reply(status: u16, reply: &Value) -> Result<String, String> {
    if let Some(msg) = reply["error"]["message"].as_str().or_else(|| reply["error"].as_str()) {
        return Err(format!("AI error ({}): {}", status, msg));
    }
    if !(200..300).contains(&status) {
        return Err(format!("AI error: HTTP {}", status));
    }
    let text = reply["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("AI answer has no text")?;
    Ok(text.trim().to_string())
}

/// Make an answer suitable for text-to-speech: drop markdown symbols and links.
pub fn for_speech(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let line = line.trim_start_matches(|c: char| c == '#' || c == '>' || c == '-' || c == '*' || c.is_whitespace());
        out.push_str(line);
        out.push(' ');
    }
    let cleaned: String = out.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '#')).collect();
    cleaned
        .split_whitespace()
        .filter(|w| !w.starts_with("http://") && !w.starts_with("https://"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_answers_and_errors() {
        let ok = json!({ "choices": [{ "message": { "role": "assistant", "content": " Привет! " } }] });
        assert_eq!(parse_reply(200, &ok).unwrap(), "Привет!");
        let err = json!({ "error": { "message": "Incorrect API key provided" } });
        assert!(parse_reply(401, &err).unwrap_err().contains("Incorrect API key"));
        assert!(parse_reply(500, &json!({})).is_err());
    }

    #[test]
    fn cleans_text_for_speech() {
        assert_eq!(
            for_speech("## Ответ\n- **Москва** — столица\n- см. https://ru.wikipedia.org"),
            "Ответ Москва — столица см."
        );
    }

    #[test]
    fn needs_key_only_for_openai() {
        let mut s = Settings::default();
        assert!(!AiConfig::from_settings(&s).is_configured());
        s.ai.base_url = "http://localhost:11434/v1/".into();
        let c = AiConfig::from_settings(&s);
        assert!(c.is_configured());
        assert_eq!(c.base_url, "http://localhost:11434/v1");
    }
}
