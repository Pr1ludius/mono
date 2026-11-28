//! Natural-language quick-add parser, Fantastical style. Understands English,
//! Russian, Ukrainian, German, French, Spanish and Dutch (mixed freely).
//!
//! `parse("Lunch with Alex tomorrow at 1pm", today)`,
//! `parse("завтра в 15 созвон 1ч", today)` or `parse("Termin morgen um 15 Uhr", today)`
//! produce a [`Parsed`] description; [`resolve_event`] turns it into concrete
//! start / end datetimes.
//!
//! How it works: the input is split into tokens that remember their byte span
//! in the original string. Matchers run left to right and mark the tokens they
//! recognise (dates, times, ranges, durations, repeats, #tags, plus the
//! prepositions in front of them). Whatever is left is stitched back together
//! from the original text, so the title keeps the user's casing.
//!
//! Priority markers ("!!", "!!!", "p1".."p3", "urgent", "срочно", "#high", ...)
//! are picked up in a final pass, once the dates and times are known, because
//! whether an adjective such as "important" leaves the title depends on where
//! it ends up in the remaining text.

use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

use crate::model::{Category, Priority, Repeat};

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
    /// Importance from "!!" / "!!!", "p1".."p3", "urgent", "срочно", "#high" ...
    pub priority: Priority,
}

/// Parse a quick-add string. `today` anchors all relative dates.
pub fn parse(input: &str, today: NaiveDate) -> Parsed {
    parse_with(input, today, true)
}

/// Like [`parse`], but never a task: "task …" / "сделать …" stay part of an event title.
/// Used while the to-do list is turned off.
pub fn parse_event(input: &str, today: NaiveDate) -> Parsed {
    parse_with(input, today, false)
}

fn parse_with(input: &str, today: NaiveDate, tasks: bool) -> Parsed {
    let trimmed = input.trim_start();
    let (kind, body) = match strip_task_prefix(trimmed).filter(|_| tasks) {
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
        wd_date: false,
        prio: Priority::None,
        all_day: false,
    };
    p.run();
    p.m_priority();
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
    const PREFIXES: &[&str] = &[
        "task:", "todo:", "задача:", "завдання:", "aufgabe:", "tâche:", "tache:", "tarea:", "taak:", "task ", "todo ",
        "to-do ", "задача ", "завдання ", "сделать ", "зробити ", "aufgabe ", "tâche ", "tache ", "tarea ", "taak ",
        "[] ", "[ ] ", "- ",
    ];
    if let Some(rest) = PREFIXES.iter().find_map(|p| prefix_len(s, p).map(|n| &s[n..])) {
        // A Markdown checklist item: "- [ ] buy milk".
        let rest = rest.trim_start();
        let rest = ["[ ] ", "[] "].iter().find_map(|p| prefix_len(rest, p).map(|n| &rest[n..])).unwrap_or(rest);
        return Some(rest);
    }
    // A single leading "!" marks a task; "!!" / "!!!" are priority markers instead.
    let rest = s.strip_prefix('!')?;
    (!rest.starts_with('!')).then_some(rest)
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
    // Ukrainian is often typed with the modifier letter apostrophe U+02BC ("пʼятниця").
    s.to_lowercase().replace('ё', "е").replace(['’', '\u{2bc}'], "'")
}

fn is_apos(c: char) -> bool {
    matches!(c, '\'' | '’')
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
            while k < n {
                let c = chars[k].1;
                // "#здоров'я": an apostrophe between letters stays inside the tag.
                let apos = is_apos(c) && k + 1 < n && chars[k + 1].1.is_alphabetic() && chars[k - 1].1.is_alphabetic();
                if !(is_word_char(c) || apos) {
                    break;
                }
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
                if (matches!(ch, '.' | ':' | ',') && digits) || (is_apos(ch) && letters) {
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
//
// Words from all supported languages live in the same tables. Short words
// that are common in another language ("à", "о", "de") only count when the
// surrounding tokens confirm the reading (see `P::strict_ok`).

const DATE_PREPS: &[&str] = &[
    "on", "by", "due", "until", "till", "в", "во", "на", "к", "до", "у", "am", "bis", "zum", "le", "la", "pour", "el",
    "para", "hasta", "op", "tegen", "tot", "voor", "avant", "del",
];
const TIME_PREPS: &[&str] = &[
    "at", "@", "around", "by", "from", "в", "во", "к", "около", "о", "об", "um", "gegen", "à", "vers", "dès", "om",
    "rond", "omstreeks", "ab",
];
/// Time prepositions that are also everyday words elsewhere ("о 5 задачах",
/// "réunion à 5 personnes"): a bare hour after them needs confirmation.
const STRICT_PREPS: &[&str] = &["à", "о", "об", "de", "ab"];
const EN_AT: &[&str] = &["at", "@", "around", "by", "from"];
const RANGE_PREPS: &[&str] = &[
    "from", "between", "at", "@", "с", "со", "между", "в", "во", "von", "zwischen", "um", "de", "desde", "entre", "van",
    "tussen", "om", "з", "із", "зі", "між", "о", "об",
];
/// Range prepositions that are ordinary words in another language ("van",
/// "um"): a bare range starting before 6 after them needs confirmation.
const SOFT_RANGE_PREPS: &[&str] =
    &["von", "van", "um", "om", "з", "із", "зі", "zwischen", "entre", "tussen", "між", "desde"];
const BETWEEN: &[&str] = &["between", "между", "zwischen", "entre", "tussen", "між"];
const AND: &[&str] = &["and", "и", "und", "et", "y", "en", "та", "і", "й"];
const DUR_PREPS: &[&str] = &["for", "на", "für", "pendant", "pour", "durante", "por", "voor", "gedurende"];
const CONNECTORS: &[&str] = &[
    "at", "on", "in", "of", "from", "to", "for", "by", "and", "between", "around", "until", "till", "due", "@", "в", "во",
    "на", "с", "со", "до", "к", "и", "между", "около", "по", "у", "о", "об", "з", "із", "та", "і", "um", "bis", "von",
    "für", "zum", "gegen", "und", "à", "de", "du", "le", "la", "les", "vers", "et", "en", "el", "los", "las", "por",
    "desde", "hasta", "om", "voor", "tegen", "avant", "antes", "del",
];
/// Date prepositions that are also English words ("photo op", "concrete pour").
const FOREIGN_DATE_PREPS: &[&str] = &["op", "pour", "am", "le", "la", "el", "bis", "tot", "voor", "para", "del"];

/// English date words: a foreign preposition in front of them is part of the title.
fn en_date_word(s: &str) -> bool {
    matches!(
        s,
        "today"
            | "tonight"
            | "tomorrow"
            | "tmr"
            | "tmrw"
            | "tomorow"
            | "tommorow"
            | "yesterday"
            | "day"
            | "next"
            | "this"
            | "coming"
            | "every"
            | "each"
            | "daily"
            | "weekly"
            | "monthly"
            | "yearly"
            | "monday"
            | "mon"
            | "tuesday"
            | "tue"
            | "tues"
            | "wednesday"
            | "wed"
            | "thursday"
            | "thu"
            | "thur"
            | "thurs"
            | "friday"
            | "fri"
            | "saturday"
            | "sat"
            | "sunday"
            | "sun"
    )
}

/// Articles that may sit between a preposition and a date ("on the 12th", "den 16. November").
const ARTICLES: &[&str] = &["the", "den", "der"];
/// Prepositions allowed between "next week" and a weekday ("next week on tuesday").
const WEEK_WD_PREPS: &[&str] = &["on", "в", "во", "у", "am", "op", "le", "el"];

fn int(s: &str) -> Option<u32> {
    if !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

/// Small counts: digits (<= 999) or number words (also "ein", "une", "een" = 1).
fn count_word(s: &str) -> Option<u32> {
    if let Some(n) = int(s) {
        return if n <= 999 { Some(n) } else { None };
    }
    Some(match s {
        "one" | "один" | "одну" | "одна" | "одно" | "одного" | "ein" | "eine" | "einer" | "einem" | "einen" | "un"
        | "une" | "uno" | "una" | "een" | "één" => 1,
        "two" | "два" | "две" | "дві" | "zwei" | "deux" | "dos" | "twee" => 2,
        "three" | "три" | "drei" | "trois" | "tres" | "drie" => 3,
        "four" | "четыре" | "чотири" | "vier" | "quatre" | "cuatro" => 4,
        "five" | "пять" | "п'ять" | "fünf" | "cinq" | "cinco" | "vijf" => 5,
        "six" | "шесть" | "шість" | "sechs" | "seis" | "zes" => 6,
        "seven" | "семь" | "сім" | "sieben" | "sept" | "siete" | "zeven" => 7,
        "eight" | "восемь" | "вісім" | "acht" | "huit" | "ocho" => 8,
        "nine" | "девять" | "дев'ять" | "neun" | "neuf" | "nueve" | "negen" => 9,
        "ten" | "десять" | "zehn" | "dix" | "diez" | "tien" => 10,
        "eleven" | "elf" | "onze" => 11,
        "twelve" | "zwölf" | "douze" | "doce" | "twaalf" => 12,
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
        "h" | "hr" | "hrs" | "hour" | "hours" | "ч" | "час" | "часа" | "часов" | "год" | "година" | "години" | "годин"
        | "годину" | "std" | "stunde" | "stunden" | "heure" | "heures" | "hora" | "horas" | "uur" => Some(60),
        "m" | "min" | "mins" | "minute" | "minutes" | "м" | "мин" | "минут" | "минуты" | "минуту" | "минута" | "хв"
        | "хвилин" | "хвилини" | "хвилину" | "хвилина" | "minuten" | "mn" | "minuto" | "minutos" | "minuut" => Some(1),
        _ => None,
    }
}

/// Words that turn a preceding number into a clock time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hw {
    /// Always a time: "15 Uhr", "о 15 годині".
    Strong,
    /// A time after a preposition ("в 3 часа", "à 15 heures", "om 3 uur"),
    /// otherwise a duration ("2 часа", "2 heures") unless the hour is 13+.
    Prep,
}

fn hour_word(s: &str) -> Option<Hw> {
    match s {
        "uhr" | "годині" => Some(Hw::Strong),
        "час" | "часа" | "часов" | "uur" | "h" | "heure" | "heures" | "hora" | "horas" | "год" => Some(Hw::Prep),
        _ => None,
    }
}

/// French / Dutch / German compact clock: "15h", "15h30", "9u", "15u30", "15uhr".
/// Returns (hour, minute, has minutes, glued unit is unambiguous).
fn hclock(a: &str) -> Option<(u32, u32, bool, bool)> {
    let b = a.as_bytes();
    let mut k = 0;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k > 2 {
        return None;
    }
    let h: u32 = a[..k].parse().ok()?;
    let rest = &a[k..];
    let (unit, tail) = lead_alpha(rest);
    let strong = match unit {
        "h" | "u" => false,
        "uhr" | "uur" => true,
        _ => return None,
    };
    let m = match tail {
        "" => None,
        t if t.len() == 2 && t.bytes().all(|c| c.is_ascii_digit()) && !strong => Some(t.parse().ok()?),
        _ => return None,
    };
    Some((h, m.unwrap_or(0), m.is_some(), strong))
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
        "january" | "jan" | "январь" | "января" | "янв" | "січня" | "січень" | "januar" | "jänner" | "janvier" | "janv"
        | "enero" | "ene" | "januari" => 1,
        "february" | "feb" | "февраль" | "февраля" | "фев" | "февр" | "лютого" | "лютий" | "februar" | "février"
        | "fevrier" | "févr" | "fevr" | "febrero" | "februari" => 2,
        "march" | "mar" | "март" | "марта" | "мар" | "березня" | "березень" | "märz" | "maerz" | "mär" | "mars"
        | "marzo" | "maart" | "mrt" => 3,
        "april" | "apr" | "апрель" | "апреля" | "апр" | "квітня" | "квітень" | "avril" | "avr" | "abril" | "abr" => 4,
        "may" | "май" | "мая" | "травня" | "травень" | "mai" | "mayo" | "mei" => 5,
        "june" | "jun" | "июнь" | "июня" | "июн" | "червня" | "червень" | "juni" | "juin" | "junio" => 6,
        "july" | "jul" | "июль" | "июля" | "июл" | "липня" | "липень" | "juli" | "juillet" | "juil" | "julio" => 7,
        "august" | "aug" | "август" | "августа" | "авг" | "серпня" | "серпень" | "août" | "aout" | "agosto"
        | "augustus" => 8,
        "september" | "sep" | "sept" | "сентябрь" | "сентября" | "сен" | "сент" | "вересня" | "вересень"
        | "septembre" | "septiembre" | "setiembre" => 9,
        "october" | "oct" | "октябрь" | "октября" | "окт" | "жовтня" | "жовтень" | "oktober" | "okt" | "octobre"
        | "octubre" => 10,
        "november" | "nov" | "ноябрь" | "ноября" | "ноя" | "нояб" | "листопада" | "листопад" | "novembre"
        | "noviembre" => 11,
        "december" | "dec" | "декабрь" | "декабря" | "дек" | "грудня" | "грудень" | "dezember" | "dez" | "décembre"
        | "decembre" | "déc" | "diciembre" | "dic" => 12,
        _ => return None,
    })
}

/// Month names that may come before the day ("nov 12", "ноябрь 12").
fn month_first_ok(s: &str) -> bool {
    matches!(
        s,
        "january" | "jan" | "february" | "feb" | "march" | "mar" | "april" | "apr" | "may" | "june" | "jun" | "july"
            | "jul" | "august" | "aug" | "september" | "sep" | "sept" | "october" | "oct" | "november" | "nov"
            | "december" | "dec"
    ) || (!s.is_ascii() && s.chars().all(|c| ('\u{400}'..='\u{4ff}').contains(&c)))
}

/// Singular weekday forms (all cases that make sense after a preposition).
/// Two-letter German / Dutch abbreviations ("do", "so", "di") are left out on
/// purpose: they are everyday English words.
fn weekday_of(s: &str) -> Option<Weekday> {
    Some(match s {
        "monday" | "mon" | "понедельник" | "понедельника" | "понедельнику" | "пн" | "пнд" | "понеділок" | "понеділка"
        | "понеділку" | "montag" | "lundi" | "lunes" | "maandag" => Weekday::Mon,
        "tuesday" | "tue" | "tues" | "вторник" | "вторника" | "вторнику" | "вт" | "вівторок" | "вівторка" | "вівторку"
        | "dienstag" | "mardi" | "martes" | "dinsdag" => Weekday::Tue,
        "wednesday" | "wed" | "среда" | "среду" | "среды" | "среде" | "ср" | "середа" | "середу" | "середи" | "середі"
        | "mittwoch" | "mercredi" | "miércoles" | "miercoles" | "woensdag" => Weekday::Wed,
        "thursday" | "thu" | "thur" | "thurs" | "четверг" | "четверга" | "четвергу" | "чт" | "четвер" | "donnerstag"
        | "jeudi" | "jueves" | "donderdag" => Weekday::Thu,
        "friday" | "fri" | "пятница" | "пятницу" | "пятницы" | "пятнице" | "пт" | "п'ятниця" | "п'ятницю" | "п'ятниці"
        | "freitag" | "vendredi" | "viernes" | "vrijdag" => Weekday::Fri,
        "saturday" | "sat" | "суббота" | "субботу" | "субботы" | "субботе" | "сб" | "субота" | "суботу" | "суботи"
        | "суботі" | "samstag" | "sonnabend" | "samedi" | "sábado" | "sabado" | "zaterdag" => Weekday::Sat,
        "sunday" | "sun" | "воскресенье" | "воскресенья" | "воскресенью" | "вс" | "неділя" | "неділю" | "неділі" | "нд"
        | "sonntag" | "dimanche" | "domingo" | "zondag" => Weekday::Sun,
        _ => return None,
    })
}

/// Plural / adverbial forms meaning "on Xs" ("mondays", "(по) понедельникам", "montags").
fn weekday_plural(s: &str) -> Option<Weekday> {
    Some(match s {
        "mondays" | "понедельникам" | "понеділках" | "montags" | "maandags" => Weekday::Mon,
        "tuesdays" | "вторникам" | "вівторках" | "dienstags" | "dinsdags" => Weekday::Tue,
        "wednesdays" | "средам" | "середах" | "mittwochs" | "woensdags" => Weekday::Wed,
        "thursdays" | "четвергам" | "четвергах" | "donnerstags" | "donderdags" => Weekday::Thu,
        "fridays" | "пятницам" | "п'ятницях" | "freitags" | "vrijdags" => Weekday::Fri,
        "saturdays" | "субботам" | "суботах" | "samstags" | "zaterdags" => Weekday::Sat,
        "sundays" | "воскресеньям" | "неділях" | "sonntags" | "zondags" => Weekday::Sun,
        _ => return None,
    })
}

/// Weekdays after a plural article: "los lunes", "tous les lundis".
fn weekday_after_les(s: &str) -> Option<Weekday> {
    Some(match s {
        "lundis" | "lunes" => Weekday::Mon,
        "mardis" | "martes" => Weekday::Tue,
        "mercredis" | "miércoles" | "miercoles" => Weekday::Wed,
        "jeudis" | "jueves" => Weekday::Thu,
        "vendredis" | "viernes" => Weekday::Fri,
        "samedis" | "sábados" | "sabados" => Weekday::Sat,
        "dimanches" | "domingos" => Weekday::Sun,
        _ => return None,
    })
}

/// Ukrainian "every <weekday>" adverbs: "щопонеділка", "щоп'ятниці".
fn uk_every_weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "щопонеділка" => Weekday::Mon,
        "щовівторка" => Weekday::Tue,
        "щосереди" => Weekday::Wed,
        "щочетверга" => Weekday::Thu,
        "щоп'ятниці" => Weekday::Fri,
        "щосуботи" => Weekday::Sat,
        "щонеділі" => Weekday::Sun,
        _ => return None,
    })
}

/// "next"-style (true) or "this"-style (false) modifiers before a weekday.
fn weekday_modifier(s: &str) -> Option<bool> {
    match s {
        "next" | "следующий" | "следующую" | "следующее" | "следующая" | "след" | "наступний" | "наступного" | "наступну"
        | "наступної" | "наступна" | "наступне" | "nächsten" | "nächster" | "nächste" | "nächstes" | "próximo" | "próxima"
        | "proximo" | "proxima" | "volgende" => Some(true),
        "this" | "coming" | "этот" | "эту" | "это" | "эта" | "ближайший" | "ближайшую" | "ближайшее" | "ближайшая" | "цей"
        | "цього" | "цю" | "цієї" | "це" | "найближчий" | "найближчого" | "найближчу" | "найближчої" | "diesen"
        | "dieser" | "diese" | "kommenden" | "kommender" | "kommende" | "ce" | "este" | "esta" | "komende"
        | "aanstaande" | "deze" => Some(false),
        _ => None,
    }
}

/// "next" placed after the weekday: "lundi prochain", "lunes próximo".
fn post_next(s: &str) -> bool {
    matches!(s, "prochain" | "prochaine" | "próximo" | "próxima" | "proximo" | "proxima")
}

