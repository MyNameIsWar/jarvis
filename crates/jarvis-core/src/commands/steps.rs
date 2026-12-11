// Command builder data model: a command of type "steps" runs a flat list of steps.
//
// Blocks are written the way they are shown in the editor: an opener
// (if_*, repeat, while_var, random), optional `else`, and a closing `end`.
// The runner turns the flat list into a tree (see `parse_blocks`).
//
// TOML example:
//
//   [[commands]]
//   id = "open_calc"
//   type = "steps"
//   phrases.ru = ["открой калькулятор"]
//   steps = [
//     { do = "if_app_running", apps = ["CalculatorApp.exe"] },
//       { do = "show_window", process = "CalculatorApp.exe" },
//     { do = "else" },
//       { do = "open", target = "calc" },
//     { do = "end" },
//   ]

use serde::{Deserialize, Serialize};

fn is_false(v: &bool) -> bool { !*v }
fn is_zero_i32(v: &i32) -> bool { *v == 0 }
fn default_one() -> u32 { 1 }

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    #[default]
    Eq,
    Ne,
    Contains,
    Gt,
    Lt,
    Empty,
    NotEmpty,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClickKind {
    #[default]
    Click,
    Double,
    Down,
    Up,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Delete,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Step {
    // ### CONDITIONS AND BLOCKS
    /// Foreground window belongs to one of these processes (e.g. "chrome.exe")
    IfAppActive { apps: Vec<String> },
    /// One of these processes is running
    IfAppRunning { apps: Vec<String> },
    /// Active browser tab URL contains one of these strings (needs the browser extension)
    IfSiteOpen { sites: Vec<String> },
    /// Text is selected on the active web page (needs the browser extension)
    IfSiteSelection,
    /// A window shows this text (a button, label or any element with this name; Windows UI Automation)
    IfText {
        text: String,
        /// process whose window is searched, e.g. "notepad.exe"; empty = the active window
        #[serde(default, skip_serializing_if = "String::is_empty")]
        process: String,
    },
    /// Compare a variable
    IfVar {
        name: String,
        #[serde(default)]
        op: CompareOp,
        #[serde(default)]
        value: String,
    },
    /// Runs exactly one randomly chosen step (or nested block) inside
    Random,
    /// Repeat the block N times
    Repeat {
        #[serde(default = "default_one")]
        times: u32,
    },
    /// Repeat the block while the variable comparison holds
    WhileVar {
        name: String,
        #[serde(default)]
        op: CompareOp,
        #[serde(default)]
        value: String,
    },
    Else,
    End,
    /// Stop the innermost loop, or the whole command outside loops
    Break,

    // ### ACTIONS
    /// Open a program, file, folder or link
    Open {
        target: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
    },
    /// Close a program by process name
    Close { process: String },
    /// Restore and focus a program's window
    ShowWindow { process: String },
    /// HTTP request; the response body can be stored in a variable
    Http {
        #[serde(default)]
        method: HttpMethod,
        url: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        save_to: String,
    },
    /// Run a .bat script (multi-line text)
    Bat {
        script: String,
        #[serde(default, skip_serializing_if = "is_false")]
        wait: bool,
    },
    /// Speak text with the system voice
    Say { text: String },
    /// Play a voice-pack sound by name, or an audio file by path
    Play { sound: String },
    /// Run another voice command as if it was spoken
    RunPhrase { phrase: String },

    // ### UTILITIES
    Wait { ms: u64 },
    /// Time, date, timers, alarms, reminders and the stopwatch (see runner::clock_step)
    Clock {
        action: String,
        /// duration, clock time or reminder phrase, usually "{время}"
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
        /// what to say when a timer or alarm goes off (default: a standard phrase)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
    },
    /// Wait until a window shows this text; the command stops if it does not appear in time
    WaitText {
        text: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        process: String,
        #[serde(default = "default_wait_text_timeout")]
        timeout_ms: u64,
    },
    /// Wait for the next spoken phrase and store it in a variable
    WaitPhrase {
        #[serde(default = "default_phrase_var")]
        save_to: String,
        #[serde(default = "default_wait_phrase_timeout")]
        timeout_ms: u64,
    },
    /// Run a phrase later
    Schedule {
        phrase: String,
        #[serde(default)]
        delay_ms: u64,
    },
    SetVar { name: String, value: String },
    /// Enable or disable a command pack (no value = toggle)
    TogglePack {
        pack: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
    },
    Notify {
        #[serde(default)]
        title: String,
        text: String,
    },
    Comment { text: String },
    /// Ask ChatGPT (or another OpenAI-compatible server) and save the answer
    AskAi {
        prompt: String,
        #[serde(default = "default_answer_var")]
        save_to: String,
        /// read the answer aloud right away
        #[serde(default, skip_serializing_if = "is_false")]
        say: bool,
    },

    // ### INPUT
    /// Key combination like "ctrl+shift+esc" or "win+d"; "down,down,enter" presses them in turn
    Keys {
        combo: String,
        /// "" = press and release, "down" = hold, "up" = release
        #[serde(default, skip_serializing_if = "String::is_empty")]
        mode: String,
    },
    /// Interactive grid: say digits to place the cursor
    AimCursor,
    MoveCursor {
        x: i32,
        y: i32,
        #[serde(default, skip_serializing_if = "is_false")]
        relative: bool,
    },
    /// Move the cursor to a UI element found by its name
    HoverElement { name: String },
    Mouse {
        #[serde(default)]
        button: MouseButton,
        #[serde(default)]
        kind: ClickKind,
    },
    Scroll {
        amount: i32,
        #[serde(default, skip_serializing_if = "is_false")]
        horizontal: bool,
    },
    TypeText { text: String },

    // ### WEB (need the browser extension)
    WebOpen { url: String },
    WebJs { code: String },
    WebClick { selector: String },
    WebFocus { selector: String },
    WebSelect {
        selector: String,
        #[serde(default)]
        value: String,
    },
    WebOpenSelect { selector: String },
    WebGetText {
        selector: String,
        #[serde(default = "default_text_var")]
        save_to: String,
    },
    WebPopup { url: String },
    WebFetchText {
        url: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        selector: String,
        #[serde(default = "default_text_var")]
        save_to: String,
        #[serde(default, skip_serializing_if = "is_zero_i32")]
        max_chars: i32,
    },
}

fn default_phrase_var() -> String { "фраза".to_string() }
fn default_text_var() -> String { "текст".to_string() }
fn default_answer_var() -> String { "ответ".to_string() }
fn default_wait_phrase_timeout() -> u64 { 10_000 }
fn default_wait_text_timeout() -> u64 { 10_000 }

impl Step {
    pub fn opens_block(&self) -> bool {
        matches!(self,
            Step::IfAppActive { .. } | Step::IfAppRunning { .. } | Step::IfSiteOpen { .. }
            | Step::IfSiteSelection | Step::IfText { .. } | Step::IfVar { .. } | Step::Random
            | Step::Repeat { .. } | Step::WhileVar { .. })
    }

    pub fn is_condition(&self) -> bool {
        matches!(self,
            Step::IfAppActive { .. } | Step::IfAppRunning { .. } | Step::IfSiteOpen { .. }
            | Step::IfSiteSelection | Step::IfText { .. } | Step::IfVar { .. })
    }
}

/// A step list turned into a tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Step(Step),
    If { cond: Step, then: Vec<Node>, otherwise: Vec<Node> },
    Random(Vec<Node>),
    Repeat { times: u32, body: Vec<Node> },
    While { cond: Step, body: Vec<Node> },
}

