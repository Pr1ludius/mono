//! iCalendar (RFC 5545) import and export.
//!
//! Lets users move events in and out of Google Calendar, Apple Calendar and
//! anything else that speaks `.ics`. Only `VEVENT`s are handled; everything
//! else (`VTODO`, `VALARM`, `VTIMEZONE`, …) is skipped safely.
//!
//! Times are kept as naive local times, matching the data model:
//! * `DTSTART;VALUE=DATE:20261120` → all-day event,
//! * `DTSTART;TZID=Europe/Moscow:20261120T100000` → taken as local wall time,
//! * `DTSTART:20261120T070000Z` → converted from UTC with [`chrono::Local`],
//! * `DTSTART:20261120T100000` (floating) → local wall time.
//!
//! The importer never panics on malformed input; anything it cannot make
//! sense of is skipped.

use std::collections::HashSet;

use chrono::{
    Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc, Weekday,
};

use crate::model::{Category, Data, Event, Repeat};

const PRODID: &str = "-//Mono//Calendar//EN";
/// Maximum length of a physical line in octets, excluding the CRLF.
const MAX_LINE_OCTETS: usize = 75;
/// Upper bound for COUNT so the "until" computation stays cheap.
const MAX_COUNT: u64 = 100_000;
/// Upper bound for a DURATION value (about 100 years) to avoid overflow.
const MAX_DURATION_SECS: i64 = 100 * 366 * 24 * 3600;

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

/// Serialises every event in `data` as an iCalendar document (CRLF line
/// endings, lines folded at 75 octets).
pub fn export_ics(data: &Data) -> String {
    export_ics_at(data, Utc::now().naive_utc())
}

/// Same as [`export_ics`] but with an explicit `DTSTAMP` (UTC), for tests.
fn export_ics_at(data: &Data, stamp_utc: NaiveDateTime) -> String {
    let mut out = String::new();
    let stamp = format!("{}Z", fmt_datetime(stamp_utc));
    for line in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        &format!("PRODID:{PRODID}"),
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
    ] {
        push_folded(&mut out, line);
    }
    for ev in &data.events {
        write_event(&mut out, ev, &stamp);
    }
    push_folded(&mut out, "END:VCALENDAR");
    out
}

fn write_event(out: &mut String, ev: &Event, stamp: &str) {
    push_folded(out, "BEGIN:VEVENT");
    push_folded(out, &format!("UID:{}@mono", ev.id));
    push_folded(out, &format!("DTSTAMP:{stamp}"));

    if ev.all_day {
        let start = ev.start.date();
        let mut end = if ev.end.time() == NaiveTime::MIN {
            ev.end.date()
        } else {
            ev.end.date().succ_opt().unwrap_or(ev.end.date())
        };
        if end <= start {
            end = start.succ_opt().unwrap_or(start);
        }
        push_folded(out, &format!("DTSTART;VALUE=DATE:{}", fmt_date(start)));
        push_folded(out, &format!("DTEND;VALUE=DATE:{}", fmt_date(end)));
    } else {
        let end = if ev.end > ev.start {
            ev.end
        } else {
            ev.start
                .checked_add_signed(ev.duration())
                .unwrap_or(ev.start)
        };
        push_folded(out, &format!("DTSTART:{}", fmt_datetime(ev.start)));
        push_folded(out, &format!("DTEND:{}", fmt_datetime(end)));
    }

    push_folded(out, &format!("SUMMARY:{}", escape_text(&ev.title)));
    if !ev.notes.is_empty() {
        push_folded(out, &format!("DESCRIPTION:{}", escape_text(&ev.notes)));
    }
    if !ev.location.is_empty() {
        push_folded(out, &format!("LOCATION:{}", escape_text(&ev.location)));
    }
    push_folded(out, &format!("CATEGORIES:{}", category_name(ev.category)));

    if let Some(rule) = rrule_for(ev.repeat) {
        let mut line = format!("RRULE:{rule}");
        if let Some(until) = ev.repeat_until {
            line.push_str(";UNTIL=");
            line.push_str(&fmt_date(until));
        }
        push_folded(out, &line);

        let mut exdates = ev.exdates.clone();
        exdates.sort();
        exdates.dedup();
        for d in exdates {
            if ev.all_day {
                push_folded(out, &format!("EXDATE;VALUE=DATE:{}", fmt_date(d)));
            } else {
                // EXDATE must have the same value type as DTSTART for other
                // clients to actually remove the occurrence.
                push_folded(
                    out,
                    &format!("EXDATE:{}", fmt_datetime(d.and_time(ev.start.time()))),
                );
            }
        }
    }
    push_folded(out, "END:VEVENT");
}

fn rrule_for(repeat: Repeat) -> Option<&'static str> {
    match repeat {
        Repeat::None => None,
        Repeat::Daily => Some("FREQ=DAILY"),
        Repeat::Weekdays => Some("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"),
        Repeat::Weekly => Some("FREQ=WEEKLY"),
        Repeat::Biweekly => Some("FREQ=WEEKLY;INTERVAL=2"),
        Repeat::Monthly => Some("FREQ=MONTHLY"),
        Repeat::Yearly => Some("FREQ=YEARLY"),
    }
}

fn category_name(c: Category) -> &'static str {
    match c {
        Category::Work => "work",
        Category::Personal => "personal",
        Category::Focus => "focus",
        Category::Health => "health",
        Category::Social => "social",
        Category::Other => "other",
    }
}

fn fmt_date(d: NaiveDate) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

fn fmt_datetime(dt: NaiveDateTime) -> String {
    dt.format("%Y%m%dT%H%M%S").to_string()
}

/// Escapes a TEXT value (RFC 5545 §3.3.11).
fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push_str("\\n");
                }
            }
            '\t' => out.push('\t'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Appends `line` folded at 75 octets (never splitting a UTF-8 character),
/// followed by CRLF.
fn push_folded(out: &mut String, line: &str) {
    let mut used = 0usize;
    for ch in line.chars() {
        let len = ch.len_utf8();
        if used + len > MAX_LINE_OCTETS {
            out.push_str("\r\n ");
            used = 1; // the leading space of the continuation line
        }
        out.push(ch);
        used += len;
    }
    out.push_str("\r\n");
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

/// Parses VEVENTs and appends them to data (ids via data.new_id()). Returns number of events imported.
/// Skip events that already exist with the same title+start (avoid duplicate import).
pub fn import_ics(text: &str, data: &mut Data) -> usize {
    let mut imported = 0usize;
    // Component nesting, e.g. ["VCALENDAR", "VEVENT", "VALARM"].
    let mut stack: Vec<String> = Vec::new();
    // Index in `stack` of the VEVENT being collected.
    let mut event_level: Option<usize> = None;
    let mut props: Vec<Prop> = Vec::new();
    // (title, start) of every known event, so duplicate detection stays
    // O(1) per event even for very large files.
    let mut seen: HashSet<(String, NaiveDateTime)> = data
        .events
        .iter()
        .map(|e| (e.title.clone(), e.start))
        .collect();

    for line in unfold(text) {
        let Some(prop) = parse_line(&line) else {
            continue;
        };
        match prop.name.as_str() {
            "BEGIN" => {
                let comp = prop.value.trim().to_ascii_uppercase();
                if comp == "VEVENT" {
                    if let Some(level) = event_level {
                        // VEVENTs never nest: the previous one is missing its
                        // END line. Finish it and start the new one, instead
                        // of swallowing every following event.
                        stack.truncate(level);
                        event_level = None;
                        imported += commit_event(&props, data, &mut seen);
                        props.clear();
                    }
                }
                if event_level.is_none()
                    && comp == "VEVENT"
                    && stack.iter().all(|c| c == "VCALENDAR")
                {
                    event_level = Some(stack.len());
                    props.clear();
                }
                stack.push(comp);
            }
            "END" => {
                let comp = prop.value.trim().to_ascii_uppercase();
                let Some(pos) = stack.iter().rposition(|c| *c == comp) else {
                    continue; // stray END: ignore
                };
                stack.truncate(pos);
                if let Some(level) = event_level {
                    if pos <= level {
                        // The event (or something enclosing it) was closed.
                        event_level = None;
                        imported += commit_event(&props, data, &mut seen);
                        props.clear();
                    }
                }
            }
            _ => {
                if let Some(level) = event_level {
                    // Only direct properties of the VEVENT, not of a nested VALARM.
                    if stack.len() == level + 1 {
                        props.push(prop);
                    }
                }
            }
        }
    }
    // An unterminated VEVENT at EOF is treated as truncated and dropped.
    imported
}

/// Builds the event from `props` and appends it unless an event with the
/// same title and start already exists. Returns 1 if it was added.
fn commit_event(
    props: &[Prop],
    data: &mut Data,
    seen: &mut HashSet<(String, NaiveDateTime)>,
) -> usize {
    let Some(ev) = build_event(props) else {
        return 0;
    };
    if !seen.insert((ev.title.clone(), ev.start)) {
        return 0;
    }
    let id = data.new_id();
    data.events.push(Event { id, ..ev });
    1
}

/// One content line: `NAME;PARAM=VALUE;...:value`.
#[derive(Debug, Clone)]
struct Prop {
    /// Upper-cased property name.
    name: String,
    /// Upper-cased parameter names with unquoted values.
    params: Vec<(String, String)>,
    /// Raw (still escaped) value.
    value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn is_date_valued(&self) -> bool {
        self.param("VALUE")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("DATE"))
    }
}

/// Splits text into logical lines: handles CRLF / LF / CR and unfolds lines
/// that continue with a leading space or tab.
fn unfold(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw in normalized.split('\n') {
        let continuation = raw.strip_prefix(' ').or_else(|| raw.strip_prefix('\t'));
        if let Some(rest) = continuation {
            match lines.last_mut() {
                Some(last) => last.push_str(rest),
                // A continuation with nothing before it: keep it as a line.
                None if !rest.trim().is_empty() => lines.push(rest.to_string()),
                None => {}
            }
            continue;
        }
        if raw.trim().is_empty() {
            continue;
        }
        lines.push(raw.to_string());
    }
    lines
}

fn parse_line(line: &str) -> Option<Prop> {
    // Find the first ':' that is not inside a quoted parameter value.
    let mut in_quotes = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let head = line.get(..colon)?;
    let value = line.get(colon + 1..)?.to_string();

    let mut segments = split_outside_quotes(head, ';').into_iter();
    let name = segments.next()?.trim().to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = segments
        .filter_map(|seg| {
            let (k, v) = seg.split_once('=')?;
            let k = k.trim().to_ascii_uppercase();
            let v: String = v.chars().filter(|c| *c != '"').collect();
            Some((k, v))
        })
        .collect();
    Some(Prop {
        name,
        params,
        value,
    })
}

fn split_outside_quotes(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
        } else if c == sep && !in_quotes {
            if let Some(p) = s.get(start..i) {
                parts.push(p);
            }
            start = i + c.len_utf8();
        }
    }
    if let Some(p) = s.get(start..) {
        parts.push(p);
    }
    parts
}

