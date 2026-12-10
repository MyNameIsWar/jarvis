// Import of Laitis command collections (the user's own Save.json).
//
// Laitis stores everything in one JSON file with one-letter keys. The parts we read:
//   D.B[]          collections: N = name, A = enabled, P[] = categories
//   P[].N, P[].C[] category name and its commands
//   C[].V[]        phrases; "a/b" in a word means alternatives
//   C[].A[]        actions: T = action type, P[] = parameters (strings)
//
// Every action is turned into the closest builder step. Actions without a match
// become `comment` steps that keep the original, so nothing is lost silently.

use serde_json::{json, Value};

use super::steps::Step;
use super::JCommand;

/// Most phrase variants created from one Laitis phrase with "a/b" words.
const MAX_VARIANTS: usize = 24;

pub struct ImportedPack {
    pub name: String,
    pub enabled: bool,
    pub commands: Vec<JCommand>,
}

#[derive(Default, Debug, Clone, serde::Serialize)]
pub struct ImportStats {
    pub packs: usize,
    pub commands: usize,
    pub steps: usize,
    /// actions that were kept only as comments
    pub unsupported: usize,
}

pub fn convert(text: &str) -> Result<(Vec<ImportedPack>, ImportStats), String> {
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("not a Laitis Save.json: {}", e))?;
    let collections = root
        .pointer("/D/B")
        .and_then(Value::as_array)
        .ok_or("not a Laitis Save.json: no command collections")?;

    let mut stats = ImportStats::default();
    let mut packs = Vec::new();
    let mut used_names = Vec::new();

    for coll in collections {
        let title = str_of(coll, "N");
        let mut name = pack_name(&title);
        let mut n = 2;
        while used_names.contains(&name) {
            name = format!("{} ({})", pack_name(&title), n);
            n += 1;
        }

        let mut commands = Vec::new();
        for cat in coll.get("P").and_then(Value::as_array).into_iter().flatten() {
            let cat_name = str_of(cat, "N");
            for cmd in cat.get("C").and_then(Value::as_array).into_iter().flatten() {
                let phrases: Vec<String> = cmd
                    .get("V")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .flat_map(expand_phrase)
                    .fold(Vec::new(), |mut acc, p| {
                        if !acc.contains(&p) {
                            acc.push(p);
                        }
                        acc
                    });
                if phrases.is_empty() {
                    continue;
                }
                let actions = cmd.get("A").and_then(Value::as_array).cloned().unwrap_or_default();
                let (steps, unsupported) = convert_actions(&actions);
                stats.steps += steps.len();
                stats.unsupported += unsupported;

                let id = format!("laitis_{}", commands.len() + 1);
                let description = if cat_name.is_empty() || cat_name == "Новая категория" {
                    String::new()
                } else {
                    cat_name.clone()
                };
                let value = json!({
                    "id": id,
                    "type": "steps",
                    "description": description,
                    "phrases": { "ru": phrases },
                    "steps": steps,
                });
                let command: JCommand = serde_json::from_value(value).map_err(|e| e.to_string())?;
                commands.push(command);
            }
        }
        if commands.is_empty() {
            continue;
        }
        stats.commands += commands.len();
        stats.packs += 1;
        used_names.push(name.clone());
        packs.push(ImportedPack {
            name,
            enabled: coll.get("A").and_then(Value::as_bool).unwrap_or(true),
            commands,
        });
    }
    if packs.is_empty() {
        return Err("no commands found in the file".into());
    }
    Ok((packs, stats))
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn pack_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c })
        .collect();
    let clean = clean.trim().trim_matches('.').trim();
    if clean.is_empty() {
        "Laitis".to_string()
    } else {
        format!("Laitis - {}", clean)
    }
}

/// "открыть chrome/хром" -> ["открыть chrome", "открыть хром"]
pub fn expand_phrase(phrase: &str) -> Vec<String> {
    let mut variants = vec![String::new()];
    for word in phrase.split_whitespace() {
        let options: Vec<&str> = if word.starts_with('{') {
            vec![word]
        } else {
            word.split('/').filter(|o| !o.is_empty()).collect()
        };
        let mut next = Vec::new();
        'outer: for v in &variants {
            for o in &options {
                if next.len() >= MAX_VARIANTS {
                    break 'outer;
                }
                next.push(if v.is_empty() { o.to_string() } else { format!("{} {}", v, o) });
            }
        }
        variants = next;
    }
    variants.into_iter().map(|v| v.to_lowercase()).filter(|v| !v.is_empty()).collect()
}

