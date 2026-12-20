// Time by voice: spoken durations ("пять минут", "полтора часа"), clock times
// ("в семь вечера", "половина восьмого", "без пятнадцати восемь", "19:30")
// and phrases a person can hear back ("14 часов 5 минут", "четверг, 11 декабря").
// Timers and alarms themselves run in commands::runner.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

use crate::numbers::{is_number_word, parse_number};

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != ':').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

fn unit_seconds(w: &str) -> Option<i64> {
    if w.starts_with("секунд") || w == "сек" || w.starts_with("second") || w == "sec" || w == "secs" {
        Some(1)
    } else if w.starts_with("минут") || w == "мин" || w.starts_with("minute") || w == "min" || w == "mins" {
        Some(60)
    } else if w == "час" || w == "часа" || w == "часов" || w == "часик" || w.starts_with("hour") {
        Some(3600)
    } else {
        None
    }
}

/// Words that are a whole amount by themselves.
fn special_duration(w: &str) -> Option<i64> {
    match w {
        "полчаса" => Some(1800),
        "полминуты" => Some(30),
        "полчасика" => Some(1800),
        _ => None,
    }
}

/// Parse the start of `text` as a duration. Returns (seconds, number of words used).
fn duration_prefix(text: &str) -> Option<(i64, usize)> {
    let ws = words(text);
    let mut total = 0i64;
    let mut buffer: Vec<String> = Vec::new();
    let mut last_unit = 0i64;
    let mut used = 0usize;
    let mut half_extra = false; // "полтора"/"полторы"
    let mut quarter = false; // "четверть часа"
    let mut found = false;
    let mut buffer_end = 0usize;

    for (i, w) in ws.iter().enumerate() {
        let w = w.as_str();
        if i == 0 && matches!(w, "через" | "на" | "in" | "for") {
            used = 1;
            continue;
        }
        if let Some(s) = special_duration(w) {
            total += s;
            found = true;
            used = i + 1;
            continue;
        }
        if matches!(w, "полтора" | "полторы") {
            half_extra = true;
            used = i + 1;
            continue;
        }
        if w == "четверть" || w == "quarter" {
            quarter = true;
            used = i + 1;
            continue;
        }
        if matches!(w, "и" | "and" | "a" | "an") && (found || !buffer.is_empty() || half_extra) {
            continue;
        }
        if let Some(unit) = unit_seconds(w) {
            let n = if buffer.is_empty() { 1 } else { parse_number(&buffer.join(" "))? };
            let mut add = n * unit;
            if half_extra {
                add = unit * 3 / 2;
                half_extra = false;
            }
            if quarter {
                add = unit / 4;
                quarter = false;
            }
            total += add;
            buffer.clear();
            last_unit = unit;
            found = true;
            used = i + 1;
            continue;
        }
        if is_number_word(w) {
            buffer.push(w.to_string());
            buffer_end = i + 1;
            continue;
        }
        break;
    }

    // "час двадцать" -> minutes after hours; a bare number means minutes
    if !buffer.is_empty() {
        let n = parse_number(&buffer.join(" "))?;
        let unit = match last_unit {
            3600 => 60,
            60 => 1,
            0 => 60,
            _ => return if found { Some((total, used)) } else { None },
        };
        total += n * unit;
        found = true;
        used = buffer_end;
    }
    if found && total > 0 {
        Some((total, used))
    } else {
        None
    }
}

/// "пять минут" -> 300, "полтора часа" -> 5400, "час двадцать" -> 4800, "10" -> 600.
pub fn parse_duration(text: &str) -> Option<i64> {
    let (secs, used) = duration_prefix(text)?;
    if used < words(text).len() {
        return None;
    }
    Some(secs)
}

