// Phrase expansion, so a command does not need every wording typed out:
//   "(открой|запусти) ютуб"   -> "открой ютуб", "запусти ютуб"
//   "открой [мне] ютуб"       -> "открой мне ютуб", "открой ютуб"
//   "открой ютуб"             -> also "включи ютуб", "запусти ютуб", ... (built-in synonyms)
// A phrase starting with "=" is taken literally: no synonyms are added to it
// (alternatives and optional words still work).
// Placeholders like {name} are never touched.

const MAX_VARIANTS: usize = 64;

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

fn groups(lang: &str) -> &'static [&'static [&'static str]] {
    if lang == "en" { EN_GROUPS } else { RU_GROUPS }
}

// variants of `phrase` with one word swapped for each of its synonyms
fn synonyms(phrase: &str, lang: &str) -> Vec<String> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if word.contains('{') {
            continue;
        }
        let lower = word.to_lowercase();
        let Some(group) = groups(lang).iter().find(|g| g.contains(&lower.as_str())) else {
            continue;
        };
        for synonym in group.iter().filter(|s| **s != lower) {
            let mut swapped = words.clone();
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
    fn variant_count_is_capped() {
        let p = "(а|б|в|г) (а|б|в|г) (а|б|в|г) (а|б|в|г)";
        assert!(expand(p, "ru").len() <= MAX_VARIANTS);
    }
}