/// Build a tree from the flat step list. Errors name the 1-based step number.
pub fn parse_blocks(steps: &[Step]) -> Result<Vec<Node>, String> {
    let mut pos = 0;
    let nodes = parse_until_end(steps, &mut pos, 0)?;
    if pos < steps.len() {
        return Err(format!("step {}: unexpected `{}`", pos + 1, step_name(&steps[pos])));
    }
    Ok(nodes)
}

fn parse_until_end(steps: &[Step], pos: &mut usize, depth: usize) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();

    while *pos < steps.len() {
        let step = &steps[*pos];
        match step {
            Step::End | Step::Else => {
                if depth == 0 {
                    return Err(format!("step {}: `{}` without an opening block", *pos + 1, step_name(step)));
                }
                return Ok(nodes);
            }
            s if s.opens_block() => {
                let opener_at = *pos;
                *pos += 1;
                let body = parse_until_end(steps, pos, depth + 1)?;

                let mut otherwise = Vec::new();
                if *pos < steps.len() && steps[*pos] == Step::Else {
                    if !s.is_condition() {
                        return Err(format!("step {}: `else` only follows a condition", *pos + 1));
                    }
                    *pos += 1;
                    otherwise = parse_until_end(steps, pos, depth + 1)?;
                }

                if *pos >= steps.len() || steps[*pos] != Step::End {
                    return Err(format!("step {}: block `{}` has no `end`", opener_at + 1, step_name(s)));
                }
                *pos += 1; // consume End

                nodes.push(match s {
                    Step::Random => Node::Random(body),
                    Step::Repeat { times } => Node::Repeat { times: *times, body },
                    Step::WhileVar { .. } => Node::While { cond: s.clone(), body },
                    _ => Node::If { cond: s.clone(), then: body, otherwise },
                });
            }
            _ => {
                nodes.push(Node::Step(step.clone()));
                *pos += 1;
            }
        }
    }

    if depth > 0 {
        // reached the end of the list inside a block; caller reports the missing `end`
    }
    Ok(nodes)
}

/// Machine name of a step, as written in TOML (`do = "..."`).
pub fn step_name(step: &Step) -> String {
    serde_json::to_value(step)
        .ok()
        .and_then(|v| v.get("do").and_then(|d| d.as_str()).map(String::from))
        .unwrap_or_else(|| "?".to_string())
}