/// Splits an escaped TEXT list on commas that are not escaped.
fn split_unescaped_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                cur.push('\\');
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ',' => parts.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

/// Unescapes a TEXT value: `\n`/`\N` → newline, `\,` `\;` `\\` → literal.
fn unescape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A parsed DATE or DATE-TIME, already converted to local naive time.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Dt {
    Date(NaiveDate),
    DateTime(NaiveDateTime),
}

impl Dt {
    fn date(self) -> NaiveDate {
        match self {
            Dt::Date(d) => d,
            Dt::DateTime(dt) => dt.date(),
        }
    }
}

fn utc_to_local(utc: NaiveDateTime) -> NaiveDateTime {
    Local.from_utc_datetime(&utc).naive_local()
}

fn parse_date8(s: &str) -> Option<NaiveDate> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y: i32 = s.get(0..4)?.parse().ok()?;
    let m: u32 = s.get(4..6)?.parse().ok()?;
    let d: u32 = s.get(6..8)?.parse().ok()?;
    NaiveDate::from_ymd_opt(y, m, d)
}

fn parse_time(s: &str) -> Option<NaiveTime> {
    // Accept HHMMSS, HHMM, and ignore fractional seconds ("HHMMSS.sss").
    let s = s.split('.').next().unwrap_or(s);
    if !(s.len() == 6 || s.len() == 4) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h: u32 = s.get(0..2)?.parse().ok()?;
    let m: u32 = s.get(2..4)?.parse().ok()?;
    let sec: u32 = match s.get(4..6) {
        Some(x) if !x.is_empty() => x.parse().ok()?,
        _ => 0,
    };
    NaiveTime::from_hms_opt(h, m, sec.min(59))
}

/// Parses `20261120`, `20261120T100000`, `20261120T070000Z` (and leniently
/// `2026-11-20T10:00:00`). `force_date` is set for `VALUE=DATE`.
fn parse_dt_value(value: &str, force_date: bool) -> Option<Dt> {
    parse_dt(value, force_date, true)
}

/// Like [`parse_dt_value`]; with `to_local == false` a UTC value is kept in
/// UTC (needed to read BYDAY rules, which refer to DTSTART's own zone).
fn parse_dt(value: &str, force_date: bool, to_local: bool) -> Option<Dt> {
    let cleaned: String = value
        .trim()
        .chars()
        .filter(|c| *c != '-' && *c != ':')
        .collect();
    if !cleaned.is_ascii() {
        return None;
    }
    let (date_part, time_part) = match cleaned.find(['T', 't']) {
        Some(i) => (cleaned.get(..i)?, cleaned.get(i + 1..)),
        None => (cleaned.as_str(), None),
    };
    let date = parse_date8(date_part)?;
    let time_part = match time_part {
        Some(t) if !force_date => t,
        _ => return Some(Dt::Date(date)),
    };
    let (time_str, utc) = match time_part
        .strip_suffix('Z')
        .or_else(|| time_part.strip_suffix('z'))
    {
        Some(t) => (t, true),
        None => (time_part, false),
    };
    let naive = date.and_time(parse_time(time_str)?);
    Some(Dt::DateTime(if utc && to_local {
        utc_to_local(naive)
    } else {
        naive
    }))
}

fn parse_prop_dt(p: &Prop) -> Option<Dt> {
    parse_dt_value(&p.value, p.is_date_valued())
}

/// Parses a DURATION such as `PT1H30M`, `P1D`, `P2W`, `P1DT12H`.
/// Negative durations are rejected (they make no sense for an event length).
fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim().to_ascii_uppercase();
    let s = s.strip_prefix('+').unwrap_or(&s);
    if s.starts_with('-') {
        return None;
    }
    let rest = s.strip_prefix('P')?;
    let mut total: i64 = 0;
    let mut num: Option<i64> = None;
    let mut in_time = false;
    let mut any = false;
    for c in rest.chars() {
        if let Some(d) = c.to_digit(10) {
            let n = num.unwrap_or(0).checked_mul(10)?.checked_add(d as i64)?;
            num = Some(n.min(MAX_DURATION_SECS));
            continue;
        }
        let unit: i64 = match (c, in_time) {
            ('T', false) => {
                if num.is_some() {
                    return None;
                }
                in_time = true;
                continue;
            }
            ('W', false) => 7 * 24 * 3600,
            ('D', false) => 24 * 3600,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => return None,
        };
        let n = num.take()?;
        total = total.checked_add(n.checked_mul(unit)?)?;
        if total > MAX_DURATION_SECS {
            return None;
        }
        any = true;
    }
    if num.is_some() || !any {
        return None;
    }
    Some(Duration::seconds(total))
}

fn map_category(name: &str) -> Category {
    match name.trim().to_lowercase().as_str() {
        "work" => Category::Work,
        "personal" | "home" => Category::Personal,
        "focus" => Category::Focus,
        "health" | "sport" => Category::Health,
        "social" | "friends" => Category::Social,
        _ => Category::Other,
    }
}

/// Picks the first recognised category; unknown names give `Other`, no
/// categories at all give the default (`Work`).
fn pick_category(names: &[String]) -> Category {
    let names: Vec<&String> = names.iter().filter(|n| !n.trim().is_empty()).collect();
    if names.is_empty() {
        return Category::default();
    }
    names
        .iter()
        .map(|n| map_category(n))
        .find(|c| *c != Category::Other)
        .unwrap_or(Category::Other)
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    // BYDAY entries may carry an ordinal, e.g. "1MO" or "-1FR".
    let s = s.trim().to_ascii_uppercase();
    let code = s.trim_start_matches(|c: char| c == '+' || c == '-' || c.is_ascii_digit());
    match code {
        "MO" => Some(Weekday::Mon),
        "TU" => Some(Weekday::Tue),
        "WE" => Some(Weekday::Wed),
        "TH" => Some(Weekday::Thu),
        "FR" => Some(Weekday::Fri),
        "SA" => Some(Weekday::Sat),
        "SU" => Some(Weekday::Sun),
        _ => None,
    }
}

const WORK_DAYS: [Weekday; 5] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
];

/// What an RRULE means for the data model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RuleInfo {
    repeat: Repeat,
    /// Last occurrence date. From UNTIL it is already local; from COUNT it
    /// is in DTSTART's own zone (see `until_from_count`).
    until: Option<NaiveDate>,
    until_from_count: bool,
    /// Days to move DTSTART forward so it falls on the single BYDAY weekday
    /// of a weekly rule (0 when no move is needed).
    shift_days: i64,
}

/// Maps an RRULE onto the closest supported [`Repeat`] and computes the
/// last occurrence date from UNTIL or COUNT.
#[cfg(test)]
fn parse_rrule(value: &str, start: NaiveDateTime) -> (Repeat, Option<NaiveDate>) {
    let info = analyze_rrule(value, start.date());
    (info.repeat, info.until)
}

/// `start` is the date of DTSTART in its own time zone (not converted to
/// local), because BYDAY and COUNT refer to that zone.
fn analyze_rrule(value: &str, start: NaiveDate) -> RuleInfo {
    let mut freq = String::new();
    let mut interval: u32 = 1;
    let mut byday: Vec<Weekday> = Vec::new();
    let mut until: Option<NaiveDate> = None;
    let mut count: Option<u64> = None;

    for part in value.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => freq = v.to_ascii_uppercase(),
            "INTERVAL" => interval = v.parse::<u32>().ok().filter(|n| *n >= 1).unwrap_or(1),
            "BYDAY" => byday = v.split(',').filter_map(parse_weekday).collect(),
            "UNTIL" => until = parse_dt_value(v, false).map(Dt::date),
            "COUNT" => {
                count = match v.parse::<u64>() {
                    Ok(n) if n >= 1 => Some(n),
                    // A number too big for u64 is still a (huge) count.
                    Err(_) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
                        Some(MAX_COUNT)
                    }
                    _ => None,
                }
            }
            _ => {}
        }
    }

    byday.sort_by_key(|d| d.num_days_from_monday());
    byday.dedup();
    let is_work_week = byday == WORK_DAYS;
    let is_every_day = byday.len() == 7;
    let single_day = match byday.as_slice() {
        [d] => Some(*d),
        _ => None,
    };

    let repeat = match freq.as_str() {
        "DAILY" => match interval {
            1 if is_work_week => Repeat::Weekdays,
            // DAILY;BYDAY=MO is the same as WEEKLY;BYDAY=MO.
            1 if single_day.is_some() => Repeat::Weekly,
            7 => Repeat::Weekly,
            14 => Repeat::Biweekly,
            _ => Repeat::Daily,
        },
        "HOURLY" | "MINUTELY" | "SECONDLY" => Repeat::Daily,
        "WEEKLY" => match interval {
            1 if is_work_week => Repeat::Weekdays,
            1 if is_every_day => Repeat::Daily,
            1 => Repeat::Weekly,
            2 | 3 => Repeat::Biweekly,
            _ => Repeat::Monthly,
        },
        "MONTHLY" => {
            if interval == 12 {
                Repeat::Yearly
            } else {
                Repeat::Monthly
            }
        }
        "YEARLY" => Repeat::Yearly,
        _ => Repeat::None,
    };
    if repeat == Repeat::None {
        return RuleInfo {
            repeat,
            until: None,
            until_from_count: false,
            shift_days: 0,
        };
    }

    // "Every Wednesday" with DTSTART on a Monday: the model repeats on the
    // start's weekday, so move the start to the first Wednesday instead of
    // putting every occurrence on the wrong day.
    let shift_days = match (repeat, single_day) {
        (Repeat::Weekly | Repeat::Biweekly, Some(target))
            if freq == "WEEKLY" || (freq == "DAILY" && interval == 1) =>
        {
            let from = i64::from(start.weekday().num_days_from_monday());
            let to = i64::from(target.num_days_from_monday());
            let weeks = if freq == "WEEKLY" {
                i64::from(interval)
            } else {
                1
            };
            if to > from {
                to - from
            } else if to < from {
                to - from + 7 * weeks
            } else {
                0
            }
        }
        _ => 0,
    };

    let (until, until_from_count) = match until {
        Some(u) => (Some(u), false),
        None => (
            count.and_then(|n| count_to_until(&freq, interval, &byday, start, n)),
            count.is_some(),
        ),
    };
    RuleInfo {
        repeat,
        until,
        until_from_count,
        shift_days,
    }
}