fn list(text: &str) -> Vec<String> {
    text.split('/').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

/// Laitis variable names that have a builder counterpart.
fn fix_vars(text: &str) -> String {
    text.replace("{BrowserSelectedText}", "{выделение}")
}

fn convert_actions(actions: &[Value]) -> (Vec<Value>, usize) {
    let mut out: Vec<Value> = Vec::new();
    let mut unsupported = 0;
    // open blocks: true = an `else` was already added
    let mut open: Vec<bool> = Vec::new();

    let mut i = 0;
    while i < actions.len() {
        let a = &actions[i];
        i += 1;
        let t = a.get("T").and_then(Value::as_i64).unwrap_or(-1);
        let p: Vec<String> = a
            .get("P")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|v| fix_vars(v.as_str().unwrap_or("")))
            .collect();
        let arg = |n: usize| p.get(n).cloned().unwrap_or_default();
        let mut keep = |out: &mut Vec<Value>, what: &str| {
            unsupported += 1;
            let params = p.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" | ");
            out.push(json!({ "do": "comment", "text": format!("Laitis: {} (не перенесено) {}", what, params).trim_end().to_string() }));
        };

        match t {
            0 => {
                let args: Vec<String> = arg(1).split_whitespace().map(String::from).collect();
                out.push(json!({ "do": "open", "target": arg(0), "args": args }));
            }
            1 => out.push(json!({ "do": "close", "process": arg(0) })),
            2 => {
                let mode = match arg(1).as_str() { "1" => "down", "2" => "up", _ => "" };
                out.push(json!({ "do": "keys", "combo": arg(0).to_lowercase(), "mode": mode }));
            }
            3 => match (arg(0).trim().parse::<i32>(), arg(1).trim().parse::<i32>()) {
                (Ok(x), Ok(y)) => out.push(json!({ "do": "move_cursor", "x": x, "y": y })),
                _ => keep(&mut out, "переместить курсор"),
            },
            4 => out.push(json!({ "do": "say", "text": arg(0) })),
            5 => out.push(json!({ "do": "type_text", "text": arg(0) })),
            6 => keep(&mut out, "звук"),
            7 => out.push(json!({ "do": "open", "target": arg(0) })),
            8 => out.push(json!({ "do": "web_js", "code": arg(0) })),
            9 => out.push(json!({ "do": "wait", "ms": arg(0).trim().parse::<u64>().unwrap_or(1000) })),
            10 | 11 | 12 => {
                let (kind, key) = match t {
                    10 => ("if_app_active", "apps"),
                    11 => ("if_app_running", "apps"),
                    _ => ("if_site_open", "sites"),
                };
                out.push(json!({ "do": kind, key: list(&arg(0)) }));
                open.push(false);
            }
            13 => {
                let button = match arg(0).as_str() { "1" => "right", "2" => "middle", _ => "left" };
                let kind = match arg(1).as_str() { "1" => "double", "2" => "down", "3" => "up", _ => "click" };
                out.push(json!({ "do": "mouse", "button": button, "kind": kind }));
            }
            14 => out.push(json!({ "do": "open", "target": arg(1) })),
            15 if arg(2) == "0" || arg(2).is_empty() => {
                out.push(json!({ "do": "set_var", "name": arg(0), "value": arg(1) }));
            }
            15 => keep(&mut out, "изменить переменную"),
            16 => {
                let op = match arg(1).as_str() {
                    "0" => "not_empty",
                    "2" => "ne",
                    "3" => "gt",
                    "4" => "lt",
                    "7" => "contains",
                    _ => "eq",
                };
                out.push(json!({ "do": "if_var", "name": arg(0), "op": op, "value": arg(2) }));
                open.push(false);
            }
            17 | 19 => out.push(json!({ "do": "web_focus", "selector": arg(0) })),
            20 | 23 => out.push(json!({ "do": "web_click", "selector": arg(0) })),
            21 => {
                let var = if arg(1).is_empty() { "текст".to_string() } else { arg(1) };
                out.push(json!({ "do": "web_get_text", "selector": arg(0), "save_to": var }));
            }
            22 => out.push(json!({ "do": "web_open_select", "selector": arg(0) })),
            24 => {
                // "load a page in the background" + the next "get text" = one fetch step
                let next = actions.get(i);
                let next_t = next.and_then(|n| n.get("T")).and_then(Value::as_i64);
                if next_t == Some(21) {
                    let np: Vec<String> = next
                        .and_then(|n| n.get("P"))
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|v| v.as_str().unwrap_or("").to_string())
                        .collect();
                    let var = np.get(1).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "текст".into());
                    out.push(json!({ "do": "web_fetch_text", "url": arg(0), "selector": np.first().cloned().unwrap_or_default(), "save_to": var }));
                    i += 1;
                } else {
                    out.push(json!({ "do": "web_fetch_text", "url": arg(0), "selector": arg(1), "save_to": "текст" }));
                }
            }
            25 => out.push(json!({ "do": "hover_element", "name": arg(1) })),
            26 => match open.last_mut() {
                Some(has_else) if !*has_else => {
                    *has_else = true;
                    out.push(json!({ "do": "else" }));
                }
                _ => {}
            },
            27 => {
                if open.pop().is_some() {
                    out.push(json!({ "do": "end" }));
                }
            }
            28 => out.push(json!({ "do": "comment", "text": arg(0).replace("\r\n", "\n") })),
            29 => {
                let f: f64 = arg(1).trim().replace(',', ".").parse().unwrap_or(0.0);
                // Laitis: positive = up; builder: positive = down
                let amount = if f.abs() < 1.0 { -f.signum() } else { -f.round() } as i32;
                out.push(json!({ "do": "scroll", "amount": amount, "horizontal": arg(0) == "1" }));
            }
            32 => {
                match arg(0).trim().parse::<u32>() {
                    Ok(n) => out.push(json!({ "do": "repeat", "times": n.max(1) })),
                    Err(_) => {
                        keep(&mut out, "число повторов из переменной, поставлено 1");
                        out.push(json!({ "do": "repeat", "times": 1 }));
                    }
                }
                open.push(false);
            }
            33 => out.push(json!({ "do": "aim_cursor" })),
            35 => out.push(json!({ "do": "break" })),
            36 => {
                let var = if arg(0).is_empty() { "фраза".to_string() } else { arg(0) };
                out.push(json!({ "do": "wait_phrase", "save_to": var }));
            }
            37 => keep(&mut out, "отложить на время"),
            38 => out.push(json!({ "do": "notify", "title": "Jarvis", "text": arg(1) })),
            39 => out.push(json!({ "do": "run_phrase", "phrase": arg(0) })),
            18 if arg(1) == "0" || arg(1).is_empty() => out.push(json!({ "do": "show_window", "process": arg(0) })),
            18 => keep(&mut out, "свернуть или развернуть окно"),
            _ => keep(&mut out, &format!("действие №{}", t)),
        }
    }
    // Laitis lets a condition run to the end of the command without "end"
    for _ in open.drain(..) {
        out.push(json!({ "do": "end" }));
    }
    // make sure every step is valid for the builder
    let out: Vec<Value> = out
        .into_iter()
        .filter(|s| serde_json::from_value::<Step>(s.clone()).is_ok())
        .collect();
    (out, unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_alternatives() {
        assert_eq!(expand_phrase("открыть chrome/хром"), vec!["открыть chrome", "открыть хром"]);
        assert_eq!(expand_phrase("{num} окон/окна вперёд"), vec!["{num} окон вперёд", "{num} окна вперёд"]);
        assert!(expand_phrase("a/b/c/d e/f/g/h i/j/k/l").len() <= MAX_VARIANTS);
    }

    #[test]
    fn converts_a_collection() {
        let save = r#"{"D":{"B":[{"N":"Google Chrome","A":true,"P":[{"N":"Общие","C":[
            {"V":["новая вкладка"],"A":[{"T":10,"P":["chrome.exe"]},{"T":2,"P":["Ctrl+T","0"]}]},
            {"V":["прочитай"],"A":[{"T":16,"P":["BrowserSelectedText","0",""]},{"T":4,"P":["{BrowserSelectedText}"]},{"T":26,"P":[""]},{"T":2,"P":["Ctrl+C","0"]},{"T":27,"P":[""]}]},
            {"V":["странное"],"A":[{"T":99,"P":["x"]},{"T":27,"P":[""]}]}
        ]}]},{"N":"Пустая","A":false,"P":[]}]}}"#;
        let (packs, stats) = convert(save).unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, "Laitis - Google Chrome");
        assert_eq!(stats.commands, 3);
        assert_eq!(stats.unsupported, 1);
        for c in &packs[0].commands {
            super::super::steps::parse_blocks(&c.steps).unwrap();
        }
        let first = &packs[0].commands[0].steps;
        assert_eq!(first.len(), 3);
        assert!(matches!(&first[1], Step::Keys { combo, .. } if combo == "ctrl+t"));
        assert!(matches!(&packs[0].commands[1].steps[1], Step::Say { text } if text == "{выделение}"));
    }
}

#[cfg(test)]
mod real_file {
    /// Set LAITIS_SAVE to a Save.json to print what an import would produce.
    #[test]
    fn report() {
        let Ok(path) = std::env::var("LAITIS_SAVE") else { return };
        let text = std::fs::read_to_string(path).unwrap();
        let (packs, stats) = super::convert(&text).unwrap();
        for p in &packs {
            println!("{} ({}): {} commands", p.name, if p.enabled { "on" } else { "off" }, p.commands.len());
            for c in &p.commands {
                super::super::steps::parse_blocks(&c.steps).unwrap();
            }
        }
        println!("{:?}", stats);
    }
}
