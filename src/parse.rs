//! Natural-language quick-add parser (English and Russian), Fantastical style.
//!
//! `parse("Lunch with Alex tomorrow at 1pm", today)` or
//! `parse("завтра в 15 созвон 1ч", today)` produce a [`Parsed`] description;
//! [`resolve_event`] turns it into concrete start / end datetimes.
//!
//! How it works: the input is split into tokens that remember their byte span
//! in the original string. Matchers run left to right and mark the tokens they
//! recognise (dates, times, ranges, durations, repeats, #tags, plus the
//! prepositions in front of them). Whatever is left is stitched back together
//! from the original text, so the title keeps the user's casing.

use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

use crate::model::{Category, Repeat};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Event,
    Task,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub kind: Kind,
    /// Cleaned title with all recognised tokens removed (original casing).
    pub title: String,
    pub date: Option<NaiveDate>,
    pub start: Option<NaiveTime>,
    /// Set when a range or a duration (with a start) was given.
    pub end: Option<NaiveTime>,
    pub duration_min: Option<u32>,
    /// True when a date (or repeat) was given but no time, and kind == Event.
    pub all_day: bool,
    pub repeat: Repeat,
    pub category: Option<Category>,
}

/// Parse a quick-add string. `today` anchors all relative dates.
pub fn parse(input: &str, today: NaiveDate) -> Parsed {
    let trimmed = input.trim_start();
    let (kind, body) = match strip_task_prefix(trimmed) {
        Some(rest) => (Kind::Task, rest),
        None => (Kind::Event, trimmed),
    };
    let toks = tokenize(body);
    let mut p = P {
        src: body,
        toks: &toks,
        used: vec![None; toks.len()],
        today,
        date: None,
        start: None,
        soft_hour: None,
        end: None,
        dur: None,
        repeat: Repeat::None,
        cat: None,
        pod: None,
    };
    p.run();
    p.finish(kind)
}

/// Turn a Parsed into concrete start/end for an Event. `now` = current local
/// datetime, `default_minutes` = default length.
///
/// * No date: today.
/// * No time and not all-day: the next full hour after `now` (if that rolls
///   past midnight, 9:00 of the next day).
/// * All-day: date 00:00 .. date+1 00:00.
/// * If end <= start for timed events, the end rolls to the next day.
pub fn resolve_event(p: &Parsed, now: NaiveDateTime, default_minutes: u32) -> (NaiveDateTime, NaiveDateTime, bool) {
    let default_minutes = if default_minutes == 0 { 60 } else { default_minutes };
    let today = now.date();
    let date = p.date.unwrap_or(today);
    if p.all_day && p.start.is_none() {
        let s = date.and_time(NaiveTime::MIN);
        let e = add_days(date, 1).unwrap_or(date).and_time(NaiveTime::MIN);
        return (s, e, true);
    }
    let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap_or(NaiveTime::MIN);
    let start = match p.start {
        Some(t) => date.and_time(t),
        None => {
            let next = now.hour() + 1;
            match NaiveTime::from_hms_opt(next, 0, 0) {
                Some(t) if next < 24 => date.and_time(t),
                _ => {
                    let day = if p.date.is_some() { date } else { add_days(date, 1).unwrap_or(date) };
                    day.and_time(nine)
                }
            }
        }
    };
    // Checked arithmetic: chrono panics on overflow near NaiveDate::MAX.
    let plus = |t: NaiveDateTime, m: u32| t.checked_add_signed(Duration::minutes(m as i64));
    let mut end = match (p.end, p.duration_min) {
        (Some(e), _) => Some(date.and_time(e)),
        (None, Some(d)) if d > 0 => plus(start, d),
        _ => plus(start, default_minutes),
    }
    .unwrap_or(start);
    while end <= start {
        match end.checked_add_signed(Duration::days(1)) {
            Some(e) => end = e,
            None => break,
        }
    }
    (start, end.max(start), false)
}

// ---------------------------------------------------------------------------
// Task prefix

fn strip_task_prefix(s: &str) -> Option<&str> {
    const PREFIXES: [&str; 12] = [
        "task:", "todo:", "задача:", "task ", "todo ", "to-do ", "задача ", "сделать ", "[] ", "[ ] ", "- ", "!",
    ];
    PREFIXES.iter().find_map(|p| prefix_len(s, p).map(|n| &s[n..]))
}

fn prefix_len(s: &str, prefix: &str) -> Option<usize> {
    let mut it = s.char_indices();
    for pc in prefix.chars() {
        let (_, c) = it.next()?;
        let ok = if pc == ' ' { c.is_whitespace() } else { c.to_lowercase().eq(pc.to_lowercase()) };
        if !ok {
            return None;
        }
    }
    Some(it.next().map(|(i, _)| i).unwrap_or(s.len()))
}

// ---------------------------------------------------------------------------
// Tokens

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tk {
    Word,
    Hash,
    Punct,
}

#[derive(Clone, Debug)]
struct Tok {
    s: usize,
    e: usize,
    low: String,
    kind: Tk,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || ('\u{300}'..='\u{36f}').contains(&c)
}

fn is_dash(s: &str) -> bool {
    matches!(s, "-" | "–" | "—" | "‒" | "−" | "―")
}

fn norm(s: &str) -> String {
    s.to_lowercase().replace('ё', "е").replace('’', "'")
}

fn tokenize(src: &str) -> Vec<Tok> {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let n = chars.len();
    let pos = |k: usize| if k < n { chars[k].0 } else { src.len() };
    let mut out = Vec::new();
    let mut k = 0;
    while k < n {
        let c = chars[k].1;
        if c.is_whitespace() {
            k += 1;
            continue;
        }
        if c == '#' && k + 1 < n && is_word_char(chars[k + 1].1) {
            let st = k;
            k += 1;
            while k < n && is_word_char(chars[k].1) {
                k += 1;
            }
            out.push(Tok { s: pos(st), e: pos(k), low: norm(&src[pos(st + 1)..pos(k)]), kind: Tk::Hash });
            continue;
        }
        if is_word_char(c) {
            let st = k;
            while k < n {
                let ch = chars[k].1;
                if is_word_char(ch) {
                    k += 1;
                    continue;
                }
                let has_next = k + 1 < n;
                let digits = k > st && chars[k - 1].1.is_ascii_digit() && has_next && chars[k + 1].1.is_ascii_digit();
                let letters = k > st && chars[k - 1].1.is_alphabetic() && has_next && chars[k + 1].1.is_alphabetic();
                if (matches!(ch, '.' | ':' | ',') && digits) || (matches!(ch, '\'' | '’') && letters) {
                    k += 1;
                    continue;
                }
                break;
            }
            out.push(Tok { s: pos(st), e: pos(k), low: norm(&src[pos(st)..pos(k)]), kind: Tk::Word });
            continue;
        }
        out.push(Tok { s: pos(k), e: pos(k + 1), low: norm(&src[pos(k)..pos(k + 1)]), kind: Tk::Punct });
        k += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Vocabulary

const DATE_PREPS: &[&str] = &["on", "by", "due", "until", "till", "в", "во", "на", "к", "до"];
const TIME_PREPS: &[&str] = &["at", "@", "around", "by", "from", "в", "во", "к", "около"];
const EN_AT: &[&str] = &["at", "@", "around", "by", "from"];
const RANGE_PREPS: &[&str] = &["from", "between", "at", "@", "с", "со", "между", "в", "во"];
const DUR_PREPS: &[&str] = &["for", "на"];
const CONNECTORS: &[&str] = &[
    "at", "on", "in", "of", "from", "to", "for", "by", "and", "between", "around", "until", "till", "due", "@", "в", "во",
    "на", "с", "со", "до", "к", "и", "между", "около", "по",
];

fn int(s: &str) -> Option<u32> {
    if !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

/// Small counts: digits (<= 999) or number words.
fn count_word(s: &str) -> Option<u32> {
    if let Some(n) = int(s) {
        return if n <= 999 { Some(n) } else { None };
    }
    Some(match s {
        "one" | "один" | "одну" | "одна" | "одно" => 1,
        "two" | "два" | "две" => 2,
        "three" | "три" => 3,
        "four" | "четыре" => 4,
        "five" | "пять" => 5,
        "six" | "шесть" => 6,
        "seven" | "семь" => 7,
        "eight" | "восемь" => 8,
        "nine" | "девять" => 9,
        "ten" | "десять" => 10,
        "eleven" => 11,
        "twelve" => 12,
        _ => return None,
    })
}

/// Leading decimal number ("1", "1.5", "1,5") and the rest of the string.
fn lead_num(s: &str) -> Option<(f64, &str)> {
    let b = s.as_bytes();
    let mut k = 0;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k > 6 {
        return None;
    }
    if k + 1 < b.len() && (b[k] == b'.' || b[k] == b',') && b[k + 1].is_ascii_digit() {
        k += 1;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
        }
    }
    let v: f64 = s[..k].replace(',', ".").parse().ok()?;
    Some((v, &s[k..]))
}

fn lead_alpha(s: &str) -> (&str, &str) {
    let idx = s.char_indices().find(|(_, c)| !c.is_alphabetic()).map(|(i, _)| i).unwrap_or(s.len());
    (&s[..idx], &s[idx..])
}

fn decimal(s: &str) -> Option<f64> {
    match lead_num(s) {
        Some((v, "")) => Some(v),
        _ => None,
    }
}

/// Minutes per unit for duration unit words.
fn dur_unit(s: &str) -> Option<u32> {
    match s {
        "h" | "hr" | "hrs" | "hour" | "hours" | "ч" | "час" | "часа" | "часов" => Some(60),
        "m" | "min" | "mins" | "minute" | "minutes" | "м" | "мин" | "минут" | "минуты" | "минуту" | "минута" => {
            Some(1)
        }
        _ => None,
    }
}

/// Compact durations written as one word: "1h", "1.5h", "1,5ч", "90m", "1h30", "1ч30м".
fn parse_dur_word(a: &str) -> Option<u32> {
    let (n1, rest) = lead_num(a)?;
    let (u1, rest) = lead_alpha(rest);
    let m1 = dur_unit(u1)?;
    let mut total = n1 * m1 as f64;
    if !rest.is_empty() {
        if m1 != 60 {
            return None;
        }
        let (n2, rest2) = lead_num(rest)?;
        let (u2, rest3) = lead_alpha(rest2);
        if !rest3.is_empty() || !(u2.is_empty() || dur_unit(u2) == Some(1)) || n2.fract() != 0.0 {
            return None;
        }
        total += n2;
    }
    Some(total.round() as u32)
}

fn month_of(s: &str) -> Option<u32> {
    Some(match s {
        "january" | "jan" | "январь" | "января" | "янв" => 1,
        "february" | "feb" | "февраль" | "февраля" | "фев" | "февр" => 2,
        "march" | "mar" | "март" | "марта" | "мар" => 3,
        "april" | "apr" | "апрель" | "апреля" | "апр" => 4,
        "may" | "май" | "мая" => 5,
        "june" | "jun" | "июнь" | "июня" | "июн" => 6,
        "july" | "jul" | "июль" | "июля" | "июл" => 7,
        "august" | "aug" | "август" | "августа" | "авг" => 8,
        "september" | "sep" | "sept" | "сентябрь" | "сентября" | "сен" | "сент" => 9,
        "october" | "oct" | "октябрь" | "октября" | "окт" => 10,
        "november" | "nov" | "ноябрь" | "ноября" | "ноя" | "нояб" => 11,
        "december" | "dec" | "декабрь" | "декабря" | "дек" => 12,
        _ => return None,
    })
}

/// Singular weekday forms (all Russian cases that make sense after a preposition).
fn weekday_of(s: &str) -> Option<Weekday> {
    Some(match s {
        "monday" | "mon" | "понедельник" | "понедельника" | "понедельнику" | "пн" | "пнд" => Weekday::Mon,
        "tuesday" | "tue" | "tues" | "вторник" | "вторника" | "вторнику" | "вт" => Weekday::Tue,
        "wednesday" | "wed" | "среда" | "среду" | "среды" | "среде" | "ср" => Weekday::Wed,
        "thursday" | "thu" | "thur" | "thurs" | "четверг" | "четверга" | "четвергу" | "чт" => Weekday::Thu,
        "friday" | "fri" | "пятница" | "пятницу" | "пятницы" | "пятнице" | "пт" => Weekday::Fri,
        "saturday" | "sat" | "суббота" | "субботу" | "субботы" | "субботе" | "сб" => Weekday::Sat,
        "sunday" | "sun" | "воскресенье" | "воскресенья" | "воскресенью" | "вс" => Weekday::Sun,
        _ => return None,
    })
}

/// Plural forms meaning "on Xs" ("mondays", "(по) понедельникам").
fn weekday_plural(s: &str) -> Option<Weekday> {
    Some(match s {
        "mondays" | "понедельникам" => Weekday::Mon,
        "tuesdays" | "вторникам" => Weekday::Tue,
        "wednesdays" | "средам" => Weekday::Wed,
        "thursdays" | "четвергам" => Weekday::Thu,
        "fridays" | "пятницам" => Weekday::Fri,
        "saturdays" | "субботам" => Weekday::Sat,
        "sundays" | "воскресеньям" => Weekday::Sun,
        _ => return None,
    })
}

/// "next"-style (true) or "this"-style (false) modifiers before a weekday.
fn weekday_modifier(s: &str) -> Option<bool> {
    match s {
        "next" | "следующий" | "следующую" | "следующее" | "следующая" | "след" => Some(true),
        "this" | "coming" | "этот" | "эту" | "это" | "эта" | "ближайший" | "ближайшую" | "ближайшее" | "ближайшая" => {
            Some(false)
        }
        _ => None,
    }
}

fn category_of(s: &str) -> Option<Category> {
    Some(match s {
        "work" | "работа" => Category::Work,
        "personal" | "личное" => Category::Personal,
        "focus" | "фокус" => Category::Focus,
        "health" | "sport" | "здоровье" | "спорт" => Category::Health,
        "social" | "friends" | "встреча" | "друзья" => Category::Social,
        "other" | "другое" => Category::Other,
        _ => return None,
    })
}

fn valid_dm(d: u32, m: u32) -> bool {
    const DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    (1..=12).contains(&m) && d >= 1 && d <= DAYS[(m - 1) as usize]
}

fn day_num(s: &str) -> Option<u32> {
    let digits = s
        .strip_suffix("st")
        .or_else(|| s.strip_suffix("nd"))
        .or_else(|| s.strip_suffix("rd"))
        .or_else(|| s.strip_suffix("th"))
        .unwrap_or(s);
    if digits.len() > 2 {
        return None;
    }
    int(digits).filter(|d| (1..=31).contains(d))
}

fn add_days(d: NaiveDate, n: i64) -> Option<NaiveDate> {
    d.checked_add_signed(Duration::try_days(n)?)
}

fn next_monday(t: NaiveDate) -> Option<NaiveDate> {
    add_days(t, 7 - t.weekday().num_days_from_monday() as i64)
}

/// `wd` in the week after the current one (weeks start on Monday).
fn weekday_next_week(t: NaiveDate, wd: Weekday) -> Option<NaiveDate> {
    add_days(next_monday(t)?, wd.num_days_from_monday() as i64)
}

fn first_next_month(t: NaiveDate) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(t.year(), t.month(), 1)?.checked_add_months(Months::new(1))
}

// ---------------------------------------------------------------------------
// Times

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mer {
    Am,
    Pm,
    /// "дня": 1–7 => afternoon.
    Day,
    /// "вечера".
    Evening,
    /// "ночи": 12 => 0, 6–11 => evening, 0–5 as is.
    Night,
}

fn apply_mer(raw: u32, mer: Mer) -> Option<u32> {
    match mer {
        Mer::Am => match raw {
            12 => Some(0),
            0..=11 => Some(raw),
            _ => None,
        },
        Mer::Pm => match raw {
            1..=11 => Some(raw + 12),
            12..=23 => Some(raw),
            _ => None,
        },
        Mer::Day => match raw {
            1..=7 => Some(raw + 12),
            8..=23 => Some(raw),
            _ => None,
        },
        Mer::Evening => match raw {
            1..=11 => Some(raw + 12),
            12..=23 => Some(raw),
            _ => None,
        },
        Mer::Night => match raw {
            12 => Some(0),
            0..=5 => Some(raw),
            6..=11 => Some(raw + 12),
            13..=23 => Some(raw),
            _ => None,
        },
    }
}

fn ampm(s: &str) -> Option<Mer> {
    match s {
        "am" => Some(Mer::Am),
        "pm" => Some(Mer::Pm),
        _ => None,
    }
}

fn ru_mer(s: &str) -> Option<Mer> {
    match s {
        "утра" => Some(Mer::Am),
        "дня" => Some(Mer::Day),
        "вечера" => Some(Mer::Evening),
        "ночи" => Some(Mer::Night),
        _ => None,
    }
}

/// "15", "15:30", "15.30", "3pm", "3:30pm" -> (hour, minute, separator, suffix).
fn split_clock(a: &str) -> Option<(u32, u32, Option<char>, &str)> {
    let b = a.as_bytes();
    let mut k = 0;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k > 2 {
        return None;
    }
    let h: u32 = a[..k].parse().ok()?;
    let mut m = 0;
    let mut sep = None;
    if k < b.len() && (b[k] == b':' || b[k] == b'.') {
        let two = k + 3 <= b.len() && b[k + 1].is_ascii_digit() && b[k + 2].is_ascii_digit();
        if !two || (k + 3 < b.len() && b[k + 3].is_ascii_digit()) {
            return None;
        }
        m = a[k + 1..k + 3].parse().ok()?;
        sep = Some(b[k] as char);
        k += 3;
    }
    let suffix = &a[k..];
    if !suffix.chars().all(|c| c.is_alphabetic()) {
        return None;
    }
    Some((h, m, sep, suffix))
}

/// A time literal found in the token stream (meridiem not yet applied).
#[derive(Clone, Copy, Debug)]
struct Tl {
    raw: u32,
    m: u32,
    minutes: bool,
    mer: Option<Mer>,
    strong: bool,
    len: usize,
}

fn range_hours(t1: &Tl, t2: &Tl) -> Option<(u32, u32)> {
    let v = |h: u32, m: u32| h * 60 + m;
    // An end that is not after the start moves to the afternoon ("11-1" = 11:00-13:00,
    // "10am-10" = 10:00-22:00). An explicit "10:00-10:00" is left as a zero-length range.
    let lift = |h1: u32, m1: u32, raw2: u32, m2: u32| -> u32 {
        let before = v(raw2, m2) < v(h1, m1) || (v(raw2, m2) == v(h1, m1) && !t2.minutes);
        if raw2 < 12 && before && v(raw2 + 12, m2) > v(h1, m1) {
            raw2 + 12
        } else {
            raw2
        }
    };
    let (h1, h2) = match (t1.mer, t2.mer) {
        (Some(a), Some(b)) => (apply_mer(t1.raw, a)?, apply_mer(t2.raw, b)?),
        (None, Some(b)) => {
            let h2 = apply_mer(t2.raw, b)?;
            let h1 = match apply_mer(t1.raw, b) {
                Some(x) if v(x, t1.m) < v(h2, t2.m) => x,
                _ => t1.raw,
            };
            (h1, h2)
        }
        (Some(a), None) => {
            let h1 = apply_mer(t1.raw, a)?;
            (h1, lift(h1, t1.m, t2.raw, t2.m))
        }
        (None, None) => {
            let h1 = if !t1.minutes && (1..=7).contains(&t1.raw) { t1.raw + 12 } else { t1.raw };
            (h1, lift(h1, t1.m, t2.raw, t2.m))
        }
    };
    if h1 > 23 || h2 > 24 || (h2 == 24 && t2.m != 0) {
        return None;
    }
    Some((h1, h2))
}

// ---------------------------------------------------------------------------
// Parser state

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mk {
    Date,
    Time,
    Dur,
    Repeat,
    Cat,
    Pod,
    /// Preposition absorbed by a neighbouring match.
    Prep,
    /// Recognised but deliberately left in the title (e.g. "через 2 часа").
    Keep,
    /// Removed by title cleanup.
    Clean,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pod {
    Morning,
    Day,
    Afternoon,
    Evening,
    Tonight,
    /// "ночью": 1–5 as is, 6–11 => evening, 12 => midnight.
    Night,
}

impl Pod {
    fn time(self) -> Option<NaiveTime> {
        let h = match self {
            Pod::Morning => 9,
            Pod::Day => 13,
            Pod::Afternoon => 14,
            Pod::Evening => 19,
            Pod::Tonight => 20,
            Pod::Night => 23,
        };
        NaiveTime::from_hms_opt(h, 0, 0)
    }
}

type Matcher<'t> = fn(&mut P<'t>, usize) -> Option<usize>;

struct P<'t> {
    src: &'t str,
    toks: &'t [Tok],
    used: Vec<Option<Mk>>,
    today: NaiveDate,
    date: Option<NaiveDate>,
    start: Option<NaiveTime>,
    /// Raw hour of a single start time whose meridiem was not explicit.
    soft_hour: Option<u32>,
    end: Option<NaiveTime>,
    dur: Option<u32>,
    repeat: Repeat,
    cat: Option<Category>,
    pod: Option<Pod>,
}