/// Date of the `n`-th occurrence (DTSTART is the first).
fn count_to_until(
    freq: &str,
    interval: u32,
    byday: &[Weekday],
    start: NaiveDate,
    n: u64,
) -> Option<NaiveDate> {
    let steps = n.min(MAX_COUNT) - 1;
    let interval = interval as u64;
    let add_days = |days: u64| -> Option<NaiveDate> {
        start.checked_add_signed(Duration::days(i64::try_from(days).ok()?.min(1_000_000)))
    };
    match freq {
        "DAILY" if !byday.is_empty() => walk_byday(start, byday, 1, n),
        "DAILY" => add_days(steps.checked_mul(interval)?),
        "WEEKLY" if !byday.is_empty() => walk_byday(start, byday, interval, n),
        "WEEKLY" => add_days(steps.checked_mul(interval)?.checked_mul(7)?),
        "MONTHLY" => walk_months(start, interval, n),
        "YEARLY" => walk_months(start, interval.checked_mul(12)?, n),
        "HOURLY" => add_days(steps.checked_mul(interval)? / 24),
        "MINUTELY" => add_days(steps.checked_mul(interval)? / (24 * 60)),
        "SECONDLY" => add_days(steps.checked_mul(interval)? / (24 * 3600)),
        _ => None,
    }
}

/// Date of the `n`-th occurrence of a rule repeating every `step_months`
/// months on the start's day of month. Months that lack that day (the 31st,
/// February 29th) are skipped, as RFC 5545 and the calendar view do.
fn walk_months(start: NaiveDate, step_months: u64, n: u64) -> Option<NaiveDate> {
    let n = n.min(MAX_COUNT);
    let step = i64::try_from(step_months.max(1)).ok()?;
    let base = i64::from(start.year()) * 12 + i64::from(start.month0());
    let mut seen = 1u64;
    let mut last = start;
    // A valid month comes back at least every 400 years, so 8 tries per
    // occurrence on average is plenty; the cap keeps this bounded anyway.
    let max_tries = n.saturating_mul(8).saturating_add(64);
    let mut k: i64 = 0;
    while seen < n {
        k += 1;
        if k as u64 > max_tries {
            break;
        }
        let Some(total) = k.checked_mul(step).and_then(|x| x.checked_add(base)) else {
            break;
        };
        let (Ok(year), Ok(month0)) = (
            i32::try_from(total.div_euclid(12)),
            u32::try_from(total.rem_euclid(12)),
        ) else {
            break;
        };
        // Past the end of the representable range: stop at the last one.
        if NaiveDate::from_ymd_opt(year, month0 + 1, 1).is_none() {
            break;
        }
        if let Some(d) = NaiveDate::from_ymd_opt(year, month0 + 1, start.day()) {
            seen += 1;
            last = d;
        }
    }
    Some(last)
}

/// Returns the date of the `n`-th occurrence of a rule that repeats on
/// `days` every `interval_weeks` weeks (DTSTART counts as the first
/// occurrence). Computed in O(1), so huge COUNTs in big files stay cheap.
fn walk_byday(
    start: NaiveDate,
    days: &[Weekday],
    interval_weeks: u64,
    n: u64,
) -> Option<NaiveDate> {
    let n = n.min(MAX_COUNT);
    let mut offsets: Vec<i64> = days
        .iter()
        .map(|d| i64::from(d.num_days_from_monday()))
        .collect();
    offsets.sort_unstable();
    offsets.dedup();
    if offsets.is_empty() {
        return None;
    }
    let start_off = i64::from(start.weekday().num_days_from_monday());
    let week_start = start.checked_sub_signed(Duration::try_days(start_off)?)?;
    // An absurd interval is clamped; anything past year 262143 is cut below.
    let step = i64::try_from(interval_weeks.clamp(1, 1 << 40))
        .ok()?
        .checked_mul(7)?;
    // Occurrences in DTSTART's own week that come after it.
    let first_week: Vec<i64> = offsets.iter().copied().filter(|o| *o > start_off).collect();
    let per_period = offsets.len() as u64;
    let at = |days: i64| week_start.checked_add_signed(Duration::try_days(days)?);

    let rest = n.saturating_sub(1); // occurrences after DTSTART
    if rest == 0 {
        return Some(start);
    }
    let target = if rest <= first_week.len() as u64 {
        first_week
            .get(usize::try_from(rest - 1).ok()?)
            .copied()
            .and_then(at)
    } else {
        let r = rest - first_week.len() as u64 - 1;
        let period = i64::try_from(r / per_period + 1).ok()?;
        let off = *offsets.get(usize::try_from(r % per_period).ok()?)?;
        period
            .checked_mul(step)
            .and_then(|x| x.checked_add(off))
            .and_then(at)
    };
    if target.is_some() {
        return target;
    }
    // The n-th occurrence is not representable: take the last one that is.
    let max_days = NaiveDate::MAX.signed_duration_since(week_start).num_days();
    let last_period = max_days / step;
    for period in [last_period, last_period - 1] {
        if period < 0 {
            break;
        }
        let candidates = if period == 0 { &first_week } else { &offsets };
        let base = period * step;
        if let Some(off) = candidates.iter().rev().find(|o| base + **o <= max_days) {
            return at(base + off);
        }
        if period == 0 {
            break;
        }
    }
    Some(start)
}

fn add(dt: NaiveDateTime, d: Duration) -> NaiveDateTime {
    dt.checked_add_signed(d).unwrap_or(dt)
}