/// Parse the start of `text` as a clock time. Returns (time, words used).
fn clock_prefix(text: &str) -> Option<(NaiveTime, usize)> {
    let ws = words(text);
    let mut i = 0;
    if matches!(ws.first().map(String::as_str), Some("в" | "во" | "на" | "к" | "at" | "for")) {
        i = 1;
    }
    let rest = &ws[i..];
    let first = rest.first()?.as_str();

    let (mut hour, minute, mut used);
    if first == "полдень" || first == "noon" {
        return Some((NaiveTime::from_hms_opt(12, 0, 0)?, i + 1));
    } else if first == "полночь" || first == "midnight" {
        return Some((NaiveTime::from_hms_opt(0, 0, 0)?, i + 1));
    } else if let Some((h, m)) = first.split_once(':') {
        hour = h.parse::<i64>().ok()?;
        minute = m.parse::<i64>().ok()?;
        used = 1;
    } else if first == "половина" || first == "полвосьмого" {
        // "половина восьмого" = 7:30
        let h = parse_number(rest.get(1)?)?;
        hour = h - 1;
        minute = 30;
        used = 2;
    } else if first == "без" {
        // "без пятнадцати восемь", "без четверти восемь"
        let mut j = 1;
        let mut mins: Vec<&str> = Vec::new();
        while j < rest.len() && (is_number_word(&rest[j]) || rest[j] == "четверти") && mins.len() < 3 {
            mins.push(rest[j].as_str());
            j += 1;
            // the last number word is the hour
            if j < rest.len() && is_number_word(&rest[j]) && j + 1 >= rest.len() {
                break;
            }
            if j < rest.len() && unit_seconds(&rest[j]) == Some(60) {
                j += 1;
                break;
            }
        }
        let m = if mins == ["четверти"] { 15 } else { parse_number(&mins.join(" "))? };
        let h = parse_number(rest.get(j)?)?;
        hour = h - 1;
        minute = 60 - m;
        used = j + 1;
    } else {
        // "7", "семь тридцать", "7 часов 30 минут", "19 30"
        let mut j = 0;
        let mut hour_words = Vec::new();
        while j < rest.len() && is_number_word(&rest[j]) && hour_words.len() < 2 {
            // "двадцать один" is one hour, "семь тридцать" is hour + minutes
            let candidate: Vec<&str> = hour_words.iter().copied().chain(std::iter::once(rest[j].as_str())).collect();
            match parse_number(&candidate.join(" ")) {
                Some(n) if n <= 24 && (hour_words.is_empty() || n > parse_number(&hour_words.join(" ")).unwrap_or(0)) && hour_words.len() < 2 => {
                    hour_words.push(rest[j].as_str());
                    j += 1;
                }
                _ => break,
            }
        }
        if hour_words.is_empty() {
            return None;
        }
        hour = parse_number(&hour_words.join(" "))?;
        if j < rest.len() && unit_seconds(&rest[j]) == Some(3600) {
            j += 1;
        }
        let mut min_words = Vec::new();
        while j < rest.len() && is_number_word(&rest[j]) && min_words.len() < 3 {
            min_words.push(rest[j].as_str());
            j += 1;
        }
        minute = if min_words.is_empty() { 0 } else { parse_number(&min_words.join(" "))? };
        if !min_words.is_empty() && j < rest.len() && unit_seconds(&rest[j]) == Some(60) {
            j += 1;
        }
        used = j;
    }

    // "утра / дня / вечера / ночи", "am / pm"
    if let Some(part) = rest.get(used).map(String::as_str) {
        match part {
            "вечера" | "дня" | "pm" | "p.m" => {
                if hour < 12 {
                    hour += 12;
                }
                used += 1;
            }
            "утра" | "am" | "a.m" => {
                if hour == 12 {
                    hour = 0;
                }
                used += 1;
            }
            "ночи" => {
                if hour == 12 {
                    hour = 0;
                } else if hour >= 6 && hour < 12 {
                    hour += 12;
                }
                used += 1;
            }
            _ => {}
        }
    }
    if hour == 24 {
        hour = 0;
    }
    if hour < 0 {
        hour += 24;
    }
    let time = NaiveTime::from_hms_opt(hour as u32, minute as u32, 0)?;
    Some((time, i + used))
}

/// "в семь вечера" -> 19:00, "половина восьмого" -> 7:30, "19:30" -> 19:30.
pub fn parse_clock_time(text: &str) -> Option<NaiveTime> {
    let (time, used) = clock_prefix(text)?;
    if used < words(text).len() {
        return None;
    }
    Some(time)
}

/// The next moment the clock shows `time` (today or tomorrow).
pub fn next_occurrence(time: NaiveTime, now: NaiveDateTime) -> NaiveDateTime {
    let today = now.date().and_time(time);
    if today > now {
        today
    } else {
        today + Duration::days(1)
    }
}

/// "через 10 минут выключить чайник" -> (in 600 s, "выключить чайник"),
/// "в 7 вечера позвонить маме" -> (at 19:00, "позвонить маме").
pub fn parse_reminder(text: &str, now: NaiveDateTime) -> Option<(NaiveDateTime, String)> {
    let ws = words(text);
    let starts_in = matches!(ws.first().map(String::as_str), Some("через" | "in"));
    let (when, used) = if starts_in {
        let (secs, used) = duration_prefix(text)?;
        (now + Duration::seconds(secs), used)
    } else {
        let (time, used) = clock_prefix(text)?;
        (next_occurrence(time, now), used)
    };
    // keep the original spelling of the reminder text
    let rest: Vec<&str> = text.split_whitespace().skip(used).collect();
    let mut rest = rest.join(" ");
    for lead in ["что ", "чтобы ", "о том что ", "to ", "that "] {
        if let Some(r) = rest.strip_prefix(lead) {
            rest = r.to_string();
        }
    }
    Some((when, rest.trim().to_string()))
}

fn ru_plural<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let n = n.abs();
    if (11..=14).contains(&(n % 100)) {
        many
    } else {
        match n % 10 {
            1 => one,
            2..=4 => few,
            _ => many,
        }
    }
}

/// "14 часов 5 минут" / "2:05 PM".
pub fn spoken_time(time: NaiveTime, lang: &str) -> String {
    let (h, m) = (time.hour() as i64, time.minute() as i64);
    if lang == "en" {
        return time.format("%-I:%M %p").to_string();
    }
    let hours = format!("{} {}", h, ru_plural(h, "час", "часа", "часов"));
    if m == 0 {
        hours
    } else {
        format!("{} {} {}", hours, m, ru_plural(m, "минута", "минуты", "минут"))
    }
}

