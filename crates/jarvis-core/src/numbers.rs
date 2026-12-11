// Spoken numbers -> digits. Speech recognition returns "двадцать пять" or
// "третью", commands usually need "25" or "3".
//
// Handles Russian and English cardinals in any grammatical case ("двух",
// "пятью", "тысячи"), ordinals ("первую", "двадцать первой", "third"),
// "полтора", and digits mixed with words ("2 тысячи"). The whole text must be
// a number; anything else returns None so ordinary words stay untouched.

/// Value of one word: a plain number (0-999 part) or a multiplier (1000, 1e6...).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Word {
    Num(i64),
    Scale(i64),
}

fn strip_yo(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

/// Russian cardinals in all common case forms.
fn ru_cardinal(w: &str) -> Option<i64> {
    let v = match w {
        "ноль" | "нуль" | "ноля" | "нуля" | "нолю" | "нулю" | "нолем" | "нулем" => 0,
        "один" | "одна" | "одно" | "одну" | "одного" | "одной" | "одному" | "одним" | "одном" | "раз" => 1,
        "два" | "две" | "двух" | "двум" | "двумя" => 2,
        "три" | "трех" | "трем" | "тремя" => 3,
        "четыре" | "четырех" | "четырем" | "четырьмя" => 4,
        "пять" | "пяти" | "пятью" => 5,
        "шесть" | "шести" | "шестью" => 6,
        "семь" | "семи" | "семью" => 7,
        "восемь" | "восьми" | "восемью" | "восьмью" => 8,
        "девять" | "девяти" | "девятью" => 9,
        "десять" | "десяти" | "десятью" => 10,
        "одиннадцать" | "одиннадцати" => 11,
        "двенадцать" | "двенадцати" => 12,
        "тринадцать" | "тринадцати" => 13,
        "четырнадцать" | "четырнадцати" => 14,
        "пятнадцать" | "пятнадцати" => 15,
        "шестнадцать" | "шестнадцати" => 16,
        "семнадцать" | "семнадцати" => 17,
        "восемнадцать" | "восемнадцати" => 18,
        "девятнадцать" | "девятнадцати" => 19,
        "двадцать" | "двадцати" | "двадцатью" => 20,
        "тридцать" | "тридцати" | "тридцатью" => 30,
        "сорок" | "сорока" => 40,
        "пятьдесят" | "пятидесяти" | "пятьюдесятью" => 50,
        "шестьдесят" | "шестидесяти" | "шестьюдесятью" => 60,
        "семьдесят" | "семидесяти" | "семьюдесятью" => 70,
        "восемьдесят" | "восьмидесяти" | "восемьюдесятью" => 80,
        "девяносто" | "девяноста" => 90,
        "сто" | "ста" => 100,
        "двести" | "двухсот" | "двумстам" => 200,
        "триста" | "трехсот" | "тремстам" => 300,
        "четыреста" | "четырехсот" | "четыремстам" => 400,
        "пятьсот" | "пятисот" => 500,
        "шестьсот" | "шестисот" => 600,
        "семьсот" | "семисот" => 700,
        "восемьсот" | "восьмисот" => 800,
        "девятьсот" | "девятисот" => 900,
        _ => return None,
    };
    Some(v)
}

/// Russian ordinals: stem + adjective ending ("перв|ую", "двадцат|ой", "сот|ый").
fn ru_ordinal(w: &str) -> Option<i64> {
    const ENDINGS: [&str; 14] = ["ого", "ому", "ыми", "ими", "ая", "ое", "ую", "ой", "ом", "ым", "ые", "ых", "ый", "ий"];
    const STEMS: [(&str, i64); 37] = [
        ("перв", 1), ("втор", 2), ("трет", 3), ("четверт", 4), ("пят", 5), ("шест", 6), ("седьм", 7),
        ("восьм", 8), ("девят", 9), ("десят", 10), ("одиннадцат", 11), ("двенадцат", 12),
        ("тринадцат", 13), ("четырнадцат", 14), ("пятнадцат", 15), ("шестнадцат", 16),
        ("семнадцат", 17), ("восемнадцат", 18), ("девятнадцат", 19), ("двадцат", 20), ("тридцат", 30),
        ("сороков", 40), ("пятидесят", 50), ("шестидесят", 60), ("семидесят", 70), ("восьмидесят", 80),
        ("девяност", 90), ("сот", 100), ("двухсот", 200), ("трехсот", 300), ("четырехсот", 400),
        ("пятисот", 500), ("шестисот", 600), ("семисот", 700), ("восьмисот", 800), ("девятисот", 900),
        ("тысячн", 1000),
    ];
    // "третий/третья/третью/третьего..." keep a soft sign before the ending
    for end in ENDINGS.iter().chain(["ье", "ья", "ью", "ьего", "ьей", "ьему", "ьим", "ьих", "ьи", "ей", "его", "ему", "им", "их"].iter()) {
        if let Some(stem) = w.strip_suffix(end) {
            if let Some((_, v)) = STEMS.iter().find(|(s, _)| *s == stem) {
                return Some(*v);
            }
        }
    }
    None
}

fn ru_scale(w: &str) -> Option<i64> {
    if w.starts_with("тысяч") {
        Some(1_000)
    } else if w.starts_with("миллион") {
        Some(1_000_000)
    } else if w.starts_with("миллиард") {
        Some(1_000_000_000)
    } else {
        None
    }
}

fn en_word(w: &str) -> Option<Word> {
    let num = |n| Some(Word::Num(n));
    match w {
        "zero" | "oh" => num(0),
        "one" | "first" | "a" | "an" => num(1),
        "two" | "second" => num(2),
        "three" | "third" => num(3),
        "four" | "fourth" => num(4),
        "five" | "fifth" => num(5),
        "six" | "sixth" => num(6),
        "seven" | "seventh" => num(7),
        "eight" | "eighth" => num(8),
        "nine" | "ninth" => num(9),
        "ten" | "tenth" => num(10),
        "eleven" | "eleventh" => num(11),
        "twelve" | "twelfth" => num(12),
        "thirteen" | "thirteenth" => num(13),
        "fourteen" | "fourteenth" => num(14),
        "fifteen" | "fifteenth" => num(15),
        "sixteen" | "sixteenth" => num(16),
        "seventeen" | "seventeenth" => num(17),
        "eighteen" | "eighteenth" => num(18),
        "nineteen" | "nineteenth" => num(19),
        "twenty" | "twentieth" => num(20),
        "thirty" | "thirtieth" => num(30),
        "forty" | "fortieth" => num(40),
        "fifty" | "fiftieth" => num(50),
        "sixty" | "sixtieth" => num(60),
        "seventy" | "seventieth" => num(70),
        "eighty" | "eightieth" => num(80),
        "ninety" | "ninetieth" => num(90),
        "hundred" | "hundredth" => Some(Word::Scale(100)),
        "thousand" | "thousandth" => Some(Word::Scale(1_000)),
        "million" | "millionth" => Some(Word::Scale(1_000_000)),
        _ => None,
    }
}

fn word_value(w: &str) -> Option<Word> {
    if let Ok(n) = w.parse::<i64>() {
        return Some(Word::Num(n));
    }
    if let Some(n) = ru_cardinal(w).or_else(|| ru_ordinal(w)) {
        return Some(Word::Num(n));
    }
    if let Some(s) = ru_scale(w) {
        return Some(Word::Scale(s));
    }
    en_word(w)
}

/// Is this one word (or digits) part of a number?
pub fn is_number_word(word: &str) -> bool {
    let w = strip_yo(word);
    let w = w.trim_matches(|c: char| !c.is_alphanumeric());
    !w.is_empty() && word_value(w).is_some() && !matches!(w, "a" | "an" | "раз")
}

/// "двадцать пять" -> 25, "третью" -> 3, "две тысячи двадцать шестой" -> 2026,
/// "полтора" -> None (not a whole number). None if the text is not just a number.
pub fn parse_number(text: &str) -> Option<i64> {
    let text = strip_yo(text);
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == '-')
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty() && *w != "and" && *w != "и")
        .collect();
    if words.is_empty() {
        return None;
    }

    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut have_current = false;
    // "a"/"an" only count as 1 before a scale word ("a hundred")
    for (i, w) in words.iter().enumerate() {
        let value = word_value(w)?;
        if matches!(*w, "a" | "an" | "раз") && !matches!(words.get(i + 1).and_then(|n| word_value(n)), Some(Word::Scale(_))) {
            return None;
        }
        match value {
            Word::Num(n) => {
                current = current.checked_add(n)?;
                have_current = true;
            }
            Word::Scale(100) => {
                current = if have_current { current } else { 1 } * 100;
                have_current = true;
            }
            Word::Scale(s) => {
                total = total.checked_add(if have_current { current } else { 1 }.checked_mul(s)?)?;
                current = 0;
                have_current = false;
            }
        }
    }
    Some(total + current)
}

