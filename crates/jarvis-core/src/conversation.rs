// Conversation mode: "Джарвис, давай поговорим" keeps the microphone open, so every
// next phrase is heard without the wake word. Phrases that match a command still run
// the command; everything else goes to the AI. "Хватит" / "режим команд" (or two
// minutes of silence) switch back to the usual wake word mode.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

/// conversation ends by itself after this much silence (no phrase, no spoken answer)
pub const IDLE_LIMIT: Duration = Duration::from_secs(120);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_ACTIVITY: Lazy<Mutex<Instant>> = Lazy::new(|| Mutex::new(Instant::now()));

const START_RU: &[&str] = &[
    "давай поговорим", "давай пообщаемся", "давай поболтаем",
    "поговорим", "пообщаемся", "поболтаем", "поговори со мной",
    "режим разговора", "включи режим разговора",
];
const STOP_RU: &[&str] = &[
    "хватит", "хватит общаться", "хватит болтать", "хватит разговаривать",
    "закончи разговор", "закончим разговор", "конец разговора", "закрой диалог",
    "режим команд", "выключи режим разговора", "спасибо хватит",
];
const START_EN: &[&str] = &[
    "let's talk", "lets talk", "let's chat", "lets chat", "talk to me",
    "conversation mode", "start conversation",
];
const STOP_EN: &[&str] = &[
    "enough", "stop talking", "end conversation", "end the conversation",
    "command mode", "that's all", "thats all",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Start,
    Stop,
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

pub fn start() {
    ACTIVE.store(true, Ordering::SeqCst);
    touch();
    info!("Conversation mode on.");
}

pub fn stop() {
    if ACTIVE.swap(false, Ordering::SeqCst) {
        info!("Conversation mode off.");
    }
}

/// Something was said or read aloud: the conversation is still going.
pub fn touch() {
    *LAST_ACTIVITY.lock() = Instant::now();
}

/// The conversation has been silent for too long.
pub fn idle_expired() -> bool {
    LAST_ACTIVITY.lock().elapsed() > IDLE_LIMIT
}

fn normalize(text: &str) -> String {
    let lowered = text.to_lowercase().replace('ё', "е").replace('’', "'");
    let cleaned: String = lowered
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Is the whole phrase (wake words already removed) a command to start or stop the
/// conversation? Only whole phrases count, so "хватит" inside a question is not a stop.
pub fn detect(text: &str, lang: &str, wake_words: &[&str]) -> Option<Switch> {
    let mut words: Vec<String> = normalize(text).split(' ').map(str::to_string).collect();
    words.retain(|w| !w.is_empty() && !wake_words.contains(&w.as_str()));
    // polite fillers around the phrase
    let fillers: &[&str] = match lang {
        "en" => &["please", "ok", "okay", "hey", "now"],
        _ => &["пожалуйста", "ну", "ладно", "все", "окей"],
    };
    while words.first().is_some_and(|w| fillers.contains(&w.as_str())) {
        words.remove(0);
    }
    while words.last().is_some_and(|w| fillers.contains(&w.as_str())) {
        words.pop();
    }
    let phrase = words.join(" ");
    if phrase.is_empty() {
        return None;
    }
    let (start, stop) = match lang {
        "en" => (START_EN, STOP_EN),
        _ => (START_RU, STOP_RU),
    };
    if start.contains(&phrase.as_str()) {
        Some(Switch::Start)
    } else if stop.contains(&phrase.as_str()) {
        Some(Switch::Stop)
    } else {
        None
    }
}

/// What Jarvis says when the mode changes.
pub fn line(lang: &str, what: &str) -> &'static str {
    match (lang, what) {
        ("en", "start") => "Sure, let's talk. Say \"enough\" when you're done.",
        ("en", "stop") => "Back to commands.",
        ("en", "idle") => "Conversation ended.",
        ("en", "no_ai") => "Set up an AI service in the settings first.",
        (_, "start") => "Давайте поговорим. Скажите «хватит», когда закончим.",
        (_, "stop") => "Возвращаюсь к командам.",
        (_, "idle") => "Разговор окончен.",
        _ => "Сначала подключите нейросеть в настройках.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAKE: &[&str] = &["джарвис", "jarvis"];

    #[test]
    fn detects_whole_phrases_only() {
        assert_eq!(detect("давай поговорим", "ru", WAKE), Some(Switch::Start));
        assert_eq!(detect("Джарвис, давай пообщаемся!", "ru", WAKE), Some(Switch::Start));
        assert_eq!(detect("ну хватит", "ru", WAKE), Some(Switch::Stop));
        assert_eq!(detect("режим команд пожалуйста", "ru", WAKE), Some(Switch::Stop));
        assert_eq!(detect("хватит ли мне денег на отпуск", "ru", WAKE), None);
        assert_eq!(detect("о чём поговорим сегодня", "ru", WAKE), None);
        assert_eq!(detect("", "ru", WAKE), None);
        assert_eq!(detect("Jarvis, let's talk", "en", WAKE), Some(Switch::Start));
        assert_eq!(detect("okay that's all", "en", WAKE), Some(Switch::Stop));
        assert_eq!(detect("is that enough money", "en", WAKE), None);
    }

    #[test]
    fn start_and_stop() {
        stop();
        assert!(!is_active());
        start();
        assert!(is_active());
        assert!(!idle_expired());
        stop();
        assert!(!is_active());
    }
}
