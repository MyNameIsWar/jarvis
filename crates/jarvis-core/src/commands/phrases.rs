// Phrase expansion, so a command does not need every wording typed out:
//   "(открой|запусти) ютуб"   -> "открой ютуб", "запусти ютуб"
//   "открой [мне] ютуб"       -> "открой мне ютуб", "открой ютуб"
//   "открой ютуб"             -> also "включи ютуб", "запусти ютуб", ... (built-in synonyms)
// A phrase starting with "=" is taken literally: no synonyms are added to it
// (alternatives and optional words still work).
// Placeholders like {name} are never touched.
// The user adds own groups in commands/synonyms.toml (created on first run).

use std::path::PathBuf;
use std::time::SystemTime;

use parking_lot::Mutex;
use serde::Deserialize;

const MAX_VARIANTS: usize = 64;

pub const SYNONYMS_FILE: &str = "synonyms.toml";

const SYNONYMS_TEMPLATE: &str = r#"# Свои синонимы для фраз команд / Your own phrase synonyms.
# Каждая строка в [ ] - группа взаимозаменяемых слов. Если слово уже есть во
# встроенной группе (открой, включи, запусти ...), группы объединяются.
# Each [ ] line is a group of interchangeable words; groups sharing a word with
# a built-in group are merged with it.
# Изменения подхватываются сами через пару секунд.

ru = [
    # ["открой", "зайди"],
    # ["ютуб", "youtube"],
]

en = [
    # ["open", "go to"],
]
"#;

#[derive(Deserialize, Default)]
struct UserSynonyms {
    #[serde(default)]
    ru: Vec<Vec<String>>,
    #[serde(default)]
    en: Vec<Vec<String>>,
}

static USER: Mutex<Option<(Option<SystemTime>, std::sync::Arc<UserSynonyms>)>> = Mutex::new(None);

fn user_file() -> Option<PathBuf> {
    super::user_dir().map(|d| d.join(SYNONYMS_FILE))
}

/// Create commands/synonyms.toml with examples if it does not exist yet.
pub fn ensure_user_file() {
    if let Some(path) = user_file() {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, SYNONYMS_TEMPLATE);
        }
    }
}

fn user_synonyms() -> std::sync::Arc<UserSynonyms> {
    let Some(path) = user_file() else { return Default::default() };
    let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let mut cache = USER.lock();
    if let Some((cached_mtime, data)) = cache.as_ref() {
        if *cached_mtime == mtime {
            return data.clone();
        }
    }
    let data = std::fs::read_to_string(&path).ok()
        .and_then(|text| match toml::from_str::<UserSynonyms>(text.trim_start_matches('\u{feff}')) {
            Ok(d) => Some(d),
            Err(e) => {
                warn!("{}: {}", path.display(), e);
                None
            }
        })
        .unwrap_or_default();
    let data = std::sync::Arc::new(data);
    *cache = Some((mtime, data.clone()));
    data
}

// groups of interchangeable words; a word of a phrase found in a group is
// replaced by every other word of that group
const RU_GROUPS: &[&[&str]] = &[
    &["открой", "открыть", "открывай", "включи", "включить", "включай", "запусти", "запустить", "запускай", "вруби", "врубай", "покажи"],
    &["закрой", "закрыть", "закрывай", "выключи", "выключить", "выключай", "выруби", "вырубай", "заверши"],
    &["останови", "остановить", "стоп", "прекрати", "хватит"],
    &["найди", "найти", "поищи", "ищи", "загугли", "отыщи"],
    &["громче", "погромче", "прибавь"],
    &["тише", "потише", "убавь"],
    &["скажи", "подскажи", "назови"],
    &["поставь", "установи", "заведи"],
    &["сверни", "спрячь"],
    &["разверни", "восстанови"],
];

const EN_GROUPS: &[&[&str]] = &[
    &["open", "launch", "start", "run", "show"],
    &["close", "quit", "exit", "shut"],
    &["stop", "halt", "pause"],
    &["find", "search", "look"],
    &["louder"],
    &["quieter", "softer"],
    &["tell", "say"],
    &["set", "put"],
    &["minimize", "hide"],
    &["maximize", "restore"],
];

/// Every wording of `phrase`, the explicit ones first. The bool is true for
/// variants that only exist because of built-in synonyms.
pub fn expand(phrase: &str, lang: &str) -> Vec<(String, bool)> {
    let (literal, body) = match phrase.trim().strip_prefix('=') {
        Some(rest) => (true, rest.trim()),
        None => (false, phrase.trim()),
    };

    let mut out: Vec<(String, bool)> = Vec::new();
    for variant in alternatives(body) {
        push_unique(&mut out, variant, false);
    }
    if !literal {
        let explicit: Vec<String> = out.iter().map(|(p, _)| p.clone()).collect();
        for p in explicit {
            for variant in synonyms(&p, lang) {
                if out.len() >= MAX_VARIANTS {
                    break;
                }
                push_unique(&mut out, variant, true);
            }
        }
    }
    out
}

fn push_unique(out: &mut Vec<(String, bool)>, phrase: String, derived: bool) {
    let phrase = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
    if !phrase.is_empty() && out.len() < MAX_VARIANTS && !out.iter().any(|(p, _)| *p == phrase) {
        out.push((phrase, derived));
    }
}