/// The text with a spoken number turned into digits, or the text unchanged.
pub fn normalize(text: &str) -> String {
    match parse_number(text) {
        Some(n) => n.to_string(),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_cardinals() {
        assert_eq!(parse_number("один"), Some(1));
        assert_eq!(parse_number("двадцать пять"), Some(25));
        assert_eq!(parse_number("сто сорок два"), Some(142));
        assert_eq!(parse_number("две тысячи двадцать шесть"), Some(2026));
        assert_eq!(parse_number("тысяча"), Some(1000));
        assert_eq!(parse_number("пятью"), Some(5));
        assert_eq!(parse_number("трёх"), Some(3));
        assert_eq!(parse_number("три миллиона"), Some(3_000_000));
        assert_eq!(parse_number("2 тысячи"), Some(2000));
    }

    #[test]
    fn russian_ordinals() {
        assert_eq!(parse_number("первую"), Some(1));
        assert_eq!(parse_number("вторая"), Some(2));
        assert_eq!(parse_number("третью"), Some(3));
        assert_eq!(parse_number("третьей"), Some(3));
        assert_eq!(parse_number("четвёртой"), Some(4));
        assert_eq!(parse_number("седьмое"), Some(7));
        assert_eq!(parse_number("двадцать первой"), Some(21));
        assert_eq!(parse_number("сотый"), Some(100));
    }

    #[test]
    fn english() {
        assert_eq!(parse_number("twenty five"), Some(25));
        assert_eq!(parse_number("twenty-first"), Some(21));
        assert_eq!(parse_number("a hundred and five"), Some(105));
        assert_eq!(parse_number("three thousand two hundred"), Some(3200));
        assert_eq!(parse_number("third"), Some(3));
    }

    #[test]
    fn leaves_other_text_alone() {
        assert_eq!(parse_number("ютуб"), None);
        assert_eq!(parse_number("первый канал"), None);
        assert_eq!(parse_number("a"), None);
        assert_eq!(parse_number(""), None);
        assert_eq!(normalize("музыку"), "музыку");
        assert_eq!(normalize("пятую"), "5");
    }
}
