//! Find free time: the open stretches of the working day where something of a given length
//! still fits ("free 1h this week", «найди час на этой неделе»). Pure logic, tested below; the
//! sheet that shows it is `ui/freetime_sheet.rs`.
//!
//! Every time here is a wall-clock time in the chosen time zone, like every event. Lengths are
//! measured in real time with that zone's rules, so a window across a daylight-saving jump is
//! as long as it really is (01:00–04:00 on the night the clocks go forward holds two hours).

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Weekday};
use serde::{Deserialize, Serialize};

use crate::model::{Data, Id};

/// The shortest and the longest length to look for (minutes).
pub const MIN_LEN: u32 = 15;
pub const MAX_LEN: u32 = 8 * 60;
/// The buffers on offer: minutes kept free before and after every event.
pub const BUFFERS: [u32; 4] = [0, 5, 10, 15];
/// A range of your own covers at most this many days.
pub const MAX_DAYS: i64 = 62;

/// Which days to look in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Span {
    Today,
    Tomorrow,
    /// From today to the end of this week.
    #[default]
    ThisWeek,
    NextWeek,
    /// Dates picked in the sheet.
    Custom,
}

/// What the sheet remembers (per device, in Settings): the length last looked for, the
/// working hours, weekends and the buffer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct FreePrefs {
    /// Minutes.
    pub minutes: u32,
    /// Working hours as minutes after midnight, [day_from, day_to); day_to may be 24:00.
    pub day_from: u16,
    pub day_to: u16,
    pub weekends: bool,
    /// Minutes kept free around every event (one of [`BUFFERS`]).
    pub buffer: u8,
}

impl Default for FreePrefs {
    fn default() -> Self {
        FreePrefs { minutes: 60, day_from: 9 * 60, day_to: 18 * 60, weekends: false, buffer: 0 }
    }
}

impl FreePrefs {
    /// Read field by field: a value this version can't read falls back to its default alone.
    pub fn from_value(v: &serde_json::Value) -> FreePrefs {
        let mut p = FreePrefs::default();
        let num = |k: &str| v.get(k).and_then(|x| x.as_u64());
        if let Some(x) = num("minutes") {
            p.minutes = x.min(u32::MAX as u64) as u32;
        }
        if let Some(x) = num("day_from") {
            p.day_from = x.min(24 * 60) as u16;
        }
        if let Some(x) = num("day_to") {
            p.day_to = x.min(24 * 60) as u16;
        }
        if let Some(x) = v.get("weekends").and_then(|x| x.as_bool()) {
            p.weekends = x;
        }
        if let Some(x) = num("buffer") {
            p.buffer = x.min(255) as u8;
        }
        p.sane()
    }

    /// Kept within what the sheet offers (a hand-edited file can't make the search odd).
    pub fn sane(mut self) -> FreePrefs {
        self.minutes = self.minutes.clamp(MIN_LEN, MAX_LEN);
        self.day_from = self.day_from.min(24 * 60 - 15);
        self.day_to = self.day_to.min(24 * 60);
        if self.day_to <= self.day_from {
            let def = FreePrefs::default();
            self.day_from = def.day_from;
            self.day_to = def.day_to;
        }
        if !BUFFERS.contains(&(self.buffer as u32)) {
            self.buffer = BUFFERS.iter().copied().filter(|b| *b <= self.buffer as u32).max().unwrap_or(0) as u8;
        }
        self
    }
}

/// For `#[serde(deserialize_with)]` in Settings: never fails, whatever was saved.
pub fn lenient_prefs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<FreePrefs, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(FreePrefs::from_value(&v))
}

/// One search.
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    /// The length to fit (minutes).
    pub minutes: u32,
    /// The days [from, to).
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Working hours, minutes after midnight [day_from, day_to).
    pub day_from: u32,
    pub day_to: u32,
    pub weekends: bool,
    /// Minutes kept free before and after every event.
    pub buffer: u32,
    /// The calendars whose events count as busy.
    pub cals: Vec<Id>,
}

impl Query {
    pub fn new(p: &FreePrefs, minutes: u32, days: (NaiveDate, NaiveDate), cals: Vec<Id>) -> Query {
        Query {
            minutes,
            from: days.0,
            to: days.1,
            day_from: p.day_from as u32,
            day_to: p.day_to as u32,
            weekends: p.weekends,
            buffer: p.buffer as u32,
            cals,
        }
    }
}

/// An open window and where a new event would go in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub day: NaiveDate,
    /// The whole free window.
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// The suggested start: on the hour or half hour when the length still fits there.
    pub at: NaiveDateTime,
    pub at_end: NaiveDateTime,
    /// The window's real length (minutes).
    pub free: i64,
}

/// Wall clock ↔ real time in a time zone. `None`: no daylight saving (wall clock = real time).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Zone(pub Option<chrono_tz::Tz>);

impl Zone {
    /// A zone by its IANA name ("Europe/Berlin"); unknown names count as none.
    pub fn named(name: Option<&str>) -> Zone {
        Zone(name.and_then(|n| n.parse::<chrono_tz::Tz>().ok()))
    }

    /// The real moment (as UTC) of a wall-clock time. Ambiguous times (the hour the clocks
    /// go back) are the earlier one; skipped times (the clocks go forward) the jump itself.
    pub fn real(self, t: NaiveDateTime) -> NaiveDateTime {
        let Some(z) = self.0 else { return t };
        if let Some(x) = z.from_local_datetime(&t).earliest() {
            return x.naive_utc();
        }
        // In the gap: the first wall time after it is the moment of the jump.
        let mut w = t;
        for _ in 0..180 {
            w += Duration::minutes(1);
            if let Some(x) = z.from_local_datetime(&w).earliest() {
                let sec = w.and_utc().timestamp().rem_euclid(60);
                return x.naive_utc() - Duration::seconds(sec);
            }
        }
        t
    }