fn category_of(s: &str) -> Option<Category> {
    Some(match s {
        "work" | "работа" | "робота" | "arbeit" | "job" | "travail" | "boulot" | "trabajo" | "werk" => Category::Work,
        "personal" | "личное" | "особисте" | "приватне" | "persönlich" | "persoenlich" | "privat"
        | "personnel" | "perso" | "privé" | "prive" | "persoonlijk" => Category::Personal,
        "focus" | "фокус" | "fokus" | "concentration" | "enfoque" | "foco" | "concentración" => Category::Focus,
        "health" | "sport" | "здоровье" | "спорт" | "здоров'я" | "gesundheit" | "santé" | "sante" | "salud"
        | "deporte" | "gezondheid" => Category::Health,
        "social" | "friends" | "встреча" | "друзья" | "друзі" | "зустріч" | "sozial" | "freunde" | "amis" | "amigos"
        | "sociaal" | "vrienden" => Category::Social,
        "other" | "другое" | "інше" | "sonstiges" | "andere" | "autre" | "autres" | "otro" | "otros" | "overig"
        | "overige" | "anders" => Category::Other,
        _ => return None,
    })
}

/// Priority hashtags: "#high", "#urgent", "#важно", "#p2", "#niedrig".
fn prio_tag(s: &str) -> Option<Priority> {
    Some(match s {
        "high" | "urgent" | "important" | "asap" | "p1" | "важно" | "срочно" | "высокий" | "терміново" | "важливо"
        | "високий" | "hoch" | "dringend" | "wichtig" | "haute" | "haut" | "urgente" | "importante" | "alta" | "alto"
        | "hoog" | "belangrijk" => Priority::High,
        "medium" | "med" | "mid" | "p2" | "средний" | "середній" | "mittel" | "moyenne" | "moyen" | "media" | "medio"
        | "gemiddeld" | "midden" => Priority::Medium,
        "low" | "p3" | "низкий" | "низький" | "niedrig" | "basse" | "bas" | "baja" | "bajo" | "laag" => Priority::Low,
        _ => return None,
    })
}

/// How a priority word in the text is treated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pw {
    /// Removed wherever it is: "срочно", "asap", "dringend".
    Adverb,
    /// Removed at the start or the end of the title only: "важно: купить
    /// билеты", "Steuer wichtig". In the middle it is an ordinary word
    /// ("Обсудить, что важно для клиента", "Was wichtig ist").
    Edge,
    /// Removed only at the end ("Call mom urgent", "réunion importante"); at
    /// the start it sets the priority but stays ("Important meeting").
    Adjective,
}

fn prio_word(s: &str) -> Option<Pw> {
    match s {
        "asap" | "срочно" | "терміново" | "dringend" => Some(Pw::Adverb),
        "важно" | "важливо" | "wichtig" => Some(Pw::Edge),
        "urgent" | "important" | "urgente" | "importante" | "belangrijk" => Some(Pw::Adjective),
        _ => None,
    }
}

/// The stronger of two priorities (independent of the enum's derive list).
fn prio_max(a: Priority, b: Priority) -> Priority {
    let rank = |p: Priority| match p {
        Priority::None => 0,
        Priority::Low => 1,
        Priority::Medium => 2,
        Priority::High => 3,
    };
    if rank(b) > rank(a) {
        b
    } else {
        a
    }
}

/// Units and counted nouns after a number: "в 5 км", "в 2 раза", "à 5 personnes".
fn measure_word(s: &str) -> bool {
    matches!(
        s,
        "km" | "kms" | "kg" | "kgs" | "lb" | "lbs" | "mi" | "mile" | "miles" | "meters" | "metres" | "percent"
            | "people" | "persons" | "guests" | "км" | "кг" | "раз" | "раза" | "разів" | "рази" | "процентов"
            | "процента" | "відсотків" | "этаж" | "этаже" | "поверсі" | "классе" | "класі" | "рублей" | "руб"
            | "гривень" | "грн" | "штук" | "шт" | "человек" | "людей" | "осіб" | "prozent" | "personen" | "leute"
            | "stück" | "euro" | "euros" | "personnes" | "personas" | "procent"
    )
}

/// Nouns that are followed by a span of numbers rather than hours.
fn item_noun(s: &str) -> bool {
    matches!(
        s,
        "page" | "pages" | "pp" | "p" | "chapter" | "chapters" | "ch" | "lesson" | "lessons" | "exercise" | "exercises"
            | "ex" | "task" | "tasks" | "item" | "items" | "row" | "rows" | "line" | "lines" | "verse" | "verses"
            | "episode" | "episodes" | "ep" | "eps" | "slide" | "slides" | "question" | "questions" | "level"
            | "levels" | "step" | "steps" | "units" | "unit" | "стр" | "страницы" | "страниц" | "главы" | "глава"
            | "задачи" | "задания" | "упражнения" | "уроки" | "серии" | "сторінки" | "розділи" | "вправи" | "seite"
            | "seiten" | "kapitel" | "aufgaben" | "übungen" | "folgen" | "chapitres" | "chapitre" | "exercices"
            | "épisodes" | "página" | "páginas" | "capítulos" | "capítulo" | "ejercicios" | "pagina's" | "paginas"
            | "hoofdstuk" | "hoofdstukken" | "opdrachten" | "afleveringen"
    )
}

/// Words before a count of days ("на 3 дня", "за 2 дня", "через 3 дня").
fn days_prep(s: &str) -> bool {
    matches!(s, "на" | "за" | "через")
}

fn is_negation(s: &str) -> bool {
    matches!(s, "not" | "no" | "не" | "ні" | "nicht" | "pas" | "niet")
}

/// Single-word relative days (without context checks).
fn rel_day(s: &str) -> Option<i64> {
    Some(match s {
        "today" | "сегодня" | "сьогодні" | "heute" | "aujourd'hui" | "aujourdhui" | "hoy" | "vandaag" => 0,
        "tomorrow" | "tmr" | "tmrw" | "tomorow" | "tommorow" | "завтра" | "morgen" | "demain" | "mañana" | "manana" => 1,
        "yesterday" | "вчера" | "вчора" | "учора" | "gestern" | "ayer" | "gisteren" => -1,
        "послезавтра" | "післязавтра" | "übermorgen" | "uebermorgen" | "overmorgen" => 2,
        "позавчера" | "позавчора" | "vorgestern" | "anteayer" | "eergisteren" => -2,
        _ => return None,
    })
}

/// Dutch one-word "today/tomorrow + part of day": "vanavond", "morgenochtend".
fn nl_day_pod(s: &str) -> Option<(i64, Pod)> {
    Some(match s {
        "vanochtend" | "vanmorgen" => (0, Pod::Morning),
        "vanmiddag" => (0, Pod::Afternoon),
        "vanavond" | "vannacht" => (0, Pod::Tonight),
        "morgenochtend" | "morgenvroeg" => (1, Pod::Morning),
        "morgenmiddag" => (1, Pod::Afternoon),
        "morgenavond" => (1, Pod::Evening),
        _ => return None,
    })
}

/// Part-of-day nouns ("tomorrow morning", "demain soir", "morgen früh", "por la tarde").
fn pod_noun(s: &str) -> Option<Pod> {
    Some(match s {
        "morning" | "früh" | "morgen" | "vormittag" | "matin" | "matinée" | "mañana" | "manana" | "ochtend" => {
            Pod::Morning
        }
        "mittag" => Pod::Day,
        "afternoon" | "nachmittag" | "tarde" | "middag" => Pod::Afternoon,
        "evening" | "abend" | "soir" | "soirée" | "avond" => Pod::Evening,
        "night" | "tonight" | "nacht" | "nuit" | "noche" => Pod::Tonight,
        _ => return None,
    })
}

/// Part-of-day adverbs that stand on their own ("вечером", "ввечері", "abends").
fn pod_adverb(s: &str) -> Option<Pod> {
    Some(match s {
        "утром" | "вранці" | "зранку" | "morgens" | "vormittags" => Pod::Morning,
        "днем" | "вдень" | "удень" | "mittags" => Pod::Day,
        "nachmittags" => Pod::Afternoon,
        "вечером" | "ввечері" | "увечері" | "abends" => Pod::Evening,
        "ночью" | "вночі" | "уночі" | "nachts" => Pod::Night,
        _ => return None,
    })
}

/// Dutch "'s ochtends", "'s avonds" (the word after "'s").
fn nl_s_pod(s: &str) -> Option<Pod> {
    Some(match s {
        "ochtends" | "morgens" => Pod::Morning,
        "middags" => Pod::Afternoon,
        "avonds" => Pod::Evening,
        "nachts" => Pod::Night,
        _ => return None,
    })
}