// expand the first (...) or [...] group, then the rest recursively
fn alternatives(phrase: &str) -> Vec<String> {
    let Some((start, end, optional)) = first_group(phrase) else {
        return vec![phrase.to_string()];
    };
    let inner = &phrase[start + 1..end];
    let before = &phrase[..start];
    let after = &phrase[end + 1..];

    let mut choices: Vec<String> = split_top(inner);
    if optional {
        choices.push(String::new());
    }

    let mut out = Vec::new();
    for choice in choices {
        for rest in alternatives(&format!("{}{}{}", before, choice, after)) {
            if out.len() >= MAX_VARIANTS {
                return out;
            }
            out.push(rest);
        }
    }
    out
}

// (start, end, optional) of the first top-level group; None when there is none
// or the brackets don't match (then the phrase is used as written)
fn first_group(phrase: &str) -> Option<(usize, usize, bool)> {
    let start = phrase.find(|c| c == '(' || c == '[')?;
    let open = phrase[start..].chars().next()?;
    let close = if open == '(' { ')' } else { ']' };
    let mut depth = 0;
    for (i, c) in phrase[start..].char_indices() {
        if c == '(' || c == '[' {
            depth += 1;
        } else if c == ')' || c == ']' {
            depth -= 1;
            if depth == 0 {
                return (c == close).then_some((start, start + i, open == '['));
            }
        }
    }
    None
}

// split on '|' that is not inside a nested group
fn split_top(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    for c in inner.chars() {
        match c {
            '(' | '[' => { depth += 1; current.push(c); }
            ')' | ']' => { depth -= 1; current.push(c); }
            '|' if depth == 0 => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    parts.into_iter().map(|p| p.trim().to_string()).collect()
}

fn builtin_groups(lang: &str) -> &'static [&'static [&'static str]] {
    if lang == "en" { EN_GROUPS } else { RU_GROUPS }
}

// every word interchangeable with `word`: built-in and user groups that contain
// it, merged (so a user group can extend a built-in one)
fn synonyms_of(word: &str, user: &UserSynonyms, lang: &str) -> Vec<String> {
    let user_groups = if lang == "en" { &user.en } else { &user.ru };
    let mut all: Vec<String> = vec![word.to_string()];
    // grow until no group adds anything new
    loop {
        let before = all.len();
        let groups = builtin_groups(lang).iter()
            .map(|g| g.iter().map(|w| w.to_string()).collect::<Vec<_>>())
            .chain(user_groups.iter().map(|g| g.iter().map(|w| w.trim().to_lowercase()).collect()));
        for group in groups {
            if group.iter().any(|w| all.contains(w)) {
                for w in group {
                    if !w.is_empty() && !all.contains(&w) {
                        all.push(w);
                    }
                }
            }
        }
        if all.len() == before {
            break;
        }
    }
    all.remove(0);
    all
}

// variants of `phrase` with one word swapped for each of its synonyms
fn synonyms(phrase: &str, lang: &str) -> Vec<String> {
    synonyms_with(phrase, lang, &user_synonyms())
}

fn synonyms_with(phrase: &str, lang: &str, user: &UserSynonyms) -> Vec<String> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if word.contains('{') {
            continue;
        }
        for synonym in synonyms_of(&word.to_lowercase(), user, lang) {
            let mut swapped: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            swapped[i] = synonym;
            out.push(swapped.join(" "));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrases(p: &str, lang: &str) -> Vec<String> {
        expand(p, lang).into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn alternatives_and_optional_words() {
        assert_eq!(phrases("=(открой|запусти) ютуб", "ru"), vec!["открой ютуб", "запусти ютуб"]);
        assert_eq!(phrases("=открой [мне] ютуб", "ru"), vec!["открой мне ютуб", "открой ютуб"]);
        assert_eq!(
            phrases("=(открой|покажи) [сайт] {сайт}", "ru"),
            vec!["открой сайт {сайт}", "открой {сайт}", "покажи сайт {сайт}", "покажи {сайт}"]
        );
        // unmatched brackets are left alone
        assert_eq!(phrases("=открой (ютуб", "ru"), vec!["открой (ютуб"]);
    }

    #[test]
    fn builtin_synonyms() {
        let all = expand("открой ютуб", "ru");
        assert_eq!(all[0], ("открой ютуб".to_string(), false));
        assert!(all.contains(&("включи ютуб".to_string(), true)));
        assert!(all.contains(&("запусти ютуб".to_string(), true)));
        assert!(all.contains(&("врубай ютуб".to_string(), true)));
        assert!(!all.iter().any(|(p, _)| p.contains("закрой")));

        let en = phrases("open youtube", "en");
        assert!(en.contains(&"launch youtube".to_string()));

        // placeholders and literal phrases are kept as written
        assert_eq!(phrases("={открой} ютуб", "ru"), vec!["{открой} ютуб"]);
        assert_eq!(phrases("=открой ютуб", "ru"), vec!["открой ютуб"]);
    }

    #[test]
    fn user_groups_extend_builtin_ones() {
        let user = UserSynonyms {
            ru: vec![vec!["открой".into(), "зайди на".into()], vec!["ютуб".into(), "youtube".into()]],
            en: vec![],
        };
        let all = synonyms_with("открой ютуб", "ru", &user);
        assert!(all.contains(&"зайди на ютуб".to_string()));
        assert!(all.contains(&"включи ютуб".to_string()));
        assert!(all.contains(&"открой youtube".to_string()));
    }

    #[test]
    fn template_parses() {
        let t: UserSynonyms = toml::from_str(SYNONYMS_TEMPLATE).unwrap();
        assert!(t.ru.is_empty() && t.en.is_empty());
    }

    #[test]
    fn variant_count_is_capped() {
        let p = "(а|б|в|г) (а|б|в|г) (а|б|в|г) (а|б|в|г)";
        assert!(expand(p, "ru").len() <= MAX_VARIANTS);
    }
}