impl<'t> P<'t> {
    fn free(&self, i: usize) -> bool {
        i < self.toks.len() && self.used[i].is_none()
    }

    /// Consumed (and therefore removed from the title).
    fn gone(&self, i: usize) -> bool {
        matches!(self.used.get(i), Some(Some(m)) if *m != Mk::Keep)
    }

    fn w(&self, i: usize) -> Option<&'t str> {
        let toks: &'t [Tok] = self.toks;
        if self.free(i) && toks[i].kind == Tk::Word {
            Some(toks[i].low.as_str())
        } else {
            None
        }
    }

    /// Any free non-hashtag token (words and punctuation such as "@").
    fn tok(&self, i: usize) -> Option<&'t str> {
        let toks: &'t [Tok] = self.toks;
        if self.free(i) && toks[i].kind != Tk::Hash {
            Some(toks[i].low.as_str())
        } else {
            None
        }
    }

    fn dash(&self, i: usize) -> bool {
        self.free(i) && self.toks[i].kind == Tk::Punct && is_dash(&self.toks[i].low)
    }

    fn adj(&self, a: usize, b: usize) -> bool {
        a < self.toks.len() && b < self.toks.len() && self.toks[a].e == self.toks[b].s
    }

    fn prev(&self, i: usize) -> Option<&'t str> {
        if i == 0 {
            None
        } else {
            self.tok(i - 1)
        }
    }

    /// The token right before `i` was a date / weekday / repeat: a bare number may be an hour.
    /// Also after an English part of day ("tomorrow afternoon 3"); Russian ones
    /// are skipped because "утром 5 км" is a distance, not an hour.
    fn ctx(&self, i: usize) -> bool {
        i > 0
            && match self.used[i - 1] {
                Some(Mk::Date) | Some(Mk::Repeat) => true,
                Some(Mk::Pod) => self.toks[i - 1].low.is_ascii(),
                _ => false,
            }
    }

    fn mark(&mut self, i: usize, len: usize, mk: Mk) {
        let end = (i + len).min(self.toks.len());
        if i < end {
            self.used[i..end].fill(Some(mk));
        }
    }

    fn absorb(&mut self, i: usize, preps: &[&str]) {
        if let Some(p) = self.prev(i) {
            if preps.contains(&p) {
                self.used[i - 1] = Some(Mk::Prep);
            }
        }
    }

    fn coming(&self, wd: Weekday) -> NaiveDate {
        let diff = (wd.num_days_from_monday() as i64 - self.today.weekday().num_days_from_monday() as i64).rem_euclid(7);
        add_days(self.today, diff).unwrap_or(self.today)
    }

    fn resolve_md(&self, m: u32, d: u32) -> Option<NaiveDate> {
        let y0 = self.today.year();
        (y0..=y0 + 8).find_map(|y| NaiveDate::from_ymd_opt(y, m, d).filter(|dt| *dt >= self.today))
    }

    fn ymd(&self, y: Option<i32>, m: u32, d: u32) -> Option<NaiveDate> {
        match y {
            Some(y) => NaiveDate::from_ymd_opt(y, m, d),
            None => self.resolve_md(m, d),
        }
    }

    fn run(&mut self) {
        let matchers: [Matcher<'t>; 9] = [
            P::m_cat,
            P::m_repeat,
            P::m_relative,
            P::m_weekday,
            P::m_date,
            P::m_pod,
            P::m_range,
            P::m_time,
            P::m_dur,
        ];
        let n = self.toks.len();
        let mut i = 0;
        while i < n {
            let mut adv = 1;
            if self.free(i) {
                for m in matchers.iter() {
                    if let Some(len) = m(self, i) {
                        adv = len.max(1);
                        break;
                    }
                }
            }
            i += adv;
        }
    }

    // --- matchers ------------------------------------------------------------

    fn m_cat(&mut self, i: usize) -> Option<usize> {
        let toks: &'t [Tok] = self.toks;
        let t = toks.get(i)?;
        if !self.free(i) || t.kind != Tk::Hash {
            return None;
        }
        let c = category_of(&t.low)?;
        if self.cat.is_none() {
            self.cat = Some(c);
        }
        self.mark(i, 1, Mk::Cat);
        Some(1)
    }

    fn m_repeat(&mut self, i: usize) -> Option<usize> {
        if !self.repeat.is_none() {
            return None;
        }
        let a = self.w(i)?;
        let b = self.w(i + 1);
        let c = self.w(i + 2);
        let d = self.w(i + 3);
        use Repeat::{Biweekly, Daily, Monthly, Weekdays, Weekly, Yearly};
        if let Some(len) = self.mon_to_fri(i, a) {
            self.repeat = Weekdays;
            self.mark(i, len, Mk::Repeat);
            self.absorb(i, &["on", "from", "с", "со"]);
            return Some(len);
        }
        let (rep, len, wd) = match a {
            "daily" | "everyday" | "ежедневно" => (Daily, 1, None),
            "weekdays" | "workdays" => (Weekdays, 1, None),
            "weekly" | "еженедельно" => (Weekly, 1, None),
            "biweekly" | "fortnightly" => (Biweekly, 1, None),
            "monthly" | "ежемесячно" => (Monthly, 1, None),
            "yearly" | "annually" | "ежегодно" => (Yearly, 1, None),
            "every" | "each" | "каждый" | "каждую" | "каждое" | "каждые" => {
                let (r, l, wd) = every_tail(b?, c)?;
                (r, l + 1, wd)
            }
            "по" => match (b?, c) {
                ("будням", _) => (Weekdays, 2, None),
                ("рабочим", Some("дням")) => (Weekdays, 3, None),
                (x, _) => (Weekly, 2, Some(weekday_plural(x)?)),
            },
            "раз" if b == Some("в") => match (c?, d) {
                ("день" | "сутки", _) => (Daily, 3, None),
                ("неделю", _) => (Weekly, 3, None),
                ("месяц", _) => (Monthly, 3, None),
                ("год", _) => (Yearly, 3, None),
                ("две" | "2", Some("недели")) => (Biweekly, 4, None),
                _ => return None,
            },
            x => (Weekly, 1, Some(weekday_plural(x)?)),
        };
        self.repeat = rep;
        if let Some(wd) = wd {
            if self.date.is_none() {
                self.date = Some(self.coming(wd));
            }
        }
        self.mark(i, len, Mk::Repeat);
        self.absorb(i, &["on"]);
        Some(len)
    }

    /// "mon-fri", "monday to friday", "пн–пт", "с понедельника по пятницу".
    fn mon_to_fri(&self, i: usize, a: &str) -> Option<usize> {
        if weekday_of(a)? != Weekday::Mon {
            return None;
        }
        let sep = self.dash(i + 1)
            || matches!(self.w(i + 1), Some("to" | "through" | "thru" | "till" | "until" | "по" | "до"));
        (sep && weekday_of(self.w(i + 2)?)? == Weekday::Fri).then_some(3)
    }

    fn m_relative(&mut self, i: usize) -> Option<usize> {
        let a = self.w(i)?;
        if a == "in" || a == "через" {
            return self.m_in(i);
        }
        if self.date.is_some() {
            return None;
        }
        let b = self.w(i + 1);
        let c = self.w(i + 2);
        let t = self.today;
        let (date, len, pod) = match a {
            "today" | "сегодня" => (Some(t), 1, None),
            "tonight" => (Some(t), 1, Some(Pod::Tonight)),
            "tomorrow" | "tmr" | "tmrw" | "tomorow" | "tommorow" | "завтра" => (add_days(t, 1), 1, None),
            "yesterday" | "вчера" => (add_days(t, -1), 1, None),
            "послезавтра" => (add_days(t, 2), 1, None),
            "позавчера" => (add_days(t, -2), 1, None),
            "day" if b == Some("after") && c == Some("tomorrow") => (add_days(t, 2), 3, None),
            "next" => match b? {
                "week" => match self.week_weekday(i + 2, &["on"]) {
                    Some((wd, l)) => (weekday_next_week(t, wd), 2 + l, None),
                    None => (next_monday(t), 2, None),
                },
                "month" => (first_next_month(t), 2, None),
                "year" => (NaiveDate::from_ymd_opt(t.year() + 1, 1, 1), 2, None),
                _ => return None,
            },
            "следующей" if b == Some("неделе") => match self.week_weekday(i + 2, &["в", "во"]) {
                Some((wd, l)) => (weekday_next_week(t, wd), 2 + l, None),
                None => (next_monday(t), 2, None),
            },
            "следующем" => match b? {
                "месяце" => (first_next_month(t), 2, None),
                "году" => (NaiveDate::from_ymd_opt(t.year() + 1, 1, 1), 2, None),
                _ => return None,
            },
            _ => return None,
        };
        self.date = Some(date?);
        if pod.is_some() && self.pod.is_none() {
            self.pod = pod;
        }
        self.mark(i, len, Mk::Date);
        self.absorb(i, DATE_PREPS);
        Some(len)
    }

    /// An optional preposition plus a plain weekday at `j` ("on tuesday", "в пятницу").
    fn week_weekday(&self, j: usize, preps: &[&str]) -> Option<(Weekday, usize)> {
        let skip = usize::from(self.w(j).is_some_and(|x| preps.contains(&x)));
        let wd = weekday_of(self.w(j + skip)?)?;
        Some((wd, skip + 1))
    }

    /// "next week" / "на следующей неделе" right at `j`: its token count.
    fn next_week_at(&self, j: usize) -> Option<usize> {
        match (self.w(j)?, self.w(j + 1), self.w(j + 2)) {
            ("next", Some("week"), _) => Some(2),
            ("на", Some("следующей"), Some("неделе")) => Some(3),
            ("следующей", Some("неделе"), _) => Some(2),
            _ => None,
        }
    }

    /// "in 3 days", "in a week", "через 2 недели", "через неделю".
    /// Relative *times* ("in 2 hours", "через час") are left in the title untouched.
    fn m_in(&mut self, i: usize) -> Option<usize> {
        let ru = self.w(i)? == "через";
        let mut j = i + 1;
        let next = self.w(j)?;
        if parse_dur_word(next).is_some() {
            self.mark(i, 2, Mk::Keep);
            return Some(2);
        }
        let n = if let Some(n) = count_word(next) {
            j += 1;
            n
        } else if !ru && (next == "a" || next == "an") {
            j += 1;
            1
        } else if ru {
            1
        } else {
            return None;
        };
        let unit = self.w(j)?;
        let len = j + 1 - i;
        let t = self.today;
        let date = match unit {
            "day" | "days" | "день" | "дня" | "дней" | "сутки" => add_days(t, n as i64),
            "week" | "weeks" | "неделю" | "недели" | "недель" | "неделя" => add_days(t, 7 * n as i64),
            "month" | "months" | "месяц" | "месяца" | "месяцев" => t.checked_add_months(Months::new(n)),
            "year" | "years" | "год" | "года" | "лет" => t.checked_add_months(Months::new(n.saturating_mul(12))),
            u if dur_unit(u).is_some() => {
                self.mark(i, len, Mk::Keep);
                return Some(len);
            }
            _ => return None,
        };
        if self.date.is_some() {
            return None;
        }
        self.date = Some(date?);
        self.mark(i, len, Mk::Date);
        Some(len)
    }

    fn m_weekday(&mut self, i: usize) -> Option<usize> {
        if self.date.is_some() {
            return None;
        }
        let a = self.w(i)?;
        let (next, len, wd) = match weekday_modifier(a) {
            Some(nx) => (nx, 2, weekday_of(self.w(i + 1)?)?),
            None => (false, 1, weekday_of(a)?),
        };
        let mut d = self.coming(wd);
        let mut len = len;
        if next {
            d = add_days(d, 7)?;
        } else if let Some(l) = self.next_week_at(i + len) {
            // "tuesday next week", "в пятницу на следующей неделе"
            d = weekday_next_week(self.today, wd)?;
            len += l;
        }
        self.date = Some(d);
        self.mark(i, len, Mk::Date);
        self.absorb(i, DATE_PREPS);
        Some(len)
    }

    fn m_date(&mut self, i: usize) -> Option<usize> {
        if self.date.is_some() {
            return None;
        }
        let a = self.w(i)?;
        if let Some(date) = self.day_of_month_at(i, a) {
            // "on the 15th", "monthly on the 1st", "every month 15th"
            self.date = Some(date);
            self.mark(i, 1, Mk::Date);
            self.absorb_date_preps(i);
            return Some(1);
        }
        let (date, len) = self.date_at(i, a)?;
        self.date = Some(date);
        self.mark(i, len, Mk::Date);
        self.absorb_date_preps(i);
        Some(len)
    }

    /// "on", "by" etc. before a date, also across an article: "on the 12th of november".
    fn absorb_date_preps(&mut self, i: usize) {
        if self.prev(i) == Some("the") {
            self.used[i - 1] = Some(Mk::Prep);
            self.absorb(i - 1, DATE_PREPS);
        } else {
            self.absorb(i, DATE_PREPS);
        }
    }

    /// A bare ordinal day ("the 15th") with no month: the next date with that day.
    fn day_of_month_at(&self, i: usize, a: &str) -> Option<NaiveDate> {
        if a.bytes().all(|b| b.is_ascii_digit()) || !(self.prev(i) == Some("the") || self.ctx(i)) {
            return None;
        }
        let d = day_num(a)?;
        let mut j = i + 1;
        if self.w(j) == Some("of") {
            j += 1;
        }
        if self.w(j).and_then(month_of).is_some() {
            return None; // "the 12th of november" is a full date
        }
        let first = NaiveDate::from_ymd_opt(self.today.year(), self.today.month(), 1)?;
        (0..=12).find_map(|k| {
            let m = first.checked_add_months(Months::new(k))?;
            NaiveDate::from_ymd_opt(m.year(), m.month(), d).filter(|dt| *dt >= self.today)
        })
    }

    /// A '.' glued to an abbreviated month ("Nov.").
    fn skip_abbr_dot(&self, j: usize) -> usize {
        if j > 0 && self.tok(j) == Some(".") && self.adj(j - 1, j) {
            j + 1
        } else {
            j
        }
    }

    fn year_at(&self, j: usize) -> (Option<i32>, usize) {
        let year = |s: Option<&str>| {
            s.filter(|s| s.len() == 4).and_then(int).filter(|y| (1970..=2200).contains(y)).map(|y| y as i32)
        };
        if let Some(y) = year(self.w(j)) {
            return (Some(y), j + 1);
        }
        if self.tok(j) == Some(",") {
            if let Some(y) = year(self.w(j + 1)) {
                return (Some(y), j + 2);
            }
        }
        (None, j)
    }

    fn date_at(&self, i: usize, a: &str) -> Option<(NaiveDate, usize)> {
        // ISO 2026-11-20
        if let Some(y) = int(a).filter(|_| a.len() == 4) {
            {
                let glued = (i..i + 4).all(|k| self.adj(k, k + 1));
                if glued && self.dash(i + 1) && self.dash(i + 3) {
                    if let (Some(m), Some(d)) = (self.w(i + 2).and_then(int), self.w(i + 4).and_then(int)) {
                        if let Some(dt) = NaiveDate::from_ymd_opt(y as i32, m, d) {
                            return Some((dt, 5));
                        }
                    }
                }
            }
            return None;
        }
        // Dotted: 12.11, 12.11.2026, 2026.11.20
        if a.contains('.') {
            let parts: Vec<&str> = a.split('.').collect();
            if !parts.iter().all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            return match parts.as_slice() {
                [d, m] if d.len() <= 2 && m.len() <= 2 => {
                    let (d, m) = (int(d)?, int(m)?);
                    let after_time_prep = self.prev(i).is_some_and(|p| TIME_PREPS.contains(&p));
                    let next_blocks = self
                        .w(i + 1)
                        .is_some_and(|x| ampm(x).is_some() || ru_mer(x).is_some() || dur_unit(x).is_some())
                        || self.dotted_mer(i + 1).is_some();
                    if (after_time_prep && d <= 23 && m <= 59) || next_blocks || !valid_dm(d, m) {
                        return None;
                    }
                    Some((self.resolve_md(m, d)?, 1))
                }
                [d, m, y] if d.len() <= 2 && m.len() <= 2 && (y.len() == 2 || y.len() == 4) => {
                    let y = int(y)? as i32;
                    let y = if y < 100 { 2000 + y } else { y };
                    Some((NaiveDate::from_ymd_opt(y, int(m)?, int(d)?)?, 1))
                }
                [y, m, d] if y.len() == 4 && m.len() <= 2 && d.len() <= 2 => {
                    Some((NaiveDate::from_ymd_opt(int(y)? as i32, int(m)?, int(d)?)?, 1))
                }
                _ => None,
            };
        }
        // 12 nov / 12th of november / 1 января [2027]
        if let Some(d) = day_num(a) {
            let mut j = i + 1;
            if self.w(j) == Some("of") {
                j += 1;
            }
            let m = self.w(j).and_then(month_of)?;
            let j = self.skip_abbr_dot(j + 1);
            let (y, j) = self.year_at(j);
            return Some((self.ymd(y, m, d)?, j - i));
        }
        // nov 12 / November 12th / Dec 3, 2027
        if let Some(m) = month_of(a) {
            let j = self.skip_abbr_dot(i + 1);
            let d = day_num(self.w(j)?)?;
            let (y, j) = self.year_at(j + 1);
            return Some((self.ymd(y, m, d)?, j - i));
        }
        None
    }

    fn m_pod(&mut self, i: usize) -> Option<usize> {
        if self.pod.is_some() {
            return None;
        }
        let a = self.w(i)?;
        let en = |s: &str| match s {
            "morning" => Some(Pod::Morning),
            "afternoon" => Some(Pod::Afternoon),
            "evening" => Some(Pod::Evening),
            "night" | "tonight" => Some(Pod::Tonight),
            _ => None,
        };
        let (pod, len) = match a {
            "утром" => (Pod::Morning, 1),
            "днем" => (Pod::Day, 1),
            "вечером" => (Pod::Evening, 1),
            "ночью" => (Pod::Night, 1),
            "this" => (en(self.w(i + 1)?)?, 2),
            "in" if self.w(i + 1) == Some("the") => (en(self.w(i + 2)?)?, 3),
            x if self.ctx(i) => (en(x)?, 1),
            _ => return None,
        };
        self.pod = Some(pod);
        self.mark(i, len, Mk::Pod);
        Some(len)
    }

    /// Reads a time literal at `i`.
    /// * `allow_weak`: a bare number ("15") may be an hour.
    /// * `prep`: preceded by at / в etc. ("в 3 часа", "в 12.11" = time, "в час").
    fn time_lit(&self, i: usize, allow_weak: bool, prep: bool) -> Option<Tl> {
        let a = self.w(i)?;
        let fixed = |raw, mer| Some(Tl { raw, m: 0, minutes: false, mer: Some(mer), strong: true, len: 1 });
        match a {
            "noon" | "midday" | "полдень" => return fixed(12, Mer::Pm),
            "midnight" | "полночь" => return fixed(12, Mer::Am),
            _ => {}
        }
        let (raw, m, sep, suffix) = if a == "час" && prep {
            (1, 0, None, "")
        } else if let Some(n) = self.word_hour(i, a) {
            (n, 0, None, "")
        } else {
            split_clock(a)?
        };
        let mut j = i + 1;
        let mut mer = match suffix {
            "" => None,
            // "3p.m.": the "p" is glued to the digits, ".m." follows.
            "a" | "p" => {
                let glued = self.adj(i, i + 1) && self.adj(i + 1, i + 2);
                if !(glued && self.tok(i + 1) == Some(".") && self.w(i + 2) == Some("m")) {
                    return None;
                }
                j = if self.adj(i + 2, i + 3) && self.tok(i + 3) == Some(".") { i + 4 } else { i + 3 };
                Some(if suffix == "a" { Mer::Am } else { Mer::Pm })
            }
            s => Some(ampm(s)?),
        };
        let mer_next = self.w(j).is_some_and(|x| ampm(x).is_some()) || self.dotted_mer(j).is_some();
        if sep == Some('.') && mer.is_none() && !prep && !mer_next && valid_dm(raw, m) {
            return None; // dd.mm date, not a time
        }
        if mer.is_none() {
            if let Some(mm) = self.w(j).and_then(ampm) {
                mer = Some(mm);
                j += 1;
            } else if let Some((mm, l)) = self.dotted_mer(j) {
                mer = Some(mm);
                j += l;
            } else if raw == 12 && sep.is_none() {
                // "12 noon", "12 midnight"
                let word = match self.w(j) {
                    Some("noon" | "midday" | "полдень") => Some(Mer::Pm),
                    Some("midnight" | "полночь") => Some(Mer::Am),
                    _ => None,
                };
                if word.is_some() {
                    mer = word;
                    j += 1;
                }
            }
        }
        let mut ru_hour = false;
        let mut oclock = false;
        if mer.is_none() {
            match self.w(j) {
                Some("час" | "часа" | "часов") if a != "час" => {
                    ru_hour = true;
                    j += 1;
                }
                Some("o'clock" | "oclock") => {
                    oclock = true;
                    j += 1;
                }
                _ => {}
            }
        }
        if mer.is_none() {
            if let Some(mm) = self.w(j).and_then(ru_mer) {
                mer = Some(mm);
                j += 1;
            }
        }
        let minutes = sep.is_some();
        let strong = minutes || mer.is_some() || oclock;
        if !strong {
            if !allow_weak || (ru_hour && !prep) {
                return None;
            }
            if !ru_hour && self.w(j).is_some_and(|x| dur_unit(x).is_some() || month_of(x).is_some()) {
                return None;
            }
        }
        if m > 59 || raw > 24 {
            return None;
        }
        if let Some(mm) = mer {
            apply_mer(raw, mm)?;
        }
        Some(Tl { raw, m, minutes, mer, strong, len: j - i })
    }

    /// A spelled-out hour ("два", "five") followed by a word that makes it a time:
    /// "в два часа дня", "в пять вечера", "five pm", "three o'clock".
    fn word_hour(&self, i: usize, a: &str) -> Option<u32> {
        if a.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = count_word(a).filter(|n| (1..=12).contains(n))?;
        let next = self.w(i + 1)?;
        let hint = matches!(next, "час" | "часа" | "часов" | "o'clock" | "oclock")
            || ampm(next).is_some()
            || ru_mer(next).is_some()
            || self.dotted_mer(i + 1).is_some();
        hint.then_some(n)
    }

    /// "a.m." / "p.m." (also without the final dot): returns the meridiem and its token count.
    fn dotted_mer(&self, j: usize) -> Option<(Mer, usize)> {
        let mer = match self.w(j)? {
            "a" => Mer::Am,
            "p" => Mer::Pm,
            _ => return None,
        };
        let glued = self.adj(j, j + 1) && self.adj(j + 1, j + 2);
        if !(glued && self.tok(j + 1) == Some(".") && self.w(j + 2) == Some("m")) {
            return None;
        }
        let len = if self.adj(j + 2, j + 3) && self.tok(j + 3) == Some(".") { 4 } else { 3 };
        Some((mer, len))
    }

    fn m_range(&mut self, i: usize) -> Option<usize> {
        if self.start.is_some() {
            return None;
        }
        let prev = self.prev(i);
        let prep = prev.is_some_and(|p| RANGE_PREPS.contains(&p));
        let between = matches!(prev, Some("between" | "между"));
        let t1 = self.time_lit(i, true, true)?;
        let j = i + t1.len;
        let sep = self.dash(j)
            || matches!(self.w(j), Some("to" | "till" | "until" | "til" | "thru" | "through" | "до"))
            || (between && matches!(self.w(j), Some("and" | "и")));
        if !sep {
            return None;
        }
        let t2 = self.time_lit(j + 1, true, true)?;
        let bare_ok =
            !t1.strong && !t2.strong && (6..=23).contains(&t1.raw) && (1..=24).contains(&t2.raw) && t2.raw != t1.raw;
        if !(prep || self.ctx(i) || t1.strong || t2.strong || bare_ok) {
            return None;
        }
        let (h1, h2) = range_hours(&t1, &t2)?;
        let s = NaiveTime::from_hms_opt(h1, t1.m, 0)?;
        let e = NaiveTime::from_hms_opt(h2 % 24, t2.m, 0)?;
        let diff = ((h2 * 60 + t2.m) as i64 - (h1 * 60 + t1.m) as i64).rem_euclid(24 * 60);
        self.start = Some(s);
        self.soft_hour = None;
        // A zero-length range ("1pm-1pm") would otherwise resolve to a 24-hour event:
        // keep only the start and let the default length apply.
        if diff > 0 {
            self.end = Some(e);
            self.dur = Some(diff as u32);
        }
        let len = t1.len + 1 + t2.len;
        self.mark(i, len, Mk::Time);
        self.absorb(i, RANGE_PREPS);
        Some(len)
    }

    fn m_time(&mut self, i: usize) -> Option<usize> {
        if self.start.is_some() {
            return None;
        }
        let prev = self.prev(i);
        let prep = prev.is_some_and(|p| TIME_PREPS.contains(&p));
        let en_at = prev.is_some_and(|p| EN_AT.contains(&p));
        let t = self.time_lit(i, prep || self.ctx(i), prep)?;
        let (h, soft) = match t.mer {
            Some(mm) => (apply_mer(t.raw, mm)?, false),
            None => {
                if t.raw > 23 {
                    return None;
                }
                let guess = (1..=7).contains(&t.raw) && (!t.minutes || en_at);
                (if guess { t.raw + 12 } else { t.raw }, t.raw <= 12)
            }
        };
        self.start = Some(NaiveTime::from_hms_opt(h, t.m, 0)?);
        self.soft_hour = if soft { Some(t.raw) } else { None };
        self.mark(i, t.len, Mk::Time);
        self.absorb(i, TIME_PREPS);
        Some(t.len)
    }

    fn m_dur(&mut self, i: usize) -> Option<usize> {
        if self.dur.is_some() {
            return None;
        }
        let a = self.w(i)?;
        let (mins, len) = self.dur_at(i, a)?;
        if mins == 0 || mins > 14 * 24 * 60 {
            return None;
        }
        self.dur = Some(mins);
        self.mark(i, len, Mk::Dur);
        self.absorb(i, DUR_PREPS);
        Some(len)
    }

    /// Minutes part after an hour part: "30m", "30 min", "30 минут" (< 60).
    fn minutes_tail(&self, j: usize) -> Option<(u32, usize)> {
        let a = self.w(j)?;
        if let Some((n, rest)) = lead_num(a) {
            let (u, rest) = lead_alpha(rest);
            if rest.is_empty() && dur_unit(u) == Some(1) && n.fract() == 0.0 && n < 60.0 {
                return Some((n as u32, 1));
            }
        }
        let n = int(a).filter(|n| *n < 60)?;
        (self.w(j + 1).and_then(dur_unit) == Some(1)).then_some((n, 2))
    }

    fn dur_at(&self, i: usize, a: &str) -> Option<(u32, usize)> {
        if let Some(m) = parse_dur_word(a) {
            // "1h 30m": a whole-hours word followed by a minutes part.
            let hours_only = lead_num(a).is_some_and(|(_, rest)| {
                let (u, rest) = lead_alpha(rest);
                rest.is_empty() && dur_unit(u) == Some(60)
            });
            if hours_only {
                if let Some((m2, l)) = self.minutes_tail(i + 1) {
                    return Some((m + m2, 1 + l));
                }
            }
            return Some((m, 1));
        }
        let b = self.w(i + 1);
        match a {
            "полчаса" => return Some((30, 1)),
            "час" => return Some((60, 1)),
            "полтора" if matches!(b, Some("часа" | "час")) => return Some((90, 2)),
            "half" => {
                return match (b, self.w(i + 2)) {
                    (Some("an" | "a"), Some("hour")) => Some((30, 3)),
                    (Some("hour"), _) => Some((30, 2)),
                    _ => None,
                }
            }
            "a" | "an" => {
                return match b {
                    Some("hour") => Some((60, 2)),
                    Some("minute") => Some((1, 2)),
                    _ => None,
                }
            }
            _ => {}
        }
        let n = decimal(a).or_else(|| count_word(a).map(f64::from))?;
        let unit = dur_unit(b?)?;
        let mut total = n * unit as f64;
        let mut len = 2;
        if unit == 60 {
            if let Some((m2, l)) = self.minutes_tail(i + 2) {
                total += m2 as f64;
                len = 2 + l;
            }
        }
        if !total.is_finite() || total < 0.0 {
            return None;
        }
        Some((total.round() as u32, len))
    }

    // --- finishing -----------------------------------------------------------

    fn finish(mut self, kind: Kind) -> Parsed {
        // "вечером в 8" -> 20:00, "утром в 7" -> 07:00, "tonight at 9" -> 21:00.
        if let (Some(start), Some(raw), Some(pod), None) = (self.start, self.soft_hour, self.pod, self.end) {
            let h = match pod {
                Pod::Morning => raw,
                Pod::Day => {
                    if (1..=7).contains(&raw) {
                        raw + 12
                    } else {
                        raw
                    }
                }
                Pod::Night => match raw {
                    12 => 0,
                    6..=11 => raw + 12,
                    _ => raw,
                },
                _ => {
                    if (1..=11).contains(&raw) {
                        raw + 12
                    } else {
                        raw
                    }
                }
            };
            if let Some(t) = NaiveTime::from_hms_opt(h % 24, start.minute(), 0) {
                self.start = Some(t);
            }
        }
        if self.start.is_none() {
            self.start = self.pod.and_then(Pod::time);
        }
        // A weekday series typed on a weekend starts on Monday, so that its first
        // occurrence (e.g. DTSTART in an .ics export) is itself a weekday.
        if self.repeat == Repeat::Weekdays
            && self.date.is_none()
            && matches!(self.today.weekday(), Weekday::Sat | Weekday::Sun)
        {
            self.date = next_monday(self.today);
        }
        if self.end.is_none() {
            if let (Some(s), Some(d)) = (self.start, self.dur) {
                self.end = Some(s.overflowing_add_signed(Duration::minutes(d as i64)).0);
            }
        }
        let title = self.title();
        let all_day = kind == Kind::Event && self.start.is_none() && (self.date.is_some() || !self.repeat.is_none());
        Parsed {
            kind,
            title,
            date: self.date,
            start: self.start,
            end: self.end,
            duration_min: self.dur,
            all_day,
            repeat: self.repeat,
            category: self.cat,
        }
    }

    fn is_conn(&self, k: usize) -> bool {
        self.toks[k].kind != Tk::Hash && CONNECTORS.contains(&self.toks[k].low.as_str())
    }

    fn title(&mut self) -> String {
        let toks: &'t [Tok] = self.toks;
        let n = toks.len();
        let soft_punct = |s: &str| is_dash(s) || matches!(s, "," | ";" | ":");
        let strippable = |s: &str| soft_punct(s) || matches!(s, "." | "/" | "|" | "·" | "•");
        loop {
            let rem: Vec<usize> = (0..n).filter(|&k| !self.gone(k)).collect();
            let mut strip: Vec<usize> = Vec::new();
            for (pos, &k) in rem.iter().enumerate() {
                let t = &toks[k];
                let left = k > 0 && self.gone(k - 1);
                let right = k + 1 < n && self.gone(k + 1);
                let edge = pos == 0 || pos + 1 == rem.len();
                if self.is_conn(k) {
                    let doubled = (left && pos + 1 < rem.len() && self.is_conn(rem[pos + 1]))
                        || (right && pos > 0 && self.is_conn(rem[pos - 1]));
                    if (left || right) && (edge || (left && right) || doubled) {
                        strip.push(k);
                        break;
                    }
                } else if t.kind == Tk::Punct && strippable(&t.low) {
                    let near = left || right;
                    let attached = left && toks[k - 1].e == t.s;
                    let doubled = near
                        && pos > 0
                        && toks[rem[pos - 1]].kind == Tk::Punct
                        && strippable(&toks[rem[pos - 1]].low);
                    if (edge && (soft_punct(&t.low) || near)) || attached || (left && right) || doubled {
                        strip.push(k);
                        break;
                    }
                }
            }
            if strip.is_empty() {
                for w in rem.windows(2) {
                    let pair = (toks[w[0]].low.as_str(), toks[w[1]].low.as_str());
                    if matches!(pair, ("(", ")") | ("[", "]")) && w[1] > w[0] + 1 {
                        strip.extend_from_slice(w);
                        break;
                    }
                }
            }
            if strip.is_empty() {
                break;
            }
            for k in strip {
                self.used[k] = Some(Mk::Clean);
            }
        }
        let mut out = String::new();
        let mut last: Option<usize> = None;
        for k in 0..n {
            if self.gone(k) {
                continue;
            }
            if let Some(l) = last {
                if toks[l].e != toks[k].s {
                    out.push(' ');
                }
            }
            out.push_str(&self.src[toks[k].s..toks[k].e]);
            last = Some(k);
        }
        out.trim().to_string()
    }
}