/// Words that may follow a bare hour after a strict preposition without
/// making it doubtful ("à 5 demain", "о 15 у понеділок").
fn temporal_word(s: &str) -> bool {
    rel_day(s).is_some()
        || nl_day_pod(s).is_some()
        || weekday_of(s).is_some()
        || weekday_modifier(s).is_some()
        || month_of(s).is_some()
        || pod_noun(s).is_some()
        || pod_adverb(s).is_some()
        || hour_word(s).is_some()
        || DATE_PREPS.contains(&s)
        || DUR_PREPS.contains(&s)
        || matches!(s, "this" | "next" | "every" | "each" | "in")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unit {
    Day,
    Week,
    Month,
    Year,
}

/// Unit words after a count in "in 3 days", "через 2 недели", "dans 3 jours" ...
fn in_unit(s: &str) -> Option<Unit> {
    Some(match s {
        "day" | "days" | "день" | "дня" | "дней" | "сутки" | "дні" | "днів" | "tag" | "tage" | "tagen" | "jour" | "jours"
        | "día" | "días" | "dia" | "dias" | "dag" | "dagen" => Unit::Day,
        "week" | "weeks" | "неделю" | "недели" | "недель" | "неделя" | "тиждень" | "тижні" | "тижнів" | "woche"
        | "wochen" | "semaine" | "semaines" | "semana" | "semanas" | "weken" => Unit::Week,
        "month" | "months" | "месяц" | "месяца" | "месяцев" | "місяць" | "місяці" | "місяців" | "monat" | "monate"
        | "monaten" | "mois" | "mes" | "meses" | "maand" | "maanden" => Unit::Month,
        "year" | "years" | "год" | "года" | "лет" | "рік" | "роки" | "років" | "jahr" | "jahre" | "jahren" | "an" | "ans"
        | "année" | "années" | "año" | "años" | "jaar" | "jaren" => Unit::Year,
        _ => return None,
    })
}

/// Units after "next" ("next week", "nächste Woche", "la semaine prochaine").
fn next_unit_word(s: &str) -> Option<Unit> {
    let s = s.strip_prefix("l'").unwrap_or(s);
    Some(match s {
        "week" | "неделе" | "тижня" | "тиждень" | "тижні" | "woche" | "semaine" | "semana" => Unit::Week,
        "month" | "месяце" | "місяця" | "місяць" | "місяці" | "monat" | "mois" | "mes" | "maand" => Unit::Month,
        "year" | "году" | "року" | "рік" | "році" | "jahr" | "année" | "an" | "año" | "jaar" => Unit::Year,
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
        .or_else(|| s.strip_suffix("er"))
        .or_else(|| s.strip_suffix("e"))
        .or_else(|| s.strip_suffix("º"))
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

/// One-word meridiem after an hour: Russian / Ukrainian "утра", "вечора",
/// German "morgens", "abends".
fn ru_mer(s: &str) -> Option<Mer> {
    match s {
        "утра" | "ранку" | "morgens" | "früh" | "vormittags" => Some(Mer::Am),
        "дня" => Some(Mer::Day),
        "nachmittags" => Some(Mer::Pm),
        "вечера" | "вечора" | "abends" => Some(Mer::Evening),
        "ночи" | "ночі" | "nachts" => Some(Mer::Night),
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
            // "3-5" is the afternoon, but "von 6 bis 14 Uhr" / "van 7 tot 15" end on a
            // 24-hour clock, so the start is the morning.
            let day_end = t2.raw > 12 && v(t1.raw, t1.m) < v(t2.raw, t2.m);
            let h1 = if !t1.minutes && !day_end && (1..=7).contains(&t1.raw) { t1.raw + 12 } else { t1.raw };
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
    /// Priority marker ("!!", "p1", "urgent").
    Prio,
    /// "all day", "весь день", "ganztägig" …
    AllDay,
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
    /// The date came from a bare weekday, so an explicit date may still replace
    /// it ("Montag, 16. November", "Monday, Nov 16").
    wd_date: bool,
    prio: Priority,
    /// "all day" was said outright.
    all_day: bool,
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

    /// A number glued to a slash ("3/12", "1/2") is a date or a fraction, never an hour.
    fn after_slash(&self, i: usize) -> bool {
        let slash = |k: usize| self.toks.get(k).is_some_and(|t| matches!(t.low.as_str(), "/" | "\\"));
        (i > 0 && slash(i - 1) && self.adj(i - 1, i)) || (slash(i + 1) && self.adj(i, i + 1))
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
            // "Photo op tomorrow", "Concrete pour tomorrow": a Dutch / French
            // preposition is only absorbed before a non-English date word.
            let foreign = FOREIGN_DATE_PREPS.contains(&p) && en_date_word(&self.toks[i].low);
            if preps.contains(&p) && !foreign {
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
        let matchers: [Matcher<'t>; 10] = [
            P::m_cat,
            P::m_allday,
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

    /// Marks the `n` tokens right before `i` as absorbed prepositions.
    fn absorb_n(&mut self, i: usize, n: usize) {
        for k in 1..=n.min(i) {
            self.used[i - k] = Some(Mk::Prep);
        }
    }

    /// The preposition in front of a time at `i`: (word, token count).
    /// Spanish "a las" / "a la" / "desde las" count as one preposition.
    fn time_prep(&self, i: usize, preps: &[&str]) -> Option<(&'t str, usize)> {
        let p = self.prev(i)?;
        if matches!(p, "las" | "la") {
            let q = if i >= 2 { self.tok(i - 2) } else { None }?;
            return matches!(q, "a" | "sobre" | "hacia" | "desde" | "hasta" | "de" | "entre" | "para").then_some((q, 2));
        }
        preps.contains(&p).then_some((p, 1))
    }

    /// After a bare hour that follows a strict preposition ("о", "à", "de") the
    /// next token must not be an ordinary word: "о 5 задачах" and "à 5 personnes"
    /// stay in the title, "о 15" and "à 5 demain" are times.
    ///
    /// Also accepted: the preposition opens the input ("о 15 нарада", "de 10 a 12
    /// clase") or follows a date ("у п'ятницю о 10 футбол").
    fn strict_ok(&self, i: usize, plen: usize, j: usize) -> bool {
        let p = i.saturating_sub(plen);
        if p == 0 || (p > 0 && matches!(self.used[p - 1], Some(Mk::Date | Mk::Repeat | Mk::Pod))) {
            return true;
        }
        match self.toks.get(j) {
            None => true,
            Some(t) if t.kind != Tk::Word || !self.free(j) => true,
            Some(t) => temporal_word(&t.low),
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

    /// "all day", "весь день", "цілий день", "ganztägig", "den ganzen Tag", "toute la journée",
    /// "todo el día", "de hele dag": an all-day event; the words leave the title.
    fn m_allday(&mut self, i: usize) -> Option<usize> {
        let a = self.w(i)?;
        let b = self.w(i + 1);
        let c = self.w(i + 2);
        let len = match a {
            "allday" | "ganztägig" | "ganztaegig" | "ganztags" => 1,
            "all" if self.dash(i + 1) && self.w(i + 2) == Some("day") => 3,
            "all" | "whole" if b == Some("day") => 2,
            "the" if b == Some("whole") && c == Some("day") => 3,
            "весь" | "целый" | "цілий" | "увесь" if b == Some("день") => 2,
            "den" if b == Some("ganzen") && c == Some("tag") => 3,
            "toute" if b == Some("la") && matches!(c, Some("journée" | "journee")) => 3,
            "todo" if b == Some("el") && matches!(c, Some("día" | "dia")) => 3,
            "de" if b == Some("hele") && c == Some("dag") => 3,
            "hele" if b == Some("dag") => 2,
            _ => return None,
        };
        self.all_day = true;
        self.mark(i, len, Mk::AllDay);
        // "на весь день", "for the whole day", "für den ganzen Tag", "pour toute la journée",
        // "durante todo el día", "voor de hele dag".
        self.absorb(i, &["на", "for", "für", "fuer", "pour", "durant", "durante", "voor"]);
        Some(len)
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
            self.absorb(i, &["on", "from", "с", "со", "von", "du", "de", "van", "з", "із", "від"]);
            return Some(len);
        }
        let two = |x: Option<&str>| matches!(x, Some("2" | "two" | "две" | "два" | "дві" | "zwei" | "deux" | "dos" | "twee"));
        let (rep, len, wd) = match a {
            "daily" | "everyday" | "ежедневно" | "щодня" | "täglich" | "taeglich" | "quotidien" | "quotidiennement"
            | "diariamente" | "dagelijks" => (Daily, 1, None),
            "weekdays" | "workdays" | "werktags" | "doordeweeks" => (Weekdays, 1, None),
            "weekly" | "еженедельно" | "щотижня" | "wöchentlich" | "woechentlich" | "hebdomadaire" | "semanal"
            | "semanalmente" | "wekelijks" => (Weekly, 1, None),
            "biweekly" | "fortnightly" | "zweiwöchentlich" | "tweewekelijks" => (Biweekly, 1, None),
            "monthly" | "ежемесячно" | "щомісяця" | "monatlich" | "mensuel" | "mensuelle" | "mensuellement" | "mensual"
            | "mensualmente" | "maandelijks" => (Monthly, 1, None),
            "yearly" | "annually" | "ежегодно" | "щороку" | "jährlich" | "jaehrlich" | "annuel" | "annuelle"
            | "annuellement" | "anual" | "anualmente" | "jaarlijks" => (Yearly, 1, None),
            "every" | "each" | "каждый" | "каждую" | "каждое" | "каждые" | "кожен" | "кожний" | "кожного" | "кожну"
            | "кожної" | "кожне" | "кожні" | "jeden" | "jede" | "jedes" | "jedem" | "chaque" | "cada" | "elke" | "elk"
            | "iedere" | "ieder" => {
                let (r, l, wd) = every_tail(b?, c)?;
                (r, l + 1, wd)
            }
            // tous les jours / toutes les semaines / tous les lundis / toutes les deux semaines
            "tous" | "toutes" if b == Some("les") => match (c?, d) {
                ("jours", _) => (Daily, 3, None),
                ("semaines", _) => (Weekly, 3, None),
                ("mois", _) => (Monthly, 3, None),
                ("ans" | "années", _) => (Yearly, 3, None),
                (x, Some("semaines")) if two(Some(x)) => (Biweekly, 4, None),
                (x, _) => (Weekly, 3, Some(weekday_after_les(x)?)),
            },
            // todos los días / todas las semanas / todos los lunes
            "todos" | "todas" if matches!(b, Some("los" | "las")) => match c? {
                "días" | "dias" => (Daily, 3, None),
                "semanas" => (Weekly, 3, None),
                "meses" => (Monthly, 3, None),
                "años" => (Yearly, 3, None),
                x => (Weekly, 3, Some(weekday_after_les(x)?)),
            },
            // los lunes / les lundis
            "los" | "les" => (Weekly, 2, Some(weekday_after_les(b?)?)),
            "en" if b == Some("semaine") => (Weekdays, 2, None),
            "entre" if b == Some("semana") => (Weekdays, 2, None),
            "alle" if two(b) && c == Some("wochen") => (Biweekly, 3, None),
            "om" if b == Some("de") && two(c) && d == Some("weken") => (Biweekly, 4, None),
            "по" => match (b?, c) {
                ("будням" | "буднях", _) => (Weekdays, 2, None),
                ("рабочим", Some("дням")) | ("робочих", Some("днях")) => (Weekdays, 3, None),
                (x, _) => (Weekly, 2, Some(weekday_plural(x)?)),
            },
            "раз" if matches!(b, Some("в" | "на")) => match (c?, d) {
                ("день" | "сутки", _) => (Daily, 3, None),
                ("неделю" | "тиждень", _) => (Weekly, 3, None),
                ("месяц" | "місяць", _) => (Monthly, 3, None),
                ("год" | "рік", _) => (Yearly, 3, None),
                ("две" | "2" | "два", Some("недели" | "тижні")) => (Biweekly, 4, None),
                _ => return None,
            },
            x => match uk_every_weekday(x) {
                Some(wd) => (Weekly, 1, Some(wd)),
                None => (Weekly, 1, Some(weekday_plural(x)?)),
            },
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

    /// "mon-fri", "monday to friday", "пн–пт", "с понедельника по пятницу",
    /// "von Montag bis Freitag", "du lundi au vendredi", "de lunes a viernes".
    fn mon_to_fri(&self, i: usize, a: &str) -> Option<usize> {
        if weekday_of(a)? != Weekday::Mon {
            return None;
        }
        let sep = self.dash(i + 1)
            || matches!(
                self.w(i + 1),
                Some("to" | "through" | "thru" | "till" | "until" | "по" | "до" | "bis" | "au" | "à" | "a" | "tot" | "hasta")
            );
        (sep && weekday_of(self.w(i + 2)?)? == Weekday::Fri).then_some(3)
    }

    fn m_relative(&mut self, i: usize) -> Option<usize> {
        let a = self.w(i)?;
        if matches!(a, "in" | "через" | "dans" | "en" | "over" | "dentro") {
            return self.m_in(i);
        }
        if self.date.is_some() {
            return None;
        }
        let b = self.w(i + 1);
        let c = self.w(i + 2);
        let t = self.today;
        let (date, len, pod) = if let Some((n, pod)) = nl_day_pod(a) {
            (add_days(t, n), 1, Some(pod))
        } else if a == "tonight" {
            (Some(t), 1, Some(Pod::Tonight))
        } else if a == "day" && b == Some("after") && c == Some("tomorrow") {
            (add_days(t, 2), 3, None)
        } else if a == "pasado" && matches!(b, Some("mañana" | "manana")) {
            (add_days(t, 2), 2, None)
        } else if a == "après" && self.dash(i + 1) && c == Some("demain") {
            (add_days(t, 2), 3, None)
        } else if a == "avant" && self.dash(i + 1) && c == Some("hier") {
            (add_days(t, -2), 3, None)
        } else if let Some(n) = rel_day(a).filter(|_| self.rel_ok(i, a)) {
            (add_days(t, n), 1, None)
        } else if let Some((u, l)) = self.next_unit(i) {
            match u {
                Unit::Week => match self.week_weekday(i + l, WEEK_WD_PREPS) {
                    Some((wd, l2)) => (weekday_next_week(t, wd), l + l2, None),
                    None => (next_monday(t), l, None),
                },
                Unit::Month => (first_next_month(t), l, None),
                Unit::Year => (NaiveDate::from_ymd_opt(t.year() + 1, 1, 1), l, None),
                Unit::Day => return None,
            }
        } else {
            return None;
        };
        self.date = Some(date?);
        if pod.is_some() && self.pod.is_none() {
            self.pod = pod;
        }
        self.mark(i, len, Mk::Date);
        self.absorb(i, DATE_PREPS);
        Some(len)
    }

    /// German "morgen" and Spanish "mañana" also mean "morning": not after an
    /// article ("am Morgen", "la mañana") or another day word ("heute Morgen").
    fn rel_ok(&self, i: usize, a: &str) -> bool {
        let prev = if i > 0 { Some(self.toks[i - 1].low.as_str()) } else { None };
        match a {
            "morgen" => !matches!(
                prev,
                Some("am" | "jeden" | "guten" | "heute" | "gestern" | "den" | "der" | "diesen" | "jedem" | "vom" | "einen")
            ),
            "mañana" | "manana" => {
                !matches!(prev, Some("la" | "por" | "esta" | "cada" | "de" | "toda" | "en" | "las" | "una"))
            }
            _ => true,
        }
    }

    /// "next week" style phrases at `j`: "next week", "на следующей неделе"
    /// (from "следующей"), "nächste Woche", "la semaine prochaine" (from
    /// "semaine"), "la semana que viene", "volgende maand", "наступного року".
    fn next_unit(&self, j: usize) -> Option<(Unit, usize)> {
        let a = self.w(j)?;
        let b = self.w(j + 1);
        let pre = matches!(
            a,
            "next"
                | "следующей"
                | "следующем"
                | "следующий"
                | "наступного"
                | "наступний"
                | "наступному"
                | "наступної"
                | "nächste"
                | "nächster"
                | "nächsten"
                | "nächstes"
                | "kommende"
                | "kommenden"
                | "prochaine"
                | "prochain"
                | "próxima"
                | "próximo"
                | "proxima"
                | "proximo"
                | "volgende"
                | "volgend"
                | "komende"
        );
        if pre {
            return Some((next_unit_word(b?)?, 2));
        }
        let u = next_unit_word(a)?;
        if post_next(b?) {
            return Some((u, 2));
        }
        (b == Some("que") && self.w(j + 2) == Some("viene")).then_some((u, 3))
    }

    /// An optional preposition plus a plain weekday at `j` ("on tuesday", "в пятницу").
    fn week_weekday(&self, j: usize, preps: &[&str]) -> Option<(Weekday, usize)> {
        let skip = usize::from(self.w(j).is_some_and(|x| preps.contains(&x)));
        let wd = weekday_of(self.w(j + skip)?)?;
        Some((wd, skip + 1))
    }

    /// "next week" / "на следующей неделе" / "nächste Woche" right at `j`: its token count.
    fn next_week_at(&self, j: usize) -> Option<usize> {
        // "на следующей неделе", "de la semaine prochaine", "in der nächsten Woche"
        let mut skip = usize::from(matches!(self.w(j), Some("на" | "in" | "у" | "в" | "de" | "op")));
        if matches!(self.w(j + skip), Some("la" | "el" | "der" | "the")) {
            skip += 1;
        }
        match self.next_unit(j + skip) {
            Some((Unit::Week, l)) => Some(skip + l),
            _ => None,
        }
    }

    /// "in 3 days", "in a week", "через 2 недели", "через неделю", "in 3 Tagen",
    /// "dans 3 jours", "en 3 días", "dentro de 3 días", "over 3 dagen", "через 3 дні".
    /// Relative *times* ("in 2 hours", "через час") are left in the title untouched.
    fn m_in(&mut self, i: usize) -> Option<usize> {
        let p = self.w(i)?;
        let ru = p == "через";
        let over = p == "over";
        let mut j = i + 1;
        if p == "dentro" {
            if self.w(j) != Some("de") {
                return None;
            }
            j += 1;
        }
        let next = self.w(j)?;
        if !over && parse_dur_word(next).is_some() {
            self.mark(i, j + 1 - i, Mk::Keep);
            return Some(j + 1 - i);
        }
        let n = if let Some(n) = count_word(next) {
            j += 1;
            n
        } else if p == "in" && (next == "a" || next == "an") {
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
        let u = match in_unit(unit) {
            // English "over 3 days" is a span, not a date: only Dutch units count.
            Some(_)
                if over
                    && !(matches!(unit, "dag" | "dagen" | "weken" | "maand" | "maanden" | "jaar" | "jaren")
                        || (unit == "week" && matches!(next, "een" | "één" | "1"))) =>
            {
                return None
            }
            Some(u) => u,
            None => {
                if dur_unit(unit).is_some() && (!over || matches!(unit, "uur" | "minuten" | "minuut")) {
                    self.mark(i, len, Mk::Keep);
                    return Some(len);
                }
                return None;
            }
        };
        let date = match u {
            Unit::Day => add_days(t, n as i64),
            Unit::Week => add_days(t, 7 * n as i64),
            Unit::Month => t.checked_add_months(Months::new(n)),
            Unit::Year => t.checked_add_months(Months::new(n.saturating_mul(12))),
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
        if a == "mardi" && self.w(i + 1) == Some("gras") {
            return None;
        }
        let (mut next, mut len, wd) = match weekday_modifier(a) {
            Some(nx) => (nx, 2, weekday_of(self.w(i + 1)?)?),
            None => (false, 1, weekday_of(a)?),
        };
        // "lundi prochain", "lunes próximo", "el lunes que viene"
        if !next {
            if self.w(i + len).is_some_and(post_next) {
                next = true;
                len += 1;
            } else if self.w(i + len) == Some("que") && self.w(i + len + 1) == Some("viene") {
                next = true;
                len += 2;
            }
        }
        let mut d = self.coming(wd);
        if next {
            d = add_days(d, 7)?;
        } else if let Some(l) = self.next_week_at(i + len) {
            // "tuesday next week", "в пятницу на следующей неделе", "Montag nächste Woche"
            d = weekday_next_week(self.today, wd)?;
            len += l;
        }
        self.date = Some(d);
        self.wd_date = !next && len == 1;
        self.mark(i, len, Mk::Date);
        self.absorb(i, DATE_PREPS);
        Some(len)
    }

    fn m_date(&mut self, i: usize) -> Option<usize> {
        let a = self.w(i)?;
        if self.date.is_some() {
            if !self.wd_date {
                return None;
            }
            let (date, len) = self.date_at(i, a)?;
            self.date = Some(date);
            self.wd_date = false;
            self.mark(i, len, Mk::Date);
            self.absorb_date_preps(i);
            return Some(len);
        }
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

    /// "on", "by" etc. before a date, also across an article: "on the 12th of november",
    /// "am 16. November", "le 16 novembre", "el 16 de noviembre".
    fn absorb_date_preps(&mut self, i: usize) {
        if self.prev(i).is_some_and(|p| ARTICLES.contains(&p)) {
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
        // "Dec 3, 2027", "16 de noviembre de 2027"
        if self.tok(j) == Some(",") || self.w(j) == Some("de") {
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
                    let after_time_prep = self.time_prep(i, TIME_PREPS).is_some();
                    let next_blocks = self
                        .w(i + 1)
                        .is_some_and(|x| ampm(x).is_some() || dur_unit(x).is_some() || hour_word(x).is_some())
                        || self.mer_phrase(i + 1).is_some()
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
        // 12 nov / 12th of november / 1 января [2027] / 16. November / 16 de noviembre de 2027
        if let Some(d) = day_num(a) {
            let mut j = i + 1;
            if self.tok(j) == Some(".") && self.adj(i, j) {
                j += 1;
            }
            if matches!(self.w(j), Some("of" | "de")) {
                j += 1;
            }
            let m = self.w(j).and_then(month_of)?;
            let j = self.skip_abbr_dot(j + 1);
            let (y, j) = self.year_at(j);
            return Some((self.ymd(y, m, d)?, j - i));
        }
        // nov 12 / November 12th / Dec 3, 2027. Month-first is an English (and
        // Russian) habit; "Bruno Mars 2 tickets" must not become March 2.
        if let Some(m) = month_of(a).filter(|_| month_first_ok(a)) {
            let j = self.skip_abbr_dot(i + 1);
            let d = day_num(self.w(j)?)?;
            let (y, j) = self.year_at(j + 1);
            return Some((self.ymd(y, m, d)?, j - i));
        }
        None
    }

    /// A part-of-day noun at `j` (also French "après-midi", written as three tokens).
    fn pod_noun_at(&self, j: usize) -> Option<(Pod, usize)> {
        let a = self.w(j)?;
        if matches!(a, "après" | "apres" | "l'après" | "l'apres") && self.dash(j + 1) && self.w(j + 2) == Some("midi") {
            return Some((Pod::Afternoon, 3));
        }
        Some((pod_noun(a.strip_prefix("l'").unwrap_or(a))?, 1))
    }

    fn m_pod(&mut self, i: usize) -> Option<usize> {
        if self.pod.is_some() {
            return None;
        }
        // Dutch "'s ochtends", "'s avonds"
        if self.tok(i) == Some("'") && self.w(i + 1) == Some("s") {
            let pod = nl_s_pod(self.w(i + 2)?)?;
            self.pod = Some(pod);
            self.mark(i, 3, Mk::Pod);
            return Some(3);
        }
        let a = self.w(i)?;
        let b = self.w(i + 1);
        let en = |s: &str| match s {
            "morning" => Some(Pod::Morning),
            "afternoon" => Some(Pod::Afternoon),
            "evening" => Some(Pod::Evening),
            "night" | "tonight" => Some(Pod::Tonight),
            _ => None,
        };
        let (pod, len) = if let Some(p) = pod_adverb(a) {
            (p, 1)
        } else {
            match a {
                "this" => (en(b?)?, 2),
                "in" if b == Some("the") => (en(self.w(i + 2)?)?, 3),
                // in der Nacht, in de avond
                "in" if matches!(b, Some("der" | "de")) => {
                    let (p, l) = self.pod_noun_at(i + 2)?;
                    (p, 2 + l)
                }
                // am Morgen, am Abend
                "am" if matches!(b, Some("morgen" | "vormittag" | "mittag" | "nachmittag" | "abend")) => {
                    (pod_noun(b?)?, 2)
                }
                // ce soir, cet après-midi, esta tarde, le matin, la noche
                "ce" | "cet" | "esta" | "este" | "le" | "la" => {
                    let (p, l) = self.pod_noun_at(i + 1)?;
                    (p, 1 + l)
                }
                // dans la soirée, por la mañana, en la tarde
                "dans" | "por" | "en" => {
                    let k = i + 1 + usize::from(matches!(b, Some("la" | "le")));
                    let (p, l) = self.pod_noun_at(k)?;
                    (p, k - i + l)
                }
                x if x.starts_with("l'") => self.pod_noun_at(i)?,
                _ if self.ctx(i) => self.pod_noun_at(i)?,
                _ => return None,
            }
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
            "noon" | "midday" | "полдень" | "mediodía" | "mediodia" | "опівдні" => return fixed(12, Mer::Pm),
            // "MIDI keyboard" is not lunch time: only "à midi", "demain midi".
            "midi" if allow_weak => return fixed(12, Mer::Pm),
            "midnight" | "полночь" | "minuit" | "medianoche" | "mitternacht" | "middernacht" | "опівночі" => {
                return fixed(12, Mer::Am)
            }
            _ => {}
        }
        // "half past 5", "quarter to 9", "um halb 5"
        if let Some((raw, m, l)) = self.fraction_clock(i, a, prep || allow_weak) {
            let mut j = i + l;
            if self.w(j) == Some("uhr") {
                j += 1;
            }
            let mut mer = None;
            if let Some(mm) = self.w(j).and_then(ampm) {
                mer = Some(mm);
                j += 1;
            } else if let Some((mm, l2)) = self.dotted_mer(j).or_else(|| self.mer_phrase(j)) {
                mer = Some(mm);
                j += l2;
            }
            if let Some(mm) = mer {
                apply_mer(raw, mm)?;
            }
            // `minutes: false`, so a bare "halb 5" gets the usual afternoon guess (16:30).
            return Some(Tl { raw, m, minutes: false, mer, strong: true, len: j - i });
        }
        // "15h", "15h30", "9u30", "15uhr". Without a preposition or a date in front,
        // a small "2h" stays a duration.
        if let Some((h, mut m, mut has_m, glued)) = hclock(a) {
            let mut j = i + 1;
            // "à 8h et demie", "8h et quart"
            if !has_m && (prep || allow_weak) && self.w(j) == Some("et") {
                if let Some(add) = match self.w(j + 1) {
                    Some("demie") => Some(30),
                    Some("quart") => Some(15),
                    _ => None,
                } {
                    m = add;
                    has_m = true;
                    j += 2;
                }
            }
            let mut mer = None;
            if let Some((mm, l)) = self.mer_phrase(j) {
                mer = Some(mm);
                j += l;
            }
            let ok = prep || glued || mer.is_some() || h >= 13 || (has_m && h >= 6) || (allow_weak && h >= 6);
            if !ok || h > 24 || m > 59 {
                return None;
            }
            if let Some(mm) = mer {
                apply_mer(h, mm)?;
            }
            return Some(Tl { raw: h, m, minutes: has_m, mer, strong: true, len: j - i });
        }
        // Spanish "a la una" (one o'clock).
        let una = a == "una" && self.prev(i) == Some("la");
        let (raw, m0, sep, suffix) = if (a == "час" && prep) || una {
            (1, 0, None, "")
        } else if let Some(n) = self.word_hour(i, a) {
            (n, 0, None, "")
        } else {
            split_clock(a)?
        };
        let mut m = m0;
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
        let mer_next = self.w(j).is_some_and(|x| ampm(x).is_some() || hour_word(x) == Some(Hw::Strong))
            || self.dotted_mer(j).is_some();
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
                    Some("noon" | "midday" | "полдень" | "midi") => Some(Mer::Pm),
                    Some("midnight" | "полночь" | "minuit") => Some(Mer::Am),
                    _ => None,
                };
                if word.is_some() {
                    mer = word;
                    j += 1;
                }
            }
        }
        let mut ru_hour = false;
        let mut oclock = una;
        let mut extra_minutes = false;
        if mer.is_none() {
            match self.w(j) {
                Some(x) if a != "час" && hour_word(x).is_some() => {
                    // "15 Uhr", "о 15 годині" always; "в 3 часа", "à 3 heures" after a
                    // preposition; "15 heures" (13+) is never a duration.
                    if hour_word(x) == Some(Hw::Strong) || (13..=24).contains(&raw) {
                        oclock = true;
                    } else {
                        ru_hour = true;
                    }
                    j += 1;
                    // "15 Uhr 30", "15 h 30"
                    if sep.is_none() && matches!(x, "uhr" | "h" | "heure" | "heures" | "uur") {
                        if let Some(mm) = self.w(j).filter(|s| s.len() == 2).and_then(int).filter(|n| *n < 60) {
                            if !self.w(j + 1).is_some_and(|y| dur_unit(y).is_some()) {
                                m = mm;
                                extra_minutes = true;
                                j += 1;
                            }
                        }
                    }
                }
                Some("o'clock" | "oclock") => {
                    oclock = true;
                    j += 1;
                }
                _ => {}
            }
        }
        // "a las 8 y media", "à 8 heures et demie", "a las 5 y cuarto". The hour
        // keeps the usual afternoon guess ("a las 5 y media" = 17:30).
        let mut frac = false;
        if sep.is_none() && !extra_minutes && (prep || oclock) && matches!(self.w(j), Some("y" | "et")) {
            let add = match self.w(j + 1) {
                Some("media" | "demie") => Some(30),
                Some("cuarto" | "quart") => Some(15),
                _ => None,
            };
            if let Some(add) = add {
                m = add;
                frac = true;
                j += 2;
            }
        }
        if mer.is_none() {
            if let Some((mm, l)) = self.mer_phrase(j) {
                mer = Some(mm);
                j += l;
            }
        }
        let minutes = sep.is_some() || extra_minutes;
        let strong = minutes || mer.is_some() || oclock || (frac && !ru_hour);
        if !strong {
            if !allow_weak || (ru_hour && !prep) {
                return None;
            }
            // "в 5 км", "at 5 km pace", "в 10 %", "в 2 раза": a quantity, not an hour.
            let unit_next = self.w(j).is_some_and(|x| dur_unit(x).is_some() || month_of(x).is_some() || measure_word(x));
            if !ru_hour && (unit_next || self.tok(j) == Some("%")) {
                return None;
            }
        }
        if m > 59 || raw > 24 {
            return None;
        }
        // "дня" is both "p.m." and "days": "в 3 дня" is 15:00, but "Поездка на
        // 3 дня" and "Командировка 3 дня" are three days.
        if mer == Some(Mer::Day) && !minutes && (!(prep || allow_weak) || self.prev(i).is_some_and(days_prep)) {
            return None;
        }
        if let Some(mm) = mer {
            apply_mer(raw, mm)?;
        }
        Some(Tl { raw, m, minutes, mer, strong, len: j - i })
    }

    /// Clock times spelled with fractions: English "half past 5" (5:30),
    /// "quarter past 5" (5:15), "quarter to 5" (4:45) and German "halb 5"
    /// (4:30, only after a preposition or a date). Returns (hour, minute, tokens).
    ///
    /// Dutch "om half 3" (2:30) is left alone on purpose: English speakers read
    /// "half 3" as 3:30, and a wrong hour is worse than none.
    fn fraction_clock(&self, i: usize, a: &str, prep: bool) -> Option<(u32, u32, usize)> {
        let hour = |j: usize| -> Option<u32> {
            let w = self.w(j)?;
            int(w).or_else(|| count_word(w)).filter(|n| (1..=12).contains(n))
        };
        let before = |h: u32| if h == 1 { 12 } else { h - 1 };
        match (a, self.w(i + 1)) {
            ("half", Some("past")) => Some((hour(i + 2)?, 30, 3)),
            ("quarter", Some("past" | "after")) => Some((hour(i + 2)?, 15, 3)),
            ("quarter", Some("to" | "till")) => Some((before(hour(i + 2)?), 45, 3)),
            ("halb", _) if prep => Some((before(hour(i + 1)?), 30, 2)),
            _ => None,
        }
    }

    /// Meridiem phrases after an hour: "утра", "вечора", "abends", "de la tarde",
    /// "du soir", "de l'après-midi", "'s avonds".
    fn mer_phrase(&self, j: usize) -> Option<(Mer, usize)> {
        if self.tok(j) == Some("'") && self.w(j + 1) == Some("s") {
            let m = match self.w(j + 2)? {
                "ochtends" | "morgens" => Mer::Am,
                "middags" => Mer::Pm,
                "avonds" => Mer::Evening,
                "nachts" => Mer::Night,
                _ => return None,
            };
            return Some((m, 3));
        }
        let a = self.w(j)?;
        if let Some(m) = ru_mer(a) {
            return Some((m, 1));
        }
        match (a, self.w(j + 1)) {
            ("de", Some("la")) => {
                let m = match self.w(j + 2)? {
                    "mañana" | "manana" | "madrugada" => Mer::Am,
                    "tarde" => Mer::Pm,
                    "noche" => Mer::Night,
                    _ => return None,
                };
                Some((m, 3))
            }
            ("du", Some("matin")) => Some((Mer::Am, 2)),
            ("du", Some("soir")) => Some((Mer::Evening, 2)),
            ("de", Some("l'après" | "l'apres")) if self.dash(j + 2) && self.w(j + 3) == Some("midi") => Some((Mer::Pm, 4)),
            _ => None,
        }
    }

    /// A spelled-out hour ("два", "five", "drei") followed by a word that makes it a time:
    /// "в два часа дня", "в пять вечера", "five pm", "three o'clock", "um drei Uhr".
    fn word_hour(&self, i: usize, a: &str) -> Option<u32> {
        if a.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = count_word(a).filter(|n| (1..=12).contains(n))?;
        let hint = self
            .w(i + 1)
            .is_some_and(|next| matches!(next, "o'clock" | "oclock") || ampm(next).is_some() || hour_word(next).is_some())
            || self.mer_phrase(i + 1).is_some()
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
        if self.after_slash(i) {
            return None;
        }
        let (pw, plen) = self.time_prep(i, RANGE_PREPS).unwrap_or(("", 0));
        let prep = plen > 0;
        let between = BETWEEN.contains(&pw);
        let t1 = self.time_lit(i, true, true)?;
        let j = i + t1.len;
        let old_sep =
            self.dash(j) || matches!(self.w(j), Some("to" | "till" | "until" | "til" | "thru" | "through" | "до"));
        // "von 10 bis 12", "de 10h à 12h", "de 10 a 12", "desde las 10 hasta las 12", "van 10 tot 12"
        let new_sep = matches!(self.w(j), Some("bis" | "à" | "a" | "hasta" | "tot" | "jusqu'à" | "jusqu'a"));
        let and_sep = between && self.w(j).is_some_and(|x| AND.contains(&x));
        if !(old_sep || new_sep || and_sep) {
            return None;
        }
        let mut k = j + 1;
        if matches!(self.w(k), Some("las" | "la")) {
            k += 1;
        }
        let t2 = self.time_lit(k, true, true)?;
        // "Поездка на 2-3 дня" is a number of days ("дня" = "p.m." or "days").
        let day_mer = |t: &Tl| t.mer == Some(Mer::Day) && !t.minutes;
        if (day_mer(&t1) || day_mer(&t2)) && (!(prep || self.ctx(i)) || self.prev(i).is_some_and(days_prep)) {
            return None;
        }
        let strong = t1.strong || t2.strong;
        let bare_ok = old_sep
            && !strong
            && (6..=23).contains(&t1.raw)
            && (1..=24).contains(&t2.raw)
            && t2.raw != t1.raw;
        if !(prep || self.ctx(i) || strong || bare_ok) {
            return None;
        }
        // "Read pages 10 to 20", "Kapitel 10-12": a span of items, not hours.
        if !(prep || self.ctx(i) || strong) && self.prev(i).is_some_and(item_noun) {
            return None;
        }
        if new_sep && !(prep || strong) {
            return None;
        }
        // The one-letter "a" / "à" also joins ordinary words ("el 3/12 a las 6:45"):
        // without an opening "de" / "desde" the start itself must look like a time.
        if matches!(self.w(j), Some("a" | "à")) && !(prep || self.ctx(i) || t1.strong) {
            return None;
        }
        // "groupe de 3-4 personnes", "grupos de 3 a 4 personas", "Rent van 3-4 days"
        let doubtful = STRICT_PREPS.contains(&pw) || (t1.raw < 6 && SOFT_RANGE_PREPS.contains(&pw));
        if !strong && doubtful && !self.strict_ok(i, plen, k + t2.len) {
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
        let len = k + t2.len - i;
        self.mark(i, len, Mk::Time);
        self.absorb_n(i, plen);
        Some(len)
    }

    fn m_time(&mut self, i: usize) -> Option<usize> {
        if self.start.is_some() {
            return None;
        }
        if self.after_slash(i) {
            return None;
        }
        let (pw, plen) = self.time_prep(i, TIME_PREPS).unwrap_or(("", 0));
        let prep = plen > 0;
        let en_at = EN_AT.contains(&pw);
        let mut t = self.time_lit(i, prep || self.ctx(i), prep)?;
        if !t.strong && STRICT_PREPS.contains(&pw) && !self.strict_ok(i, plen, i + t.len) {
            return None;
        }
        // "завтра 13 00", "обід завтра 13 45": an hour, a space and exactly two digits 00–59
        // are its minutes (they used to stay in the title as "00" / "45"). Not before a unit
        // ("13 30 хв") or a meridiem ("1 30 pm" is left as it was).
        if !t.minutes && t.mer.is_none() && t.raw <= 23 {
            let j = i + t.len;
            let two = self.toks.get(j).is_some_and(|k| k.kind == Tk::Word && k.low.len() == 2 && k.low.bytes().all(|b| b.is_ascii_digit()));
            let next_ok = self.w(j + 1).is_none_or(|x| dur_unit(x).is_none() && ampm(x).is_none() && hour_word(x).is_none());
            if two && self.free(j) && !self.adj(j - 1, j) && next_ok {
                let mm: u32 = self.toks[j].low.parse().unwrap_or(99);
                if mm < 60 {
                    t.m = mm;
                    t.minutes = true;
                    t.len += 1;
                }
            }
        }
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
        self.absorb_n(i, plen);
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

    /// Half-hour phrases at `i`: "half an hour", "halbe Stunde", "demi-heure",
    /// "media hora", "half uur", and the Dutch "kwartier" (15 minutes).
    fn half_at(&self, i: usize) -> Option<(u32, usize)> {
        let a = self.w(i)?;
        let b = self.w(i + 1);
        match a {
            "half" => match (b, self.w(i + 2)) {
                (Some("an" | "a"), Some("hour")) => Some((30, 3)),
                (Some("hour" | "uur"), _) => Some((30, 2)),
                _ => None,
            },
            "halbe" if b == Some("stunde") => Some((30, 2)),
            "media" if b == Some("hora") => Some((30, 2)),
            "demi" if self.dash(i + 1) && self.w(i + 2) == Some("heure") => Some((30, 3)),
            "kwartier" => Some((15, 1)),
            _ => None,
        }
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
                // "2h et demie", "1h y media"
                if self.w(i + 1).is_some_and(|x| AND.contains(&x))
                    && matches!(self.w(i + 2), Some("media" | "demie" | "half"))
                {
                    return Some((m + 30, 3));
                }
            }
            return Some((m, 1));
        }
        if let Some(r) = self.half_at(i) {
            return Some(r);
        }
        let b = self.w(i + 1);
        match a {
            "полчаса" | "півгодини" => return Some((30, 1)),
            "час" => return Some((60, 1)),
            "полтора" | "півтори" if matches!(b, Some("часа" | "час" | "години" | "год")) => return Some((90, 2)),
            "anderthalb" if matches!(b, Some("stunden" | "stunde" | "std")) => return Some((90, 2)),
            "anderhalf" if b == Some("uur") => return Some((90, 2)),
            "a" | "an" | "ein" | "eine" | "un" | "une" | "una" | "een" | "één" => {
                // "eine halbe Stunde", "une demi-heure", "een half uur", "a half hour"
                if let Some((m, l)) = self.half_at(i + 1) {
                    return Some((m, l + 1));
                }
                if matches!(a, "a" | "an") {
                    return match b {
                        Some("hour") => Some((60, 2)),
                        Some("minute") => Some((1, 2)),
                        _ => None,
                    };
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
            } else if self.w(i + 2).is_some_and(|x| AND.contains(&x))
                && matches!(self.w(i + 3), Some("media" | "demie" | "half"))
            {
                // "una hora y media", "une heure et demie"
                total += 30.0;
                len = 4;
            }
        }
        if !total.is_finite() || total < 0.0 {
            return None;
        }
        Some((total.round() as u32, len))
    }

    /// Priority markers, read after dates and times are known.
    ///
    /// * "!!" = medium, "!!!" (or more) = high, as a separate token ("Wow!!" is left alone).
    /// * "p1" / "p2" / "p3" and priority hashtags anywhere.
    /// * Adverbs ("срочно", "asap", "dringend") anywhere; adjectives ("urgent",
    ///   "importante") only at the end of the remaining title or before punctuation.
    ///   A leading adjective ("Important meeting") sets the priority but stays in the title.
    /// * A negation in front ("не срочно", "not urgent") means low priority.
    fn m_priority(&mut self) {
        let toks: &'t [Tok] = self.toks;
        let n = toks.len();
        let mut best = Priority::None;
        let mut k = 0;
        while k < n {
            if !(self.free(k) && toks[k].low == "!") {
                k += 1;
                continue;
            }
            let st = k;
            let mut e = k + 1;
            while e < n && self.free(e) && toks[e].low == "!" && toks[e - 1].e == toks[e].s {
                e += 1;
            }
            // Glued to a word ("Wow!!") or to other sentence punctuation
            // ("Really?!!", "!!!?") it is emphasis; brackets are fine ("(!!!)").
            let glued_l = st > 0
                && toks[st - 1].e == toks[st].s
                && !matches!(toks[st - 1].low.as_str(), "(" | "[" | "\"" | "«" | "“" | "„");
            let glued_r = e < n
                && toks[e - 1].e == toks[e].s
                && !matches!(toks[e].low.as_str(), ")" | "]" | "\"" | "»" | "”" | "," | ";" | ":" | ".");
            if e - st >= 2 && !glued_l && !glued_r {
                best = prio_max(best, if e - st == 2 { Priority::Medium } else { Priority::High });
                self.mark(st, e - st, Mk::Prio);
            }
            k = e;
        }
        for (k, tok) in toks.iter().enumerate() {
            if !self.free(k) {
                continue;
            }
            let p = match tok.kind {
                Tk::Hash => prio_tag(&tok.low),
                Tk::Word => match tok.low.as_str() {
                    "p1" => Some(Priority::High),
                    "p2" => Some(Priority::Medium),
                    "p3" => Some(Priority::Low),
                    _ => None,
                },
                Tk::Punct => None,
            };
            if let Some(p) = p {
                best = prio_max(best, p);
                self.mark(k, 1, Mk::Prio);
            }
        }
        let rem: Vec<usize> = (0..n).filter(|&k| !self.gone(k)).collect();
        for (pos, &k) in rem.iter().enumerate() {
            if !self.free(k) || toks[k].kind != Tk::Word {
                continue;
            }
            let Some(class) = prio_word(&toks[k].low) else { continue };
            let neg = pos > 0 && {
                let q = rem[pos - 1];
                self.free(q) && toks[q].kind == Tk::Word && is_negation(&toks[q].low)
            };
            let first = if neg { pos - 1 } else { pos };
            let at_end = rem.get(pos + 1).is_none_or(|&x| {
                toks[x].kind == Tk::Punct
                    && !matches!(toks[x].low.as_str(), "(" | "[" | "\"" | "«" | "„" | "“" | "'" | "&" | "+" | "/")
            });
            let p = if neg { Priority::Low } else { Priority::High };
            let remove = match class {
                Pw::Adverb => true,
                Pw::Edge => at_end || first == 0,
                Pw::Adjective => at_end,
            };
            if remove {
                best = prio_max(best, p);
                for &x in &rem[first..=pos] {
                    self.used[x] = Some(Mk::Prio);
                }
                // "Call mom urgent!", "Отчёт не срочно!": the "!" glued to the word goes with it.
                let mut x = k + 1;
                while x < n && self.free(x) && matches!(toks[x].low.as_str(), "!" | "?") && toks[x - 1].e == toks[x].s {
                    self.used[x] = Some(Mk::Prio);
                    x += 1;
                }
            } else if class == Pw::Adjective && first == 0 && !neg {
                best = prio_max(best, p);
                self.used[k] = Some(Mk::Keep);
            }
        }
        self.prio = best;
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
        // "All day" said outright: no time, and today unless a day was given.
        if self.all_day && kind == Kind::Event {
            self.start = None;
            self.end = None;
            if self.date.is_none() {
                self.date = Some(self.today);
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
            priority: self.prio,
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
        ("día" | "dia", Some("laborable")) => (Weekdays, 2, None),
        ("day" | "день" | "дня" | "tag" | "jour" | "día" | "dia" | "dag", _) => (Daily, 1, None),
        ("weekday" | "workday" | "weekdays" | "werktag" | "werkdag", _) => (Weekdays, 1, None),
        (
            "business" | "working" | "будний" | "рабочий" | "робочий" | "робочого" | "буднього",
            Some("day" | "день" | "дня"),
        ) => (Weekdays, 2, None),
        ("week" | "неделю" | "тижня" | "тиждень" | "woche" | "semaine" | "semana", _) => (Weekly, 1, None),
        ("month" | "месяц" | "місяця" | "місяць" | "monat" | "mois" | "mes" | "maand", _) => (Monthly, 1, None),
        ("year" | "год" | "року" | "рік" | "jahr" | "an" | "année" | "año" | "jaar", _) => (Yearly, 1, None),
        ("other" | "вторую", Some("week" | "неделю")) => (Biweekly, 2, None),
        ("other", Some(x)) => (Biweekly, 2, Some(weekday_of(x)?)),
        (
            "2" | "two" | "две" | "два" | "дві" | "zwei" | "deux" | "dos" | "twee",
            Some("weeks" | "недели" | "тижні" | "wochen" | "semaines" | "semanas" | "weken"),
        ) => (Biweekly, 2, None),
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

    // --- "all day" -------------------------------------------------------------

    #[test]
    fn all_day_words_in_every_language() {
        let tomorrow = d(2026, 11, 16);
        for (input, title, date) in [
            ("tomorrow all day conference", "conference", tomorrow),
            ("all-day offsite tomorrow", "offsite", tomorrow),
            ("Hackathon the whole day tomorrow", "Hackathon", tomorrow),
            ("послезавтра весь день поход", "поход", d(2026, 11, 17)),
            ("рыбалка на весь день завтра", "рыбалка", tomorrow),
            ("завтра цілий день навчання", "навчання", tomorrow),
            ("Workshop morgen ganztägig", "Workshop", tomorrow),
            ("Messe den ganzen Tag morgen", "Messe", tomorrow),
            ("séminaire toute la journée demain", "séminaire", tomorrow),
            ("excursión mañana todo el día", "excursión", tomorrow),
            ("cursus morgen de hele dag", "cursus", tomorrow),
        ] {
            let r = p(input);
            assert_eq!(r.title, title, "{input}");
            assert!(r.all_day, "{input}");
            assert_eq!(r.date, Some(date), "{input}");
            assert_eq!(r.start, None, "{input}");
        }
    }

    #[test]
    fn all_day_without_a_date_is_today() {
        let r = p("all day conference");
        assert_eq!(r.title, "conference");
        assert!(r.all_day);
        assert_eq!(r.date, Some(today()));
        let (s, e, all) = resolve_event(&r, dt(2026, 11, 15, 21, 30), 60);
        assert!(all);
        assert_eq!((s, e), (dt(2026, 11, 15, 0, 0), dt(2026, 11, 16, 0, 0)));
        // "All day" wins over a stray time.
        let r = p("весь день 15:00 фестиваль");
        assert!(r.all_day && r.start.is_none());
        assert_eq!(r.title, "фестиваль");
        // Not a phrase on its own: the words stay.
        assert_eq!(p("all hands meeting").title, "all hands meeting");
        assert_eq!(p("день рождения Маши").title, "день рождения Маши");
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

    // --- priority ------------------------------------------------------------

    use crate::model::Priority as Pr;

    #[test]
    fn prio_bangs() {
        let r = p("fix prod !!!");
        assert_eq!((r.priority, r.title.as_str(), r.kind.clone()), (Pr::High, "fix prod", Kind::Event));
        let r = p("call bob !!");
        assert_eq!((r.priority, r.title.as_str()), (Pr::Medium, "call bob"));
        let r = p("ship it !!!!");
        assert_eq!(r.priority, Pr::High);
        assert_eq!(p("plain").priority, Pr::None);
    }

    #[test]
    fn prio_leading_bangs_are_not_the_task_marker() {
        let r = p("!!! fix prod");
        assert_eq!((r.kind.clone(), r.priority, r.title.as_str()), (Kind::Event, Pr::High, "fix prod"));
        let r = p("!! review");
        assert_eq!((r.kind.clone(), r.priority, r.title.as_str()), (Kind::Event, Pr::Medium, "review"));
        let r = p("! buy milk !!");
        assert_eq!((r.kind.clone(), r.priority, r.title.as_str()), (Kind::Task, Pr::Medium, "buy milk"));
        let r = p("!buy milk");
        assert_eq!((r.kind.clone(), r.priority, r.title.as_str()), (Kind::Task, Pr::None, "buy milk"));
        let r = p("!!");
        assert_eq!((r.kind, r.priority, r.title.as_str()), (Kind::Event, Pr::Medium, ""));
    }

    #[test]
    fn prio_bangs_glued_to_words_are_kept() {
        for s in ["Wow!!", "Party!!!", "Go!! team"] {
            let r = p(s);
            assert_eq!((r.priority, r.title.as_str()), (Pr::None, s), "{s}");
        }
    }

    #[test]
    fn prio_p_levels() {
        assert_eq!(p("Deploy p1").priority, Pr::High);
        assert_eq!(p("Deploy p1").title, "Deploy");
        assert_eq!(p("p2 refactor").priority, Pr::Medium);
        assert_eq!(p("p2 refactor").title, "refactor");
        assert_eq!(p("tidy desk P3").priority, Pr::Low);
        // the highest marker wins
        assert_eq!(p("x p3 !!!").priority, Pr::High);
    }

    #[test]
    fn prio_hashtags() {
        let cases = [
            ("x #high", Pr::High),
            ("x #urgent", Pr::High),
            ("x #важно", Pr::High),
            ("x #терміново", Pr::High),
            ("x #wichtig", Pr::High),
            ("x #urgente", Pr::High),
            ("x #belangrijk", Pr::High),
            ("x #medium", Pr::Medium),
            ("x #mittel", Pr::Medium),
            ("x #low", Pr::Low),
            ("x #низкий", Pr::Low),
            ("x #niedrig", Pr::Low),
            ("x #laag", Pr::Low),
        ];
        for (s, pr) in cases {
            let r = p(s);
            assert_eq!((r.priority, r.title.as_str()), (pr, "x"), "{s}");
        }
        // categories and priorities together
        let r = p("Report #work #high tomorrow");
        assert_eq!((r.category, r.priority, r.title.as_str()), (Some(Category::Work), Pr::High, "Report"));
        assert_eq!(p("Fix bug #123").priority, Pr::None);
    }

    #[test]
    fn prio_adverbs_anywhere() {
        let cases = [
            ("позвонить срочно маме", "позвонить маме"),
            ("срочно отчёт завтра", "отчёт"),
            ("терміново подзвонити", "подзвонити"),
            ("Fix the bug asap", "Fix the bug"),
            ("ASAP send invoice", "send invoice"),
            ("dringend Arzt anrufen", "Arzt anrufen"),
            ("Steuer wichtig", "Steuer"),
            ("важно: купить билеты", "купить билеты"),
            ("важливо оплатити рахунок", "оплатити рахунок"),
        ];
        for (s, title) in cases {
            let r = p(s);
            assert_eq!((r.priority, r.title.as_str()), (Pr::High, title), "{s}");
        }
    }

    #[test]
    fn prio_adjectives_at_the_end_or_before_punctuation() {
        let cases = [
            ("Call mom urgent", "Call mom"),
            ("urgent: fix prod", "fix prod"),
            ("Call mom (urgent)", "Call mom"),
            ("réunion importante", "réunion"),
            ("reunión urgente mañana", "reunión"),
            ("Bespreking belangrijk", "Bespreking"),
            ("Deploy tomorrow 3pm important", "Deploy"),
        ];
        for (s, title) in cases {
            let r = p(s);
            assert_eq!((r.priority, r.title.as_str()), (Pr::High, title), "{s}");
        }
    }

    #[test]
    fn prio_adjectives_inside_titles() {
        // Leading adjective: priority set, word kept.
        let r = p("Important meeting with Bob");
        assert_eq!((r.priority, r.title.as_str()), (Pr::High, "Important meeting with Bob"));
        let r = p("!urgent thing");
        assert_eq!((r.kind.clone(), r.priority, r.title.as_str()), (Kind::Task, Pr::High, "urgent thing"));
        // In the middle: left alone.
        for s in ["Write important email", "reunión importante con Ana", "The important thing tomorrow"] {
            assert_eq!(p(s).priority, Pr::None, "{s}");
        }
        assert_eq!(p("The important thing tomorrow").title, "The important thing");
        assert_eq!(p("Importance of sleep").priority, Pr::None);
        assert_eq!(p("Urgently").priority, Pr::None);
    }

    #[test]
    fn prio_negation_means_low() {
        let r = p("не срочно позвонить");
        assert_eq!((r.priority, r.title.as_str()), (Pr::Low, "позвонить"));
        let r = p("Reply to Ann not urgent");
        assert_eq!((r.priority, r.title.as_str()), (Pr::Low, "Reply to Ann"));
        let r = p("Rechnung nicht dringend");
        assert_eq!((r.priority, r.title.as_str()), (Pr::Low, "Rechnung"));
        // A leading negated adjective is just text.
        assert_eq!(p("not urgent call").priority, Pr::None);
        assert_eq!(p("not urgent call").title, "not urgent call");
    }

    #[test]
    fn prio_with_dates_and_times() {
        let r = p("Ship release friday 10am !!!");
        assert_eq!((r.date, r.start, r.priority, r.title.as_str()), (Some(d(2026, 11, 20)), Some(t(10, 0)), Pr::High, "Ship release"));
        let r = p("todo pay rent tomorrow p2");
        assert_eq!((r.kind, r.date, r.priority, r.title.as_str()), (Kind::Task, Some(d(2026, 11, 16)), Pr::Medium, "pay rent"));
        let r = p("завтра в 15 созвон срочно");
        assert_eq!((r.start, r.priority, r.title.as_str()), (Some(t(15, 0)), Pr::High, "созвон"));
    }

    // --- German --------------------------------------------------------------

    #[test]
    fn de_relative_days() {
        let cases = [
            ("Termin heute", 0),
            ("Termin morgen", 1),
            ("Party übermorgen", 2),
            ("Anruf gestern", -1),
            ("Anruf vorgestern", -2),
        ];
        for (s, n) in cases {
            let r = p(s);
            assert_eq!(r.date, add_days(today(), n), "{s}");
            assert!(r.all_day, "{s}");
        }
        assert_eq!(p("Termin morgen").title, "Termin");
        // "Morgen" as "morning"
        assert_eq!(p("Guten Morgen Party").date, None);
        assert_eq!(p("Guten Morgen Party").title, "Guten Morgen Party");
        let r = p("heute Morgen joggen");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(today()), Some(t(9, 0)), "joggen"));
        let r = p("morgen früh joggen");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(9, 0)), "joggen"));
        let r = p("heute Abend Kino");
        assert_eq!((r.start, r.title.as_str()), (Some(t(19, 0)), "Kino"));
    }

    #[test]
    fn de_weekdays() {
        let r = p("Meeting am Montag");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "Meeting"));
        assert_eq!(p("Freitag Bier").date, Some(d(2026, 11, 20)));
        assert_eq!(p("x Sonntag").date, Some(today()));
        let r = p("nächsten Montag Termin");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 23)), "Termin"));
        assert_eq!(p("kommenden Mittwoch").date, Some(d(2026, 11, 18)));
        let r = parse("Dienstag nächste Woche Review", d(2026, 11, 18));
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 24)), "Review"));
        let r = p("nächste Woche am Dienstag");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 17)), ""));
        // Two-letter abbreviations are English words, not weekdays.
        for s in ["Do laundry", "So tired", "Mi casa"] {
            assert_eq!((p(s).date, p(s).title), (None, s.to_string()), "{s}");
        }
    }

    #[test]
    fn de_dates_and_times() {
        let r = p("Arzt am 16. November um 9:30");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(9, 30)), "Arzt"));
        let r = p("Montag, 16. November");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), ""));
        assert_eq!(p("x 3. März 2027").date, Some(d(2027, 3, 3)));
        assert_eq!(p("x 24. Dezember").date, Some(d(2026, 12, 24)));
        let r = p("Termin morgen um 15 Uhr");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "Termin"));
        assert_eq!(p("x 15:30 Uhr").start, Some(t(15, 30)));
        assert_eq!(p("x um 15.30 Uhr").start, Some(t(15, 30)));
        assert_eq!(p("x 15 Uhr 30").start, Some(t(15, 30)));
        assert_eq!(p("x um 8 Uhr abends").start, Some(t(20, 0)));
        assert_eq!(p("x um 6 Uhr früh").start, Some(t(6, 0)));
        assert_eq!(p("x um drei Uhr").start, Some(t(15, 0)));
        assert_eq!(p("x gegen 10").start, Some(t(10, 0)));
    }

    #[test]
    fn de_ranges_and_durations() {
        let r = p("von 10 bis 12 Uhr Workshop");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "Workshop"));
        let r = p("x 9-17 Uhr");
        assert_eq!((r.start, r.end), (Some(t(9, 0)), Some(t(17, 0))));
        let r = p("x zwischen 10 und 12");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
        let cases = [
            ("Meeting 1 Std", 60),
            ("Meeting 1 Std.", 60),
            ("Pause 30 Min", 30),
            ("x 2 Stunden", 120),
            ("x für 2 Stunden", 120),
            ("x 1 Std 30 Min", 90),
            ("x eine halbe Stunde", 30),
            ("x anderthalb Stunden", 90),
            ("x eine Stunde", 60),
        ];
        for (s, m) in cases {
            let r = p(s);
            assert_eq!((r.duration_min, r.start), (Some(m), None), "{s}");
            assert!(!r.title.contains("Std") && !r.title.contains("Stund"), "{s}");
        }
        assert_eq!(p("Meeting 1 Std.").title, "Meeting");
    }

    #[test]
    fn de_relative_and_repeats() {
        let r = p("in 3 Tagen Zahnarzt");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 18)), "Zahnarzt"));
        assert_eq!(p("x in einer Woche").date, Some(d(2026, 11, 22)));
        assert_eq!(p("x in 2 Wochen").date, Some(d(2026, 11, 29)));
        assert_eq!(p("x nächsten Monat").date, Some(d(2026, 12, 1)));
        assert_eq!(p("x nächstes Jahr").date, Some(d(2027, 1, 1)));
        // Relative times stay in the title.
        assert_eq!(p("x in 2 Stunden").title, "x in 2 Stunden");
        let cases = [
            ("jeden Tag Yoga", Repeat::Daily),
            ("täglich lesen", Repeat::Daily),
            ("wöchentlich Sport", Repeat::Weekly),
            ("jede Woche Sport", Repeat::Weekly),
            ("monatlich Miete", Repeat::Monthly),
            ("jährlich Steuer", Repeat::Yearly),
            ("alle zwei Wochen Sport", Repeat::Biweekly),
            ("werktags Sport", Repeat::Weekdays),
        ];
        for (s, rep) in cases {
            let r = p(s);
            assert_eq!(r.repeat, rep, "{s}");
            assert_eq!(r.title.split(' ').count(), 1, "{s}");
        }
        let r = p("jeden Montag um 9 Team");
        assert_eq!((r.repeat, r.date, r.start, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), Some(t(9, 0)), "Team"));
        let r = p("montags Yoga");
        assert_eq!((r.repeat, r.date, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), "Yoga"));
        let r = p("von Montag bis Freitag 9-17 Uhr Arbeit");
        assert_eq!((r.repeat, r.start, r.end, r.title.as_str()), (Repeat::Weekdays, Some(t(9, 0)), Some(t(17, 0)), "Arbeit"));
    }

    #[test]
    fn de_tasks_and_categories() {
        let r = p("Aufgabe Steuer machen morgen");
        assert_eq!((r.kind, r.title.as_str(), r.date), (Kind::Task, "Steuer machen", Some(d(2026, 11, 16))));
        assert_eq!(p("Aufgabe: Bericht").kind, Kind::Task);
        assert_eq!(p("Aufgaben planen").kind, Kind::Event);
        assert_eq!(p("Treffen #arbeit").category, Some(Category::Work));
        assert_eq!(p("x #privat").category, Some(Category::Personal));
        assert_eq!(p("x #gesundheit").category, Some(Category::Health));
        assert_eq!(p("x #freunde").category, Some(Category::Social));
        assert_eq!(p("x #sonstiges").category, Some(Category::Other));
        assert_eq!(p("x #fokus").category, Some(Category::Focus));
    }

    // --- French --------------------------------------------------------------

    #[test]
    fn fr_relative_days() {
        assert_eq!(p("appeler aujourd'hui").date, Some(today()));
        assert_eq!(p("appeler aujourd'hui").title, "appeler");
        assert_eq!(p("réunion demain").date, Some(d(2026, 11, 16)));
        let r = p("fête après-demain");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 17)), "fête"));
        assert_eq!(p("x avant-hier").date, Some(d(2026, 11, 13)));
        let r = p("demain matin courir");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(9, 0)), "courir"));
        let r = p("ce soir cinéma");
        assert_eq!((r.start, r.title.as_str()), (Some(t(19, 0)), "cinéma"));
        assert_eq!(p("x cet après-midi").start, Some(t(14, 0)));
        assert_eq!(p("x dans la soirée").start, Some(t(19, 0)));
        assert_eq!(p("x demain après-midi").start, Some(t(14, 0)));
    }

    #[test]
    fn fr_weekdays_and_dates() {
        let r = p("le lundi réunion");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "réunion"));
        assert_eq!(p("x mercredi").date, Some(d(2026, 11, 18)));
        assert_eq!(p("x lundi prochain").date, Some(d(2026, 11, 23)));
        assert_eq!(p("x ce vendredi").date, Some(d(2026, 11, 20)));
        let r = p("16 novembre anniversaire");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "anniversaire"));
        assert_eq!(p("x le 1er décembre").date, Some(d(2026, 12, 1)));
        assert_eq!(p("x le 1er décembre").title, "x");
        assert_eq!(p("x 14 février 2027").date, Some(d(2027, 2, 14)));
        assert_eq!(p("x 15 août").date, Some(d(2027, 8, 15)));
        assert_eq!(p("x la semaine prochaine").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x la semaine prochaine").title, "x");
        assert_eq!(p("x le mois prochain").date, Some(d(2026, 12, 1)));
        assert_eq!(p("x l'année prochaine").date, Some(d(2027, 1, 1)));
        assert_eq!(parse("x mardi de la semaine prochaine", d(2026, 11, 18)).date, Some(d(2026, 11, 24)));
    }

    #[test]
    fn fr_times() {
        let r = p("réunion demain à 15h");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "réunion"));
        assert_eq!(p("dîner à 20h30").start, Some(t(20, 30)));
        assert_eq!(p("rdv 15h30").start, Some(t(15, 30)));
        assert_eq!(p("rdv 16h").start, Some(t(16, 0)));
        assert_eq!(p("x demain 9h").start, Some(t(9, 0)));
        assert_eq!(p("x à 9h").start, Some(t(9, 0)));
        assert_eq!(p("x à 15 h").start, Some(t(15, 0)));
        assert_eq!(p("x à 15 h 30").start, Some(t(15, 30)));
        assert_eq!(p("x à 15 heures").start, Some(t(15, 0)));
        assert_eq!(p("x 8h du soir").start, Some(t(20, 0)));
        assert_eq!(p("x à 8h du matin").start, Some(t(8, 0)));
        assert_eq!(p("x à 3 heures de l'après-midi").start, Some(t(15, 0)));
        assert_eq!(p("x à midi").start, Some(t(12, 0)));
        assert_eq!(p("x à minuit").start, Some(t(0, 0)));
        assert_eq!(p("x vers 18h").start, Some(t(18, 0)));
        let r = p("de 10h à 12h atelier");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "atelier"));
        let r = p("x entre 10h et 12h");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
    }

    #[test]
    fn fr_false_positives() {
        let r = p("réunion à 5 personnes");
        assert_eq!((r.start, r.title.as_str()), (None, "réunion à 5 personnes"));
        assert_eq!(p("groupe de 3-4 personnes").start, None);
        assert_eq!(p("MIDI keyboard practice").start, None);
        assert_eq!(p("MIDI keyboard practice").title, "MIDI keyboard practice");
        assert_eq!(p("Concrete pour tomorrow").title, "Concrete pour");
        // Small "2h" without a preposition stays a duration (English "2h").
        assert_eq!((p("x 2h").start, p("x 2h").duration_min), (None, Some(120)));
    }

    #[test]
    fn fr_durations_repeats_tasks() {
        assert_eq!(p("réunion 1 heure").duration_min, Some(60));
        assert_eq!(p("x pendant 2 heures").duration_min, Some(120));
        assert_eq!(p("x pendant 2 heures").title, "x");
        assert_eq!(p("x 1 heure et demie").duration_min, Some(90));
        assert_eq!(p("x une demi-heure").duration_min, Some(30));
        assert_eq!(p("x 45 minutes").duration_min, Some(45));
        let r = p("dans 3 jours dentiste");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 18)), "dentiste"));
        assert_eq!(p("x dans une semaine").date, Some(d(2026, 11, 22)));
        assert_eq!(p("x dans 2 heures").title, "x dans 2 heures");
        let cases = [
            ("tous les jours méditer", Repeat::Daily),
            ("chaque jour méditer", Repeat::Daily),
            ("toutes les semaines méditer", Repeat::Weekly),
            ("chaque mois méditer", Repeat::Monthly),
            ("tous les ans méditer", Repeat::Yearly),
            ("toutes les deux semaines méditer", Repeat::Biweekly),
            ("en semaine méditer", Repeat::Weekdays),
        ];
        for (s, rep) in cases {
            let r = p(s);
            assert_eq!((r.repeat, r.title.as_str()), (rep, "méditer"), "{s}");
        }
        let r = p("chaque lundi à 9h sport");
        assert_eq!((r.repeat, r.date, r.start, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), Some(t(9, 0)), "sport"));
        assert_eq!(p("tous les lundis").repeat, Repeat::Weekly);
        assert_eq!(p("x du lundi au vendredi").repeat, Repeat::Weekdays);
        let r = p("tâche acheter du pain");
        assert_eq!((r.kind, r.title.as_str()), (Kind::Task, "acheter du pain"));
        assert_eq!(p("Tâche: rapport").kind, Kind::Task);
        assert_eq!(p("x #travail").category, Some(Category::Work));
        assert_eq!(p("x #santé").category, Some(Category::Health));
        assert_eq!(p("x #amis").category, Some(Category::Social));
        assert_eq!(p("x #perso").category, Some(Category::Personal));
    }

    // --- Spanish -------------------------------------------------------------

    #[test]
    fn es_relative_days() {
        assert_eq!(p("cena hoy").date, Some(today()));
        assert_eq!(p("reunión mañana").date, Some(d(2026, 11, 16)));
        assert_eq!(p("fiesta pasado mañana").date, Some(d(2026, 11, 17)));
        assert_eq!(p("fiesta pasado mañana").title, "fiesta");
        assert_eq!(p("x ayer").date, Some(d(2026, 11, 14)));
        assert_eq!(p("x anteayer").date, Some(d(2026, 11, 13)));
        let r = p("mañana por la mañana correr");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(9, 0)), "correr"));
        let r = p("correr por la mañana");
        assert_eq!((r.date, r.start), (None, Some(t(9, 0))));
        assert_eq!(p("x por la tarde").start, Some(t(14, 0)));
        assert_eq!(p("x esta noche").start, Some(t(20, 0)));
    }

    #[test]
    fn es_weekdays_and_dates() {
        let r = p("el lunes reunión");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "reunión"));
        assert_eq!(p("x miércoles").date, Some(d(2026, 11, 18)));
        assert_eq!(p("x miercoles").date, Some(d(2026, 11, 18)));
        assert_eq!(p("x sábado").date, Some(d(2026, 11, 21)));
        assert_eq!(p("x el próximo lunes").date, Some(d(2026, 11, 23)));
        assert_eq!(p("x el lunes que viene").date, Some(d(2026, 11, 23)));
        let r = p("16 de noviembre de 2027 boda");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2027, 11, 16)), "boda"));
        assert_eq!(p("x el 3 de diciembre").date, Some(d(2026, 12, 3)));
        assert_eq!(p("x el 3 de diciembre").title, "x");
        assert_eq!(p("x la próxima semana").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x la semana que viene").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x el mes que viene").date, Some(d(2026, 12, 1)));
        let r = parse("reunión el martes de la semana que viene", d(2026, 11, 18));
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 24)), "reunión"));
    }

    #[test]
    fn es_times() {
        let r = p("reunión mañana a las 15");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "reunión"));
        let r = p("cita a las 3 de la tarde");
        assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), "cita"));
        assert_eq!(p("x a las 10 de la noche").start, Some(t(22, 0)));
        assert_eq!(p("x a las 9 de la mañana").start, Some(t(9, 0)));
        assert_eq!(p("x a las 9:30").start, Some(t(9, 30)));
        assert_eq!(p("x a la una").start, Some(t(13, 0)));
        assert_eq!(p("x tres de la tarde").start, Some(t(15, 0)));
        assert_eq!(p("x a mediodía").start, Some(t(12, 0)));
        let r = p("de 10 a 12 clase");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "clase"));
        let r = p("clase de 10 a 12");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "clase"));
        let r = p("x desde las 10 hasta las 12");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "x"));
        let r = p("x entre las 10 y las 12");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
    }

    #[test]
    fn es_false_positives() {
        for s in ["grupos de 3 a 4 personas", "Buy 2 apples a la carte", "Plan A tomorrow"] {
            let r = p(s);
            assert_eq!(r.start, None, "{s}");
        }
        assert_eq!(p("grupos de 3 a 4 personas").title, "grupos de 3 a 4 personas");
        assert_eq!(p("Plan A tomorrow").title, "Plan A");
        assert_eq!(p("El Paso trip tomorrow").title, "El Paso trip");
        // "la mañana" is the morning, not tomorrow.
        assert_eq!(p("la mañana").date, None);
    }

    #[test]
    fn es_durations_repeats_tasks() {
        assert_eq!(p("30 minutos de yoga").duration_min, Some(30));
        assert_eq!(p("30 minutos de yoga").title, "yoga");
        assert_eq!(p("x durante 2 horas").duration_min, Some(120));
        assert_eq!(p("x una hora y media").duration_min, Some(90));
        assert_eq!(p("x media hora").duration_min, Some(30));
        let r = p("en 3 días médico");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 18)), "médico"));
        assert_eq!(p("x dentro de 2 semanas").date, Some(d(2026, 11, 29)));
        assert_eq!(p("x en una semana").date, Some(d(2026, 11, 22)));
        let cases = [
            ("cada día leer", Repeat::Daily),
            ("todos los días leer", Repeat::Daily),
            ("diariamente leer", Repeat::Daily),
            ("cada semana leer", Repeat::Weekly),
            ("semanal leer", Repeat::Weekly),
            ("cada mes leer", Repeat::Monthly),
            ("mensual leer", Repeat::Monthly),
            ("cada año leer", Repeat::Yearly),
            ("cada dos semanas leer", Repeat::Biweekly),
            ("entre semana leer", Repeat::Weekdays),
        ];
        for (s, rep) in cases {
            let r = p(s);
            assert_eq!((r.repeat, r.title.as_str()), (rep, "leer"), "{s}");
        }
        let r = p("cada lunes gimnasio");
        assert_eq!((r.repeat, r.date, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), "gimnasio"));
        let r = p("los martes yoga");
        assert_eq!((r.repeat, r.date, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 17)), "yoga"));
        assert_eq!(p("todos los viernes").date, Some(d(2026, 11, 20)));
        assert_eq!(p("x de lunes a viernes").repeat, Repeat::Weekdays);
        let r = p("tarea comprar leche");
        assert_eq!((r.kind, r.title.as_str()), (Kind::Task, "comprar leche"));
        assert_eq!(p("x #trabajo").category, Some(Category::Work));
        assert_eq!(p("x #salud").category, Some(Category::Health));
        assert_eq!(p("x #amigos").category, Some(Category::Social));
        assert_eq!(p("x #otro").category, Some(Category::Other));
    }

    // --- Dutch ---------------------------------------------------------------

    #[test]
    fn nl_relative_days() {
        assert_eq!(p("bellen vandaag").date, Some(today()));
        assert_eq!(p("vergadering morgen").date, Some(d(2026, 11, 16)));
        assert_eq!(p("feest overmorgen").date, Some(d(2026, 11, 17)));
        assert_eq!(p("x gisteren").date, Some(d(2026, 11, 14)));
        let r = p("vanavond film");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(today()), Some(t(20, 0)), "film"));
        let r = p("morgenochtend hardlopen");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(9, 0)), "hardlopen"));
        let r = p("'s avonds om 8 eten");
        assert_eq!((r.start, r.title.as_str()), (Some(t(20, 0)), "eten"));
        assert_eq!(p("x 's middags").start, Some(t(14, 0)));
    }

    #[test]
    fn nl_weekdays_dates_times() {
        let r = p("op maandag overleg");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "overleg"));
        assert_eq!(p("x volgende maandag").date, Some(d(2026, 11, 23)));
        assert_eq!(p("x aanstaande vrijdag").date, Some(d(2026, 11, 20)));
        assert_eq!(p("x volgende week").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x volgende maand").date, Some(d(2026, 12, 1)));
        assert_eq!(p("x volgend jaar").date, Some(d(2027, 1, 1)));
        let r = p("16 november verjaardag");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "verjaardag"));
        assert_eq!(p("x 3 maart").date, Some(d(2027, 3, 3)));
        let r = p("vergadering morgen om 15 uur");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "vergadering"));
        assert_eq!(p("om 15 vergadering").start, Some(t(15, 0)));
        assert_eq!(p("om 3 uur lunch").start, Some(t(15, 0)));
        assert_eq!(p("om 15u30 koffie").start, Some(t(15, 30)));
        assert_eq!(p("om 15u30 koffie").title, "koffie");
        assert_eq!(p("x om half 3").start, None);
        let r = p("van 10 tot 12 workshop");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "workshop"));
        let r = p("x tussen 10 en 12");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
    }

    #[test]
    fn nl_durations_repeats_tasks() {
        assert_eq!(p("vergadering 1 uur").duration_min, Some(60));
        assert_eq!(p("vergadering 1 uur").start, None);
        assert_eq!(p("pauze 30 minuten").duration_min, Some(30));
        assert_eq!(p("x een half uur").duration_min, Some(30));
        assert_eq!(p("x anderhalf uur").duration_min, Some(90));
        assert_eq!(p("x een kwartier").duration_min, Some(15));
        assert_eq!(p("x gedurende 2 uur").duration_min, Some(120));
        let r = p("over 3 dagen tandarts");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 18)), "tandarts"));
        assert_eq!(p("x over een week").date, Some(d(2026, 11, 22)));
        assert_eq!(p("x over 2 weken").date, Some(d(2026, 11, 29)));
        // English "over 3 days" is a span.
        assert_eq!(p("Conference over 3 days").date, None);
        assert_eq!(p("Conference over 3 days").title, "Conference over 3 days");
        let cases = [
            ("elke dag lezen", Repeat::Daily),
            ("dagelijks lezen", Repeat::Daily),
            ("elke week lezen", Repeat::Weekly),
            ("wekelijks lezen", Repeat::Weekly),
            ("maandelijks lezen", Repeat::Monthly),
            ("elk jaar lezen", Repeat::Yearly),
            ("jaarlijks lezen", Repeat::Yearly),
            ("om de twee weken lezen", Repeat::Biweekly),
            ("doordeweeks lezen", Repeat::Weekdays),
        ];
        for (s, rep) in cases {
            let r = p(s);
            assert_eq!((r.repeat, r.title.as_str()), (rep, "lezen"), "{s}");
        }
        let r = p("elke maandag om 9 uur sport");
        assert_eq!((r.repeat, r.date, r.start, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), Some(t(9, 0)), "sport"));
        assert_eq!(p("maandags zwemmen").repeat, Repeat::Weekly);
        assert_eq!(p("x maandag tot vrijdag").repeat, Repeat::Weekdays);
        let r = p("taak boodschappen doen");
        assert_eq!((r.kind, r.title.as_str()), (Kind::Task, "boodschappen doen"));
        assert_eq!(p("x #werk").category, Some(Category::Work));
        assert_eq!(p("x #gezondheid").category, Some(Category::Health));
        assert_eq!(p("x #vrienden").category, Some(Category::Social));
        assert_eq!(p("x #persoonlijk").category, Some(Category::Personal));
    }

    #[test]
    fn nl_false_positives() {
        assert_eq!(p("Photo op tomorrow").title, "Photo op");
        assert_eq!(p("Pick up van tomorrow").title, "Pick up van");
        assert_eq!(p("Om mani padme").start, None);
        assert_eq!(p("Elf costume tomorrow").title, "Elf costume");
    }

    // --- Ukrainian -----------------------------------------------------------

    #[test]
    fn uk_relative_days() {
        assert_eq!(p("сьогодні кіно").date, Some(today()));
        assert_eq!(p("сьогодні кіно").title, "кіно");
        assert_eq!(p("завтра нарада").date, Some(d(2026, 11, 16)));
        assert_eq!(p("післязавтра свято").date, Some(d(2026, 11, 17)));
        assert_eq!(p("вчора").date, Some(d(2026, 11, 14)));
        assert_eq!(p("учора").date, Some(d(2026, 11, 14)));
        assert_eq!(p("позавчора").date, Some(d(2026, 11, 13)));
        let r = p("сьогодні ввечері кіно");
        assert_eq!((r.start, r.title.as_str()), (Some(t(19, 0)), "кіно"));
        assert_eq!(p("вранці біг").start, Some(t(9, 0)));
        assert_eq!(p("вночі о 2").start, Some(t(2, 0)));
    }

    #[test]
    fn uk_weekdays_and_apostrophes() {
        let r = p("дзвінок у понеділок");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "дзвінок"));
        assert_eq!(p("в середу").date, Some(d(2026, 11, 18)));
        assert_eq!(p("у четвер").date, Some(d(2026, 11, 19)));
        assert_eq!(p("у суботу").date, Some(d(2026, 11, 21)));
        assert_eq!(p("в неділю").date, Some(today()));
        // Typewriter, typographic and modifier-letter apostrophes.
        for s in ["у п'ятницю кава", "у п’ятницю кава", "у пʼятницю кава"] {
            let r = p(s);
            assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 20)), "кава"), "{s}");
        }
        assert_eq!(p("наступного понеділка").date, Some(d(2026, 11, 23)));
        assert_eq!(p("наступну середу").date, Some(d(2026, 11, 25)));
        assert_eq!(p("x наступного тижня").date, Some(d(2026, 11, 16)));
        assert_eq!(p("x наступного місяця").date, Some(d(2026, 12, 1)));
        assert_eq!(p("x наступного року").date, Some(d(2027, 1, 1)));
        let r = parse("у п'ятницю наступного тижня", d(2026, 11, 18));
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 27)), ""));
    }

    #[test]
    fn uk_dates_and_times() {
        let r = p("16 листопада день народження");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "день народження"));
        assert_eq!(p("x 1 січня").date, Some(d(2027, 1, 1)));
        assert_eq!(p("x 8 березня 2027").date, Some(d(2027, 3, 8)));
        let r = p("нарада завтра о 15");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "нарада"));
        assert_eq!(p("о 15 нарада").start, Some(t(15, 0)));
        assert_eq!(p("о 15 нарада").title, "нарада");
        assert_eq!(p("зустріч о 15:30").start, Some(t(15, 30)));
        assert_eq!(p("x об 11").start, Some(t(11, 0)));
        assert_eq!(p("x о 9 ранку").start, Some(t(9, 0)));
        assert_eq!(p("x о 7 вечора").start, Some(t(19, 0)));
        assert_eq!(p("x о 3 дня").start, Some(t(15, 0)));
        assert_eq!(p("x о 15 годині").start, Some(t(15, 0)));
        assert_eq!(p("x о 15 годині").title, "x");
        let r = p("у п'ятницю о 10 футбол");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 20)), Some(t(10, 0)), "футбол"));
        let r = p("з 10 до 12 лекція");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "лекція"));
        let r = p("x між 10 та 12");
        assert_eq!((r.start, r.end), (Some(t(10, 0)), Some(t(12, 0))));
    }

    #[test]
    fn uk_ru_preposition_o_false_positives() {
        for s in ["звіт о 5 задачах", "Книга о 3 мушкетёрах", "Разговор о 2 проектах"] {
            let r = p(s);
            assert_eq!((r.start, r.title.as_str()), (None, s), "{s}");
        }
    }

    #[test]
    fn uk_durations_repeats_tasks() {
        assert_eq!(p("нарада 1 год").duration_min, Some(60));
        assert_eq!(p("нарада 1 год").title, "нарада");
        assert_eq!(p("перерва 30 хв").duration_min, Some(30));
        assert_eq!(p("x 2 години").duration_min, Some(120));
        assert_eq!(p("x 1,5 год").duration_min, Some(90));
        assert_eq!(p("x 30хв").duration_min, Some(30));
        assert_eq!(p("x півгодини").duration_min, Some(30));
        assert_eq!(p("x півтори години").duration_min, Some(90));
        assert_eq!(p("x на 2 години").duration_min, Some(120));
        let r = p("через 3 дні вечеря");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 18)), "вечеря"));
        assert_eq!(p("через тиждень").date, Some(d(2026, 11, 22)));
        assert_eq!(p("через 2 тижні").date, Some(d(2026, 11, 29)));
        assert_eq!(p("через місяць").date, Some(d(2026, 12, 15)));
        assert_eq!(p("через 2 години подзвонити").title, "через 2 години подзвонити");
        let cases = [
            ("щодня зарядка", Repeat::Daily),
            ("кожного дня зарядка", Repeat::Daily),
            ("щотижня зарядка", Repeat::Weekly),
            ("кожного тижня зарядка", Repeat::Weekly),
            ("щомісяця зарядка", Repeat::Monthly),
            ("щороку зарядка", Repeat::Yearly),
            ("кожні два тижні зарядка", Repeat::Biweekly),
            ("раз на тиждень зарядка", Repeat::Weekly),
            ("по буднях зарядка", Repeat::Weekdays),
        ];
        for (s, rep) in cases {
            let r = p(s);
            assert_eq!((r.repeat, r.title.as_str()), (rep, "зарядка"), "{s}");
        }
        let r = p("кожного понеділка о 9 планування");
        assert_eq!((r.repeat, r.date, r.start, r.title.as_str()), (Repeat::Weekly, Some(d(2026, 11, 16)), Some(t(9, 0)), "планування"));
        assert_eq!(p("кожну середу").date, Some(d(2026, 11, 18)));
        assert_eq!(p("по понеділках басейн").repeat, Repeat::Weekly);
        let r = p("щоп'ятниці");
        assert_eq!((r.repeat, r.date), (Repeat::Weekly, Some(d(2026, 11, 20))));
        assert_eq!(p("x з понеділка по п'ятницю").repeat, Repeat::Weekdays);
        let r = p("завдання купити хліб завтра");
        assert_eq!((r.kind, r.title.as_str(), r.date), (Kind::Task, "купити хліб", Some(d(2026, 11, 16))));
        assert_eq!(p("Завдання: звіт").kind, Kind::Task);
        assert_eq!(p("x #робота").category, Some(Category::Work));
        assert_eq!(p("x #здоров'я").category, Some(Category::Health));
        assert_eq!(p("x #здоров’я").category, Some(Category::Health));
        assert_eq!(p("x #друзі").category, Some(Category::Social));
        assert_eq!(p("x #особисте").category, Some(Category::Personal));
        assert_eq!(p("x #інше").category, Some(Category::Other));
    }

    // --- mixed / regressions -------------------------------------------------

    #[test]
    fn mixed_language_inputs() {
        let r = p("Call Oma morgen um 15 Uhr #familie");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(15, 0)), "Call Oma #familie"));
        let r = p("Standup demain 9:30 #work");
        assert_eq!((r.date, r.start, r.category), (Some(d(2026, 11, 16)), Some(t(9, 30)), Some(Category::Work)));
        let r = p("Встреча mañana a las 10");
        assert_eq!((r.date, r.start, r.title.as_str()), (Some(d(2026, 11, 16)), Some(t(10, 0)), "Встреча"));
    }

    #[test]
    fn english_titles_with_foreign_lookalikes() {
        let cases = [
            "La La Land tomorrow",
            "Le Mans trip friday",
            "I am tomorrow",
            "Meeting with Jan tomorrow",
            "Sam lunch tomorrow",
            "Concert in Den Haag tomorrow",
            "Team en route tomorrow",
            "Breakfast de luxe tomorrow",
            "Lunch in Paris tomorrow",
        ];
        for s in cases {
            let r = p(s);
            let want = if s.ends_with("friday") { d(2026, 11, 20) } else { d(2026, 11, 16) };
            assert_eq!(r.date, Some(want), "{s}");
            assert_eq!(r.title, s.rsplit_once(' ').unwrap().0, "{s}");
            assert_eq!((r.start, r.repeat, r.priority), (None, Repeat::None, Pr::None), "{s}");
        }
        for s in ["Mars mission 12", "Jan meeting", "Ma birthday", "Mayo clinic visit", "Sept items list"] {
            assert_eq!((p(s).date, p(s).title), (None, s.to_string()), "{s}");
        }
    }

    #[test]
    fn foreign_month_names_need_day_first() {
        for s in ["Bruno Mars 2 tickets", "noviembre 12 fiesta", "mai 5", "Mardi Gras party", "Rent van 3-4 days"] {
            let r = p(s);
            assert_eq!((r.date, r.start, r.title.as_str()), (None, None, s), "{s}");
        }
        assert_eq!(p("x 2 mars").date, Some(d(2027, 3, 2)));
        assert_eq!(p("x 5 mai").date, Some(d(2027, 5, 5)));
        assert_eq!(p("x 12 de noviembre").date, Some(d(2027, 11, 12)));
        // English and Russian month-first stay supported.
        assert_eq!(p("Sept 5 party").date, Some(d(2027, 9, 5)));
        assert_eq!(p("ноябрь 20").date, Some(d(2026, 11, 20)));
        let r = p("Workshop von 10 bis 12 im Raum 3");
        assert_eq!((r.start, r.end, r.title.as_str()), (Some(t(10, 0)), Some(t(12, 0)), "Workshop im Raum 3"));
    }

    #[test]
    fn explicit_date_after_weekday_wins() {
        let r = p("Monday, Nov 16 party");
        assert_eq!((r.date, r.title.as_str()), (Some(d(2026, 11, 16)), "party"));
        let r = p("friday 12.12");
        assert_eq!(r.date, Some(d(2026, 12, 12)));
        // A weekday with a modifier keeps its own date; a later date stays in the title.
        let r = p("next friday 12 nov");
        assert_eq!(r.date, Some(d(2026, 11, 27)));
    }

    #[test]
    fn resolve_multilingual() {
        let (s, e, all) = resolve_event(&p("Termin morgen 15 Uhr 2 Std"), dt(2026, 11, 15, 10, 0), 60);
        assert!(!all);
        assert_eq!((s, e), (dt(2026, 11, 16, 15, 0), dt(2026, 11, 16, 17, 0)));
        let (s, e, _) = resolve_event(&p("de 22h à 2h fête"), dt(2026, 11, 15, 10, 0), 60);
        assert_eq!((s, e), (dt(2026, 11, 15, 22, 0), dt(2026, 11, 16, 2, 0)));
        let (s, e, all) = resolve_event(&p("16 листопада"), dt(2026, 11, 15, 10, 0), 60);
        assert!(all);
        assert_eq!((s, e), (dt(2026, 11, 16, 0, 0), dt(2026, 11, 17, 0, 0)));
    }

    #[test]
    fn multilingual_fuzz_no_panic() {
        const V: &[&str] = &[
            "!", "!!", "!!!", "p1", "p2", "p3", "urgent", "important", "asap", "срочно", "важно", "не", "not", "nicht",
            "терміново", "dringend", "wichtig", "urgente", "belangrijk", "#high", "#low", "#важно", "#здоров'я", "'",
            "s", "avonds", "um", "Uhr", "uhr", "om", "uur", "à", "a", "las", "la", "le", "el", "de", "du", "soir",
            "matin", "tarde", "noche", "mañana", "morgen", "früh", "abends", "heute", "demain", "hoy", "vandaag",
            "сьогодні", "о", "об", "у", "п'ятницю", "пʼятницю", "понеділка", "наступного", "тижня", "nächste",
            "Woche", "semaine", "prochaine", "semana", "que", "viene", "volgende", "week", "15h", "15h30", "9u30",
            "15uhr", "1h", "h", "heures", "horas", "год", "годині", "хв", "Std", "Std.", "Min", "16.", "16", "November",
            "novembre", "noviembre", "листопада", "après", "-", "demain", "midi", "minuit", "una", "jeden", "Tag",
            "tous", "les", "jours", "cada", "todos", "los", "lunes", "elke", "dag", "щодня", "кожного", "раз", "на",
            "in", "dans", "en", "over", "dentro", "через", "3", "drei", "trois", "tres", "drie", "три", "Tagen",
            "jours", "días", "dagen", "дні", "von", "bis", "tot", "hasta", "zwischen", "und", "entre", "et", "y",
            "tussen", "між", "та", "halbe", "Stunde", "demi", "heure", "media", "hora", "half", "kwartier", "eine",
            "une", "een", "aufgabe", "tâche", "tarea", "taak", "завдання", "#arbeit", "#travail", "Montag", "lundi",
            "maandag", ",", ".", ":", "(", ")", "12.11", "2026", "\u{2bc}", "’", "", " ",
        ];
        let mut st: u64 = 0xD1B5_4A32_D192_ED03;
        let mut rnd = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        let todays = [today(), d(2028, 2, 29), d(2026, 12, 31), NaiveDate::MAX, NaiveDate::MIN];
        for it in 0..40_000usize {
            let mut s = String::new();
            for _ in 0..(rnd() % 10) {
                let r = rnd();
                if r % 11 == 0 {
                    s.push(char::from_u32((rnd() % 0x3000) as u32).unwrap_or('x'));
                } else {
                    s.push_str(V[(r as usize / 11) % V.len()]);
                }
                if rnd() % 3 != 0 {
                    s.push(' ');
                }
            }
            let day = todays[it % todays.len()];
            let r = parse(&s, day);
            assert!(r.title.len() <= s.len(), "{s:?}");
            let now = day.and_time(t((rnd() % 24) as u32, (rnd() % 60) as u32));
            let (a, b, _) = resolve_event(&r, now, (rnd() % 3000) as u32);
            assert!(b >= a, "{s:?}");
        }
    }

    #[test]
    fn random_unicode_never_panics() {
        let mut st: u64 = 0x2545_F491_4F6C_DD1D;
        let mut rnd = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        // Bias towards characters the tokenizer treats specially.
        const SPECIAL: &[char] = &['!', '#', '\'', '’', '\u{2bc}', '.', ':', ',', '-', '–', '@', '(', ')', ' ', '1', '9', 'h', 'u'];
        for _ in 0..20_000 {
            let len = (rnd() % 24) as usize;
            let s: String = (0..len)
                .map(|_| {
                    let r = rnd();
                    if r % 3 == 0 {
                        SPECIAL[(r as usize / 3) % SPECIAL.len()]
                    } else {
                        char::from_u32((rnd() % 0x11_0000) as u32).unwrap_or('\u{fffd}')
                    }
                })
                .collect();
            let r = parse(&s, today());
            let _ = resolve_event(&r, dt(2026, 11, 15, 12, 0), 60);
        }
    }

    #[test]
    fn number_words_all_languages() {
        let durs = [
            ("x zwei Stunden", 120),
            ("x deux heures", 120),
            ("x dos horas", 120),
            ("x twee uur", 120),
            ("x дві години", 120),
            ("x drei Minuten", 3),
            ("x une heure", 60),
            ("x una hora", 60),
            ("x een uur", 60),
        ];
        for (s, m) in durs {
            assert_eq!((p(s).duration_min, p(s).title), (Some(m), "x".to_string()), "{s}");
        }
        let dates = [
            ("x in zwei Tagen", 2),
            ("x dans deux jours", 2),
            ("x en dos días", 2),
            ("x over twee dagen", 2),
            ("x через два дні", 2),
            ("x in fünf Tagen", 5),
            ("x dans dix jours", 10),
        ];
        for (s, n) in dates {
            assert_eq!(p(s).date, add_days(today(), n), "{s}");
        }
    }

    #[test]
    fn parts_of_day_all_languages() {
        let cases = [
            ("x heute Nacht", 20),
            ("x am Morgen", 9),
            ("x nachmittags", 14),
            ("x abends", 19),
            ("x le soir", 19),
            ("x le matin", 9),
            ("x l'après-midi", 14),
            ("x esta tarde", 14),
            ("x en la noche", 20),
            ("x in de avond", 19),
            ("x 's ochtends", 9),
            ("x ввечері", 19),
            ("x увечері", 19),
            ("x зранку", 9),
        ];
        for (s, h) in cases {
            let r = p(s);
            assert_eq!((r.start, r.title.as_str()), (Some(t(h, 0)), "x"), "{s}");
        }
        // A part of day plus an hour: "abends um 8", "ввечері о 8", "'s avonds om 7".
        assert_eq!(p("x abends um 8").start, Some(t(20, 0)));
        assert_eq!(p("x ввечері о 8").start, Some(t(20, 0)));
        assert_eq!(p("x 's avonds om 7").start, Some(t(19, 0)));
        assert_eq!(p("x esta noche a las 9").start, Some(t(21, 0)));
        // "tarde" on its own means "late".
        assert_eq!(p("llegar tarde").start, None);
    }

    #[test]
    fn compact_european_hours() {
        // with a preposition or a date in front: always a time
        assert_eq!(p("x à 2h").start, Some(t(14, 0)));
        assert_eq!(p("x um 7h").start, Some(t(19, 0)));
        assert_eq!(p("x demain 8h").start, Some(t(8, 0)));
        // glued "uhr" / "uur" is unambiguous
        assert_eq!(p("x 9uhr").start, Some(t(9, 0)));
        assert_eq!(p("x 9uur").start, Some(t(9, 0)));
        // with minutes from 6 o'clock, or 13+ on its own
        assert_eq!(p("x 7h45").start, Some(t(7, 45)));
        assert_eq!(p("x 18h").start, Some(t(18, 0)));
        // otherwise a duration, as before
        for (s, m) in [("x 1h30", 90), ("x 3h", 180), ("x 8h", 480)] {
            let r = p(s);
            assert_eq!((r.start, r.duration_min), (None, Some(m)), "{s}");
        }
        assert_eq!(p("x 25h").start, None);
        assert_eq!(p("x 15h75").start, None);
    }

    #[test]
    fn hour_words_after_13_are_times() {
        assert_eq!(p("x 15 heures").start, Some(t(15, 0)));
        assert_eq!(p("x 15 uur").start, Some(t(15, 0)));
        assert_eq!(p("x 17 часов").start, Some(t(17, 0)));
        // small numbers stay durations without a preposition
        assert_eq!(p("x 2 heures").duration_min, Some(120));
        assert_eq!(p("x 2 uur").duration_min, Some(120));
        assert_eq!(p("x 2 heures").start, None);
    }

    #[test]
    fn spanish_preposition_pairs_are_absorbed() {
        for s in ["x a las 15", "x sobre las 15", "x hacia las 15", "x desde las 15"] {
            let r = p(s);
            assert_eq!((r.start, r.title.as_str()), (Some(t(15, 0)), "x"), "{s}");
        }
        // "las" alone is not a preposition
        assert_eq!(p("las 15 velas").start, None);
        assert_eq!(p("las 15 velas").title, "las 15 velas");
    }

    #[test]
    fn strict_prepositions_at_start_or_after_date() {
        assert_eq!(p("à 5 cours de yoga").start, Some(t(17, 0)));
        assert_eq!(p("demain à 5 cours").start, Some(t(17, 0)));
        assert_eq!(p("cours de yoga à 5 élèves").start, None);
        let r = p("de 9 a 13 turno");
        assert_eq!((r.start, r.end), (Some(t(9, 0)), Some(t(13, 0))));
        // a following date word confirms the time
        let r = p("cours à 5 demain");
        assert_eq!((r.start, r.date, r.title.as_str()), (Some(t(17, 0)), Some(d(2026, 11, 16)), "cours"));
    }

    #[test]
    fn hashtag_tokenizer_handles_apostrophes() {
        let r = p("Run #здоров'я tomorrow");
        assert_eq!((r.category, r.title.as_str()), (Some(Category::Health), "Run"));
        // An apostrophe that does not sit between letters ends the tag.
        let r = p("#work's done");
        assert_eq!(r.category, None);
        assert_eq!(p("#work' done").category, Some(Category::Work));
    }

    #[test]
    fn prio_and_title_cleanup_together() {
        let r = p("Urgent: Meeting tomorrow at 3pm #work");
        assert_eq!((r.priority, r.title.as_str(), r.category), (Pr::High, "Meeting", Some(Category::Work)));
        let r = p("Deploy – asap – tomorrow");
        assert_eq!((r.priority, r.title.as_str()), (Pr::High, "Deploy"));
        let r = p("не важно");
        assert_eq!((r.priority, r.title.as_str()), (Pr::Low, ""));
        let r = p("urgent important");
        assert_eq!((r.priority, r.title.as_str()), (Pr::High, "urgent"));
    }

    // --- adversarial round 2 ---------------------------------------------------

    /// (title, date, start, end) in one tuple for compact table tests.
    type Tdse = (String, Option<NaiveDate>, Option<NaiveTime>, Option<NaiveTime>);

    fn tdse(s: &str) -> Tdse {
        let r = p(s);
        (r.title, r.date, r.start, r.end)
    }

    #[test]
    fn adv2_english_titles_with_short_foreign_words() {
        for s in [
            "Meeting om Bob",
            "Pay rent à Paris",
            "Plan a trip",
            "Call Dan",
            "Lunch el Mono",
            "Dinner at Le Bernardin",
            "Watch El Camino",
            "Read Le Monde",
            "Concert la la land",
            "Book van 3 days",
            "Meeting van Dam",
            "Meet van Gogh exhibit",
            "Pour 2 drinks",
            "Para 2 sailing",
            "Am I late",
            "Am 5 meeting",
            "Meeting le 5",
            "The Le Mans race",
            "Hasta la vista",
            "Watch over 3 days",
            "Movie la vie en rose",
            "Gym en route",
            "Coffee y bagels",
            "Project de 3 a 4 people",
            "Rent a car voor 3 days",
            "Buy une baguette",
            "Elf movie night",
            "Mar a Lago trip",
            "Bruno Mars 2 tickets",
            "May the force",
            "Score 3-1 win",
            "Team of 5 to 7 people",
            "Chapters 3 to 5",
            "Hello 7/11",
            "Pay 1/2 rent",
            "Shift 3-5",
            "Halb Zeit",
            "Pays half past due",
        ] {
            assert_eq!(tdse(s), (s.to_string(), None, None, None), "{s}");
        }
        for (s, title) in [
            ("Lunch el Mono tomorrow", "Lunch el Mono"),
            ("Visit El Paso tomorrow", "Visit El Paso"),
            ("Lunch at Del Taco tomorrow", "Lunch at Del Taco"),
            ("Del Taco tomorrow", "Del Taco"),
            ("Avant-garde show tomorrow", "Avant-garde show"),
            ("Sell van tomorrow", "Sell van"),
            ("Pour concrete tomorrow", "Pour concrete"),
        ] {
            assert_eq!(tdse(s), (title.to_string(), Some(d(2026, 11, 16)), None, None), "{s}");
        }
        assert_eq!(tdse("Trip to Las Vegas on friday"), ("Trip to Las Vegas".into(), Some(d(2026, 11, 20)), None, None));
        assert_eq!(tdse("Concert at La Scala at 8"), ("Concert at La Scala".into(), None, Some(t(8, 0)), None));
        assert_eq!(tdse("Call Ana y Bob a las 5"), ("Call Ana y Bob".into(), None, Some(t(17, 0)), None));
        assert_eq!(tdse("Ab workout at 5"), ("Ab workout".into(), None, Some(t(17, 0)), None));
    }

    #[test]
    fn adv2_russian_titles_stay_put() {
        for s in [
            "Позвонить маме о 5 задачах",
            "Встреча о проекте",
            "Купить 2 хлеба",
            "Сходить в магазин",
            "Лекция у профессора",
            "Заехать к маме",
            "Фильм о любви",
            "Встреча с де Голлем",
            "Встреча с Ла Скала",
            "Встреча et cetera",
            "Купить en масло",
            "Встреча с Колей",
            "Встреча с 5 друзьями",
            "Книга 1984",
            "Купить 10 яиц",
            "Пробежка 5 км",
            "Отправить письмо до 18",
            "Обсудить что важно для клиента",
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.date, r.start, r.priority), (s, None, None, Pr::None), "{s}");
        }
    }

    #[test]
    fn adv2_russian_day_counts_are_not_pm() {
        // "дня" is both "p.m." ("в 3 дня") and "days" ("на 3 дня").
        for s in ["Поездка на 3 дня", "Командировка 3 дня", "3 дня назад", "Поездка на 2-3 дня", "Отпуск на два дня"] {
            assert_eq!(tdse(s), (s.to_string(), None, None, None), "{s}");
        }
        let r = p("Отпуск на 2 дня в пятницу");
        assert_eq!((r.title.as_str(), r.date, r.start, r.all_day), ("Отпуск на 2 дня", Some(d(2026, 11, 20)), None, true));
        // ... while the afternoon reading still works after a preposition or a date.
        assert_eq!(tdse("в 3 дня обед"), ("обед".into(), None, Some(t(15, 0)), None));
        assert_eq!(tdse("завтра в 3 дня"), ("".into(), Some(d(2026, 11, 16)), Some(t(15, 0)), None));
        assert_eq!(tdse("около 3 дня обед"), ("обед".into(), None, Some(t(15, 0)), None));
        assert_eq!(tdse("Обід о 3 дня"), ("Обід".into(), None, Some(t(15, 0)), None));
        assert_eq!(tdse("Встреча в 2 часа дня"), ("Встреча".into(), None, Some(t(14, 0)), None));
        assert_eq!(tdse("с 2 до 3 дня встреча"), ("встреча".into(), None, Some(t(14, 0)), Some(t(15, 0))));
        assert_eq!(tdse("в 3:30 дня"), ("".into(), None, Some(t(15, 30)), None));
    }

    #[test]
    fn adv2_quantities_after_time_prepositions() {
        for s in ["Забег в 5 км", "Скидка в 10 %", "Урок в 10 классе", "Run at 5 km pace", "Купить в 2 раза больше"] {
            assert_eq!(tdse(s), (s.to_string(), None, None, None), "{s}");
        }
        assert_eq!(tdse("Встреча в 5"), ("Встреча".into(), None, Some(t(17, 0)), None));
        assert_eq!(tdse("Run at 5 tomorrow"), ("Run".into(), Some(d(2026, 11, 16)), Some(t(17, 0)), None));
    }

    #[test]
    fn adv2_ranges_ending_on_a_24h_clock_start_in_the_morning() {
        assert_eq!(tdse("Schicht von 6 bis 14 Uhr"), ("Schicht".into(), None, Some(t(6, 0)), Some(t(14, 0))));
        assert_eq!(tdse("Dienst van 7 tot 15"), ("Dienst".into(), None, Some(t(7, 0)), Some(t(15, 0))));
        assert_eq!(tdse("7 to 15 shift"), ("shift".into(), None, Some(t(7, 0)), Some(t(15, 0))));
        assert_eq!(p("Schicht von 6 bis 14 Uhr").duration_min, Some(480));
        // the afternoon guess stays for 12-hour ranges
        assert_eq!(tdse("tomorrow 3-5 call"), ("call".into(), Some(d(2026, 11, 16)), Some(t(15, 0)), Some(t(17, 0))));
        assert_eq!(tdse("from 2 to 4 tea"), ("tea".into(), None, Some(t(14, 0)), Some(t(16, 0))));
        assert_eq!(tdse("1-3pm call"), ("call".into(), None, Some(t(13, 0)), Some(t(15, 0))));
        assert_eq!(tdse("Turno de 8 a 16"), ("Turno".into(), None, Some(t(8, 0)), Some(t(16, 0))));
        assert_eq!(tdse("Смена с 8 до 20"), ("Смена".into(), None, Some(t(8, 0)), Some(t(20, 0))));
    }

    #[test]
    fn adv2_slash_numbers_are_not_hours() {
        assert_eq!(tdse("Vuelo el 3/12 a las 6:45"), ("Vuelo el 3/12".into(), None, Some(t(6, 45)), None));
        assert_eq!(tdse("Vol le 3/12 à 6h45"), ("Vol le 3/12".into(), None, Some(t(6, 45)), None));
        assert_eq!(tdse("Anna tomorrow 12/1"), ("Anna 12/1".into(), Some(d(2026, 11, 16)), None, None));
        assert_eq!(tdse("Pay 1/2 rent at 5"), ("Pay 1/2 rent".into(), None, Some(t(17, 0)), None));
    }

    #[test]
    fn adv2_item_spans_are_not_time_ranges() {
        for s in ["Read pages 10 to 20", "Read pages 10-20", "Kapitel 10-12 lesen", "Ejercicios 10 a 20", "Episodes 7-9"] {
            assert_eq!(tdse(s), (s.to_string(), None, None, None), "{s}");
        }
        assert_eq!(tdse("Work 9-17"), ("Work".into(), None, Some(t(9, 0)), Some(t(17, 0))));
        // an explicit preposition still makes it a time
        assert_eq!(tdse("pages from 10 to 12"), ("pages".into(), None, Some(t(10, 0)), Some(t(12, 0))));
    }

    #[test]
    fn adv2_fractional_clock_times() {
        assert_eq!(tdse("Meeting at half past 5"), ("Meeting".into(), None, Some(t(17, 30)), None));
        assert_eq!(tdse("Meeting half past five pm"), ("Meeting".into(), None, Some(t(17, 30)), None));
        assert_eq!(tdse("Call at quarter to 9"), ("Call".into(), None, Some(t(8, 45)), None));
        assert_eq!(tdse("Standup quarter past 10 tomorrow"), ("Standup".into(), Some(d(2026, 11, 16)), Some(t(10, 15)), None));
        // German "halb 5" is 4:30 (the half hour *before* five)
        assert_eq!(tdse("Kita abholen um halb 5"), ("Kita abholen".into(), None, Some(t(16, 30)), None));
        assert_eq!(tdse("Frühstück morgens um halb 8"), ("Frühstück".into(), None, Some(t(7, 30)), None));
        assert_eq!(tdse("Treffen um halb 12"), ("Treffen".into(), None, Some(t(11, 30)), None));
        assert_eq!(tdse("morgen halb 3 Zahnarzt"), ("Zahnarzt".into(), Some(d(2026, 11, 16)), Some(t(14, 30)), None));
        assert_eq!(tdse("um halb 1 Uhr Mittag"), ("Mittag".into(), None, Some(t(12, 30)), None));
        // Spanish / French "y media", "et demie", "y cuarto"
        assert_eq!(tdse("Tren mañana a las 8 y media"), ("Tren".into(), Some(d(2026, 11, 16)), Some(t(8, 30)), None));
        assert_eq!(tdse("Llamada a las 5 y cuarto"), ("Llamada".into(), None, Some(t(17, 15)), None));
        assert_eq!(tdse("a la una y media"), ("".into(), None, Some(t(13, 30)), None));
        assert_eq!(tdse("Cours à 8 heures et demie"), ("Cours".into(), None, Some(t(8, 30)), None));
        assert_eq!(tdse("Cours à 8h et demie"), ("Cours".into(), None, Some(t(8, 30)), None));
        assert_eq!(tdse("demain 9h et quart réunion"), ("réunion".into(), Some(d(2026, 11, 16)), Some(t(9, 15)), None));
        // durations with halves are untouched
        assert_eq!(p("half an hour walk").duration_min, Some(30));
        assert_eq!(p("Halbe Stunde Pause").duration_min, Some(30));
        assert_eq!(p("una hora y media").duration_min, Some(90));
        assert_eq!(p("Gym durante 1 hora y media").duration_min, Some(90));
        let r = p("Film 2h et demie");
        assert_eq!((r.title.as_str(), r.duration_min, r.start), ("Film", Some(150), None));
        // Dutch "om half 3" (2:30) is deliberately left alone
        assert_eq!(p("x om half 3").start, None);
    }

    #[test]
    fn adv2_foreign_before_and_from() {
        let fri = Some(d(2026, 11, 20));
        assert_eq!(tdse("Payer le loyer avant vendredi"), ("Payer le loyer".into(), fri, None, None));
        assert_eq!(tdse("Rendre le rapport avant le 3 décembre"), ("Rendre le rapport".into(), Some(d(2026, 12, 3)), None, None));
        assert_eq!(tdse("Pagar antes del viernes"), ("Pagar".into(), fri, None, None));
        assert_eq!(tdse("Pagar hasta el viernes"), ("Pagar".into(), fri, None, None));
        let r = p("Tâche: payer le loyer avant vendredi");
        assert_eq!((r.kind, r.title.as_str(), r.date), (Kind::Task, "payer le loyer", fri));
        assert_eq!(tdse("Treffen ab 18 Uhr"), ("Treffen".into(), None, Some(t(18, 0)), None));
        assert_eq!(tdse("Party ab 20"), ("Party".into(), None, Some(t(20, 0)), None));
        assert_eq!(tdse("ab 5 Leute"), ("ab 5 Leute".into(), None, None, None));
    }

    #[test]
    fn adv2_bangs_next_to_other_punctuation() {
        for s in ["Really?!!", "What?!!!", "Hello world !!!?", "buy milk!!", "wow!!!", "!!task"] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.priority, r.kind), (s, Pr::None, Kind::Event), "{s}");
        }
        assert_eq!((p("Call mom (!!!)").title, p("Call mom (!!!)").priority), ("Call mom".to_string(), Pr::High));
        assert_eq!((p("Call (!!) mom").title, p("Call (!!) mom").priority), ("Call mom".to_string(), Pr::Medium));
        assert_eq!((p("buy milk !!.").title, p("buy milk !!.").priority), ("buy milk".to_string(), Pr::Medium));
    }

    #[test]
    fn adv2_priority_words_take_their_bang() {
        for (s, title, pr) in [
            ("important!!!", "", Pr::High),
            ("Call mom urgent!", "Call mom", Pr::High),
            ("Call mom urgent!!", "Call mom", Pr::High),
            ("mom urgent!?", "mom", Pr::High),
            ("Отчёт не срочно!", "Отчёт", Pr::Low),
            ("Steuer wichtig!", "Steuer", Pr::High),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.priority), (title, pr), "{s}");
        }
    }

    #[test]
    fn adv2_edge_priority_words() {
        // "важно" / "важливо" / "wichtig" count at the start or the end, not inside a sentence.
        for s in ["Обсудить что важно для клиента", "Was wichtig ist besprechen", "Сказати що важливо для нас"] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.priority), (s, Pr::None), "{s}");
        }
        for (s, title, pr) in [
            ("Это важно", "Это", Pr::High),
            ("важно: купить билеты", "купить билеты", Pr::High),
            ("важливо оплатити рахунок", "оплатити рахунок", Pr::High),
            ("Termin wichtig morgen", "Termin", Pr::High),
            ("не важно позвонить", "позвонить", Pr::Low),
            ("Это не важно", "Это", Pr::Low),
            ("nicht wichtig", "", Pr::Low),
            // adverbs still count anywhere
            ("Позвонить срочно маме", "Позвонить маме", Pr::High),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.priority), (title, pr), "{s}");
        }
    }

    #[test]
    fn adv2_markdown_checklist_prefix() {
        for (s, title) in [("- [ ] fix", "fix"), ("- [] fix tomorrow", "fix"), ("-  [ ] spaced", "spaced"), ("[ ] [ ] x", "x")] {
            let r = p(s);
            assert_eq!((r.kind, r.title.as_str()), (Kind::Task, title), "{s}");
        }
        assert_eq!(p("- [] fix tomorrow").date, Some(d(2026, 11, 16)));
    }

    #[test]
    fn adv2_priority_and_task_markers_together() {
        for (s, kind, title, pr) in [
            ("! task !!", Kind::Task, "task", Pr::Medium),
            ("!!!", Kind::Event, "", Pr::High),
            ("!!", Kind::Event, "", Pr::Medium),
            ("!", Kind::Task, "", Pr::None),
            ("!!!!", Kind::Event, "", Pr::High),
            ("!!!!!!!!!!", Kind::Event, "", Pr::High),
            ("!!! !!!", Kind::Event, "", Pr::High),
            ("! !!", Kind::Task, "", Pr::Medium),
            ("! buy milk", Kind::Task, "buy milk", Pr::None),
            ("! buy milk !!", Kind::Task, "buy milk", Pr::Medium),
            ("! buy milk !!!", Kind::Task, "buy milk", Pr::High),
            ("!! buy milk", Kind::Event, "buy milk", Pr::Medium),
            ("!p1 fix bug", Kind::Task, "fix bug", Pr::High),
            ("p1", Kind::Event, "", Pr::High),
            ("p1 fix bug", Kind::Event, "fix bug", Pr::High),
            ("fix bug p1", Kind::Event, "fix bug", Pr::High),
            ("Call p1 Dan", Kind::Event, "Call Dan", Pr::High),
            ("task fix bug p2", Kind::Task, "fix bug", Pr::Medium),
            ("task: p1", Kind::Task, "", Pr::High),
            ("task !!! fix server", Kind::Task, "fix server", Pr::High),
            ("todo: !! fix", Kind::Task, "fix", Pr::Medium),
            ("- !!! fix", Kind::Task, "fix", Pr::High),
            ("[ ] !! buy milk", Kind::Task, "buy milk", Pr::Medium),
            ("- [ ] p3 fix", Kind::Task, "fix", Pr::Low),
            ("Fix bug #p2 !!!", Kind::Event, "Fix bug", Pr::High),
            ("!! p3", Kind::Event, "", Pr::Medium),
            ("задача !!! починить сервер", Kind::Task, "починить сервер", Pr::High),
            ("Aufgabe: Steuer !!", Kind::Task, "Steuer", Pr::Medium),
        ] {
            let r = p(s);
            assert_eq!((r.kind, r.title.as_str(), r.priority), (kind, title, pr), "{s}");
        }
        let r = p("! tomorrow call mom !!!");
        assert_eq!((r.kind, r.title.as_str(), r.date, r.priority, r.all_day), (Kind::Task, "call mom", Some(d(2026, 11, 16)), Pr::High, false));
        let r = p("Fix p1 server tomorrow at 5");
        assert_eq!((r.title.as_str(), r.start, r.priority), ("Fix server", Some(t(17, 0)), Pr::High));
    }

    #[test]
    fn adv2_native_speaker_phrases() {
        let mon = Some(d(2026, 11, 16));
        let tue = Some(d(2026, 11, 17));
        let wed = Some(d(2026, 11, 18));
        let fri = Some(d(2026, 11, 20));
        let sat = Some(d(2026, 11, 21));
        type Case<'a> = (&'a str, &'a str, Option<NaiveDate>, Option<NaiveTime>, Option<NaiveTime>);
        let cases: &[Case] = &[
            // German
            ("Termin morgen um 15 Uhr", "Termin", mon, Some(t(15, 0)), None),
            ("Zahnarzt am Freitag um 10", "Zahnarzt", fri, Some(t(10, 0)), None),
            ("Meeting nächste Woche Dienstag", "Meeting", tue, None, None),
            ("Geburtstag Oma am 3. Dezember", "Geburtstag Oma", Some(d(2026, 12, 3)), None, None),
            ("Arzttermin 16.11. 9:30", "Arzttermin", mon, Some(t(9, 30)), None),
            ("Präsentation übermorgen 14-15 Uhr", "Präsentation", tue, Some(t(14, 0)), Some(t(15, 0))),
            ("Telefonat 30 Min um 9", "Telefonat", None, Some(t(9, 0)), Some(t(9, 30))),
            ("Einkaufen heute Abend", "Einkaufen", Some(today()), Some(t(19, 0)), None),
            // French
            ("Rendez-vous chez le médecin demain à 10h", "Rendez-vous chez le médecin", mon, Some(t(10, 0)), None),
            ("Déjeuner avec Marie vendredi à midi", "Déjeuner avec Marie", fri, Some(t(12, 0)), None),
            ("Réunion lundi prochain 14h-15h30", "Réunion", Some(d(2026, 11, 23)), Some(t(14, 0)), Some(t(15, 30))),
            ("Anniversaire de Paul le 3 décembre", "Anniversaire de Paul", Some(d(2026, 12, 3)), None, None),
            ("Ciné à 20h30 samedi", "Ciné", sat, Some(t(20, 30)), None),
            ("Faire les courses demain matin", "Faire les courses", mon, Some(t(9, 0)), None),
            // Spanish
            ("Cita con el dentista mañana a las 10", "Cita con el dentista", mon, Some(t(10, 0)), None),
            ("Comida con Ana el viernes a las 2", "Comida con Ana", fri, Some(t(14, 0)), None),
            ("Reunión el lunes de 9 a 11", "Reunión", mon, Some(t(9, 0)), Some(t(11, 0))),
            ("Cumpleaños de mamá el 3 de diciembre", "Cumpleaños de mamá", Some(d(2026, 12, 3)), None, None),
            ("Cena a las 9 de la noche", "Cena", None, Some(t(21, 0)), None),
            ("Pagar el alquiler pasado mañana", "Pagar el alquiler", tue, None, None),
            // Dutch
            ("Afspraak bij de tandarts morgen om 10 uur", "Afspraak bij de tandarts", mon, Some(t(10, 0)), None),
            ("Lunch met Sanne vrijdag om 12:30", "Lunch met Sanne", fri, Some(t(12, 30)), None),
            ("Vergadering maandag van 9 tot 11", "Vergadering", mon, Some(t(9, 0)), Some(t(11, 0))),
            ("Verjaardag oma op 3 december", "Verjaardag oma", Some(d(2026, 12, 3)), None, None),
            ("Bellen met Piet morgenochtend", "Bellen met Piet", mon, Some(t(9, 0)), None),
            // Ukrainian
            ("Зустріч завтра о 10", "Зустріч", mon, Some(t(10, 0)), None),
            ("Нарада у понеділок о 9:30", "Нарада", mon, Some(t(9, 30)), None),
            ("Обід з Олею в п'ятницю о 13", "Обід з Олею", fri, Some(t(13, 0)), None),
            ("Лікар післязавтра о 8 ранку", "Лікар", tue, Some(t(8, 0)), None),
            ("Зустріч з 10 до 12 у середу", "Зустріч", wed, Some(t(10, 0)), Some(t(12, 0))),
            // Russian
            ("Тренировка в среду в 19:00", "Тренировка", wed, Some(t(19, 0)), None),
            ("Созвон с Петей в пн в 11", "Созвон с Петей", mon, Some(t(11, 0)), None),
            ("Поход в кино в пт вечером", "Поход в кино", fri, Some(t(19, 0)), None),
            ("Обед у мамы в субботу", "Обед у мамы", sat, None, None),
            ("Встреча на 2 часа в 15", "Встреча", None, Some(t(15, 0)), Some(t(17, 0))),
        ];
        for (s, title, date, start, end) in cases {
            assert_eq!(tdse(s), (title.to_string(), *date, *start, *end), "{s}");
        }
    }

    #[test]
    fn adv2_fuzz_never_panics() {
        let vocab: Vec<&str> = "! !! !!! p1 p2 p3 #high #p1 #работа ' 's - – : . , / ( ) [ ] @ a la las \
            le el de del du en y et und и à am pm h 0 1 2 3 5 7 9 12 13 14 23 24 25 59 60 99 999 9999 \
            0:00 24:00 12:60 1.5 1,5 1h30 15h 15h30 9u30 2026-11-20 31.02 29.02 12.11.2026 1st 31st nov \
            ноября mei mai tomorrow завтра morgen mañana next every каждый tous les lundis los lunes in \
            через dans over dentro days дня tagen week year an halb half past quarter to till um op van \
            tot bis von ab avant antes hasta с до з по о в на за около midi noon midnight o'clock uhr \
            uur heures часа годині утра вечера abends de la tarde du soir morning tonight вечером urgent \
            important asap срочно важно wichtig не not nicht task todo задача [] сделать pages km % раза \
            media cuarto demie quart Bob Встреча 🎉 é ʼ ’"
            .split(' ')
            .filter(|w| !w.is_empty())
            .collect();
        let dates = [today(), NaiveDate::MIN, NaiveDate::MAX, d(2024, 2, 29), d(2026, 12, 31)];
        let mut st: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut rnd = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        for it in 0..30_000 {
            let mut s = String::new();
            for _ in 0..(rnd() % 8) {
                s.push_str(vocab[(rnd() % vocab.len() as u64) as usize]);
                if rnd() % 4 != 0 {
                    s.push(' ');
                }
            }
            let day = dates[it % dates.len()];
            let r = parse(&s, day);
            assert_eq!(r.title, r.title.trim(), "{s:?}");
            if let Some(now) = day.and_hms_opt(23, 30, 0) {
                let (a, b, _) = resolve_event(&r, now, 60);
                assert!(b >= a, "{s:?}");
            }
        }
    }

    #[test]
    fn event_only_parsing_keeps_task_words() {
        let r = parse_event("task call bank fri !!", d(2026, 11, 16));
        assert_eq!(r.kind, Kind::Event);
        assert!(r.title.to_lowercase().starts_with("task call bank"), "{}", r.title);
        assert!(r.all_day, "a dated event without a time is all-day");
        let r = parse_event("сделать ремонт завтра", d(2026, 11, 16));
        assert_eq!(r.kind, Kind::Event);
        assert!(r.title.to_lowercase().starts_with("сделать ремонт"), "{}", r.title);
    }

    /// Every example shown in the quick-add hints must actually parse.
    #[test]
    fn hint_examples_parse_in_every_language() {
        use crate::i18n::locale;
        use crate::model::Lang;
        let today = d(2026, 11, 16);
        let quoted = |s: &str| -> Vec<String> {
            let mut out = vec![];
            let mut cur: Option<String> = None;
            for ch in s.chars() {
                match (ch, cur.as_mut()) {
                    ('“' | '«' | '„' | '‘', None) => cur = Some(String::new()),
                    ('”' | '»' | '“' | '’', Some(_)) => out.push(cur.take().unwrap()),
                    (c, Some(buf)) => buf.push(c),
                    _ => {}
                }
            }
            out.into_iter().map(|x| x.trim_matches(|c: char| c.is_whitespace() || c == '\u{202F}').to_string()).collect()
        };
        for lang in Lang::ALL {
            let tr = &locale(lang).tr;
            for (hint, tasks) in [(tr.palette_hint, true), (tr.palette_hint_events, false)] {
                let ex = quoted(hint);
                assert_eq!(ex.len(), 3, "{lang:?}: {hint}");
                for e in ex {
                    let p = if tasks { parse(&e, today) } else { parse_event(&e, today) };
                    assert!(
                        p.date.is_some() || p.start.is_some() || p.repeat != Repeat::None,
                        "{lang:?}: example '{e}' parses to nothing ({p:?})"
                    );
                }
            }
        }
    }

}

#[cfg(test)]
mod hour_space_minutes {
    use chrono::{NaiveDate, NaiveTime};

    /// "завтра 13 00 !!" used to make an event called "00".
    #[test]
    fn hour_then_two_digits_is_a_time() {
        let t = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let tm = |h, m| Some(NaiveTime::from_hms_opt(h, m, 0).unwrap());
        for (s, title, start) in [
            ("завтра 13 00 !!", "", tm(13, 0)),
            ("обід завтра 13 45", "обід", tm(13, 45)),
            ("завтра о 13 00 обід", "обід", tm(13, 0)),
            ("lunch tomorrow at 13 30", "lunch", tm(13, 30)),
            ("купити 2 15", "купити 2 15", None),
        ] {
            let p = super::parse(s, t);
            assert_eq!((p.title.as_str(), p.start), (title, start), "{s}");
        }
    }
}