/// Builds an event (with id 0) from the properties of one VEVENT.
fn build_event(props: &[Prop]) -> Option<Event> {
    let mut title: Option<String> = None;
    let mut notes: Option<String> = None;
    let mut location: Option<String> = None;
    let mut dtstart: Option<Dt> = None;
    // DTSTART in its own zone (UTC kept as UTC), for BYDAY / COUNT.
    let mut dtstart_raw: Option<Dt> = None;
    let mut dtend: Option<Dt> = None;
    let mut duration: Option<Duration> = None;
    let mut rrule: Option<&str> = None;
    let mut exdates: Vec<NaiveDate> = Vec::new();
    let mut categories: Vec<String> = Vec::new();

    for p in props {
        match p.name.as_str() {
            "SUMMARY" => {
                title.get_or_insert_with(|| unescape_text(&p.value));
            }
            "DESCRIPTION" => {
                notes.get_or_insert_with(|| unescape_text(&p.value));
            }
            "LOCATION" => {
                location.get_or_insert_with(|| unescape_text(&p.value));
            }
            "DTSTART" => {
                if dtstart.is_none() {
                    dtstart = parse_prop_dt(p);
                    dtstart_raw = parse_dt(&p.value, p.is_date_valued(), false);
                }
            }
            "DTEND" => {
                if dtend.is_none() {
                    dtend = parse_prop_dt(p);
                }
            }
            "DURATION" => {
                if duration.is_none() {
                    duration = parse_duration(&p.value);
                }
            }
            "RRULE" => {
                rrule.get_or_insert(p.value.as_str());
            }
            "EXDATE" => {
                let force_date = p.is_date_valued();
                exdates.extend(
                    p.value
                        .split(',')
                        .filter_map(|v| parse_dt_value(v, force_date))
                        .map(Dt::date),
                );
            }
            "CATEGORIES" => {
                categories.extend(
                    split_unescaped_commas(&p.value)
                        .iter()
                        .map(|c| unescape_text(c)),
                );
            }
            "STATUS" => {
                if p.value.trim().eq_ignore_ascii_case("CANCELLED") {
                    return None;
                }
            }
            // An override of a single occurrence of another series.
            "RECURRENCE-ID" => return None,
            _ => {}
        }
    }

    let midnight = NaiveTime::MIN;
    let (mut start, all_day) = match dtstart? {
        Dt::Date(d) => (d.and_time(midnight), true),
        Dt::DateTime(dt) => (dt, false),
    };

    let mut end = match (dtend, duration) {
        (Some(Dt::Date(d)), _) => d.and_time(midnight),
        (Some(Dt::DateTime(dt)), _) => dt,
        (None, Some(d)) => add(start, d),
        (None, None) => add(
            start,
            if all_day {
                Duration::days(1)
            } else {
                Duration::hours(1)
            },
        ),
    };
    if all_day {
        if end.time() != midnight {
            end = end
                .date()
                .succ_opt()
                .map(|d| d.and_time(midnight))
                .unwrap_or(end);
        }
        if end <= start {
            end = add(start, Duration::days(1));
        }
    } else if end < start {
        end = add(start, Duration::hours(1));
    }

    let raw_start = dtstart_raw.map(Dt::date).unwrap_or(start.date());
    let info = match rrule {
        Some(r) => analyze_rrule(r, raw_start),
        None => analyze_rrule("", raw_start),
    };
    let repeat = info.repeat;
    let mut repeat_until = info.until;
    if info.until_from_count {
        // COUNT was evaluated in DTSTART's zone; move it to local dates.
        let offset = start.date().signed_duration_since(raw_start);
        repeat_until = repeat_until.map(|u| u.checked_add_signed(offset).unwrap_or(u));
    }
    if info.shift_days != 0 {
        let shifted = Duration::try_days(info.shift_days)
            .and_then(|d| Some((start.checked_add_signed(d)?, end.checked_add_signed(d)?)));
        if let Some((s, e)) = shifted {
            // Never move the start past the end of the series.
            if repeat_until.is_none_or(|u| u >= s.date()) {
                start = s;
                end = e;
            }
        }
    }
    if repeat == Repeat::None {
        exdates.clear();
    }
    exdates.sort();
    exdates.dedup();

    let title = title.unwrap_or_default();
    let title = if title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        title
    };

    Some(Event {
        id: 0,
        title,
        notes: notes.unwrap_or_default(),
        location: location.unwrap_or_default(),
        start,
        end,
        all_day,
        category: pick_category(&categories),
        repeat,
        repeat_until,
        exdates,
        task: None,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
    }

    fn dt(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_hms_opt(h, min, 0).expect("valid time")
    }

    fn ev(title: &str, start: NaiveDateTime, end: NaiveDateTime) -> Event {
        Event {
            id: 0,
            title: title.into(),
            notes: String::new(),
            location: String::new(),
            start,
            end,
            all_day: false,
            category: Category::Work,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
        }
    }

    fn cal(body: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n")
    }

    fn import(text: &str) -> Data {
        let mut data = Data::default();
        import_ics(text, &mut data);
        data
    }

    fn local(utc: NaiveDateTime) -> NaiveDateTime {
        Local.from_utc_datetime(&utc).naive_local()
    }

    #[test]
    fn unfold_handles_crlf_lf_and_tabs() {
        let lines = unfold("A:1\r\n 23\r\nB:x\n\ty\nC:z\r\n\r\n");
        assert_eq!(lines, vec!["A:123", "B:xy", "C:z"]);
        // Leading continuation with nothing before it does not panic.
        assert_eq!(unfold(" orphan\nX:1"), vec!["orphan", "X:1"]);
    }

    #[test]
    fn escape_and_unescape_text() {
        let raw = "a, b; c\\d\nnext";
        let esc = escape_text(raw);
        assert_eq!(esc, "a\\, b\\; c\\\\d\\nnext");
        assert_eq!(unescape_text(&esc), raw);
        assert_eq!(unescape_text("x\\Ny\\"), "x\ny\\");
        assert_eq!(escape_text("a\r\nb\rc"), "a\\nb\\nc");
    }

    #[test]
    fn folding_respects_75_octets_and_utf8() {
        let long = format!("DESCRIPTION:{}", "Привет мир 🌍 ".repeat(20));
        let mut out = String::new();
        push_folded(&mut out, &long);
        assert!(out.ends_with("\r\n"));
        for physical in out.split("\r\n").filter(|l| !l.is_empty()) {
            assert!(physical.len() <= 75, "line too long: {}", physical.len());
        }
        // Unfolding restores the original exactly.
        assert_eq!(unfold(&out), vec![long]);
        // A short line is not folded.
        let mut short = String::new();
        push_folded(&mut short, "SUMMARY:hi");
        assert_eq!(short, "SUMMARY:hi\r\n");
    }

    #[test]
    fn export_structure() {
        let mut data = Data::default();
        let mut e = ev(
            "Standup, daily",
            dt(2026, 11, 23, 10, 0),
            dt(2026, 11, 23, 10, 15),
        );
        e.id = 7;
        e.repeat = Repeat::Weekdays;
        e.repeat_until = Some(d(2026, 12, 31));
        e.exdates = vec![d(2026, 11, 25)];
        e.category = Category::Health;
        data.events.push(e);
        let mut a = ev("Trip", dt(2026, 12, 1, 0, 0), dt(2026, 12, 4, 0, 0));
        a.id = 8;
        a.all_day = true;
        a.repeat = Repeat::Biweekly;
        a.exdates = vec![d(2026, 12, 15)];
        data.events.push(a);

        let out = export_ics_at(&data, dt(2026, 11, 15, 12, 0));
        assert!(out.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Mono//Calendar//EN\r\nCALSCALE:GREGORIAN\r\n"));
        assert!(out.ends_with("END:VCALENDAR\r\n"));
        assert!(
            !out.replace("\r\n", "").contains('\n'),
            "only CRLF line endings"
        );
        for needle in [
            "UID:7@mono",
            "DTSTAMP:20261115T120000Z",
            "DTSTART:20261123T100000",
            "DTEND:20261123T101500",
            "SUMMARY:Standup\\, daily",
            "CATEGORIES:health",
            "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;UNTIL=20261231",
            "EXDATE:20261125T100000",
            "UID:8@mono",
            "DTSTART;VALUE=DATE:20261201",
            "DTEND;VALUE=DATE:20261204",
            "RRULE:FREQ=WEEKLY;INTERVAL=2",
            "EXDATE;VALUE=DATE:20261215",
            "CATEGORIES:work",
        ] {
            assert!(out.contains(needle), "missing {needle:?} in\n{out}");
        }
        assert_eq!(out.matches("BEGIN:VEVENT").count(), 2);
        assert!(!out.contains("DESCRIPTION"), "empty notes are omitted");
    }

    #[test]
    fn round_trip_reproduces_events() {
        let mut src = Data::default();
        let mut a = ev(
            "Planning; Q4, review",
            dt(2026, 11, 20, 9, 30),
            dt(2026, 11, 20, 11, 0),
        );
        a.id = src.new_id();
        a.notes = "Line one\nLine two, with comma; semicolon \\ backslash".into();
        a.location = "Room 4, floor 2".into();
        a.category = Category::Focus;
        a.repeat = Repeat::Weekly;
        a.repeat_until = Some(d(2027, 2, 1));
        a.exdates = vec![d(2026, 12, 25), d(2026, 12, 4)];
        src.events.push(a);

        let mut b = ev(
            "Vacation 🌴 в горах",
            dt(2026, 12, 20, 0, 0),
            dt(2026, 12, 27, 0, 0),
        );
        b.id = src.new_id();
        b.all_day = true;
        b.category = Category::Personal;
        b.notes = "x".repeat(300);
        src.events.push(b);

        for (i, rep) in Repeat::ALL.iter().enumerate() {
            let mut e = ev(
                &format!("Rep {i}"),
                dt(2026, 11, 2 + i as u32, 8, 0),
                dt(2026, 11, 2 + i as u32, 8, 45),
            );
            e.id = src.new_id();
            e.repeat = *rep;
            e.category = Category::ALL[i % Category::ALL.len()];
            src.events.push(e);
        }

        let text = export_ics(&src);
        let mut dst = Data::default();
        assert_eq!(import_ics(&text, &mut dst), src.events.len());
        assert_eq!(dst.events.len(), src.events.len());
        for (s, o) in src.events.iter().zip(dst.events.iter()) {
            assert_eq!(o.title, s.title);
            assert_eq!(o.notes, s.notes);
            assert_eq!(o.location, s.location);
            assert_eq!(o.start, s.start);
            assert_eq!(o.end, s.end);
            assert_eq!(o.all_day, s.all_day);
            assert_eq!(o.category, s.category);
            assert_eq!(o.repeat, s.repeat);
            assert_eq!(o.repeat_until, s.repeat_until);
            let mut ex = s.exdates.clone();
            ex.sort();
            assert_eq!(o.exdates, ex);
        }
    }

    const GOOGLE_SAMPLE: &str = "BEGIN:VCALENDAR\r\n\
PRODID:-//Google Inc//Google Calendar 70.9054//EN\r\n\
VERSION:2.0\r\n\
CALSCALE:GREGORIAN\r\n\
METHOD:PUBLISH\r\n\
X-WR-CALNAME:someone@example.com\r\n\
X-WR-TIMEZONE:Europe/Moscow\r\n\
BEGIN:VTIMEZONE\r\n\
TZID:Europe/Moscow\r\n\
X-LIC-LOCATION:Europe/Moscow\r\n\
BEGIN:STANDARD\r\n\
TZOFFSETFROM:+0300\r\n\
TZOFFSETTO:+0300\r\n\
TZNAME:MSK\r\n\
DTSTART:19700101T000000\r\n\
END:STANDARD\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261120T070000Z\r\n\
DTEND:20261120T080000Z\r\n\
DTSTAMP:20261101T120000Z\r\n\
UID:abc123@google.com\r\n\
CREATED:20261101T100000Z\r\n\
BEGIN:VALARM\r\n\
ACTION:DISPLAY\r\n\
DESCRIPTION:This is an event reminder\r\n\
TRIGGER:-P0DT0H10M0S\r\n\
END:VALARM\r\n\
DESCRIPTION:Agenda: review the roadmap\\, discuss hiring\\; plan the offsite\r\n\
\x20\x20for next quarter.\\nBring laptops.\\nJoin: https://meet.example.com/abc-defg-h\r\n \
ij\r\n\
LAST-MODIFIED:20261101T120000Z\r\n\
LOCATION:Office\\, Room 4\r\n\
SEQUENCE:0\r\n\
STATUS:CONFIRMED\r\n\
SUMMARY:Team sync\r\n\
TRANSP:OPAQUE\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;TZID=Europe/Moscow:20261123T100000\r\n\
DTEND;TZID=Europe/Moscow:20261123T103000\r\n\
RRULE:FREQ=WEEKLY;WKST=MO;UNTIL=20261231T205959Z;BYDAY=MO,TU,WE,TH,FR\r\n\
EXDATE;TZID=Europe/Moscow:20261125T100000,20261126T100000\r\n\
EXDATE;TZID=Europe/Moscow:20261204T100000\r\n\
SUMMARY:Standup\r\n\
CATEGORIES:Sport\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;TZID=Europe/Moscow:20261124T100000\r\n\
DTEND;TZID=Europe/Moscow:20261124T110000\r\n\
RECURRENCE-ID;TZID=Europe/Moscow:20261124T100000\r\n\
SUMMARY:Standup (moved)\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261121T100000Z\r\n\
SUMMARY:Cancelled thing\r\n\
STATUS:CANCELLED\r\n\
END:VEVENT\r\n\
BEGIN:VTODO\r\n\
DTSTART:20261121T100000\r\n\
SUMMARY:A todo\r\n\
END:VTODO\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn google_sample_with_timezone_utc_and_folding() {
        let mut data = Data::default();
        assert_eq!(import_ics(GOOGLE_SAMPLE, &mut data), 2);

        let sync = &data.events[0];
        assert_eq!(sync.title, "Team sync");
        assert_eq!(sync.start, local(dt(2026, 11, 20, 7, 0)));
        assert_eq!(sync.end, local(dt(2026, 11, 20, 8, 0)));
        assert!(!sync.all_day);
        assert_eq!(sync.location, "Office, Room 4");
        assert_eq!(
            sync.notes,
            "Agenda: review the roadmap, discuss hiring; plan the offsite for next quarter.\nBring laptops.\nJoin: https://meet.example.com/abc-defg-hij"
        );
        assert_eq!(sync.category, Category::Work, "missing CATEGORIES -> Work");
        assert_eq!(sync.repeat, Repeat::None);

        let standup = &data.events[1];
        assert_eq!(standup.title, "Standup");
        assert_eq!(
            standup.start,
            dt(2026, 11, 23, 10, 0),
            "TZID times are local naive"
        );
        assert_eq!(standup.end, dt(2026, 11, 23, 10, 30));
        assert_eq!(standup.repeat, Repeat::Weekdays);
        assert_eq!(
            standup.repeat_until,
            Some(local(dt(2026, 12, 31, 20, 59)).date())
        );
        assert_eq!(
            standup.exdates,
            vec![d(2026, 11, 25), d(2026, 11, 26), d(2026, 12, 4)]
        );
        assert_eq!(standup.category, Category::Health);

        // ids come from data.new_id().
        assert_ne!(sync.id, standup.id);
        assert!(data.next_id > standup.id);
    }

    #[test]
    fn all_day_multi_day_event() {
        let text = cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261120\r\nDTEND;VALUE=DATE:20261123\r\nSUMMARY:Conference\r\nEND:VEVENT\r\n");
        let data = import(&text);
        let e = &data.events[0];
        assert!(e.all_day);
        assert_eq!(e.start, dt(2026, 11, 20, 0, 0));
        assert_eq!(e.end, dt(2026, 11, 23, 0, 0));

        // A bare 8-digit value without VALUE=DATE is also a date.
        let data = import(&cal(
            "BEGIN:VEVENT\nDTSTART:20261120\nSUMMARY:Bare\nEND:VEVENT\n",
        ));
        assert!(data.events[0].all_day);
        assert_eq!(
            data.events[0].end,
            dt(2026, 11, 21, 0, 0),
            "missing DTEND -> +1 day"
        );
    }

    #[test]
    fn duration_property() {
        let text = cal("BEGIN:VEVENT\r\nDTSTART:20261120T100000\r\nDURATION:PT1H30M\r\nSUMMARY:Long\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261120\r\nDURATION:P2D\r\nSUMMARY:Two days\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20261121T100000\r\nDURATION:P1W\r\nSUMMARY:Week\r\nEND:VEVENT\r\n");
        let data = import(&text);
        assert_eq!(data.events[0].end, dt(2026, 11, 20, 11, 30));
        assert_eq!(data.events[1].end, dt(2026, 11, 22, 0, 0));
        assert!(data.events[1].all_day);
        assert_eq!(data.events[2].end, dt(2026, 11, 28, 10, 0));

        assert_eq!(
            parse_duration("P1DT2H3M4S"),
            Some(Duration::seconds(86400 + 7200 + 184))
        );
        assert_eq!(parse_duration("+PT15M"), Some(Duration::minutes(15)));
        assert_eq!(parse_duration("-PT15M"), None);
        assert_eq!(parse_duration("P"), None);
        assert_eq!(parse_duration("PT"), None);
        assert_eq!(parse_duration("P1H"), None);
        assert_eq!(parse_duration("PT5"), None);
        assert_eq!(parse_duration("P99999999999999999999999D"), None);
    }

    #[test]
    fn missing_end_defaults_and_bad_end() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:No end\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T150000\nDTEND:20261120T140000\nSUMMARY:Backwards\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261120\nDTEND;VALUE=DATE:20261120\nSUMMARY:Zero all-day\nEND:VEVENT\n");
        let data = import(&text);
        assert_eq!(data.events[0].end, dt(2026, 11, 20, 11, 0));
        assert_eq!(data.events[1].end, dt(2026, 11, 20, 16, 0));
        assert_eq!(data.events[2].end, dt(2026, 11, 21, 0, 0));
    }

    #[test]
    fn rrule_count_computes_until() {
        let start = dt(2026, 11, 20, 10, 0); // Friday
        assert_eq!(
            parse_rrule("FREQ=DAILY;COUNT=5", start),
            (Repeat::Daily, Some(d(2026, 11, 24)))
        );
        assert_eq!(
            parse_rrule("FREQ=WEEKLY;COUNT=3", start),
            (Repeat::Weekly, Some(d(2026, 12, 4)))
        );
        assert_eq!(
            parse_rrule("FREQ=WEEKLY;INTERVAL=2;COUNT=3", start),
            (Repeat::Biweekly, Some(d(2026, 12, 18)))
        );
        assert_eq!(
            parse_rrule("FREQ=MONTHLY;COUNT=3", start),
            (Repeat::Monthly, Some(d(2027, 1, 20)))
        );
        assert_eq!(
            parse_rrule("FREQ=YEARLY;COUNT=2", start),
            (Repeat::Yearly, Some(d(2027, 11, 20)))
        );
        // Fri, Mon, Tue, Wed, Thu -> 5th occurrence is Thu 26th.
        assert_eq!(
            parse_rrule("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=5", start),
            (Repeat::Weekdays, Some(d(2026, 11, 26)))
        );
        assert_eq!(
            parse_rrule("FREQ=DAILY;COUNT=1", start),
            (Repeat::Daily, Some(d(2026, 11, 20)))
        );
        // Absurd counts do not hang or panic.
        let (rep, until) = parse_rrule("FREQ=DAILY;COUNT=99999999999999999", start);
        assert_eq!(rep, Repeat::Daily);
        assert!(until.is_some());
        let (_, until) = parse_rrule(
            "FREQ=WEEKLY;BYDAY=MO;INTERVAL=4000000000;COUNT=100000",
            start,
        );
        assert!(until.is_some());
        // COUNT=0 / garbage is ignored.
        assert_eq!(
            parse_rrule("FREQ=DAILY;COUNT=0", start),
            (Repeat::Daily, None)
        );
        assert_eq!(
            parse_rrule("FREQ=DAILY;COUNT=abc", start),
            (Repeat::Daily, None)
        );
    }

    #[test]
    fn rrule_frequency_mapping_and_until() {
        let s = dt(2026, 11, 20, 10, 0);
        let rep = |r: &str| parse_rrule(r, s).0;
        assert_eq!(rep("FREQ=DAILY"), Repeat::Daily);
        assert_eq!(rep("FREQ=DAILY;INTERVAL=3"), Repeat::Daily);
        assert_eq!(rep("FREQ=DAILY;INTERVAL=7"), Repeat::Weekly);
        assert_eq!(rep("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR"), Repeat::Weekdays);
        assert_eq!(rep("FREQ=WEEKLY"), Repeat::Weekly);
        assert_eq!(rep("FREQ=WEEKLY;BYDAY=FR"), Repeat::Weekly);
        assert_eq!(rep("FREQ=WEEKLY;BYDAY=FR,TH,WE,TU,MO"), Repeat::Weekdays);
        assert_eq!(rep("FREQ=WEEKLY;BYDAY=MO,WE,FR"), Repeat::Weekly);
        assert_eq!(rep("FREQ=WEEKLY;INTERVAL=2"), Repeat::Biweekly);
        assert_eq!(
            rep("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TU,WE,TH,FR"),
            Repeat::Biweekly
        );
        assert_eq!(rep("FREQ=MONTHLY;BYMONTHDAY=20"), Repeat::Monthly);
        assert_eq!(rep("FREQ=MONTHLY;BYDAY=-1FR"), Repeat::Monthly);
        assert_eq!(rep("FREQ=MONTHLY;INTERVAL=12"), Repeat::Yearly);
        assert_eq!(rep("FREQ=YEARLY"), Repeat::Yearly);
        assert_eq!(rep("freq=weekly"), Repeat::Weekly);
        assert_eq!(rep("FREQ=HOURLY;INTERVAL=4"), Repeat::Daily);
        assert_eq!(rep("FREQ=BOGUS"), Repeat::None);
        assert_eq!(rep(""), Repeat::None);
        assert_eq!(rep("FREQ=WEEKLY;INTERVAL=0"), Repeat::Weekly);

        assert_eq!(
            parse_rrule("FREQ=DAILY;UNTIL=20261231", s).1,
            Some(d(2026, 12, 31))
        );
        assert_eq!(
            parse_rrule("FREQ=DAILY;UNTIL=20261231T235959Z", s).1,
            Some(local(dt(2026, 12, 31, 23, 59)).date())
        );
        assert_eq!(
            parse_rrule("FREQ=DAILY;UNTIL=20261231T120000", s).1,
            Some(d(2026, 12, 31))
        );
        assert_eq!(parse_rrule("FREQ=DAILY;UNTIL=garbage", s).1, None);
        // UNTIL wins over COUNT if both are (illegally) present.
        assert_eq!(
            parse_rrule("FREQ=DAILY;COUNT=3;UNTIL=20261230", s).1,
            Some(d(2026, 12, 30))
        );
    }

    #[test]
    fn exdate_variants() {
        let text = cal("BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261102\r\nRRULE:FREQ=DAILY\r\n\
EXDATE;VALUE=DATE:20261105,20261103\r\nEXDATE:20261110T000000Z\r\nEXDATE;TZID=\"America/New_York\":20261112T000000\r\n\
EXDATE:20261103\r\nEXDATE:nonsense,20261199\r\nSUMMARY:Daily\r\nEND:VEVENT\r\n");
        let data = import(&text);
        let e = &data.events[0];
        assert_eq!(
            e.exdates,
            vec![
                d(2026, 11, 3),
                d(2026, 11, 5),
                local(dt(2026, 11, 10, 0, 0)).date(),
                d(2026, 11, 12)
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
    }

    #[test]
    fn categories_mapping() {
        let names = |s: &str| {
            split_unescaped_commas(s)
                .iter()
                .map(|c| unescape_text(c))
                .collect::<Vec<_>>()
        };
        assert_eq!(pick_category(&names("WORK")), Category::Work);
        assert_eq!(pick_category(&names("Home")), Category::Personal);
        assert_eq!(pick_category(&names("personal")), Category::Personal);
        assert_eq!(pick_category(&names("Focus")), Category::Focus);
        assert_eq!(pick_category(&names("sport")), Category::Health);
        assert_eq!(pick_category(&names("Health")), Category::Health);
        assert_eq!(pick_category(&names("Friends")), Category::Social);
        assert_eq!(pick_category(&names("social")), Category::Social);
        assert_eq!(pick_category(&names("Birthdays")), Category::Other);
        assert_eq!(pick_category(&names("Birthdays,Friends")), Category::Social);
        assert_eq!(pick_category(&names("a\\,b")), Category::Other);
        assert_eq!(pick_category(&[]), Category::Work);
        assert_eq!(pick_category(&names("")), Category::Work);

        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:x\nCATEGORIES:Misc\nCATEGORIES:FOCUS\nEND:VEVENT\n");
        assert_eq!(import(&text).events[0].category, Category::Focus);
    }

    #[test]
    fn utc_tzid_and_floating_times() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T070000Z\nDTEND:20261120T073000Z\nSUMMARY:utc\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;TZID=Europe/Moscow:20261120T100000\nSUMMARY:tz\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:floating\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE-TIME:2026-11-20T10:15:00\nSUMMARY:lenient\nEND:VEVENT\n");
        let data = import(&text);
        assert_eq!(data.events.len(), 4);
        assert_eq!(data.events[0].start, local(dt(2026, 11, 20, 7, 0)));
        assert_eq!(data.events[0].end, local(dt(2026, 11, 20, 7, 30)));
        assert_eq!(data.events[1].start, dt(2026, 11, 20, 10, 0));
        assert_eq!(data.events[1].end, dt(2026, 11, 20, 11, 0));
        assert_eq!(data.events[2].start, dt(2026, 11, 20, 10, 0));
        assert_eq!(data.events[3].start, dt(2026, 11, 20, 10, 15));
    }

    #[test]
    fn cancelled_and_overrides_are_skipped() {
        let mut data = Data::default();
        let n = import_ics(GOOGLE_SAMPLE, &mut data);
        assert_eq!(n, 2);
        assert!(data.events.iter().all(|e| e.title != "Cancelled thing"));
        assert!(data.events.iter().all(|e| e.title != "Standup (moved)"));
        assert!(data.events.iter().all(|e| e.title != "A todo"));
        // The VALARM description did not leak into the event.
        assert!(data.events.iter().all(|e| !e.notes.contains("reminder")));
    }

    #[test]
    fn duplicate_import_is_skipped() {
        let mut data = Data::default();
        let mut existing = ev(
            "Team sync",
            local(dt(2026, 11, 20, 7, 0)),
            local(dt(2026, 11, 20, 8, 0)),
        );
        existing.id = data.new_id();
        data.events.push(existing);

        assert_eq!(
            import_ics(GOOGLE_SAMPLE, &mut data),
            1,
            "Team sync already exists"
        );
        assert_eq!(data.events.len(), 2);
        assert_eq!(import_ics(GOOGLE_SAMPLE, &mut data), 0);
        assert_eq!(data.events.len(), 2);

        // Duplicates inside one file are imported once.
        let one = "BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:Same\nEND:VEVENT\n";
        let mut d2 = Data::default();
        assert_eq!(import_ics(&cal(&format!("{one}{one}")), &mut d2), 1);
    }

    #[test]
    fn ids_do_not_collide_with_existing_data() {
        let mut data = Data::default();
        let mut e = ev("Existing", dt(2026, 1, 1, 9, 0), dt(2026, 1, 1, 10, 0));
        e.id = 41;
        data.events.push(e);
        data.next_id = 1;
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:A\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20261121T100000\nSUMMARY:B\nEND:VEVENT\n");
        assert_eq!(import_ics(&text, &mut data), 2);
        let ids: Vec<_> = data.events.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![41, 42, 43]);
    }

    #[test]
    fn garbage_input_returns_zero() {
        let samples = [
            "",
            "hello world",
            "\u{0}\u{1}\u{2}",
            "BEGIN:VEVENT",
            "BEGIN:VEVENT\nSUMMARY:no start\nEND:VEVENT\n",
            "BEGIN:VEVENT\nDTSTART:2026\nSUMMARY:bad date\nEND:VEVENT\n",
            "BEGIN:VEVENT\nDTSTART:20261340T250000\nEND:VEVENT\n",
            "BEGIN:VEVENT\nDTSTART:ДДДДДДДД\nEND:VEVENT\n",
            "BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:unterminated\n",
            "END:VEVENT\nEND:VCALENDAR\nEND:",
            ":::::;;;;;\"\"\"\n;;:\n\"",
            "BEGIN:VTODO\nBEGIN:VEVENT\nDTSTART:20261120T100000\nEND:VEVENT\nEND:VTODO\n",
            "BEGIN:VEVENT\nDTSTART;VALUE=DATE:99999999\nEND:VEVENT\n",
            "BEGIN:VEVENT\nDTSTART:20261120T100000\nRECURRENCE-ID:20261120T100000\nEND:VEVENT\n",
        ];
        for s in samples {
            let mut data = Data::default();
            assert_eq!(import_ics(s, &mut data), 0, "input {s:?}");
            assert!(data.events.is_empty());
        }
    }

    #[test]
    fn mangled_input_never_panics() {
        // Deterministic pseudo-random mutation of a realistic file.
        let base = GOOGLE_SAMPLE.as_bytes();
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = b":;=,\\\" \t\r\nTZ0123456789-PDHMSW\xd0\xbf";
        for _ in 0..400 {
            let mut bytes = base.to_vec();
            let edits = (next() % 30) as usize + 1;
            for _ in 0..edits {
                let len = bytes.len().max(1);
                let pos = (next() as usize) % len;
                match next() % 3 {
                    0 if !bytes.is_empty() => {
                        bytes.remove(pos.min(bytes.len() - 1));
                    }
                    1 => bytes.insert(
                        pos.min(bytes.len()),
                        alphabet[(next() as usize) % alphabet.len()],
                    ),
                    _ => {
                        if pos < bytes.len() {
                            bytes[pos] = alphabet[(next() as usize) % alphabet.len()];
                        }
                    }
                }
            }
            let text = String::from_utf8_lossy(&bytes);
            let mut data = Data::default();
            let n = import_ics(&text, &mut data);
            assert_eq!(n, data.events.len());
        }
        // Every truncation point.
        for (i, _) in GOOGLE_SAMPLE.char_indices() {
            let mut data = Data::default();
            let _ = import_ics(&GOOGLE_SAMPLE[..i], &mut data);
        }
    }

    #[test]
    fn quoted_params_and_apple_style() {
        let text = cal("BEGIN:VEVENT\r\n\
DTSTART;TZID=\"GMT+03:00; Moscow\":20261120T100000\r\n\
DTEND;TZID=\"GMT+03:00; Moscow\":20261120T120000\r\n\
X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-TITLE=\"Cafe: Main\":geo:55.7,37.6\r\n\
location:Cafe\\; Main\r\n\
Summary:Brunch\r\n\
END:VEVENT\r\n");
        let data = import(&text);
        assert_eq!(data.events.len(), 1);
        let e = &data.events[0];
        assert_eq!(e.title, "Brunch");
        assert_eq!(e.location, "Cafe; Main");
        assert_eq!(e.start, dt(2026, 11, 20, 10, 0));
        assert_eq!(e.end, dt(2026, 11, 20, 12, 0));
    }

    #[test]
    fn missing_summary_gets_placeholder_title() {
        let data = import(&cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nEND:VEVENT\n"));
        assert_eq!(data.events[0].title, "Untitled");
    }

    #[test]
    fn export_of_odd_events_is_importable() {
        let mut data = Data::default();
        // Zero-length timed event and an all-day event whose end is not midnight.
        let mut a = ev("Zero", dt(2026, 11, 20, 10, 0), dt(2026, 11, 20, 10, 0));
        a.id = data.new_id();
        data.events.push(a);
        let mut b = ev(
            "Odd all-day",
            dt(2026, 11, 20, 0, 0),
            dt(2026, 11, 21, 5, 0),
        );
        b.id = data.new_id();
        b.all_day = true;
        data.events.push(b);
        let text = export_ics(&data);
        assert!(text.contains("DTEND:20261120T101500"));
        assert!(text.contains("DTEND;VALUE=DATE:20261122"));
        let back = import(&text);
        assert_eq!(back.events.len(), 2);
        assert_eq!(back.events[1].end, dt(2026, 11, 22, 0, 0));
    }
}