/// Replace `{name}` placeholders with values from `lookup`. Unknown names stay as they are.
pub fn fill_template(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let name = after[..end].trim();
                match lookup(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('{');
                        out.push_str(&after[..end]);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Match a recognized phrase against a pattern like "открой {программа}" and
/// return the captured placeholder values. Matching ignores case and extra spaces.
pub fn match_pattern(pattern: &str, text: &str) -> Option<Vec<(String, String)>> {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let pattern = norm(pattern);
    let text = norm(text);

    // split pattern into literal parts and placeholder names
    let mut literals = Vec::new();
    let mut names = Vec::new();
    let mut rest = pattern.as_str();
    loop {
        match (rest.find('{'), rest.find('}')) {
            (Some(s), Some(e)) if e > s => {
                literals.push(rest[..s].to_string());
                names.push(rest[s + 1..e].trim().to_string());
                rest = &rest[e + 1..];
            }
            _ => {
                literals.push(rest.to_string());
                break;
            }
        }
    }
    if names.is_empty() {
        return if pattern == text { Some(Vec::new()) } else { None };
    }

    // greedy-free left-to-right matching: each placeholder takes text up to the next literal
    let mut values = Vec::new();
    let mut cursor = text.as_str();
    let first = literals[0].trim_end();
    if !first.is_empty() {
        cursor = cursor.strip_prefix(first)?.trim_start();
    }
    for (i, name) in names.iter().enumerate() {
        let next = literals[i + 1].trim();
        let value = if next.is_empty() {
            if i + 1 == names.len() {
                let v = cursor.trim();
                cursor = "";
                v
            } else {
                return None; // two placeholders in a row are ambiguous
            }
        } else {
            let at = cursor.find(next)?;
            let v = cursor[..at].trim();
            cursor = cursor[at + next.len()..].trim_start();
            v
        };
        if value.is_empty() {
            return None;
        }
        values.push((name.clone(), value.to_string()));
    }
    if !cursor.trim().is_empty() {
        return None;
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(toml_src: &str) -> Vec<Step> {
        #[derive(Deserialize)]
        struct W { steps: Vec<Step> }
        toml::from_str::<W>(toml_src).unwrap().steps
    }

    #[test]
    fn parses_nested_blocks() {
        let s = steps(r#"steps = [
            { do = "if_app_running", apps = ["calc.exe"] },
              { do = "show_window", process = "calc.exe" },
            { do = "else" },
              { do = "repeat", times = 2 },
                { do = "wait", ms = 10 },
              { do = "end" },
              { do = "open", target = "calc" },
            { do = "end" },
            { do = "comment", text = "done" },
        ]"#);
        let tree = parse_blocks(&s).unwrap();
        assert_eq!(tree.len(), 2);
        match &tree[0] {
            Node::If { then, otherwise, .. } => {
                assert_eq!(then.len(), 1);
                assert_eq!(otherwise.len(), 2);
                assert!(matches!(otherwise[0], Node::Repeat { times: 2, .. }));
            }
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn reports_unbalanced_blocks() {
        assert!(parse_blocks(&steps(r#"steps = [{ do = "random" }]"#)).unwrap_err().contains("no `end`"));
        assert!(parse_blocks(&steps(r#"steps = [{ do = "end" }]"#)).unwrap_err().contains("without an opening"));
        assert!(parse_blocks(&steps(r#"steps = [{ do = "repeat", times = 2 }, { do = "else" }, { do = "end" }]"#))
            .unwrap_err().contains("only follows a condition"));
    }

    #[test]
    fn round_trips_through_toml() {
        let src = steps(r#"steps = [
            { do = "keys", combo = "ctrl+shift+esc" },
            { do = "mouse", button = "right", kind = "double" },
            { do = "http", method = "post", url = "https://example.com", save_to = "answer" },
            { do = "toggle_pack", pack = "steam", enabled = false },
        ]"#);
        #[derive(Serialize, Deserialize)]
        struct W { steps: Vec<Step> }
        let back: W = toml::from_str(&toml::to_string(&W { steps: src.clone() }).unwrap()).unwrap();
        assert_eq!(back.steps, src);
    }

    #[test]
    fn fills_templates() {
        let r = fill_template("открой {программа} и {нет}", |n| (n == "программа").then(|| "блокнот".into()));
        assert_eq!(r, "открой блокнот и {нет}");
    }

    #[test]
    fn matches_patterns() {
        assert_eq!(match_pattern("открой {название}", "Открой   Google Chrome"),
            Some(vec![("название".into(), "google chrome".into())]));
        assert_eq!(match_pattern("{название} контекстное меню", "файл контекстное меню"),
            Some(vec![("название".into(), "файл".into())]));
        assert_eq!(match_pattern("скажи {фраза} громко", "скажи привет мир громко"),
            Some(vec![("фраза".into(), "привет мир".into())]));
        assert_eq!(match_pattern("открой {название}", "закрой окно"), None);
        assert_eq!(match_pattern("открой {название}", "открой"), None);
    }
}