/// "5 минут 30 секунд" / "5 minutes 30 seconds".
pub fn spoken_duration(secs: i64, lang: &str) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let mut parts = Vec::new();
    if lang == "en" {
        let unit = |n: i64, w: &str| format!("{} {}{}", n, w, if n == 1 { "" } else { "s" });
        if h > 0 { parts.push(unit(h, "hour")); }
        if m > 0 { parts.push(unit(m, "minute")); }
        if s > 0 || parts.is_empty() { parts.push(unit(s, "second")); }
    } else {
        if h > 0 { parts.push(format!("{} {}", h, ru_plural(h, "час", "часа", "часов"))); }
        if m > 0 { parts.push(format!("{} {}", m, ru_plural(m, "минута", "минуты", "минут"))); }
        if s > 0 || parts.is_empty() { parts.push(format!("{} {}", s, ru_plural(s, "секунда", "секунды", "секунд"))); }
    }
    parts.join(" ")
}

/// "четверг, 11 декабря" / "Thursday, December 11".
pub fn spoken_date(date: NaiveDate, lang: &str) -> String {
    if lang == "en" {
        return date.format("%A, %B %-d").to_string();
    }
    const MONTHS: [&str; 12] = [
        "января", "февраля", "марта", "апреля", "мая", "июня",
        "июля", "августа", "сентября", "октября", "ноября", "декабря",
    ];
    let day = match date.weekday() {
        Weekday::Mon => "понедельник",
        Weekday::Tue => "вторник",
        Weekday::Wed => "среда",
        Weekday::Thu => "четверг",
        Weekday::Fri => "пятница",
        Weekday::Sat => "суббота",
        Weekday::Sun => "воскресенье",
    };
    format!("{}, {} {}", day, date.day(), MONTHS[date.month0() as usize])
}

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("пять минут"), Some(300));
        assert_eq!(parse_duration("на 10 минут"), Some(600));
        assert_eq!(parse_duration("полчаса"), Some(1800));
        assert_eq!(parse_duration("полтора часа"), Some(5400));
        assert_eq!(parse_duration("полторы минуты"), Some(90));
        assert_eq!(parse_duration("час"), Some(3600));
        assert_eq!(parse_duration("час двадцать"), Some(4800));
        assert_eq!(parse_duration("2 часа 15 минут"), Some(8100));
        assert_eq!(parse_duration("минуту"), Some(60));
        assert_eq!(parse_duration("тридцать секунд"), Some(30));
        assert_eq!(parse_duration("15"), Some(900));
        assert_eq!(parse_duration("five minutes"), Some(300));
        assert_eq!(parse_duration("четверть часа"), Some(900));
        assert_eq!(parse_duration("чайник"), None);
    }

    #[test]
    fn clock_times() {
        assert_eq!(parse_clock_time("в семь вечера"), Some(t(19, 0)));
        assert_eq!(parse_clock_time("7 утра"), Some(t(7, 0)));
        assert_eq!(parse_clock_time("19:30"), Some(t(19, 30)));
        assert_eq!(parse_clock_time("семь тридцать"), Some(t(7, 30)));
        assert_eq!(parse_clock_time("половина восьмого"), Some(t(7, 30)));
        assert_eq!(parse_clock_time("без пятнадцати восемь"), Some(t(7, 45)));
        assert_eq!(parse_clock_time("без четверти восемь"), Some(t(7, 45)));
        assert_eq!(parse_clock_time("в полдень"), Some(t(12, 0)));
        assert_eq!(parse_clock_time("двадцать один ноль ноль"), Some(t(21, 0)));
        assert_eq!(parse_clock_time("8 часов 15 минут"), Some(t(8, 15)));
        assert_eq!(parse_clock_time("в 2 ночи"), Some(t(2, 0)));
        assert_eq!(parse_clock_time("at 7 pm"), Some(t(19, 0)));
    }

    #[test]
    fn reminders() {
        let now = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(18, 0, 0).unwrap();
        let (at, what) = parse_reminder("через 10 минут выключить чайник", now).unwrap();
        assert_eq!(at, now + Duration::minutes(10));
        assert_eq!(what, "выключить чайник");
        let (at, what) = parse_reminder("в 7 вечера позвонить маме", now).unwrap();
        assert_eq!(at.time(), t(19, 0));
        assert_eq!(what, "позвонить маме");
        let (at, _) = parse_reminder("в 7 утра что надо встать", now).unwrap();
        assert_eq!(at.date(), now.date() + Duration::days(1));
    }

    #[test]
    fn spoken() {
        assert_eq!(spoken_time(t(14, 5), "ru"), "14 часов 5 минут");
        assert_eq!(spoken_time(t(21, 0), "ru"), "21 час");
        assert_eq!(spoken_time(t(2, 22), "ru"), "2 часа 22 минуты");
        assert_eq!(spoken_duration(330, "ru"), "5 минут 30 секунд");
        assert_eq!(spoken_duration(3600, "en"), "1 hour");
        let d = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(spoken_date(d, "ru"), "пятница, 11 декабря");
    }
}