fn every_tail(b: &str, c: Option<&str>) -> Option<(Repeat, usize, Option<Weekday>)> {
    use Repeat::{Biweekly, Daily, Monthly, Weekdays, Weekly, Yearly};
    Some(match (b, c) {
        ("day" | "день", _) => (Daily, 1, None),
        ("weekday" | "workday" | "weekdays", _) => (Weekdays, 1, None),
        ("business" | "working" | "будний" | "рабочий", Some("day" | "день")) => (Weekdays, 2, None),
        ("week" | "неделю", _) => (Weekly, 1, None),
        ("month" | "месяц", _) => (Monthly, 1, None),
        ("year" | "год", _) => (Yearly, 1, None),
        ("other" | "вторую", Some("week" | "неделю")) => (Biweekly, 2, None),
        ("other", Some(x)) => (Biweekly, 2, Some(weekday_of(x)?)),
        ("2" | "two" | "две", Some("weeks" | "недели")) => (Biweekly, 2, None),
        (x, _) => (Weekly, 1, Some(weekday_of(x)?)),
    })
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }
    fn today() -> NaiveDate {
        d(2026, 11, 15) // Sunday
    }
    fn p(s: &str) -> Parsed {
        parse(s, today())
    }
    fn dt(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_time(t(h, min))
    }

    // --- required examples ---------------------------------------------------

    #[test]
    fn ex_lunch_tomorrow_1pm() {
        let r = p("Lunch with Alex tomorrow at 1pm");
        assert_eq!(r.title, "Lunch with Alex");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.start, Some(t(13, 0)));
        assert_eq!(r.kind, Kind::Event);
        assert!(!r.all_day);
    }

    #[test]
    fn ex_ru_call_tomorrow_15_1h() {
        let r = p("завтра в 15 созвон 1ч");
        assert_eq!(r.title, "созвон");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.start, Some(t(15, 0)));
        assert_eq!(r.end, Some(t(16, 0)));
        assert_eq!(r.duration_min, Some(60));
    }

    #[test]
    fn ex_design_review_fri_range() {
        let r = p("Design review fri 10:30-12");
        assert_eq!(r.title, "Design review");
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        assert_eq!(r.start, Some(t(10, 30)));
        assert_eq!(r.end, Some(t(12, 0)));
    }

    #[test]
    fn ex_every_monday_9_standup() {
        let r = p("every monday 9 standup");
        assert_eq!(r.repeat, Repeat::Weekly);
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.start, Some(t(9, 0)));
        assert_eq!(r.title, "standup");
    }

    #[test]
    fn ex_ru_daily_exercise() {
        let r = p("каждый день 8:00 зарядка 30м");
        assert_eq!(r.repeat, Repeat::Daily);
        assert_eq!(r.start, Some(t(8, 0)));
        assert_eq!(r.end, Some(t(8, 30)));
        assert_eq!(r.duration_min, Some(30));
        assert_eq!(r.title, "зарядка");
        assert!(!r.all_day);
    }

    #[test]
    fn ex_task_buy_milk() {
        let r = p("task buy milk tomorrow");
        assert_eq!(r.kind, Kind::Task);
        assert_eq!(r.title, "buy milk");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert!(!r.all_day);
    }

    #[test]
    fn ex_vacation_20_dec() {
        let r = p("Vacation 20 dec");
        assert_eq!(r.date, Some(d(2026, 12, 20)));
        assert!(r.all_day);
        assert_eq!(r.title, "Vacation");
        assert_eq!(r.start, None);
    }

    #[test]
    fn ex_ru_past_date_next_year() {
        let r = p("12 ноября Отпуск");
        assert_eq!(r.date, Some(d(2027, 11, 12)));
        assert!(r.all_day);
        assert_eq!(r.title, "Отпуск");
    }

    #[test]
    fn ex_ru_meeting_range_friday_work() {
        let r = p("Встреча с 10 до 12 в пятницу #работа");
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        assert_eq!(r.start, Some(t(10, 0)));
        assert_eq!(r.end, Some(t(12, 0)));
        assert_eq!(r.category, Some(Category::Work));
        assert_eq!(r.title, "Встреча");
    }

    #[test]
    fn ex_gym_6pm_90min_health() {
        let r = p("Gym 6pm for 90 min #health");
        assert_eq!(r.start, Some(t(18, 0)));
        assert_eq!(r.end, Some(t(19, 30)));
        assert_eq!(r.duration_min, Some(90));
        assert_eq!(r.category, Some(Category::Health));
        assert_eq!(r.title, "Gym");
    }

    #[test]
    fn ex_call_next_friday_at_3() {
        let r = p("Call next friday at 3");
        assert_eq!(r.date, Some(d(2026, 11, 27)));
        assert_eq!(r.start, Some(t(15, 0)));
        assert_eq!(r.title, "Call");
    }

    #[test]
    fn ex_ru_in_3_days_dinner_7pm() {
        let r = p("через 3 дня ужин в 7 вечера");
        assert_eq!(r.date, Some(d(2026, 11, 18)));
        assert_eq!(r.start, Some(t(19, 0)));
        assert_eq!(r.title, "ужин");
    }

    #[test]
    fn ex_dentist_dotted_time() {
        let r = p("dentist 14.30");
        assert_eq!(r.date, None);
        assert_eq!(r.start, Some(t(14, 30)));
        assert_eq!(r.title, "dentist");
    }

    #[test]
    fn ex_meeting_dotted_date() {
        let r = p("meeting 3.12");
        assert_eq!(r.date, Some(d(2026, 12, 3)));
        assert_eq!(r.start, None);
        assert!(r.all_day);
        assert_eq!(r.title, "meeting");
    }

    #[test]
    fn ex_read_plain() {
        let r = p("Read");
        assert_eq!(r.kind, Kind::Event);
        assert_eq!(r.title, "Read");
        assert_eq!(r.date, None);
        assert_eq!(r.start, None);
        assert!(!r.all_day);
        assert_eq!(r.repeat, Repeat::None);
        assert_eq!(r.category, None);
    }

    // --- edge cases ----------------------------------------------------------

    #[test]
    fn empty_and_spaces() {
        for s in ["", "   ", "\t\n"] {
            let r = p(s);
            assert_eq!(r.title, "");
            assert_eq!(r.kind, Kind::Event);
            assert_eq!(r.date, None);
            assert!(!r.all_day);
        }
    }

    #[test]
    fn emoji_kept() {
        let r = p("🎉 Party tomorrow 🍕");
        assert_eq!(r.title, "🎉 Party 🍕");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        let r = p("👨‍👩‍👧 family dinner");
        assert_eq!(r.title, "👨‍👩‍👧 family dinner");
    }

    #[test]
    fn numbers_in_titles_kept() {
        let r = p("Buy 2 apples");
        assert_eq!(r.title, "Buy 2 apples");
        assert_eq!(r.start, None);
        let r = p("Buy 2 apples tomorrow");
        assert_eq!(r.title, "Buy 2 apples");
        assert_eq!(r.start, None);
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        let r = p("Read 20 pages");
        assert_eq!(r.title, "Read 20 pages");
        assert_eq!(r.start, None);
        let r = p("Team of 3-4 people");
        assert_eq!(r.start, None);
        assert_eq!(r.title, "Team of 3-4 people");
    }

    #[test]
    fn garbage_does_not_panic() {
        for s in [
            "at", "в", "25:00", "99.99", "31.02", "в в в", "#", "##", "- ", "!", "[]", "in", "через", "every", "каждый",
            "99999999999999999999h", "1.", ".1", "12:", ":30", "2026-13-45", "2026--11", "from to", "с до", "10-",
            "-10", "next", "this", "in the", "раз в", "по", "ё", "Ё", "İstanbul tomorrow", "₽100", "1,5,6",
            "nov", "31 feb", "feb 30", "0:00", "24:00", "in 999 years", "через 999 лет",
        ] {
            let _ = p(s);
        }
        assert_eq!(p("25:00").start, None);
        assert_eq!(p("31.02").date, None);
        assert_eq!(p("31.02").start, None);
        assert_eq!(p("31 feb").date, None);
        assert_eq!(p("0:00").start, Some(t(0, 0)));
        assert_eq!(p("at").title, "at");
        assert_eq!(p("!").kind, Kind::Task);
        assert_eq!(p("!").title, "");
    }

    #[test]
    fn leap_day_finds_next_leap_year() {
        assert_eq!(p("29 feb").date, Some(d(2028, 2, 29)));
    }

    // --- relative days -------------------------------------------------------

    #[test]
    fn relative_days_en() {
        assert_eq!(p("x today").date, Some(today()));
        assert_eq!(p("x tmr").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x yesterday").date, Some(d(2026, 11, 14)));
        let r = p("Party day after tomorrow");
        assert_eq!(r.date, Some(d(2026, 11, 17)));
        assert_eq!(r.title, "Party");
        assert!(p("x Tomorrow").all_day);
    }

    #[test]
    fn relative_days_ru() {
        assert_eq!(p("сегодня").date, Some(today()));
        assert_eq!(p("сегодня").title, "");
        assert_eq!(p("Завтра").date, Some(d(2026, 11, 16)));
        assert_eq!(p("послезавтра").date, Some(d(2026, 11, 17)));
        assert_eq!(p("вчера").date, Some(d(2026, 11, 14)));
        let r = p("на завтра купить хлеб");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.title, "купить хлеб");
    }

    #[test]
    fn tonight() {
        let r = p("dinner tonight");
        assert_eq!(r.date, Some(today()));
        assert_eq!(r.start, Some(t(20, 0)));
        assert!(!r.all_day);
        assert_eq!(r.title, "dinner");
        let r = p("tonight at 9 dinner");
        assert_eq!(r.start, Some(t(21, 0)));
        assert_eq!(r.title, "dinner");
    }

    #[test]
    fn parts_of_day_ru() {
        let r = p("сегодня вечером кино");
        assert_eq!(r.date, Some(today()));
        assert_eq!(r.start, Some(t(19, 0)));
        assert_eq!(r.title, "кино");
        assert_eq!(p("завтра утром пробежка").start, Some(t(9, 0)));
        assert_eq!(p("днём обед").start, Some(t(13, 0)));
        assert_eq!(p("вечером в 8 ужин").start, Some(t(20, 0)));
        assert_eq!(p("утром в 7 бег").start, Some(t(7, 0)));
        assert_eq!(p("утром в 7 бег").title, "бег");
        assert_eq!(p("вечером в 7:30").start, Some(t(19, 30)));
    }

    #[test]
    fn parts_of_day_en_need_context() {
        let r = p("Morning run");
        assert_eq!(r.title, "Morning run");
        assert_eq!(r.start, None);
        let r = p("run tomorrow morning");
        assert_eq!(r.start, Some(t(9, 0)));
        assert_eq!(r.title, "run");
        assert_eq!(p("call this afternoon").start, Some(t(14, 0)));
        assert_eq!(p("call in the evening").title, "call");
    }

    // --- weekdays ------------------------------------------------------------

    #[test]
    fn weekdays_en() {
        assert_eq!(p("x mon").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x Sunday").date, Some(today())); // today matches
        assert_eq!(p("x sun").date, Some(today()));
        assert_eq!(p("x this friday").date, Some(d(2026, 11, 20)));
        assert_eq!(p("x next sunday").date, Some(d(2026, 11, 22)));
        assert_eq!(p("x Tuesday").date, Some(d(2026, 11, 17)));
        assert_eq!(p("x thurs").date, Some(d(2026, 11, 19)));
        let r = p("Dinner on friday with Bob");
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        assert_eq!(r.title, "Dinner with Bob");
    }

    #[test]
    fn weekdays_ru_cases() {
        assert_eq!(p("Встреча в понедельник").date, Some(d(2026, 11, 16)));
        assert_eq!(p("Встреча в понедельник").title, "Встреча");
        let r = p("во вторник обед");
        assert_eq!(r.date, Some(d(2026, 11, 17)));
        assert_eq!(r.title, "обед");
        assert_eq!(p("в среду").date, Some(d(2026, 11, 18)));
        assert_eq!(p("среда").date, Some(d(2026, 11, 18)));
        assert_eq!(p("четверг").date, Some(d(2026, 11, 19)));
        assert_eq!(p("в субботу").date, Some(d(2026, 11, 21)));
        assert_eq!(p("воскресенье").date, Some(today()));
        assert_eq!(p("к пятнице отчёт").date, Some(d(2026, 11, 20)));
        assert_eq!(p("к пятнице отчёт").title, "отчёт");
        assert_eq!(p("пт 18:00 пиво").date, Some(d(2026, 11, 20)));
        assert_eq!(p("пт 18:00 пиво").start, Some(t(18, 0)));
        assert_eq!(p("сб").date, Some(d(2026, 11, 21)));
    }

    #[test]
    fn next_weekday_ru() {
        let r = p("в следующую среду ревью");
        assert_eq!(r.date, Some(d(2026, 11, 25)));
        assert_eq!(r.title, "ревью");
        assert_eq!(p("в следующий понедельник").date, Some(d(2026, 11, 23)));
        assert_eq!(p("в следующее воскресенье").date, Some(d(2026, 11, 22)));
        assert_eq!(p("в эту пятницу").date, Some(d(2026, 11, 20)));
    }

    #[test]
    fn weekday_with_time_ru() {
        let r = p("в субботу в 10 футбол");
        assert_eq!(r.date, Some(d(2026, 11, 21)));
        assert_eq!(r.start, Some(t(10, 0)));
        assert_eq!(r.title, "футбол");
    }

    // --- in N days / next week ----------------------------------------------

    #[test]
    fn in_n_units() {
        assert_eq!(p("review in 2 weeks").date, Some(d(2026, 11, 29)));
        assert_eq!(p("review in 2 weeks").title, "review");
        assert_eq!(p("in a week").date, Some(d(2026, 11, 22)));
        assert_eq!(p("in 3 days").date, Some(d(2026, 11, 18)));
        assert_eq!(p("in two days").date, Some(d(2026, 11, 17)));
        assert_eq!(p("in 1 month").date, Some(d(2026, 12, 15)));
        assert_eq!(p("через неделю").date, Some(d(2026, 11, 22)));
        assert_eq!(p("через 2 недели").date, Some(d(2026, 11, 29)));
        assert_eq!(p("через две недели").date, Some(d(2026, 11, 29)));
        assert_eq!(p("через месяц").date, Some(d(2026, 12, 15)));
        assert_eq!(p("через 5 дней").date, Some(d(2026, 11, 20)));
        assert_eq!(p("in the office").title, "in the office");
    }

    #[test]
    fn next_week_and_month() {
        let r = p("planning next week");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.title, "planning");
        let r = p("на следующей неделе отчёт");
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert_eq!(r.title, "отчёт");
        assert_eq!(p("next month").date, Some(d(2026, 12, 1)));
        assert_eq!(p("в следующем месяце").date, Some(d(2026, 12, 1)));
    }

    #[test]
    fn relative_time_left_alone() {
        let r = p("через 2 часа позвонить");
        assert_eq!(r.date, None);
        assert_eq!(r.duration_min, None);
        assert_eq!(r.title, "через 2 часа позвонить");
        let r = p("call in 30 min");
        assert_eq!(r.duration_min, None);
        assert_eq!(r.title, "call in 30 min");
    }

    // --- absolute dates ------------------------------------------------------

    #[test]
    fn absolute_dates() {
        assert_eq!(p("12.11").date, Some(d(2027, 11, 12)));
        assert_eq!(p("x 12.11.2026").date, Some(d(2026, 11, 12)));
        assert_eq!(p("x 01.02.27").date, Some(d(2027, 2, 1)));
        let r = p("launch 2026-11-20");
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        assert_eq!(r.title, "launch");
        assert_eq!(p("nov 12").date, Some(d(2027, 11, 12)));
        assert_eq!(p("12 nov").date, Some(d(2027, 11, 12)));
        assert_eq!(p("november 20th").date, Some(d(2026, 11, 20)));
        assert_eq!(p("Party Dec 3").date, Some(d(2026, 12, 3)));
        assert_eq!(p("Party Dec 3").title, "Party");
        assert_eq!(p("Dec. 3, 2027 party").date, Some(d(2027, 12, 3)));
        assert_eq!(p("Dec. 3, 2027 party").title, "party");
        assert_eq!(p("3rd of december").date, Some(d(2026, 12, 3)));
        assert_eq!(p("1 января").date, Some(d(2027, 1, 1)));
        assert_eq!(p("ДЕНЬ РОЖДЕНИЯ 25 НОЯБРЯ").date, Some(d(2026, 11, 25)));
        assert_eq!(p("ДЕНЬ РОЖДЕНИЯ 25 НОЯБРЯ").title, "ДЕНЬ РОЖДЕНИЯ");
        assert_eq!(p("8 марта").date, Some(d(2027, 3, 8)));
        assert_eq!(p("9 мая парад").date, Some(d(2027, 5, 9)));
        assert_eq!(p("31 декабря 2026 ёлка").date, Some(d(2026, 12, 31)));
        assert_eq!(p("31 декабря 2026 ёлка").title, "ёлка");
        assert_eq!(p("I may go").date, None);
        assert_eq!(p("I may go").title, "I may go");
    }

    #[test]
    fn dotted_with_time_prep_is_time() {
        let r = p("в 12.11 созвон");
        assert_eq!(r.date, None);
        assert_eq!(r.start, Some(t(12, 11)));
        let r = p("x 3.30pm");
        assert_eq!(r.start, Some(t(15, 30)));
        assert_eq!(r.date, None);
    }

    // --- times ---------------------------------------------------------------

    #[test]
    fn times_en() {
        assert_eq!(p("x 15:00").start, Some(t(15, 0)));
        assert_eq!(p("x 3pm").start, Some(t(15, 0)));
        assert_eq!(p("x 3 pm").start, Some(t(15, 0)));
        assert_eq!(p("x 3:30pm").start, Some(t(15, 30)));
        assert_eq!(p("x 11am").start, Some(t(11, 0)));
        assert_eq!(p("x 12am").start, Some(t(0, 0)));
        assert_eq!(p("x 12pm").start, Some(t(12, 0)));
        assert_eq!(p("x at 15").start, Some(t(15, 0)));
        assert_eq!(p("x at 3").start, Some(t(15, 0)));
        assert_eq!(p("x at 9").start, Some(t(9, 0)));
        assert_eq!(p("x at 12").start, Some(t(12, 0)));
        assert_eq!(p("x at 3 o'clock").start, Some(t(15, 0)));
        assert_eq!(p("lunch at noon").start, Some(t(12, 0)));
        assert_eq!(p("lunch at noon").title, "lunch");
        assert_eq!(p("x midnight").start, Some(t(0, 0)));
        let r = p("Gym @ 7pm");
        assert_eq!(r.start, Some(t(19, 0)));
        assert_eq!(r.title, "Gym");
        let r = p("Lunch at Joe's tomorrow");
        assert_eq!(r.title, "Lunch at Joe's");
        assert_eq!(r.start, None);
    }

    #[test]
    fn times_ru() {
        assert_eq!(p("в 15").start, Some(t(15, 0)));
        assert_eq!(p("в 15:30").start, Some(t(15, 30)));
        assert_eq!(p("в 15.30").start, Some(t(15, 30)));
        assert_eq!(p("в 3 часа дня").start, Some(t(15, 0)));
        assert_eq!(p("в 9 утра").start, Some(t(9, 0)));
        assert_eq!(p("в 7 вечера").start, Some(t(19, 0)));
        assert_eq!(p("в 11 вечера").start, Some(t(23, 0)));
        assert_eq!(p("в 2 ночи").start, Some(t(2, 0)));
        assert_eq!(p("в 12 ночи").start, Some(t(0, 0)));
        assert_eq!(p("в полдень").start, Some(t(12, 0)));
        assert_eq!(p("в полночь").start, Some(t(0, 0)));
        assert_eq!(p("в час дня обед").start, Some(t(13, 0)));
        assert_eq!(p("в час дня обед").title, "обед");
        assert_eq!(p("в 15 часов").start, Some(t(15, 0)));
        let r = p("Звонок в 7 вечера");
        assert_eq!(r.title, "Звонок");
        let r = p("Встреча с Машей в 10");
        assert_eq!(r.start, Some(t(10, 0)));
        assert_eq!(r.title, "Встреча с Машей");
    }

    // --- ranges --------------------------------------------------------------

    #[test]
    fn ranges() {
        let r = p("x 10:30–11:15");
        assert_eq!((r.start, r.end), (Some(t(10, 30)), Some(t(11, 15))));
        assert_eq!(r.duration_min, Some(45));
        let r = p("x 3pm-4pm");
        assert_eq!((r.start, r.end), (Some(t(15, 0)), Some(t(16, 0))));
        let r = p("x 3-4pm");
        assert_eq!((r.start, r.end), (Some(t(15, 0)), Some(t(16, 0))));
        let r = p("x 11-1pm");
        assert_eq!((r.start, r.end), (Some(t(11, 0)), Some(t(13, 0))));
        let r = p("talk from 3 to 5pm");
        assert_eq!((r.start, r.end), (Some(t(15, 0)), Some(t(17, 0))));
        assert_eq!(r.title, "talk");
        let r = p("с 10:00 до 11:30 лекция");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(11, 30))));
        assert_eq!(r.title, "лекция");
        let r = p("sync 10 to 11");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(11, 0))));
        assert_eq!(r.title, "sync");
        let r = p("x 10-12");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
        let r = p("work 9-5");
        assert_eq!((r.start, r.end), (Some(t(9, 0)), Some(t(17, 0))));
        let r = p("party 22:00-02:00");
        assert_eq!((r.start, r.end), (Some(t(22, 0)), Some(t(2, 0))));
        assert_eq!(r.duration_min, Some(240));
        let r = p("meet between 2 and 4pm");
        assert_eq!((r.start, r.end), (Some(t(14, 0)), Some(t(16, 0))));
        assert_eq!(r.title, "meet");
    }

    // --- durations -----------------------------------------------------------

    #[test]
    fn durations_compact() {
        assert_eq!(p("x 1h").duration_min, Some(60));
        assert_eq!(p("x 1.5h").duration_min, Some(90));
        assert_eq!(p("x 1,5ч").duration_min, Some(90));
        assert_eq!(p("x 90m").duration_min, Some(90));
        assert_eq!(p("x 1h30").duration_min, Some(90));
        assert_eq!(p("x 1h30m").duration_min, Some(90));
        assert_eq!(p("x 1ч").duration_min, Some(60));
        assert_eq!(p("x 1ч30м").duration_min, Some(90));
        assert_eq!(p("x 30м").duration_min, Some(30));
        let r = p("Call mom 30m");
        assert_eq!(r.title, "Call mom");
        assert_eq!(r.start, None);
        assert_eq!(r.end, None);
    }

    #[test]
    fn durations_words() {
        assert_eq!(p("x 90 min").duration_min, Some(90));
        assert_eq!(p("x 30 mins").duration_min, Some(30));
        assert_eq!(p("x for 2 hours").duration_min, Some(120));
        assert_eq!(p("x for 2 hours").title, "x");
        assert_eq!(p("x for 45 minutes").duration_min, Some(45));
        assert_eq!(p("x 1.5 hours").duration_min, Some(90));
        assert_eq!(p("x 1.5 hours").date, None);
        assert_eq!(p("x for an hour").duration_min, Some(60));
        assert_eq!(p("x half an hour").duration_min, Some(30));
        assert_eq!(p("x 30 мин").duration_min, Some(30));
        assert_eq!(p("x 2 часа").duration_min, Some(120));
        assert_eq!(p("x 2 часа").start, None);
        assert_eq!(p("x час").duration_min, Some(60));
        assert_eq!(p("x полчаса").duration_min, Some(30));
        assert_eq!(p("x полтора часа").duration_min, Some(90));
        let r = p("тренировка на час");
        assert_eq!(r.duration_min, Some(60));
        assert_eq!(r.title, "тренировка");
        let r = p("на 2 часа кино завтра в 19");
        assert_eq!(r.duration_min, Some(120));
        assert_eq!(r.start, Some(t(19, 0)));
        assert_eq!(r.end, Some(t(21, 0)));
        assert_eq!(r.title, "кино");
        let r = p("x 1 час 30 минут");
        assert_eq!(r.duration_min, Some(90));
        // date context but followed by a unit word -> duration, not a time
        let r = p("завтра 2 часа уборка");
        assert_eq!(r.start, None);
        assert_eq!(r.duration_min, Some(120));
        assert_eq!(r.title, "уборка");
    }

    // --- repeat --------------------------------------------------------------

    #[test]
    fn repeats_en() {
        assert_eq!(p("x every day").repeat, Repeat::Daily);
        assert_eq!(p("x daily").repeat, Repeat::Daily);
        assert_eq!(p("x every weekday").repeat, Repeat::Weekdays);
        assert_eq!(p("x weekdays").repeat, Repeat::Weekdays);
        assert_eq!(p("x on weekdays").title, "x");
        assert_eq!(p("x every week").repeat, Repeat::Weekly);
        assert_eq!(p("x weekly").repeat, Repeat::Weekly);
        assert_eq!(p("x every other week").repeat, Repeat::Biweekly);
        assert_eq!(p("x biweekly").repeat, Repeat::Biweekly);
        assert_eq!(p("x every 2 weeks").repeat, Repeat::Biweekly);
        assert_eq!(p("x every month").repeat, Repeat::Monthly);
        assert_eq!(p("x monthly").repeat, Repeat::Monthly);
        assert_eq!(p("x every year").repeat, Repeat::Yearly);
        assert_eq!(p("x yearly").repeat, Repeat::Yearly);
        assert_eq!(p("x annually").repeat, Repeat::Yearly);
        let r = p("Planning every friday");
        assert_eq!(r.repeat, Repeat::Weekly);
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        assert!(r.all_day);
        assert_eq!(r.title, "Planning");
        let r = p("1:1 every other tuesday at 4pm");
        assert_eq!(r.repeat, Repeat::Biweekly);
        assert_eq!(r.date, Some(d(2026, 11, 17)));
        assert_eq!(r.start, Some(t(16, 0)));
        let r = p("Water plants every day");
        assert!(r.all_day);
        assert_eq!(r.date, None);
    }

    #[test]
    fn repeats_ru() {
        assert_eq!(p("x каждый день").repeat, Repeat::Daily);
        assert_eq!(p("x ежедневно").repeat, Repeat::Daily);
        assert_eq!(p("x по будням").repeat, Repeat::Weekdays);
        assert_eq!(p("x по будням").title, "x");
        assert_eq!(p("x каждый будний день").repeat, Repeat::Weekdays);
        assert_eq!(p("x каждую неделю").repeat, Repeat::Weekly);
        assert_eq!(p("x еженедельно").repeat, Repeat::Weekly);
        assert_eq!(p("x каждые две недели").repeat, Repeat::Biweekly);
        assert_eq!(p("x раз в две недели").repeat, Repeat::Biweekly);
        assert_eq!(p("x раз в две недели").title, "x");
        assert_eq!(p("x каждый месяц").repeat, Repeat::Monthly);
        assert_eq!(p("x ежемесячно").repeat, Repeat::Monthly);
        assert_eq!(p("x каждый год").repeat, Repeat::Yearly);
        assert_eq!(p("x ежегодно").repeat, Repeat::Yearly);
        let r = p("каждый понедельник планёрка");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(d(2026, 11, 16))));
        assert_eq!(r.title, "планёрка");
        let r = p("каждую среду в 19 йога");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(d(2026, 11, 18))));
        assert_eq!(r.start, Some(t(19, 0)));
        assert_eq!(r.title, "йога");
        let r = p("каждую пятницу");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(d(2026, 11, 20))));
        let r = p("каждое воскресенье");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(today())));
        let r = p("бассейн по понедельникам");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(d(2026, 11, 16))));
        assert_eq!(r.title, "бассейн");
    }

    // --- categories ----------------------------------------------------------

    #[test]
    fn categories() {
        assert_eq!(p("x #work").category, Some(Category::Work));
        assert_eq!(p("x #Personal").category, Some(Category::Personal));
        assert_eq!(p("x #focus").category, Some(Category::Focus));
        assert_eq!(p("x #social").category, Some(Category::Social));
        assert_eq!(p("x #other").category, Some(Category::Other));
        assert_eq!(p("x #личное").category, Some(Category::Personal));
        assert_eq!(p("x #фокус").category, Some(Category::Focus));
        assert_eq!(p("x #здоровье").category, Some(Category::Health));
        assert_eq!(p("x #спорт").category, Some(Category::Health));
        assert_eq!(p("x #встреча").category, Some(Category::Social));
        assert_eq!(p("x #друзья").category, Some(Category::Social));
        assert_eq!(p("x #другое").category, Some(Category::Other));
        let r = p("#work");
        assert_eq!(r.title, "");
        let r = p("Fix bug #123 #work");
        assert_eq!(r.title, "Fix bug #123");
        assert_eq!(r.category, Some(Category::Work));
        let r = p("#focus deep work #work");
        assert_eq!(r.category, Some(Category::Focus));
        assert_eq!(r.title, "deep work");
    }

    // --- tasks ---------------------------------------------------------------

    #[test]
    fn task_prefixes() {
        let r = p("todo call mom");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "call mom"));
        let r = p("Задача купить хлеб завтра");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "купить хлеб"));
        assert_eq!(r.date, Some(d(2026, 11, 16)));
        assert!(!r.all_day);
        let r = p("сделать отчёт к пятнице");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "отчёт"));
        assert_eq!(r.date, Some(d(2026, 11, 20)));
        let r = p("!urgent thing");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "urgent thing"));
        let r = p("[] item");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "item"));
        let r = p("- item");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "item"));
        let r = p("Task: report");
        assert_eq!((r.kind.clone(), r.title.as_str()), (Kind::Task, "report"));
        let r = p("  TODO pay rent tomorrow at 3pm");
        assert_eq!(r.kind, Kind::Task);
        assert_eq!(r.start, Some(t(15, 0)));
        assert!(!r.all_day);
        // Not prefixes:
        assert_eq!(p("Taskmaster show").kind, Kind::Event);
        assert_eq!(p("-5 degrees").kind, Kind::Event);
        assert_eq!(p("Сделатьвсё").kind, Kind::Event);
    }

    // --- title cleanup -------------------------------------------------------

    #[test]
    fn title_cleanup() {
        assert_eq!(p("Meeting: tomorrow 10am").title, "Meeting");
        assert_eq!(p("Call mom tomorrow.").title, "Call mom");
        assert_eq!(p("Lunch, tomorrow, with Alex").title, "Lunch, with Alex");
        assert_eq!(p("Meeting - tomorrow - room 4").title, "Meeting - room 4");
        assert_eq!(p("Dentist (tomorrow)").title, "Dentist");
        assert_eq!(p("Talk to Bob tomorrow").title, "Talk to Bob");
        assert_eq!(p("Meet tomorrow at 3 to discuss").title, "Meet to discuss");
        assert_eq!(p("Buy milk.").title, "Buy milk.");
        assert_eq!(p("  lots   of   space  ").title, "lots of space");
        assert_eq!(p("in tomorrow").title, "");
    }

    // --- resolve_event -------------------------------------------------------

    #[test]
    fn resolve_all_day() {
        let r = p("Vacation 20 dec");
        let (s, e, all) = resolve_event(&r, dt(2026, 11, 15, 10, 17), 60);
        assert!(all);
        assert_eq!(s, dt(2026, 12, 20, 0, 0));
        assert_eq!(e, dt(2026, 12, 21, 0, 0));
    }

    #[test]
    fn resolve_timed_with_end_and_duration() {
        let (s, e, all) = resolve_event(&p("x fri 10:30-12"), dt(2026, 11, 15, 10, 0), 60);
        assert!(!all);
        assert_eq!((s, e), (dt(2026, 11, 20, 10, 30), dt(2026, 11, 20, 12, 0)));
        let (s, e, _) = resolve_event(&p("x tomorrow 9am"), dt(2026, 11, 15, 10, 0), 45);
        assert_eq!((s, e), (dt(2026, 11, 16, 9, 0), dt(2026, 11, 16, 9, 45)));
        let (s, e, _) = resolve_event(&p("x 10am 2h"), dt(2026, 11, 15, 8, 0), 30);
        assert_eq!((s, e), (dt(2026, 11, 15, 10, 0), dt(2026, 11, 15, 12, 0)));
    }

    #[test]
    fn resolve_end_rolls_over_midnight() {
        let (s, e, _) = resolve_event(&p("party 22:00-02:00"), dt(2026, 11, 15, 10, 0), 60);
        assert_eq!((s, e), (dt(2026, 11, 15, 22, 0), dt(2026, 11, 16, 2, 0)));
        let (s, e, _) = resolve_event(&p("late 23:30 1h"), dt(2026, 11, 15, 10, 0), 60);
        assert_eq!((s, e), (dt(2026, 11, 15, 23, 30), dt(2026, 11, 16, 0, 30)));
    }

    #[test]
    fn resolve_default_time() {
        let (s, e, all) = resolve_event(&p("Read"), dt(2026, 11, 15, 10, 17), 60);
        assert!(!all);
        assert_eq!((s, e), (dt(2026, 11, 15, 11, 0), dt(2026, 11, 15, 12, 0)));
        let (s, e, _) = resolve_event(&p("Read"), dt(2026, 11, 15, 23, 10), 30);
        assert_eq!((s, e), (dt(2026, 11, 16, 9, 0), dt(2026, 11, 16, 9, 30)));
        let (s, e, _) = resolve_event(&p("Call 30m"), dt(2026, 11, 15, 14, 5), 60);
        assert_eq!((s, e), (dt(2026, 11, 15, 15, 0), dt(2026, 11, 15, 15, 30)));
        // zero default length falls back to an hour
        let (s, e, _) = resolve_event(&p("Read"), dt(2026, 11, 15, 10, 0), 0);
        assert_eq!(e - s, Duration::hours(1));
    }

    #[test]
    fn resolve_task_with_due_date() {
        let r = p("task report tomorrow");
        let (s, _, all) = resolve_event(&r, dt(2026, 11, 15, 16, 40), 60);
        assert!(!all);
        assert_eq!(s, dt(2026, 11, 16, 17, 0));
    }

    // --- adversarial / real-world inputs (verification pass) ------------------

    #[test]
    fn adv_noon_midnight_and_12() {
        assert_eq!(p("Lunch at 12").start, Some(t(12, 0)));
        assert_eq!(p("meeting at 12am").start, Some(t(0, 0)));
        assert_eq!(p("meeting at 12pm").start, Some(t(12, 0)));
        assert_eq!(p("call 12:30am").start, Some(t(0, 30)));
        let r = p("lunch at 12 noon");
        assert_eq!((r.start, r.title.as_str()), (Some(t(12, 0)), "lunch"));
        let r = p("party 12 midnight");
        assert_eq!((r.start, r.title.as_str()), (Some(t(0, 0)), "party"));
        let r = p("12pm-1pm lunch");
        assert_eq!((r.start, r.end), (Some(t(12, 0)), Some(t(13, 0))));
        let r = p("lunch noon-1pm");
        assert_eq!((r.start, r.end), (Some(t(12, 0)), Some(t(13, 0))));
        let r = p("meeting 12am-1am");
        assert_eq!((r.start, r.end, r.duration_min), (Some(t(0, 0)), Some(t(1, 0)), Some(60)));
    }

    #[test]
    fn adv_dotted_times_and_invalid_dates() {
        assert_eq!(p("call 9.30").start, Some(t(9, 30)));
        assert_eq!(p("call 9.30").date, None);
        assert_eq!(p("call at 9.30").start, Some(t(9, 30)));
        assert_eq!(p("Pickup at 3.15").start, Some(t(15, 15)));
        for s in ["call 31.02", "call 30.02", "call 31.02.2027", "call 29.02.2027", "deploy 2026-02-30"] {
            let r = p(s);
            assert_eq!((r.date, r.start), (None, None), "{s}");
            assert_eq!(r.title, s, "{s}");
        }
        assert_eq!(p("call 29.02.2028").date, Some(d(2028, 2, 29)));
        assert_eq!(p("lunch 24.12").date, Some(d(2026, 12, 24)));
        assert_eq!(p("lunch 13.13").start, Some(t(13, 13)));
        assert_eq!(p("созвон в 12.11").start, Some(t(12, 11)));
        assert_eq!(p("созвон в 12.11").date, None);
    }

    #[test]
    fn adv_dotted_meridiem() {
        for s in ["Meeting at 3 p.m.", "Meeting at 3p.m.", "Meeting at 3 p.m"] {
            let r = p(s);
            assert_eq!(r.start, Some(t(15, 0)), "{s}");
            assert_eq!(r.title, "Meeting", "{s}");
        }
        let r = p("Meeting 10 a.m.-11 a.m.");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(11, 0))));
        assert_eq!(p("lunch 12 p.m.").start, Some(t(12, 0)));
        assert_eq!(p("party at 12 a.m.").start, Some(t(0, 0)));
        assert_eq!(p("Meet a.m. people").title, "Meet a.m. people");
    }

    #[test]
    fn adv_ranges_crossing_noon() {
        let cases = [
            ("meeting 11-2", 11, 0, 14, 0),
            ("meeting 11:30-1", 11, 30, 13, 0),
            ("meeting 10-2pm", 10, 0, 14, 0),
            ("meeting 9-1", 9, 0, 13, 0),
            ("meeting 11am-2", 11, 0, 14, 0),
            ("meeting 11-12:30", 11, 0, 12, 30),
            ("call 11-1pm", 11, 0, 13, 0),
            ("from 11 to 1 lunch", 11, 0, 13, 0),
            ("meeting at 1-3", 13, 0, 15, 0),
            ("10pm-2am party", 22, 0, 2, 0),
            ("party 23-1", 23, 0, 1, 0),
        ];
        for (s, h1, m1, h2, m2) in cases {
            let r = p(s);
            assert_eq!((r.start, r.end), (Some(t(h1, m1)), Some(t(h2, m2))), "{s}");
        }
    }

    #[test]
    fn adv_zero_length_range_keeps_only_start() {
        for s in ["meeting 1pm-1pm", "meeting 10:00-10:00"] {
            let r = p(s);
            assert!(r.start.is_some(), "{s}");
            assert_eq!((r.end, r.duration_min), (None, None), "{s}");
            let (st, en, _) = resolve_event(&r, dt(2026, 11, 15, 8, 0), 30);
            assert_eq!(en - st, Duration::minutes(30), "{s}");
        }
        assert_eq!(p("meeting 10:00-10:00").start, Some(t(10, 0)));
        // A bare end hour equal to the start still means the evening.
        assert_eq!(p("meeting 10am-10").end, Some(t(22, 0)));
    }

    #[test]
    fn adv_next_week_with_weekday() {
        // today = Sunday 2026-11-15, so "next week" is Mon 16 .. Sun 22.
        for s in ["tuesday next week meeting", "next week tuesday meeting", "next week on tuesday meeting"] {
            let r = p(s);
            assert_eq!(r.date, Some(d(2026, 11, 17)), "{s}");
            assert_eq!(r.title, "meeting", "{s}");
        }
        let r = parse("tuesday next week meeting", d(2026, 11, 18)); // Wednesday
        assert_eq!(r.date, Some(d(2026, 11, 24)));
        let r = parse("next week friday 3pm", d(2026, 11, 18));
        assert_eq!((r.date, r.start), (Some(d(2026, 11, 27)), Some(t(15, 0))));
        let r = parse("в пятницу на следующей неделе", d(2026, 11, 18));
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 27)), ""));
        let r = parse("на следующей неделе в среду созвон", d(2026, 11, 18));
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 25)), "созвон"));
        let r = p("на следующей неделе созвон");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "созвон"));
        assert_eq!(p("meeting next week at 10").start, Some(t(10, 0)));
        assert_eq!(p("next tuesday meeting").date, Some(d(2026, 11, 24)));
    }

    #[test]
    fn adv_weekday_series() {
        // Typed on a Sunday: the series starts on Monday.
        for s in ["every weekday 9am standup", "weekdays 9-10 standup", "по будням в 10 созвон", "every weekday at 9:30 standup"] {
            let r = p(s);
            assert_eq!(r.repeat, Repeat::Weekdays, "{s}");
            assert_eq!(r.date, Some(d(2026, 11, 16)), "{s}");
            assert!(!r.all_day, "{s}");
        }
        // On a weekday, no date is invented.
        assert_eq!(parse("every weekday 9am standup", d(2026, 11, 18)).date, None);
        let r = p("каждый будний день с 9 до 18 работа");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(9, 0)), Some(t(18, 0)), "работа"));
        let r = p("every weekday morning standup");
        assert_eq!((r.start, r.title.as_str()), (Some(t(9, 0)), "standup"));
        for s in ["Mon-Fri 9-5 work", "monday to friday 9-5 work", "пн-пт 9-5 work", "с понедельника по пятницу 9-5 work"] {
            let r = p(s);
            assert_eq!(r.repeat, Repeat::Weekdays, "{s}");
            assert_eq!((r.start, r.end), (Some(t(9, 0)), Some(t(17, 0))), "{s}");
            assert_eq!(r.title, "work", "{s}");
        }
        // Other weekday spans are not a series.
        assert_eq!(p("Mon-Wed trip").repeat, Repeat::None);
    }

    #[test]
    fn adv_day_of_month_ordinal() {
        let r = p("Pay rent on the 1st");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 12, 1)), "Pay rent"));
        let r = p("monthly on the 15th rent");
        assert_eq!((r.date, r.repeat, r.title.as_str()), (Some(today()), Repeat::Monthly, "rent"));
        assert_eq!(p("every month 20th").date, Some(d(2026, 11, 20)));
        // The 31st skips months that do not have it.
        assert_eq!(p("bill on the 31st").date, Some(d(2026, 12, 31)));
        assert_eq!(parse("bill on the 31st", d(2027, 1, 31)).date, Some(d(2027, 1, 31)));
        assert_eq!(parse("bill on the 31st", d(2027, 2, 1)).date, Some(d(2027, 3, 31)));
        let r = p("Party on the 12th of november");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2027, 11, 12)), "Party"));
        // Ordinals without "the" or a repeat stay in the title.
        assert_eq!(p("Win 1st place").title, "Win 1st place");
        assert_eq!(p("Meet the 3 musketeers").title, "Meet the 3 musketeers");
    }

    #[test]
    fn adv_spelled_out_hours() {
        let r = p("в два часа дня");
        assert_eq!((r.start, r.duration_min, r.title.as_str()), (Some(t(14, 0)), None, ""));
        assert_eq!(p("в пять вечера ужин").start, Some(t(17, 0)));
        assert_eq!(p("в пять вечера ужин").title, "ужин");
        assert_eq!(p("five pm dinner").start, Some(t(17, 0)));
        assert_eq!(p("three o'clock tea").start, Some(t(15, 0)));
        // Without a preposition or meridiem these stay durations.
        assert_eq!(p("два часа").duration_min, Some(120));
        assert_eq!(p("на два часа").duration_min, Some(120));
        assert_eq!(p("на два часа").start, None);
        assert_eq!(p("Buy two apples").title, "Buy two apples");
    }

    #[test]
    fn adv_parts_of_day_more() {
        let r = p("ночью в 3");
        assert_eq!((r.start, r.title.as_str()), (Some(t(3, 0)), ""));
        assert_eq!(p("ночью в 11 звонок").start, Some(t(23, 0)));
        assert_eq!(p("ночью в 12").start, Some(t(0, 0)));
        let r = p("tomorrow afternoon 3");
        assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), ""));
        assert_eq!(p("in the evening 8 drinks").start, Some(t(20, 0)));
        assert_eq!(p("tomorrow morning at 7").start, Some(t(7, 0)));
        assert_eq!(p("tomorrow night at 10").start, Some(t(22, 0)));
        assert_eq!(p("dinner tonight at 11:30").start, Some(t(23, 30)));
        // A number after a Russian part of day is not an hour.
        let r = p("утром 5 км бег");
        assert_eq!((r.start, r.title.as_str()), (Some(t(9, 0)), "5 км бег"));
    }

    #[test]
    fn adv_compound_durations() {
        for s in ["Meeting 1h 30m", "Meeting for 1h 30m", "Meeting for 1h 30 min", "Meeting 1 hour 30 minutes"] {
            let r = p(s);
            assert_eq!((r.duration_min, r.title.as_str()), (Some(90), "Meeting"), "{s}");
        }
        assert_eq!(p("обед 1ч 15м").duration_min, Some(75));
        assert_eq!(p("обед 1 час 30 минут").duration_min, Some(90));
        let r = p("deep work 1.5h tomorrow 9");
        assert_eq!((r.start, r.end), (Some(t(9, 0)), Some(t(10, 30))));
        let r = p("2 hours of focus tomorrow");
        assert_eq!((r.duration_min, r.title.as_str()), (Some(120), "focus"));
        assert_eq!(p("Bank of America at 3").title, "Bank of America");
    }

    #[test]
    fn adv_mixed_languages() {
        let r = p("Встреча tomorrow в 15");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "Встреча"));
        let r = p("Встреча завтра at 3pm");
        assert_eq!((r.date, r.start), (Some(d(2026, 11, 16)), Some(t(15, 0))));
        let r = p("Meeting tomorrow #работа at 3pm");
        assert_eq!((r.category, r.start, r.title.as_str()), (Some(Category::Work), Some(t(15, 0)), "Meeting"));
        let r = p("планёрка завтра в 9:30 #работа 30 мин");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(9, 30)), Some(t(10, 0)), "планёрка"));
        let r = p("ВСТРЕЧА ЗАВТРА В 15");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "ВСТРЕЧА"));
        let r = p("MEETING TOMORROW AT 3PM");
        assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), "MEETING"));
    }

    #[test]
    fn adv_hashtags_in_the_middle() {
        let r = p("Meeting #work at 3pm with #personal Bob");
        assert_eq!((r.category, r.title.as_str()), (Some(Category::Work), "Meeting with Bob"));
        let r = p("созвон #работа в 3");
        assert_eq!((r.category, r.start, r.title.as_str()), (Some(Category::Work), Some(t(15, 0)), "созвон"));
        assert_eq!(p("sync tomorrow#work").category, Some(Category::Work));
        assert_eq!(p("sync #ЗДОРОВЬЕ").category, Some(Category::Health));
        assert_eq!(p("Meeting #12").title, "Meeting #12");
        let r = p("Обед с #друзья завтра");
        assert_eq!((r.category, r.title.as_str()), (Some(Category::Social), "Обед"));
    }

    #[test]
    fn adv_punctuation_and_unicode_titles() {
        let cases = [
            ("Meeting: tomorrow at 3pm", "Meeting"),
            ("Lunch with Alex, tomorrow, 1pm", "Lunch with Alex"),
            ("Lunch (tomorrow 1pm)", "Lunch"),
            ("Lunch - tomorrow - 1pm", "Lunch"),
            ("Meeting / tomorrow / 3pm", "Meeting"),
            ("Встреча — завтра в 15", "Встреча"),
            ("Встреча, завтра, в 15", "Встреча"),
            ("Meeting (budget) tomorrow", "Meeting (budget)"),
            ("Dinner at Joe's at 7", "Dinner at Joe's"),
            ("Dinner at 7 at Joe's", "Dinner at Joe's"),
            ("Обед с 13 до 14 с Олей", "Обед с Олей"),
            ("Ужин в 7 вечера с Машей", "Ужин с Машей"),
            ("café meeting tomorrow", "café meeting"),
            ("Zürich trip 12.12", "Zürich trip"),
            ("日本 trip tomorrow", "日本 trip"),
            ("東京 at 3pm", "東京"),
            ("ёлка завтра в 18", "ёлка"),
        ];
        for (s, title) in cases {
            assert_eq!(p(s).title, title, "{s}");
        }
    }

    #[test]
    fn adv_numbers_inside_titles() {
        for s in ["iPhone 15 launch", "Read chapter 12", "Watch Ocean's 11", "Score 3-1", "1-on-1 with Bob", "1:1 with Bob", "Version 2.0 release"] {
            let r = p(s);
            assert_eq!((r.start, r.title.as_str()), (None, s), "{s}");
        }
        let r = p("Room 101 meeting at 3");
        assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), "Room 101 meeting"));
        let r = p("Buy 3 eggs at 5");
        assert_eq!((r.start, r.title.as_str()), (Some(t(17, 0)), "Buy 3 eggs"));
        let r = p("1:1 with Bob tomorrow 3pm");
        assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), "1:1 with Bob"));
    }

    #[test]
    fn adv_typos_and_task_prefixes() {
        assert_eq!(p("tommorow lunch").date, Some(d(2026, 11, 16)));
        assert_eq!(p("lunch tomorow 1pm").start, Some(t(13, 0)));
        assert_eq!(p("taskforce meeting").kind, Kind::Event);
        assert_eq!(p("todos review").kind, Kind::Event);
        assert_eq!(p("todo").kind, Kind::Event);
        let r = p("TODO call bob tomorrow 3pm");
        assert_eq!((r.kind, r.title.as_str(), r.start), (Kind::Task, "call bob", Some(t(15, 0))));
        assert!(!r.all_day);
        assert_eq!(p("To-do review").kind, Kind::Task);
    }

    #[test]
    fn adv_resolve_extremes_do_not_panic() {
        let r = p("call 23:30 3h");
        let far = NaiveDate::MAX.and_time(t(23, 0));
        let (s, e, _) = resolve_event(&r, far, 60);
        assert!(e >= s);
        let (s, e, _) = resolve_event(&p("call"), far, 60);
        assert!(e >= s);
        let (s, e, _) = resolve_event(&p("call 10pm-2am"), far, 60);
        assert!(e >= s);
    }

    #[test]
    fn adv_fuzz_no_panic() {
        const V: &[&str] = &[
            "at", "в", "во", "с", "до", "from", "to", "-", "–", ":", ".", ",", "1", "3", "7", "9", "12", "13", "23",
            "24", "0", "00", "30", "59", "99", "999", "1.5", "12.11", "31.02", "29.02", "3pm", "12am", "pm", "am",
            "p.m.", "a.m", "3p.m.", "утра", "дня", "вечера", "ночи", "ночью", "час", "часа", "часов", "h", "м", "мин",
            "min", "for", "на", "every", "каждый", "other", "weekday", "week", "monday", "пн", "пт", "пятницу",
            "next", "this", "the", "1st", "31st", "of", "in", "через", "a", "an", "days", "недели", "следующей",
            "неделе", "tomorrow", "завтра", "tonight", "morning", "вечером", "nov", "ноября", "2026", "9999", "—",
            "#work", "#", "!", "[]", "task", "todo:", "(", ")", "🎉", "👨‍👩‍👧", "ё", "İ", "ß", "o'clock", "noon",
            "midnight", "полночь", "два", "five", "half", "hour", "between", "and", "по", "будням", "mon-fri",
            "2026-11-20", "1h30", "1h", "30m", "\u{301}", "\u{200d}", "", " ", "\t",
        ];
        let mut st: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut rnd = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        let todays = [today(), d(2028, 2, 29), d(2026, 12, 31), d(2027, 1, 31), NaiveDate::MAX, NaiveDate::MIN];
        for it in 0..30_000usize {
            let mut s = String::new();
            for _ in 0..(rnd() % 9) {
                let r = rnd();
                if r % 13 == 0 {
                    s.push(char::from_u32((rnd() % 0x3000) as u32).unwrap_or('x'));
                } else {
                    s.push_str(V[(r as usize / 13) % V.len()]);
                }
                if rnd() % 3 != 0 {
                    s.push(' ');
                }
            }
            let day = todays[it % todays.len()];
            let r = parse(&s, day);
            if let (Some(st), Some(_)) = (r.start, r.end) {
                assert!(r.duration_min.is_some() || r.end != Some(st), "{s:?}");
            }
            let now = day.and_time(t((rnd() % 24) as u32, (rnd() % 60) as u32));
            let (a, b, _) = resolve_event(&r, now, (rnd() % 3000) as u32);
            assert!(b >= a, "{s:?}");
        }
    }
}