    /// The wall-clock time of a real moment (UTC).
    pub fn wall(self, utc: NaiveDateTime) -> NaiveDateTime {
        match self.0 {
            None => utc,
            Some(z) => z.from_utc_datetime(&utc).naive_local(),
        }
    }

    /// Real minutes from `a` to `b`.
    pub fn minutes(self, a: NaiveDateTime, b: NaiveDateTime) -> i64 {
        (self.real(b) - self.real(a)).num_minutes()
    }

    /// `t` plus `mins` real minutes, as wall-clock time.
    pub fn add(self, t: NaiveDateTime, mins: i64) -> NaiveDateTime {
        match self.0 {
            None => t + Duration::minutes(mins),
            Some(_) => self.wall(self.real(t) + Duration::minutes(mins)),
        }
    }
}

/// The days a span covers ([from, to)). "This week" starts today; your own dates never reach
/// into the past and cover at most [`MAX_DAYS`].
pub fn span_days(span: Span, today: NaiveDate, monday: bool, custom: (NaiveDate, NaiveDate)) -> (NaiveDate, NaiveDate) {
    let week = crate::cal::start_of_week(today, monday);
    let day = Duration::days(1);
    match span {
        Span::Today => (today, today + day),
        Span::Tomorrow => (today + day, today + day * 2),
        Span::ThisWeek => (today, week + Duration::days(7)),
        Span::NextWeek => (week + Duration::days(7), week + Duration::days(14)),
        Span::Custom => {
            let (a, b) = (custom.0.min(custom.1), custom.0.max(custom.1));
            if b < today {
                return (today, today);
            }
            let a = a.max(today);
            (a, (b + day).min(a + Duration::days(MAX_DAYS)))
        }
    }
}

/// The calendars that count by default: the ones on screen. (Holidays are whole days, which
/// never take time.)
pub fn default_cals(d: &Data) -> Vec<Id> {
    countable_cals(d).into_iter().filter(|c| !d.is_hidden(*c)).collect()
}

/// The calendars one can choose from (all but the holidays).
pub fn countable_cals(d: &Data) -> Vec<Id> {
    d.calendars.iter().filter(|c| !crate::holiday_cal::is_holidays(c)).map(|c| c.id).collect()
}

/// `t` rounded up to a multiple of `step` minutes (seconds count: 10:15:20 → 10:30).
fn ceil_to(t: NaiveDateTime, step: u32) -> NaiveDateTime {
    let base = crate::cal::midnight(t.date());
    let ms = (t - base).num_milliseconds();
    let step = step as i64 * 60_000;
    base + Duration::milliseconds((ms + step - 1).div_euclid(step) * step)
}

/// Where a `len`-minute event goes in [a, b): on :00 / :30 when it fits there, else on a
/// quarter hour, else right at the start.
fn suggest(a: NaiveDateTime, b: NaiveDateTime, len: i64, zone: Zone) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let end = zone.real(b);
    for step in [30, 15] {
        let t = ceil_to(a, step);
        let e = zone.add(t, len);
        if zone.real(e) <= end {
            return Some((t, e));
        }
    }
    let e = zone.add(a, len);
    (zone.real(e) <= end).then_some((a, e))
}