/// Adversarial tests: real-world exports and hostile inputs.
#[cfg(test)]
mod adversarial_tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
    }

    fn dt(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_hms_opt(h, min, 0).expect("valid time")
    }

    fn local(utc: NaiveDateTime) -> NaiveDateTime {
        Local.from_utc_datetime(&utc).naive_local()
    }

    fn import(text: &str) -> Data {
        let mut data = Data::default();
        let n = import_ics(text, &mut data);
        assert_eq!(n, data.events.len());
        data
    }

    fn cal(body: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n")
    }

    fn titles(data: &Data) -> Vec<&str> {
        data.events.iter().map(|e| e.title.as_str()).collect()
    }

    const APPLE_SAMPLE: &str = "BEGIN:VCALENDAR\r\n\
METHOD:PUBLISH\r\n\
VERSION:2.0\r\n\
X-WR-CALNAME:Дом\r\n\
PRODID:-//Apple Inc.//macOS 15.1//EN\r\n\
X-APPLE-CALENDAR-COLOR:#1BADF8\r\n\
X-WR-TIMEZONE:Europe/Berlin\r\n\
CALSCALE:GREGORIAN\r\n\
BEGIN:VTIMEZONE\r\n\
TZID:Europe/Berlin\r\n\
BEGIN:DAYLIGHT\r\n\
TZOFFSETFROM:+0100\r\n\
RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\n\
DTSTART:19810329T020000\r\n\
TZNAME:CEST\r\n\
TZOFFSETTO:+0200\r\n\
END:DAYLIGHT\r\n\
BEGIN:STANDARD\r\n\
TZOFFSETFROM:+0200\r\n\
RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\n\
DTSTART:19961027T030000\r\n\
TZNAME:CET\r\n\
TZOFFSETTO:+0100\r\n\
END:STANDARD\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
CREATED:20261101T090000Z\r\n\
UID:6B29FC40-CA47-1067-B31D-00DD010662DA\r\n\
DTEND;TZID=Europe/Berlin:20261126T200000\r\n\
TRANSP:OPAQUE\r\n\
X-APPLE-TRAVEL-ADVISORY-BEHAVIOR:AUTOMATIC\r\n\
SUMMARY:Ужин с друзьями 🍝\r\n\
LAST-MODIFIED:20261101T090500Z\r\n\
DTSTAMP:20261101T090500Z\r\n\
DTSTART;TZID=Europe/Berlin:20261126T183000\r\n\
LOCATION:Ресторан «Пушкин»\\nТверской бульвар\\, 26А\r\n\
X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-ADDRESS=\"Тверской бульвар, 26А\";X-APPLE-RADIUS=70;X-TITLE=\"Ресторан: Пушкин\":geo:55.7637,37.6050\r\n\
SEQUENCE:1\r\n\
CATEGORIES:Friends\r\n\
BEGIN:VALARM\r\n\
X-WR-ALARMUID:1C2B\r\n\
UID:1C2B\r\n\
TRIGGER:-PT30M\r\n\
DESCRIPTION:Напоминание\r\n\
ACTION:DISPLAY\r\n\
STATUS:CANCELLED\r\n\
END:VALARM\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;VALUE=DATE:20261224\r\n\
DTEND;VALUE=DATE:20261227\r\n\
RRULE:FREQ=YEARLY\r\n\
SUMMARY:Рождество\r\n\
UID:2\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;TZID=Europe/Berlin:20261102T080000\r\n\
DTEND;TZID=Europe/Berlin:20261102T083000\r\n\
RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO;COUNT=4\r\n\
EXDATE;TZID=Europe/Berlin:20261116T080000\r\n\
SUMMARY:Biweekly 1:1\r\n\
UID:3\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn apple_export_sample() {
        let data = import(APPLE_SAMPLE);
        assert_eq!(
            titles(&data),
            vec!["Ужин с друзьями 🍝", "Рождество", "Biweekly 1:1"]
        );
        let dinner = &data.events[0];
        assert_eq!(dinner.start, dt(2026, 11, 26, 18, 30));
        assert_eq!(dinner.end, dt(2026, 11, 26, 20, 0));
        assert_eq!(dinner.location, "Ресторан «Пушкин»\nТверской бульвар, 26А");
        assert_eq!(dinner.category, Category::Social);
        assert_eq!(dinner.notes, "", "VALARM description must not leak");
        let xmas = &data.events[1];
        assert!(xmas.all_day);
        assert_eq!(xmas.end, dt(2026, 12, 27, 0, 0));
        assert_eq!(xmas.repeat, Repeat::Yearly);
        let one = &data.events[2];
        assert_eq!(one.repeat, Repeat::Biweekly);
        // Nov 2, 16, 30, Dec 14.
        assert_eq!(one.repeat_until, Some(d(2026, 12, 14)));
        assert_eq!(one.exdates, vec![d(2026, 11, 16)]);
    }

    const OUTLOOK_SAMPLE: &str = "BEGIN:VCALENDAR\r\n\
PRODID:-//Microsoft Corporation//Outlook 16.0 MIMEDIR//EN\r\n\
VERSION:2.0\r\n\
METHOD:PUBLISH\r\n\
X-MS-OLK-FORCEINSPECTOROPEN:TRUE\r\n\
BEGIN:VTIMEZONE\r\n\
TZID:W. Europe Standard Time\r\n\
BEGIN:STANDARD\r\n\
DTSTART:16011028T030000\r\n\
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\r\n\
TZOFFSETFROM:+0200\r\n\
TZOFFSETTO:+0100\r\n\
END:STANDARD\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
CLASS:PUBLIC\r\n\
CREATED:20261101T100000Z\r\n\
DESCRIPTION:Hi all\\,\\N\\NPlease review the deck before the call.\\N\r\n\
\t-- Anna\\n\r\n\
DTEND;TZID=\"(UTC+01:00) Amsterdam, Berlin, Bern\":20261124T150000\r\n\
DTSTAMP:20261101T100000Z\r\n\
DTSTART;TZID=\"(UTC+01:00) Amsterdam, Berlin, Bern\":20261124T140000\r\n\
LOCATION;LANGUAGE=en-US:Microsoft Teams Meeting\r\n\
PRIORITY:5\r\n\
RRULE:FREQ=WEEKLY;COUNT=3;BYDAY=TU;WKST=SU\r\n\
SEQUENCE:0\r\n\
SUMMARY;LANGUAGE=en-US:Quarterly review\r\n\
TRANSP:OPAQUE\r\n\
UID:040000008200E00074C5B7101A82E00800000000\r\n\
X-MICROSOFT-CDO-BUSYSTATUS:BUSY\r\n\
X-MICROSOFT-DISALLOW-COUNTER:FALSE\r\n\
BEGIN:VALARM\r\n\
TRIGGER:-PT15M\r\n\
ACTION:DISPLAY\r\n\
DESCRIPTION:Reminder\r\n\
END:VALARM\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn outlook_export_sample() {
        let data = import(OUTLOOK_SAMPLE);
        assert_eq!(data.events.len(), 1);
        let e = &data.events[0];
        assert_eq!(e.title, "Quarterly review");
        assert_eq!(e.location, "Microsoft Teams Meeting");
        assert_eq!(
            e.notes,
            "Hi all,\n\nPlease review the deck before the call.\n-- Anna\n"
        );
        assert_eq!(e.start, dt(2026, 11, 24, 14, 0));
        assert_eq!(e.end, dt(2026, 11, 24, 15, 0));
        assert_eq!(e.repeat, Repeat::Weekly);
        assert_eq!(e.repeat_until, Some(d(2026, 12, 8)));
    }

    #[test]
    fn line_ending_styles_give_identical_results() {
        let crlf = cal("BEGIN:VEVENT\r\nDTSTART:20261120T100000\r\nSUMMARY:Long title that is\r\n  folded\r\nDESCRIPTION:a\\nb\r\nEND:VEVENT\r\n");
        let lf = crlf.replace("\r\n", "\n");
        let cr = crlf.replace("\r\n", "\r");
        let mixed = crlf.replacen("\r\n", "\n", 3).replacen("\r\n", "\r", 2);
        let bom = format!("\u{feff}{crlf}");
        let expected = import(&crlf).events;
        assert_eq!(expected.len(), 1);
        assert_eq!(expected[0].title, "Long title that is folded");
        for text in [lf, cr, mixed, bom] {
            assert_eq!(import(&text).events, expected, "{text:?}");
        }
    }

    #[test]
    fn folds_inside_multibyte_text() {
        // Folded between two characters of a Cyrillic word and before an emoji.
        let text = cal("BEGIN:VEVENT\r\nDTSTART:20261120T100000\r\nSUMMARY:При\r\n вет 🌍\r\n\t🌍!\r\nEND:VEVENT\r\n");
        assert_eq!(import(&text).events[0].title, "Привет 🌍🌍!");

        // Export folding lands exactly on 4-byte characters at every offset.
        for pad in 0..4 {
            let mut src = Data::default();
            let title = format!("{}{}", "a".repeat(pad), "🌍".repeat(60));
            src.events.push(Event {
                id: 1,
                title: title.clone(),
                notes: "ы".repeat(200),
                location: String::new(),
                start: dt(2026, 11, 20, 10, 0),
                end: dt(2026, 11, 20, 11, 0),
                all_day: false,
                category: Category::Work,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
            });
            let out = export_ics(&src);
            for line in out.split("\r\n") {
                assert!(line.len() <= 75, "{} octets: {line:?}", line.len());
            }
            let back = import(&out);
            assert_eq!(back.events[0].title, title);
            assert_eq!(back.events[0].notes, "ы".repeat(200));
        }
    }

    #[test]
    fn empty_or_blank_summary_becomes_untitled() {
        let text = cal(
            "BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261121T100000\nSUMMARY:   \nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261122T100000\nSUMMARY;LANGUAGE=en:\nEND:VEVENT\n",
        );
        let data = import(&text);
        assert_eq!(titles(&data), vec!["Untitled"; 3]);
    }

    #[test]
    fn end_before_start_variants() {
        let text = cal("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261120\nDTEND;VALUE=DATE:20261118\nSUMMARY:a\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nDTEND;VALUE=DATE:20261119\nSUMMARY:b\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261120\nDTEND:20261120T120000\nSUMMARY:c\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nDTEND:20261120T100000\nSUMMARY:d\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nDURATION:-PT1H\nSUMMARY:e\nEND:VEVENT\n");
        let data = import(&text);
        let ends: Vec<_> = data.events.iter().map(|e| e.end).collect();
        assert_eq!(
            ends,
            vec![
                dt(2026, 11, 21, 0, 0),
                dt(2026, 11, 20, 11, 0),
                dt(2026, 11, 21, 0, 0),
                dt(2026, 11, 20, 10, 0),
                dt(2026, 11, 20, 11, 0),
            ]
        );
        assert!(data.events.iter().all(|e| e.end >= e.start));
    }

    #[test]
    fn missing_end_vevent_does_not_swallow_following_events() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:A\n\
BEGIN:VEVENT\nDTSTART:20261121T100000\nSUMMARY:B\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261122T100000\nSUMMARY:C\nBEGIN:VALARM\nTRIGGER:-PT5M\n\
BEGIN:VEVENT\nDTSTART:20261123T100000\nSUMMARY:D\nEND:VEVENT\n");
        let data = import(&text);
        assert_eq!(titles(&data), vec!["A", "B", "C", "D"]);
    }

    #[test]
    fn count_skips_months_without_the_day() {
        let s = |y, m, day| dt(y, m, day, 9, 0);
        // Jan 31, Mar 31, May 31.
        assert_eq!(
            parse_rrule("FREQ=MONTHLY;COUNT=3", s(2027, 1, 31)),
            (Repeat::Monthly, Some(d(2027, 5, 31)))
        );
        // Feb 29 2028, 2032, 2036.
        assert_eq!(
            parse_rrule("FREQ=YEARLY;COUNT=3", s(2028, 2, 29)),
            (Repeat::Yearly, Some(d(2036, 2, 29)))
        );
        // 2000 is a leap year, 2100/2200/2300 are not.
        assert_eq!(
            parse_rrule("FREQ=YEARLY;INTERVAL=100;COUNT=2", s(2000, 2, 29)).1,
            Some(d(2400, 2, 29))
        );
        // Dec 30, (no Feb 30), Apr 30, Jun 30, Aug 30.
        assert_eq!(
            parse_rrule("FREQ=MONTHLY;INTERVAL=2;COUNT=4", s(2026, 12, 30)).1,
            Some(d(2027, 8, 30))
        );
        // Huge intervals stop at the last representable occurrence.
        assert_eq!(
            parse_rrule("FREQ=MONTHLY;INTERVAL=4000000000;COUNT=5", s(2026, 11, 20)).1,
            Some(d(2026, 11, 20))
        );
        assert!(parse_rrule("FREQ=YEARLY;COUNT=100000", s(2028, 2, 29))
            .1
            .is_some());
    }

    #[test]
    fn single_byday_rules() {
        let s = dt(2026, 11, 23, 9, 0); // Monday
        let rep = |r: &str| parse_rrule(r, s).0;
        assert_eq!(rep("FREQ=WEEKLY;BYDAY=MO"), Repeat::Weekly);
        assert_eq!(rep("FREQ=DAILY;BYDAY=MO"), Repeat::Weekly);
        assert_eq!(rep("FREQ=DAILY;BYDAY=MO,WE"), Repeat::Daily);
        assert_eq!(rep("FREQ=WEEKLY;BYDAY=SU,MO,TU,WE,TH,FR,SA"), Repeat::Daily);
        assert_eq!(
            rep("FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO,TU,WE,TH,FR,SA"),
            Repeat::Biweekly
        );
        assert_eq!(
            parse_rrule("FREQ=WEEKLY;BYDAY=TH;COUNT=4", dt(2026, 11, 26, 9, 0)).1,
            Some(d(2026, 12, 17))
        );
        assert_eq!(
            parse_rrule("FREQ=DAILY;BYDAY=MO;COUNT=3", s).1,
            Some(d(2026, 12, 7))
        );

        let text = cal("BEGIN:VEVENT\nDTSTART:20261123T090000\nDTEND:20261123T100000\nRRULE:FREQ=WEEKLY;BYDAY=WE\nSUMMARY:Wed\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261127T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO\nSUMMARY:Biweekly Mon\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261127\nRRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=3\nSUMMARY:All-day Mon\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261123T090000\nRRULE:FREQ=WEEKLY;BYDAY=WE;COUNT=1\nSUMMARY:Only start\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261123T090000\nRRULE:FREQ=WEEKLY;BYDAY=WE;UNTIL=20261124\nSUMMARY:Until before\nEND:VEVENT\n");
        let data = import(&text);
        let wed = &data.events[0];
        assert_eq!(wed.start, dt(2026, 11, 25, 9, 0), "moved onto Wednesday");
        assert_eq!(wed.end, dt(2026, 11, 25, 10, 0));
        assert_eq!(wed.repeat, Repeat::Weekly);
        let bi = &data.events[1];
        assert_eq!(
            bi.start,
            dt(2026, 12, 7, 9, 0),
            "next Monday of the next period"
        );
        assert_eq!(bi.repeat, Repeat::Biweekly);
        let ad = &data.events[2];
        assert!(ad.all_day);
        assert_eq!(ad.start, dt(2026, 11, 30, 0, 0));
        assert_eq!(ad.end, dt(2026, 12, 1, 0, 0));
        // Fri 27 (DTSTART), Mon 30, Mon 7.
        assert_eq!(ad.repeat_until, Some(d(2026, 12, 7)));
        // The start is never moved past the end of the series.
        assert_eq!(data.events[3].start, dt(2026, 11, 23, 9, 0));
        assert_eq!(data.events[4].start, dt(2026, 11, 23, 9, 0));
    }

    #[test]
    fn utc_weekly_rule_is_not_shifted_by_the_local_zone() {
        // BYDAY refers to DTSTART's zone (UTC here), not to local time. In
        // America/Los_Angeles the local start is Sunday evening; it must not
        // be moved to Monday.
        let text = cal("BEGIN:VEVENT\nDTSTART:20261123T070000Z\nDTEND:20261123T080000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=3\nSUMMARY:UTC Monday\nEND:VEVENT\n");
        let e = &import(&text).events[0];
        assert_eq!(e.start, local(dt(2026, 11, 23, 7, 0)));
        assert_eq!(e.end, local(dt(2026, 11, 23, 8, 0)));
        assert_eq!(e.repeat, Repeat::Weekly);
        assert_eq!(e.repeat_until, Some(local(dt(2026, 12, 7, 7, 0)).date()));
    }

    #[test]
    fn walk_byday_matches_brute_force() {
        let all = [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..2000 {
            let start = d(2026, 1, 1) + Duration::days((next() % 400) as i64);
            let days: Vec<Weekday> = all.iter().copied().filter(|_| next() % 3 == 0).collect();
            if days.is_empty() {
                continue;
            }
            let interval = next() % 4 + 1;
            let n = next() % 40 + 1;
            // Reference: walk day by day (weeks start on Monday).
            let week_of = |x: NaiveDate| {
                (x - Duration::days(i64::from(x.weekday().num_days_from_monday())))
                    .signed_duration_since(d(2025, 12, 29))
                    .num_days()
                    / 7
            };
            let mut seen = 1;
            let mut cur = start;
            while seen < n {
                cur = cur.succ_opt().expect("in range");
                let weeks = week_of(cur) - week_of(start);
                if days.contains(&cur.weekday()) && weeks % interval as i64 == 0 {
                    seen += 1;
                }
            }
            assert_eq!(
                walk_byday(start, &days, interval, n),
                Some(cur),
                "start {start} days {days:?} interval {interval} n {n}"
            );
        }
        // Near the end of the representable range it stops at the last one.
        let late = NaiveDate::MAX - Duration::days(20);
        let last = walk_byday(late, &[Weekday::Mon], 1, 100).expect("some");
        assert!(last <= NaiveDate::MAX && last > late);
        assert_eq!(last.weekday(), Weekday::Mon);
    }

    #[test]
    fn huge_count_and_interval_values_are_bounded() {
        let s = dt(2026, 11, 20, 10, 0);
        for r in [
            "FREQ=DAILY;COUNT=999999999999999999999999999",
            "FREQ=WEEKLY;BYDAY=MO,TU;COUNT=18446744073709551616",
            "FREQ=YEARLY;COUNT=99999999999999999999",
            "FREQ=MONTHLY;INTERVAL=99999999999;COUNT=99999999999999999999",
            "FREQ=SECONDLY;INTERVAL=4294967295;COUNT=4294967295",
        ] {
            let (rep, until) = parse_rrule(r, s);
            assert_ne!(rep, Repeat::None, "{r}");
            assert!(until.is_some(), "{r} must stay a finite series");
        }
    }

    #[test]
    fn exdate_lists_and_formats() {
        let text = cal("BEGIN:VEVENT\r\nDTSTART;TZID=Europe/Paris:20261102T090000\r\nRRULE:FREQ=DAILY;COUNT=30\r\n\
EXDATE;TZID=\"Europe/Paris\":20261103T090000,20261104T090000,\r\n\
EXDATE;VALUE=DATE: 20261105 , 20261106\r\n\
exdate;tzid=Europe/Paris:2026-11-07T09:00:00\r\n\
EXDATE:20261103T090000\r\n\
SUMMARY:Daily\r\nEND:VEVENT\r\n");
        let e = &import(&text).events[0];
        assert_eq!(e.repeat_until, Some(d(2026, 12, 1)));
        assert_eq!(
            e.exdates,
            vec![
                d(2026, 11, 3),
                d(2026, 11, 4),
                d(2026, 11, 5),
                d(2026, 11, 6),
                d(2026, 11, 7)
            ]
        );
    }

    #[test]
    fn nested_components_inside_event() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\n\
BEGIN:VALARM\nSUMMARY:alarm title\nBEGIN:X-NESTED\nDTSTART:20000101T000000\nEND:X-NESTED\nEND:VALARM\n\
SUMMARY:Real title\nBEGIN:VALARM\nACTION:AUDIO\nEND:VALARM\nLOCATION:Here\nEND:VEVENT\n");
        let data = import(&text);
        assert_eq!(data.events.len(), 1);
        assert_eq!(data.events[0].title, "Real title");
        assert_eq!(data.events[0].location, "Here");
        assert_eq!(data.events[0].start, dt(2026, 11, 20, 10, 0));
    }

    #[test]
    fn huge_input_is_fast_and_deduplicated() {
        let mut text = String::from("BEGIN:VCALENDAR\r\n");
        let n = 20_000u32;
        for i in 0..n {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nDTSTART:2026{:02}{:02}T{:02}{:02}00\r\nSUMMARY:Event {i}\r\nDESCRIPTION:{}\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=100000\r\nEND:VEVENT\r\n",
                1 + i % 12,
                1 + i % 28,
                i % 24,
                i % 60,
                "x".repeat((i % 200) as usize)
            ));
        }
        text.push_str("END:VCALENDAR\r\n");
        let mut data = Data::default();
        assert_eq!(import_ics(&text, &mut data), n as usize);
        assert_eq!(
            import_ics(&text, &mut data),
            0,
            "second import is all duplicates"
        );
        assert_eq!(data.events.len(), n as usize);
        let mut ids: Vec<_> = data.events.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n as usize);

        // One enormous line and one enormous folded value.
        let big = cal(&format!(
            "BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:{}\nDESCRIPTION:{}\nEND:VEVENT\n",
            "Ж".repeat(200_000),
            "y\n ".repeat(100_000)
        ));
        let e = &import(&big).events[0];
        assert_eq!(e.title.chars().count(), 200_000);
        assert_eq!(e.notes, "y".repeat(100_000));
    }

    #[test]
    fn round_trip_after_shift_and_count_is_stable() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261123T090000\nDTEND:20261123T093000\nRRULE:FREQ=WEEKLY;BYDAY=FR;COUNT=5\nEXDATE:20261204T090000\nSUMMARY:Retro\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE:20270131\nRRULE:FREQ=MONTHLY;COUNT=4\nSUMMARY:Rent\nCATEGORIES:home\nEND:VEVENT\n");
        let first = import(&text);
        let again = import(&export_ics(&first));
        assert_eq!(first.events.len(), 2);
        for (a, b) in first.events.iter().zip(again.events.iter()) {
            assert_eq!(
                (
                    a.start,
                    a.end,
                    a.repeat,
                    a.repeat_until,
                    &a.exdates,
                    a.category
                ),
                (
                    b.start,
                    b.end,
                    b.repeat,
                    b.repeat_until,
                    &b.exdates,
                    b.category
                )
            );
        }
        assert_eq!(first.events[0].start, dt(2026, 11, 27, 9, 0));
        assert_eq!(first.events[1].repeat_until, Some(d(2027, 7, 31)));
    }

    #[test]
    fn random_garbage_never_panics() {
        let mut seed: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let pieces: [&str; 40] = [
            "BEGIN:VEVENT\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VCALENDAR\n",
            "END:VCALENDAR\n",
            "BEGIN:VALARM\n",
            "END:VALARM\n",
            "DTSTART:",
            "DTEND;VALUE=DATE:",
            "DURATION:P",
            "RRULE:FREQ=",
            "WEEKLY",
            "MONTHLY;",
            "BYDAY=",
            "MO,",
            "-1FR",
            "COUNT=",
            "UNTIL=",
            "INTERVAL=",
            "99999999999999999999",
            "0",
            "20261120",
            "T",
            "235960",
            "Z",
            "\r\n ",
            "\n\t",
            "EXDATE;TZID=\"a:b;c\":",
            ",",
            ";",
            ":",
            "\"",
            "\\",
            "Ж",
            "🌍",
            "\u{feff}",
            "SUMMARY:",
            "CATEGORIES:",
            "STATUS:CANCELLED\n",
            "RECURRENCE-ID:",
            "\r",
        ];
        for _ in 0..3000 {
            let mut text = String::new();
            for _ in 0..(next() % 80) {
                text.push_str(pieces[(next() as usize) % pieces.len()]);
            }
            let mut data = Data::default();
            let n = import_ics(&text, &mut data);
            assert_eq!(n, data.events.len());
            for e in &data.events {
                assert!(e.end >= e.start, "{text:?}");
                if e.all_day {
                    assert!(e.end > e.start);
                }
            }
            // The output of every import must be exportable and re-importable.
            let back = import(&export_ics(&data));
            assert_eq!(back.events.len(), data.events.len(), "{text:?}");
            // Lower-level parsers on raw fragments.
            let _ = parse_rrule(&text, dt(2026, 11, 20, 10, 0));
            let _ = parse_duration(&text);
            let _ = parse_dt_value(&text, false);
        }
        // Mangle the Apple and Outlook samples too, at every truncation point.
        for sample in [APPLE_SAMPLE, OUTLOOK_SAMPLE] {
            for (i, _) in sample.char_indices() {
                let mut data = Data::default();
                let _ = import_ics(&sample[..i], &mut data);
                let _ = import_ics(&sample[i..], &mut data);
            }
        }
    }
}