/// The busy times of a search: every timed occurrence (repeats expanded) in a calendar that
/// counts, widened by the buffer, overlapping ones merged; sorted.
pub fn busy(d: &Data, q: &Query) -> Vec<(NaiveDateTime, NaiveDateTime)> {
    let buf = Duration::minutes(q.buffer.min(60) as i64);
    let day = Duration::days(1);
    let mut v: Vec<(NaiveDateTime, NaiveDateTime)> = d
        .events
        .iter()
        .filter(|e| !e.all_day && q.cals.contains(&e.calendar))
        // A day either side: events from the night before, and the buffer.
        .flat_map(|e| crate::cal::occurrences_of(e, q.from - day, q.to + day))
        .filter(|o| !o.all_day && o.end > o.start)
        .map(|o| (o.start - buf, o.end + buf))
        .collect();
    v.sort();
    let mut merged: Vec<(NaiveDateTime, NaiveDateTime)> = Vec::with_capacity(v.len());
    for (s, e) in v {
        match merged.last_mut() {
            // Back to back counts as one: no zero-minute window between them.
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

/// Every free window in the working hours of the days asked for where the length fits,
/// sorted by start. Nothing before `now` (wall clock, rounded up to the next quarter hour).
pub fn find(d: &Data, q: &Query, now: NaiveDateTime, zone: Zone) -> Vec<Slot> {
    let len = q.minutes.clamp(MIN_LEN, MAX_LEN) as i64;
    let earliest = ceil_to(now, 15);
    let from = q.from.max(now.date());
    if from >= q.to || q.day_to <= q.day_from {
        return vec![];
    }
    let to = q.to.min(from + Duration::days(MAX_DAYS));
    let busy = busy(d, &Query { from, to, ..q.clone() });
    let mut out = vec![];
    let mut day = from;
    while day < to {
        let weekend = matches!(day.weekday(), Weekday::Sat | Weekday::Sun);
        if q.weekends || !weekend {
            let mid = crate::cal::midnight(day);
            let ws = (mid + Duration::minutes(q.day_from as i64)).max(earliest);
            let we = mid + Duration::minutes(q.day_to.min(24 * 60) as i64);
            let mut push = |a: NaiveDateTime, b: NaiveDateTime| {
                let free = zone.minutes(a, b);
                if free >= len {
                    if let Some((at, at_end)) = suggest(a, b, len, zone) {
                        out.push(Slot { day, start: a, end: b, at, at_end, free });
                    }
                }
            };
            if ws < we {
                let mut cur = ws;
                for &(s, e) in &busy {
                    if e <= cur {
                        continue;
                    }
                    if s >= we {
                        break;
                    }
                    if s > cur {
                        push(cur, s);
                    }
                    cur = cur.max(e);
                    if cur >= we {
                        break;
                    }
                }
                if cur < we {
                    push(cur, we);
                }
            }
        }
        day += Duration::days(1);
    }
    out.sort_by_key(|s| s.start);
    out
}

// ---------------------------------------------------------------------------------------------
// Phrases typed into ⌘K / quick add, in all seven languages.

/// What a typed phrase asks for. Missing parts are the sheet's own defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ask {
    pub minutes: Option<u32>,
    pub span: Option<Span>,
}

/// Words that say "free / an opening".
const FREE: &[&str] = &[
    "free", "available", "availability", "slot", "slots", "opening", "openings", "gap", "gaps",
    "свободное", "свободного", "свободный", "свободные", "свободная", "свободную", "свободных", "свободно", "окно", "окна", "окошко", "слот", "слоты", "промежуток",
    "вільний", "вільне", "вільного", "вільні", "вільна", "вільну", "вільних", "вільно", "вікно", "вікна", "проміжок",
    "frei", "freie", "freien", "freier", "freies", "freizeit", "lücke", "lücken", "zeitfenster",
    "libre", "libres", "créneau", "créneaux", "creneau", "disponible", "disponibles", "dispo", "disponibilité",
    "hueco", "huecos", "disponibilidad",
    "vrij", "vrije", "gat", "gaatje", "beschikbaar",
];

/// "Find / look for".
const VERBS: &[&str] = &[
    "find", "search", "look",
    "найди", "найти", "найдите", "поищи", "подбери",
    "знайди", "знайти", "пошукай", "підбери",
    "finde", "finden", "such", "suche", "suchen",
    "trouve", "trouver", "trouvez", "cherche", "chercher",
    "busca", "buscar", "busque", "encuentra", "encontrar",
    "vind", "vinden", "zoek", "zoeken",
];

/// "Time" (Ukrainian «час» is handled apart: in Russian it is an hour).
const TIME: &[&str] = &["time", "время", "времени", "часу", "zeit", "temps", "tiempo", "tijd"];

/// Little words that change nothing.
const FILLER: &[&str] = &[
    "a", "an", "the", "for", "me", "us", "my", "some", "any", "of", "in", "on", "at", "during", "please", "to", "within", "is", "there", "i", "am",
    "мне", "нам", "на", "в", "во", "для", "по", "пожалуйста", "есть", "когда", "я", "у", "меня", "с", "со", "немного", "где", "ли",
    "мені", "будь", "ласка", "є", "коли", "з",
    "für", "fur", "mir", "uns", "um", "im", "an", "bitte", "etwas", "noch", "in", "zu",
    "pour", "moi", "nous", "de", "du", "des", "la", "le", "les", "en", "dans", "vous", "plaît", "plait", "s'il",
    "para", "mí", "mi", "nos", "el", "los", "las", "del", "por", "favor", "algo", "que",
    "voor", "mij", "ons", "het", "op", "je", "wat", "er",
];

/// Ukrainian-only words: with them «час» means "time", not "an hour".
const UK: &[&str] = &[
    "вільний", "вільне", "вільного", "вільні", "вільна", "вільну", "вільних", "вільно", "знайди", "знайти", "пошукай", "підбери",
    "цього", "цьому", "цей", "тижня", "тижні", "тиждень", "наступного", "наступному", "наступний", "сьогодні", "мені", "вікно", "вікна",
    "часу", "годину", "години", "годин", "година",
];

const TODAY: &[&str] = &["today", "сегодня", "сьогодні", "heute", "aujourd'hui", "aujourdhui", "hoy", "vandaag"];
const TOMORROW: &[&str] = &["tomorrow", "завтра", "morgen", "demain", "mañana", "manana"];
const THIS: &[&str] = &["this", "эта", "этой", "эту", "этот", "этом", "цей", "цього", "цьому", "ця", "diese", "dieser", "diesen", "cette", "esta", "este", "deze", "dit"];
const NEXT: &[&str] = &[
    "next", "следующей", "следующая", "следующую", "следующий", "след", "наступного", "наступному", "наступний", "наступна", "наступну",
    "nächste", "nächster", "nächsten", "naechste", "kommende", "kommenden", "prochaine", "prochain", "próxima", "proxima", "próximo", "proximo",
    "volgende", "komende", "aankomende",
];
const WEEK: &[&str] = &["week", "неделе", "неделя", "неделю", "недели", "тижня", "тижні", "тиждень", "woche", "semaine", "semana"];

/// Words for one hour on their own ("find an hour", «найди час»).
const HOUR_WORDS: &[&str] = &["hour", "stunde", "heure", "hora", "uur", "година", "годину", "часик", "часок", "часика"];

/// Minutes per unit word.
fn unit(s: &str) -> Option<u32> {
    match s {
        "h" | "hr" | "hrs" | "hour" | "hours" | "ч" | "час" | "часа" | "часов" | "часик" | "часок" | "год" | "година" | "години" | "годин"
        | "годину" | "std" | "stunde" | "stunden" | "heure" | "heures" | "hora" | "horas" | "uur" | "u" => Some(60),
        "m" | "min" | "mins" | "minute" | "minutes" | "м" | "мин" | "минут" | "минуты" | "минуту" | "минута" | "хв" | "хвилин" | "хвилини"
        | "хвилину" | "хвилина" | "minuten" | "mn" | "minuto" | "minutos" | "minuut" => Some(1),
        _ => None,
    }
}

/// Small counts: digits or number words ("a", "eine", «два» …).
fn count(s: &str) -> Option<f64> {
    if let Some((v, "")) = lead_num(s) {
        return Some(v);
    }
    Some(match s {
        "a" | "an" | "one" | "один" | "одну" | "одна" | "одно" | "одного" | "ein" | "eine" | "einen" | "un" | "une" | "uno" | "una" | "een" | "één" => 1.0,
        "two" | "два" | "две" | "дві" | "пару" | "zwei" | "deux" | "dos" | "twee" => 2.0,
        "three" | "три" | "drei" | "trois" | "tres" | "drie" => 3.0,
        "four" | "четыре" | "чотири" | "vier" | "quatre" | "cuatro" => 4.0,
        "five" | "пять" | "п'ять" | "fünf" | "cinq" | "cinco" | "vijf" => 5.0,
        "six" | "шесть" | "шість" | "sechs" | "seis" | "zes" => 6.0,
        "seven" | "семь" | "сім" | "sieben" | "sept" | "siete" | "zeven" => 7.0,
        "eight" | "восемь" | "вісім" | "acht" | "huit" | "ocho" => 8.0,
        _ => return None,
    })
}

/// A leading number ("1", "1.5", "1,5") and the rest.
fn lead_num(s: &str) -> Option<(f64, &str)> {
    let b = s.as_bytes();
    let mut k = 0;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k > 4 {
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
    let i = s.char_indices().find(|(_, c)| !c.is_alphabetic()).map(|(i, _)| i).unwrap_or(s.len());
    (&s[..i], &s[i..])
}

/// One-word lengths: "1h", "1.5h", "90m", "1h30", "2ч", "1ч30м", "45min".
fn compact(t: &str) -> Option<u32> {
    let (n, rest) = lead_num(t)?;
    let (u, rest) = lead_alpha(rest);
    let per = unit(u)?;
    let mut total = n * per as f64;
    if !rest.is_empty() {
        let (n2, rest2) = lead_num(rest)?;
        let (u2, rest3) = lead_alpha(rest2);
        if per != 60 || !rest3.is_empty() || !(u2.is_empty() || unit(u2) == Some(1)) {
            return None;
        }
        total += n2;
    }
    Some(total.round() as u32)
}

/// "… and a half" after a number of hours: (minutes added, words used).
fn and_a_half(toks: &[String], i: usize) -> Option<usize> {
    let at = |k: usize| toks.get(i + k).map(String::as_str);
    match (at(0), at(1), at(2)) {
        (Some("and"), Some("a"), Some("half")) => Some(3),
        (Some("y"), Some("media"), _) | (Some("et"), Some("demie" | "demi"), _) | (Some("с"), Some("половиной"), _) | (Some("з"), Some("половиною"), _) => Some(2),
        _ => None,
    }
}

/// A length starting at word `i`: (minutes, words used).
fn length_at(toks: &[String], i: usize, uk: bool) -> Option<(u32, usize)> {
    let at = |k: usize| toks.get(i + k).map(String::as_str);
    let t = at(0)?;
    let hour_unit = |s: Option<&str>| s.and_then(unit) == Some(60);
    match t {
        "полчаса" | "півгодини" | "halfuur" | "halfuurtje" => return Some((30, 1)),
        "полтора" | "півтори" | "anderthalb" | "eineinhalb" | "anderhalf" if hour_unit(at(1)) => return Some((90, 2)),
        "пол" | "halbe" | "demi" | "media" | "half" if hour_unit(at(1)) => return Some((30, 2)),
        "half" if matches!(at(1), Some("an" | "a")) && hour_unit(at(2)) => return Some((30, 3)),
        _ => {}
    }
    if let Some(m) = compact(t) {
        return Some((m, 1));
    }
    if let Some(n) = count(t) {
        if let Some(per) = at(1).and_then(unit) {
            let mut mins = n * per as f64;
            let mut used = 2;
            if per == 60 {
                if let Some(k) = and_a_half(toks, i + 2) {
                    mins += 30.0;
                    used += k;
                } else if let (Some(m), Some(1)) = (at(2).and_then(|s| lead_num(s)).filter(|(_, r)| r.is_empty()), at(3).and_then(unit)) {
                    // "1 h 30 min"
                    mins += m.0;
                    used += 2;
                }
            }
            return Some((mins.round() as u32, used));
        }
    }
    // A bare "hour" (Russian «час» too; in Ukrainian «час» is "time").
    if HOUR_WORDS.contains(&t) || (t == "час" && !uk) {
        let mut used = 1;
        let mut mins = 60;
        if let Some(k) = and_a_half(toks, i + 1) {
            mins += 30;
            used += k;
        }
        return Some((mins, used));
    }
    None
}

/// A range of days starting at word `i`: (span, words used).
fn span_at(toks: &[String], i: usize) -> Option<(Span, usize)> {
    let at = |k: usize| toks.get(i + k).map(String::as_str);
    let t = at(0)?;
    let is = |list: &[&str], s: Option<&str>| s.is_some_and(|s| list.contains(&s));
    if TODAY.contains(&t) {
        return Some((Span::Today, 1));
    }
    if TOMORROW.contains(&t) {
        return Some((Span::Tomorrow, 1));
    }
    if THIS.contains(&t) && is(WEEK, at(1)) {
        return Some((Span::ThisWeek, 2));
    }
    if NEXT.contains(&t) && is(WEEK, at(1)) {
        return Some((Span::NextWeek, 2));
    }
    if WEEK.contains(&t) {
        if is(NEXT, at(1)) {
            return Some((Span::NextWeek, 2));
        }
        // "la semana que viene"
        if at(1) == Some("que") && at(2) == Some("viene") {
            return Some((Span::NextWeek, 3));
        }
        return Some((Span::ThisWeek, 1));
    }
    None
}

fn words(s: &str) -> Vec<String> {
    let s = s.to_lowercase().replace(['’', '‘', '`', 'ʼ'], "'");
    s.split(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '?' | '!' | ';' | ':' | '«' | '»' | '"' | '“' | '”' | '(' | ')' | '¿' | '¡'))
        .map(|w| w.trim_matches(|c: char| c == '.' || c == ',' || c == '\''))
        // French elision: "d'une heure", "l'heure".
        .map(|w| w.strip_prefix("d'").or_else(|| w.strip_prefix("l'")).unwrap_or(w))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Is this a request to find free time? Every word must be understood — "free lunch
/// tomorrow" is an event, "free 1h this week" a search — and it must say "free" (or "find"
/// with a time, a length or days).
pub fn ask(input: &str) -> Option<Ask> {
    let toks = words(input);
    if toks.is_empty() || toks.len() > 12 {
        return None;
    }
    let uk = toks.iter().any(|t| UK.contains(&t.as_str()));
    let mut a = Ask::default();
    let (mut free, mut verb, mut time) = (false, false, false);
    let mut i = 0;
    while i < toks.len() {
        if let Some((m, n)) = length_at(&toks, i, uk) {
            a.minutes.get_or_insert(m.clamp(MIN_LEN, MAX_LEN));
            i += n;
            continue;
        }
        if let Some((s, n)) = span_at(&toks, i) {
            a.span.get_or_insert(s);
            i += n;
            continue;
        }
        let t = toks[i].as_str();
        if FREE.contains(&t) {
            free = true;
        } else if VERBS.contains(&t) {
            verb = true;
        } else if TIME.contains(&t) || t == "час" {
            time = true;
        } else if !FILLER.contains(&t) {
            return None;
        }
        i += 1;
    }
    (free || (verb && (time || a.minutes.is_some() || a.span.is_some()))).then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Priority, Repeat};

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }
    fn at(m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        day(m, d).and_hms_opt(h, min, 0).unwrap()
    }
    fn ev(id: Id, cal: Id, s: NaiveDateTime, mins: i64) -> Event {
        Event {
            id,
            title: format!("e{id}"),
            notes: String::new(),
            location: String::new(),
            start: s,
            end: s + Duration::minutes(mins),
            all_day: false,
            calendar: cal,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::None,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        }
    }
    fn data() -> (Data, Id) {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let cal = d.calendars[0].id;
        d.next_id = 1000;
        (d, cal)
    }
    /// One day (Wed 18 Nov 2026), 09:00–18:00, from early morning.
    fn q(d: &Data, minutes: u32, from: NaiveDate, to: NaiveDate) -> Query {
        Query::new(&FreePrefs::default(), minutes, (from, to), default_cals(d))
    }
    fn windows(v: &[Slot]) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        v.iter().map(|s| (s.start, s.end)).collect()
    }
    const EARLY: (u32, u32) = (6, 0);
    fn early(m: u32, d: u32) -> NaiveDateTime {
        at(m, d, EARLY.0, EARLY.1)
    }

    #[test]
    fn an_empty_day_is_one_window() {
        let (d, _) = data();
        let v = find(&d, &q(&d, 60, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 9, 0), at(11, 18, 18, 0))]);
        assert_eq!((v[0].at, v[0].at_end, v[0].free), (at(11, 18, 9, 0), at(11, 18, 10, 0), 540));
    }

    #[test]
    fn overlapping_and_back_to_back_events() {
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 10, 0), 60));
        d.events.push(ev(2, cal, at(11, 18, 10, 30), 90)); // overlaps the first
        d.events.push(ev(3, cal, at(11, 18, 13, 0), 60));
        d.events.push(ev(4, cal, at(11, 18, 14, 0), 60)); // right after the third
        let v = find(&d, &q(&d, 30, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(
            windows(&v),
            vec![
                (at(11, 18, 9, 0), at(11, 18, 10, 0)),
                (at(11, 18, 12, 0), at(11, 18, 13, 0)),
                (at(11, 18, 15, 0), at(11, 18, 18, 0)),
            ]
        );
        // Too short for two hours: only the afternoon is left.
        let v = find(&d, &q(&d, 120, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 15, 0), at(11, 18, 18, 0))]);
        // A window exactly as long as asked still fits.
        let v = find(&d, &q(&d, 180, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].at, v[0].at_end), (at(11, 18, 15, 0), at(11, 18, 18, 0)));
    }

    #[test]
    fn buffers_keep_room_around_events() {
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 10, 0), 60));
        d.events.push(ev(2, cal, at(11, 18, 12, 0), 60));
        let mut query = q(&d, 30, day(11, 18), day(11, 19));
        query.buffer = 15;
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert_eq!(
            windows(&v),
            vec![
                (at(11, 18, 9, 0), at(11, 18, 9, 45)),
                (at(11, 18, 11, 15), at(11, 18, 11, 45)),
                (at(11, 18, 13, 15), at(11, 18, 18, 0)),
            ]
        );
        // 11:15–11:45: no half hour fits on :30, so it starts on the quarter.
        assert_eq!((v[1].at, v[1].at_end), (at(11, 18, 11, 15), at(11, 18, 11, 45)));
        // After lunch it waits for the half hour.
        assert_eq!(v[2].at, at(11, 18, 13, 30));
        // The working day's own edges need no buffer.
        assert_eq!(v[0].start, at(11, 18, 9, 0));
        // Two events 20 minutes apart with a 10-minute buffer leave nothing between them.
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 10, 0), 60));
        d.events.push(ev(2, cal, at(11, 18, 11, 20), 60));
        let mut query = q(&d, 15, day(11, 18), day(11, 19));
        query.buffer = 10;
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert!(v.iter().all(|s| s.end <= at(11, 18, 9, 50) || s.start >= at(11, 18, 12, 30)), "{v:?}");
    }

    #[test]
    fn suggestions_land_on_the_hour_or_half_hour() {
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 9, 0), 70)); // until 10:10
        d.events.push(ev(2, cal, at(11, 18, 11, 20), 30)); // 11:20–11:50
        d.events.push(ev(3, cal, at(11, 18, 12, 50), 60)); // window 11:50–12:50
        d.events.push(ev(4, cal, at(11, 18, 13, 50), 250)); // window 13:50 (after) – the rest busy
        let v = find(&d, &q(&d, 60, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        // 10:10–11:20: 10:30 doesn't fit an hour, 10:15 does.
        assert_eq!((v[0].start, v[0].at), (at(11, 18, 10, 10), at(11, 18, 10, 15)));
        // 11:50–12:50: exactly an hour, starting off the grid.
        assert_eq!((v[1].start, v[1].at, v[1].at_end), (at(11, 18, 11, 50), at(11, 18, 11, 50), at(11, 18, 12, 50)));
        // A long window: on the half hour.
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 9, 0), 70));
        let v = find(&d, &q(&d, 60, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(v[0].at, at(11, 18, 10, 30));
    }

    #[test]
    fn never_in_the_past() {
        let (d, _) = data();
        let query = q(&d, 60, day(11, 17), day(11, 20)); // starts yesterday
        let v = find(&d, &query, at(11, 18, 10, 7), Zone(None));
        assert_eq!(v[0].day, day(11, 18), "yesterday is gone");
        assert_eq!(v[0].start, at(11, 18, 10, 15), "today from now, on the next quarter hour");
        assert_eq!(v[0].at, at(11, 18, 10, 30));
        // On a quarter hour exactly: right then; a few seconds later: the next one.
        assert_eq!(find(&d, &query, at(11, 18, 10, 15), Zone(None))[0].start, at(11, 18, 10, 15));
        let late = at(11, 18, 10, 15) + Duration::seconds(20);
        assert_eq!(find(&d, &query, late, Zone(None))[0].start, at(11, 18, 10, 30));
        // After hours: today has nothing left, tomorrow does.
        let v = find(&d, &query, at(11, 18, 17, 20), Zone(None));
        assert_eq!(v[0].day, day(11, 19));
        // 17:00 today still fits half an hour… and an hour only just.
        let v = find(&d, &q(&d, 60, day(11, 18), day(11, 19)), at(11, 18, 17, 0), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 17, 0), at(11, 18, 18, 0))]);
    }

    #[test]
    fn events_across_midnight() {
        let (mut d, cal) = data();
        // A night shift: Wednesday 22:00 to Thursday 10:00.
        d.events.push(ev(1, cal, at(11, 18, 22, 0), 12 * 60));
        let v = find(&d, &q(&d, 60, day(11, 19), day(11, 20)), early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 19, 10, 0), at(11, 19, 18, 0))]);
        // Working hours to midnight, an event from 23:00 on into the next day.
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, at(11, 18, 23, 0), 120));
        let mut query = q(&d, 60, day(11, 18), day(11, 20));
        query.day_from = 20 * 60;
        query.day_to = 24 * 60;
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 20, 0), at(11, 18, 23, 0)), (at(11, 19, 20, 0), at(11, 20, 0, 0))]);
    }

    #[test]
    fn repeating_events_block_every_time() {
        let (mut d, cal) = data();
        let mut standup = ev(1, cal, at(11, 16, 9, 0), 30);
        standup.repeat = Repeat::Weekdays;
        standup.exdates = vec![day(11, 19)]; // not this Thursday
        d.events.push(standup);
        let mut weekly = ev(2, cal, at(11, 4, 14, 0), 60);
        weekly.repeat = Repeat::Weekly; // Wednesdays
        d.events.push(weekly);
        let v = find(&d, &q(&d, 30, day(11, 18), day(11, 21)), early(11, 18), Zone(None));
        assert_eq!(
            windows(&v),
            vec![
                (at(11, 18, 9, 30), at(11, 18, 14, 0)),
                (at(11, 18, 15, 0), at(11, 18, 18, 0)),
                (at(11, 19, 9, 0), at(11, 19, 18, 0)),
                (at(11, 20, 9, 30), at(11, 20, 18, 0)),
            ]
        );
    }

    #[test]
    fn what_does_not_block() {
        let (mut d, cal) = data();
        let other = d.calendars[1].id;
        // A whole-day event: still free.
        let mut trip = ev(1, cal, at(11, 18, 0, 0), 24 * 60);
        trip.all_day = true;
        trip.end = at(11, 19, 0, 0);
        d.events.push(trip);
        // An event in a hidden calendar.
        d.events.push(ev(2, other, at(11, 18, 10, 0), 60));
        d.settings.hidden_calendars = vec![other];
        // Public holidays (whole days, read-only).
        crate::holiday_cal::sync(&mut d, Some("BE"), crate::model::Lang::En, day(11, 18));
        let holidays = d.calendars.iter().find(|c| crate::holiday_cal::is_holidays(c)).unwrap().id;
        assert!(!countable_cals(&d).contains(&holidays));
        assert!(!default_cals(&d).contains(&other));
        let v = find(&d, &q(&d, 60, day(11, 18), day(11, 19)), early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 9, 0), at(11, 18, 18, 0))]);
        // …unless that calendar is chosen to count.
        let mut query = q(&d, 60, day(11, 18), day(11, 19));
        query.cals.push(other);
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert_eq!(windows(&v), vec![(at(11, 18, 9, 0), at(11, 18, 10, 0)), (at(11, 18, 11, 0), at(11, 18, 18, 0))]);
        // A calendar left out doesn't count either.
        let mut query = q(&d, 60, day(11, 18), day(11, 19));
        d.events.push(ev(3, cal, at(11, 18, 12, 0), 60));
        query.cals.retain(|c| *c != cal);
        assert_eq!(find(&d, &query, early(11, 18), Zone(None)).len(), 1);
        // In focus ("project") mode only that calendar is on screen, so only it counts.
        d.settings.focus_calendar = Some(other);
        assert_eq!(default_cals(&d), vec![other]);
    }

    #[test]
    fn weekends_and_working_hours() {
        let (d, _) = data();
        // Fri 20 – Mon 23 Nov.
        let mut query = q(&d, 60, day(11, 20), day(11, 24));
        let days = |v: &[Slot]| v.iter().map(|s| s.day).collect::<Vec<_>>();
        assert_eq!(days(&find(&d, &query, early(11, 18), Zone(None))), vec![day(11, 20), day(11, 23)]);
        query.weekends = true;
        assert_eq!(days(&find(&d, &query, early(11, 18), Zone(None))).len(), 4);
        // Your own hours.
        query.day_from = 7 * 60 + 30;
        query.day_to = 12 * 60;
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert_eq!(windows(&v[..1]), vec![(at(11, 20, 7, 30), at(11, 20, 12, 0))]);
        // Hours that end before they start find nothing (rather than something odd).
        query.day_to = 7 * 60;
        assert!(find(&d, &query, early(11, 18), Zone(None)).is_empty());
        // Ten hours are looked for as eight (the most), which a 09–18 day still holds…
        let query = Query { minutes: 10 * 60, ..q(&d, 60, day(11, 18), day(11, 19)) };
        let v = find(&d, &query, early(11, 18), Zone(None));
        assert_eq!((v.len(), v[0].at_end), (1, at(11, 18, 17, 0)));
        // …but not a morning.
        let query = Query { minutes: 5 * 60, day_to: 13 * 60, ..query };
        assert!(find(&d, &query, early(11, 18), Zone(None)).is_empty());
    }

    #[test]
    fn spans() {
        // Wednesday 18 Nov 2026.
        let t = day(11, 18);
        let none = (t, t);
        assert_eq!(span_days(Span::Today, t, true, none), (t, day(11, 19)));
        assert_eq!(span_days(Span::Tomorrow, t, true, none), (day(11, 19), day(11, 20)));
        assert_eq!(span_days(Span::ThisWeek, t, true, none), (t, day(11, 23)));
        assert_eq!(span_days(Span::ThisWeek, t, false, none), (t, day(11, 22)), "weeks from Sunday");
        assert_eq!(span_days(Span::NextWeek, t, true, none), (day(11, 23), day(11, 30)));
        assert_eq!(span_days(Span::NextWeek, t, false, none), (day(11, 22), day(11, 29)));
        // Your own dates: inclusive, in either order, never in the past, at most 62 days.
        assert_eq!(span_days(Span::Custom, t, true, (day(11, 25), day(11, 20))), (day(11, 20), day(11, 26)));
        assert_eq!(span_days(Span::Custom, t, true, (day(11, 10), day(11, 20))), (t, day(11, 21)));
        assert_eq!(span_days(Span::Custom, t, true, (day(11, 1), day(11, 10))), (t, t));
        assert_eq!(span_days(Span::Custom, t, true, (t, day(12, 31) + Duration::days(300))), (t, t + Duration::days(MAX_DAYS)));
    }

    #[test]
    fn daylight_saving_days() {
        let (d, _) = data();
        let berlin = Zone::named(Some("Europe/Berlin"));
        assert!(berlin.0.is_some());
        let night = |m: u32, dd: u32, len: u32| {
            let mut query = q(&d, len, day(m, dd), day(m, dd + 1));
            query.day_from = 0;
            query.day_to = 6 * 60;
            query.weekends = true; // both are Sundays
            find(&d, &query, at(m, dd, 0, 0) - Duration::hours(1), berlin)
        };
        // 29 March 2026: 02:00 → 03:00. Midnight to six is five real hours.
        let v = night(3, 29, 5 * 60);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].free, 300);
        assert_eq!((v[0].at, v[0].at_end), (at(3, 29, 0, 0), at(3, 29, 6, 0)), "five hours end at six");
        assert!(night(3, 29, 6 * 60).is_empty(), "six hours don't fit");
        // An hour from 01:30 ends at 03:30 on the wall clock.
        assert_eq!(berlin.add(at(3, 29, 1, 30), 60), at(3, 29, 3, 30));
        assert_eq!(berlin.minutes(at(3, 29, 1, 0), at(3, 29, 4, 0)), 120);
        // 25 October 2026: 03:00 → 02:00. Midnight to six is seven real hours.
        let v = night(10, 25, 7 * 60);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].free, 420);
        assert_eq!(v[0].at_end, at(10, 25, 6, 0));
        assert_eq!(berlin.add(at(10, 25, 0, 0), 6 * 60), at(10, 25, 5, 0));
        // Without a zone the wall clock is the real clock.
        assert_eq!(Zone(None).minutes(at(3, 29, 0, 0), at(3, 29, 6, 0)), 360);
        assert_eq!(Zone::named(Some("Mars/Olympus")), Zone(None));
    }

    #[test]
    fn the_chosen_time_zone_decides_what_now_is() {
        let (d, _) = data();
        // One moment: 08:00 UTC on Wednesday 18 November.
        let utc = at(11, 18, 8, 0);
        let first = |zone: &str| {
            let z = Zone::named(Some(zone));
            let now = z.wall(utc);
            let v = find(&d, &q(&d, 60, now.date(), now.date() + Duration::days(1)), now, z);
            v.first().map(|s| s.start)
        };
        assert_eq!(first("Europe/Berlin"), Some(at(11, 18, 9, 0)), "09:00 there: the whole day");
        assert_eq!(first("Asia/Tokyo"), Some(at(11, 18, 17, 0)), "17:00 there: one hour left");
        assert_eq!(first("Asia/Kolkata"), Some(at(11, 18, 13, 30)), "13:30 there");
        assert_eq!(first("America/New_York"), Some(at(11, 18, 9, 0)), "03:00 there: from nine");
        assert_eq!(first("Pacific/Kiritimati"), None, "22:00 there: the day is over");
    }

    #[test]
    fn results_are_sorted_and_counted_in_real_minutes() {
        let (mut d, cal) = data();
        for i in 0..20 {
            d.events.push(ev(i + 1, cal, at(11, 18 + (i as u32 % 3), 9 + (i as u32 % 8), 15), 30));
        }
        let v = find(&d, &q(&d, 15, day(11, 18), day(11, 21)), early(11, 18), Zone(None));
        assert!(v.windows(2).all(|w| w[0].start < w[1].start && w[0].end <= w[1].start));
        assert!(v.iter().all(|s| s.free == (s.end - s.start).num_minutes() && s.at >= s.start && s.at_end <= s.end));
    }

    #[test]
    fn prefs_load_leniently() {
        let p = FreePrefs::from_value(&serde_json::json!({}));
        assert_eq!(p, FreePrefs::default());
        assert_eq!((p.day_from, p.day_to, p.weekends, p.buffer, p.minutes), (540, 1080, false, 0, 60));
        let p = FreePrefs::from_value(&serde_json::json!({"minutes": "lots", "day_from": 480, "day_to": 99999, "weekends": true, "buffer": 12}));
        assert_eq!((p.minutes, p.day_from, p.day_to, p.weekends, p.buffer), (60, 480, 1440, true, 10));
        let p = FreePrefs::from_value(&serde_json::json!({"minutes": 5, "day_from": 900, "day_to": 600}));
        assert_eq!((p.minutes, p.day_from, p.day_to), (15, 540, 1080), "hours that end first go back to the default");
        assert_eq!(FreePrefs::from_value(&serde_json::json!({"minutes": 100000})).minutes, MAX_LEN);
        assert_eq!(FreePrefs::from_value(&serde_json::json!("garbage")), FreePrefs::default());
        // Round trip.
        let p = FreePrefs { minutes: 90, day_from: 600, day_to: 1200, weekends: true, buffer: 15 };
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(FreePrefs::from_value(&v), p);
    }

    #[test]
    fn settings_keep_free_time_prefs_and_old_files_load() {
        use crate::model::Settings;
        let old = Settings::from_value(serde_json::json!({"lang": "Ru"}));
        assert_eq!(old.free_time, FreePrefs::default());
        let bad = Settings::from_value(serde_json::json!({"lang": "Ru", "free_time": {"day_from": "early", "buffer": 5}}));
        assert_eq!((bad.lang, bad.free_time.day_from, bad.free_time.buffer), (crate::model::Lang::Ru, 540, 5));
        let mut s = Settings::default();
        s.free_time.minutes = 120;
        let back = Settings::from_value(serde_json::to_value(&s).unwrap());
        assert_eq!(back.free_time.minutes, 120);
    }

    fn a(m: Option<u32>, s: Option<Span>) -> Option<Ask> {
        Some(Ask { minutes: m, span: s })
    }

    #[test]
    fn phrases_in_every_language() {
        use Span::*;
        let cases: &[(&str, Option<Ask>)] = &[
            ("free 1h this week", a(Some(60), Some(ThisWeek))),
            ("Find 1 hour this week", a(Some(60), Some(ThisWeek))),
            ("free time tomorrow", a(None, Some(Tomorrow))),
            ("find 90 min next week", a(Some(90), Some(NextWeek))),
            ("find half an hour today", a(Some(30), Some(Today))),
            ("free slot 1.5h", a(Some(90), None)),
            ("find an hour and a half", a(Some(90), None)),
            ("free", a(None, None)),
            ("найди час на этой неделе", a(Some(60), Some(ThisWeek))),
            ("свободное время завтра 2 часа", a(Some(120), Some(Tomorrow))),
            ("Найти окно на 30 минут сегодня", a(Some(30), Some(Today))),
            ("найди полтора часа на следующей неделе", a(Some(90), Some(NextWeek))),
            ("свободный час", a(Some(60), None)),
            ("найди полчаса", a(Some(30), None)),
            ("найти время 1,5ч", a(Some(90), None)),
            ("знайди годину цього тижня", a(Some(60), Some(ThisWeek))),
            ("вільний час завтра 2 години", a(Some(120), Some(Tomorrow))),
            ("знайди час на наступному тижні", a(None, Some(NextWeek))),
            ("freie Zeit morgen 2 Stunden", a(Some(120), Some(Tomorrow))),
            ("finde eine Stunde diese Woche", a(Some(60), Some(ThisWeek))),
            ("freie Zeit nächste Woche", a(None, Some(NextWeek))),
            ("temps libre demain 2 heures", a(Some(120), Some(Tomorrow))),
            ("trouve une heure cette semaine", a(Some(60), Some(ThisWeek))),
            ("créneau libre d'une heure la semaine prochaine", a(Some(60), Some(NextWeek))),
            ("tiempo libre mañana 2 horas", a(Some(120), Some(Tomorrow))),
            ("busca una hora y media esta semana", a(Some(90), Some(ThisWeek))),
            ("hueco de 1 hora la semana que viene", a(Some(60), Some(NextWeek))),
            ("vrije tijd morgen 2 uur", a(Some(120), Some(Tomorrow))),
            ("zoek een uur deze week", a(Some(60), Some(ThisWeek))),
            ("vrij volgende week anderhalf uur", a(Some(90), Some(NextWeek))),
            // Lengths are kept within 15 min – 8 h.
            ("free 5 min", a(Some(15), None)),
            ("free 12h", a(Some(480), None)),
        ];
        for (s, want) in cases {
            assert_eq!(ask(s), *want, "{s:?}");
        }
    }

    #[test]
    fn events_are_not_searches() {
        for s in [
            "",
            "lunch tomorrow 1h",
            "free lunch tomorrow",
            "Free trial ends tomorrow",
            "find keys",
            "find",
            "find out what's next",
            "time",
            "Свободное плавание завтра",
            "найди ключи",
            "час",
            "встреча завтра в 3 часа",
            "Zeit für Sport morgen",
            "libre service demain",
            "15:00 free",
        ] {
            assert_eq!(ask(s), None, "{s:?}");
        }
    }
}
