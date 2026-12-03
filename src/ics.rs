//! iCalendar (RFC 5545) import and export, plus vCalendar 1.0 import.
//!
//! Lets users move events in and out of Google Calendar, Apple Calendar and
//! anything else that speaks `.ics` / `.vcs`. `VEVENT`s become events (each
//! alarm becomes one of the event's reminders), `VTODO`s become tasks; everything
//! else (`VJOURNAL`, `VTIMEZONE`, …) is skipped safely. A moved or cancelled single
//! occurrence of a repeating event (a VEVENT with the series' UID and a RECURRENCE-ID)
//! becomes an exdate of the series plus, unless cancelled, an event of its own.
//!
//! Times are kept as naive local times, matching the data model:
//! * `DTSTART;VALUE=DATE:20261120` → all-day event,
//! * `DTSTART;TZID=Europe/Moscow:20261120T100000` → converted from that zone to the app's clock
//!   (IANA names, also behind a vendor prefix; Windows / Outlook names such as
//!   `W. Europe Standard Time`; a city in an Outlook display name such as
//!   `(UTC+01:00) Amsterdam, Berlin…`; else a `GMT+03:00` / `(UTC+03:00)` offset). EXDATE and
//!   RECURRENCE-ID are converted the same way, so they still match their occurrences; an
//!   unknown TZID is read as local wall time,
//! * `DTSTART:20261120T070000Z` → converted from UTC to the app's clock (Settings time zone, else [`chrono::Local`]),
//! * `DTSTART:20261120T100000` (floating) → local wall time.
//!
//! The importer never panics on malformed input; anything it cannot make
//! sense of is skipped.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc, Weekday};
#[cfg(test)]
use chrono::{Local, TimeZone};

use crate::model::{Data, Event, Priority, Repeat, Task};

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
        // Public holidays are computed by Mono, not the user's own data: leave them out.
        if data.calendar(ev.calendar).is_some_and(crate::holiday_cal::is_holidays) {
            continue;
        }
        let cal = data.calendar(ev.calendar).map(|c| crate::i18n::calendar_name(data.settings.lang, c)).unwrap_or_default();
        write_event(&mut out, ev, &cal, &stamp);
    }
    push_folded(&mut out, "END:VCALENDAR");
    out
}

fn write_event(out: &mut String, ev: &Event, calendar: &str, stamp: &str) {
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
    if !calendar.is_empty() {
        push_folded(out, &format!("CATEGORIES:{}", escape_text(calendar)));
    }
    if let Some(p) = priority_value(ev.priority) {
        push_folded(out, &format!("PRIORITY:{p}"));
    }

    if let Some(rule) = rrule_for(ev.repeat) {
        let mut line = format!("RRULE:{rule}");
        if let Some(until) = ev.repeat_until {
            // UNTIL takes DTSTART's value type (RFC 5545 §3.3.10): a date for all-day events,
            // else a local (floating, like DTSTART) date-time at the end of that day.
            line.push_str(";UNTIL=");
            if ev.all_day {
                line.push_str(&fmt_date(until));
            } else {
                line.push_str(&fmt_datetime(until.and_hms_opt(23, 59, 59).unwrap_or(until.and_time(NaiveTime::MIN))));
            }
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
    for min in ev.alarms() {
        push_folded(out, "BEGIN:VALARM");
        push_folded(out, "ACTION:DISPLAY");
        push_folded(out, &format!("DESCRIPTION:{}", escape_text(&ev.title)));
        // On an all-day event's own day: after its start (`PT540M` = 9:00).
        push_folded(out, &if min < 0 { format!("TRIGGER:PT{}M", -min) } else { format!("TRIGGER:-PT{min}M") });
        push_folded(out, "END:VALARM");
    }
    push_folded(out, "END:VEVENT");
}

/// RFC 5545 PRIORITY for an importance (1 = highest, 9 = lowest).
fn priority_value(p: Priority) -> Option<u8> {
    match p {
        Priority::None => None,
        Priority::High => Some(1),
        Priority::Medium => Some(5),
        Priority::Low => Some(9),
    }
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

/// Parses an iCalendar (2.0) or vCalendar (1.0) document.
///
/// Returns the calendar name (`X-WR-CALNAME`, first one wins), every usable
/// `VEVENT` as an [`Event`] and every `VTODO` as a [`Task`] — all with id 0 and
/// calendar 0. Several `VCALENDAR` blocks in one file are read one after
/// another. Tasks without a `CREATED`/`DTSTAMP` get the current local time.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_ics(text: &str) -> (Option<String>, Vec<Event>, Vec<Task>) {
    parse_ics_at(text, crate::platform::now())
}

/// [`parse_ics`] with an explicit "now" (fallback creation time of tasks).
pub fn parse_ics_at(text: &str, now: NaiveDateTime) -> (Option<String>, Vec<Event>, Vec<Task>) {
    let mut out = Parsed { name: None, vevents: Vec::new(), tasks: Vec::new(), now };
    // Component nesting, e.g. ["VCALENDAR", "VEVENT", "VALARM"].
    let mut stack: Vec<String> = Vec::new();
    // The VEVENT / VTODO being collected.
    let mut cur: Option<Item> = None;
    // VERSION:1.0 of the enclosing VCALENDAR (changes PRIORITY's meaning).
    let mut vcal1 = false;

    for line in unfold(text) {
        let Some(prop) = parse_line(&line) else {
            continue;
        };
        match prop.name.as_str() {
            "BEGIN" => {
                let comp = prop.value.trim().to_ascii_uppercase();
                let is_item = comp == "VEVENT" || comp == "VTODO";
                if is_item {
                    if let Some(item) = cur.take() {
                        // Events / to-dos never nest: the previous one is
                        // missing its END line. Finish it and start the new
                        // one, instead of swallowing every following item.
                        stack.truncate(item.level);
                        out.finish(item, vcal1);
                    }
                }
                if comp == "VCALENDAR" && stack.is_empty() {
                    vcal1 = false;
                }
                match cur.as_mut() {
                    None if is_item && stack.iter().all(|c| c == "VCALENDAR") => {
                        cur = Some(Item { todo: comp == "VTODO", level: stack.len(), props: Vec::new(), alarms: Vec::new() });
                    }
                    Some(item) if comp == "VALARM" && stack.len() == item.level + 1 => item.alarms.push(Vec::new()),
                    _ => {}
                }
                stack.push(comp);
            }
            "END" => {
                let comp = prop.value.trim().to_ascii_uppercase();
                let Some(pos) = stack.iter().rposition(|c| *c == comp) else {
                    continue; // stray END: ignore
                };
                stack.truncate(pos);
                if cur.as_ref().is_some_and(|item| pos <= item.level) {
                    // The item (or something enclosing it) was closed.
                    if let Some(item) = cur.take() {
                        out.finish(item, vcal1);
                    }
                }
            }
            _ => match cur.as_mut() {
                // Direct properties of the item, not of a nested component…
                Some(item) if stack.len() == item.level + 1 => item.props.push(prop),
                // …except the TRIGGER etc. of a VALARM directly inside it.
                Some(item) if stack.len() == item.level + 2 && stack.last().is_some_and(|c| c == "VALARM") => {
                    if let Some(alarm) = item.alarms.last_mut() {
                        alarm.push(prop);
                    }
                }
                Some(_) => {}
                None if stack.len() == 1 && stack[0] == "VCALENDAR" => match prop.name.as_str() {
                    "X-WR-CALNAME" if out.name.is_none() => {
                        let name = prop_text(&prop).trim().to_string();
                        if !name.is_empty() {
                            out.name = Some(name);
                        }
                    }
                    "VERSION" => vcal1 = prop.value.trim() == "1.0",
                    _ => {}
                },
                None => {}
            },
        }
    }
    // An unterminated item at EOF is treated as truncated and dropped.
    (out.name, resolve_overrides(out.vevents), out.tasks)
}

/// A VEVENT as read, before single-occurrence overrides are matched to their series.
struct Vevent {
    uid: Option<String>,
    /// RECURRENCE-ID: this VEVENT replaces the occurrence of series `uid` on this (local) date.
    rid: Option<NaiveDate>,
    /// STATUS:CANCELLED.
    cancelled: bool,
    /// None when it has no usable DTSTART.
    event: Option<Event>,
}

/// One-off changes to a repeating event (Google, Outlook, iCloud and timetable systems
/// export a moved or cancelled single class as its own VEVENT with the series' UID and a
/// RECURRENCE-ID): the series skips that date (an exdate) and the changed occurrence becomes
/// an event of its own, unless it was cancelled. Overrides may come before or after their
/// series, and in any VCALENDAR block of the file. An override whose series isn't in the file
/// (e.g. a single invited occurrence) is kept on its own; a cancelled event is dropped.
fn resolve_overrides(vevents: Vec<Vevent>) -> Vec<Event> {
    // (uid, date) of every override: its series skips that date.
    let mut skip: HashMap<&str, Vec<NaiveDate>> = HashMap::new();
    for v in &vevents {
        if let (Some(uid), Some(rid)) = (v.uid.as_deref(), v.rid) {
            skip.entry(uid).or_default().push(rid);
        }
    }
    // A RANGE=THISANDFUTURE override is read as a change of that one occurrence only.
    let mut out = Vec::with_capacity(vevents.len());
    for v in &vevents {
        let Some(e) = v.event.as_ref() else { continue };
        if v.cancelled {
            continue;
        }
        let mut e = e.clone();
        if v.rid.is_some() {
            // The changed occurrence itself: a single event.
            e.repeat = Repeat::None;
            e.repeat_until = None;
            e.exdates.clear();
            out.push(e);
            continue;
        }
        if let Some(dates) = v.uid.as_deref().and_then(|u| skip.get(u)) {
            if e.repeat == Repeat::None {
                // Not repeating (here): an override of its only occurrence replaces it.
                if dates.contains(&e.start.date()) {
                    continue;
                }
            } else {
                e.exdates.extend(dates.iter().copied());
                e.exdates.sort();
                e.exdates.dedup();
            }
        }
        out.push(e);
    }
    out
}

/// Adds the events of `text` to `data` (calendar 0), skipping duplicates.
/// Returns the number of events added. Only the tests still use this.
#[cfg(test)]
pub fn import_ics(text: &str, data: &mut Data) -> usize {
    let (_, events, _) = parse_ics(text);
    let src = crate::import::Source { name: String::new(), file: String::new(), events, tasks: Vec::new(), kind: None };
    crate::import::apply(data, &src, 0).0
}

/// A VEVENT / VTODO being collected.
struct Item {
    todo: bool,
    /// Index in the component stack.
    level: usize,
    props: Vec<Prop>,
    /// Properties of each VALARM directly inside the item.
    alarms: Vec<Vec<Prop>>,
}

/// What [`parse_ics_at`] has found so far.
struct Parsed {
    name: Option<String>,
    vevents: Vec<Vevent>,
    tasks: Vec<Task>,
    now: NaiveDateTime,
}

impl Parsed {
    fn finish(&mut self, item: Item, vcal1: bool) {
        if item.todo {
            self.tasks.extend(build_task(&item.props, vcal1, self.now));
            return;
        }
        let first = |name: &str| item.props.iter().find(|p| p.name == name);
        let uid = first("UID").map(|p| p.value.trim().to_string()).filter(|u| !u.is_empty());
        // Read like DTSTART (TZID / UTC / VALUE=DATE): the same local date as the occurrence.
        let rid = first("RECURRENCE-ID").and_then(parse_prop_dt).map(Dt::date);
        let cancelled = item.props.iter().any(|p| p.name == "STATUS" && p.value.trim().eq_ignore_ascii_case("CANCELLED"));
        let event = build_event(&item.props, &item.alarms, vcal1);
        self.vevents.push(Vevent { uid, rid, cancelled, event });
    }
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

    /// A vCalendar 1.0 bare parameter such as `;QUOTED-PRINTABLE`, or the
    /// value of `ENCODING=`.
    fn is_quoted_printable(&self) -> bool {
        self.params.iter().any(|(k, v)| {
            k == "QUOTED-PRINTABLE" || (k == "ENCODING" && v.trim().eq_ignore_ascii_case("QUOTED-PRINTABLE"))
        })
    }

    fn is_date_valued(&self) -> bool {
        self.param("VALUE")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("DATE"))
    }
}

/// Splits text into logical lines: handles CRLF / LF / CR, unfolds lines
/// that continue with a leading space or tab, and joins vCalendar
/// quoted-printable values whose line ends with a soft break (`=`).
fn unfold(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw in normalized.split('\n') {
        if let Some(last) = lines.last_mut() {
            if last.ends_with('=') && is_qp_line(last) {
                last.pop();
                last.push_str(raw);
                continue;
            }
        }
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

/// Whether the parameters of `line` (before the value) ask for
/// quoted-printable encoding.
fn is_qp_line(line: &str) -> bool {
    let head = line.split(':').next().unwrap_or("");
    head.len() < line.len() && head.to_ascii_uppercase().contains("QUOTED-PRINTABLE")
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
            let Some((k, v)) = seg.split_once('=') else {
                // vCalendar 1.0 allows bare values: `SUMMARY;QUOTED-PRINTABLE:…`.
                let k = seg.trim().to_ascii_uppercase();
                return (!k.is_empty()).then(|| (k, String::new()));
            };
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

/// The decoded TEXT value of a property: quoted-printable (vCalendar 1.0,
/// honouring `CHARSET=`) or RFC 5545 backslash escapes.
fn prop_text(p: &Prop) -> String {
    if p.is_quoted_printable() {
        let bytes = decode_quoted_printable(&p.value);
        let text = crate::import::decode_charset(&bytes, p.param("CHARSET"));
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        unescape_text(&p.value)
    }
}

/// Decodes `=XX` escapes; a malformed escape is kept literally and a
/// trailing `=` (soft line break) is dropped.
fn decode_quoted_printable(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' {
            let hex = |c: u8| (c as char).to_digit(16);
            match (b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
                (Some(h), Some(l)) => {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                _ if i + 1 == b.len() => break,
                _ => {}
            }
        }
        out.push(b[i]);
        i += 1;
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

/// UTC (`…Z`) times land on the app's clock: the time zone chosen in Settings, else the system's.
fn utc_to_local(utc: NaiveDateTime) -> NaiveDateTime {
    crate::platform::utc_to_clock(utc)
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
    parse_dt_in(&p.value, p.is_date_valued(), zone_of(p))
}

/// Like [`parse_dt_value`]; a floating DATE-TIME given in a known `zone` (its TZID) lands on
/// the app's clock, like a UTC one does.
fn parse_dt_in(value: &str, force_date: bool, zone: Option<Zone>) -> Option<Dt> {
    let dt = parse_dt_value(value, force_date)?;
    let utc = value.trim().ends_with(['Z', 'z']);
    Some(match (dt, zone) {
        (Dt::DateTime(wall), Some(z)) if !utc => Dt::DateTime(zoned_to_local(wall, z)),
        _ => dt,
    })
}

/// The time zone of a TZID parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Zone {
    Tz(chrono_tz::Tz),
    /// Seconds east of UTC (a name that only gives an offset, e.g. "GMT+03:00").
    Fixed(i32),
}

fn zone_of(p: &Prop) -> Option<Zone> {
    p.param("TZID").and_then(zone_named)
}

/// A wall time in `zone` on the app's clock. A time skipped by a daylight-saving jump counts
/// as the moment right after it.
fn zoned_to_local(wall: NaiveDateTime, zone: Zone) -> NaiveDateTime {
    use chrono::TimeZone;
    let utc = match zone {
        Zone::Tz(tz) => tz
            .from_local_datetime(&wall)
            .earliest()
            .or_else(|| tz.from_local_datetime(&(wall + Duration::hours(1))).earliest())
            .map(|d| d.naive_utc()),
        Zone::Fixed(secs) => wall.checked_sub_signed(Duration::seconds(i64::from(secs))),
    };
    utc.map(utc_to_local).unwrap_or(wall)
}

/// An IANA zone by name (exact, else ignoring case).
fn iana(name: &str) -> Option<chrono_tz::Tz> {
    name.parse::<chrono_tz::Tz>()
        .ok()
        .or_else(|| chrono_tz::TZ_VARIANTS.iter().find(|t| t.name().eq_ignore_ascii_case(name)).copied())
}

/// Reads a TZID: IANA ("Europe/Berlin", "/mozilla.org/20050126_1/Europe/Berlin"), a Windows
/// name ("W. Europe Standard Time"), a city in a display name ("(UTC+01:00) Amsterdam, Berlin",
/// "GMT+03:00; Moscow"), else just the offset such a name gives. None = unknown.
fn zone_named(raw: &str) -> Option<Zone> {
    // A big feed names the same few zones thousands of times: look each one up once.
    thread_local! {
        static SEEN: std::cell::RefCell<HashMap<String, Option<Zone>>> = std::cell::RefCell::new(HashMap::new());
    }
    if let Some(z) = SEEN.with(|m| m.borrow().get(raw).copied()) {
        return z;
    }
    let z = lookup_zone(raw);
    SEEN.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() < 512 {
            m.insert(raw.to_string(), z);
        }
    });
    z
}

fn lookup_zone(raw: &str) -> Option<Zone> {
    let name = raw.trim().trim_matches('"').trim();
    if name.is_empty() {
        return None;
    }
    if let Some(tz) = iana(name) {
        return Some(Zone::Tz(tz));
    }
    let mut rest = name;
    while let Some(i) = rest.find('/') {
        rest = &rest[i + 1..];
        if let Some(tz) = iana(rest) {
            return Some(Zone::Tz(tz));
        }
    }
    if let Some(tz) = windows_zone(name).and_then(iana) {
        return Some(Zone::Tz(tz));
    }
    if let Some(tz) = city_zone(name) {
        return Some(Zone::Tz(tz));
    }
    fixed_offset(name).map(Zone::Fixed)
}

/// Windows time zone names (Outlook, Exchange, Teams) → IANA, the common ones.
fn windows_zone(name: &str) -> Option<&'static str> {
    const MAP: &[(&str, &str)] = &[
        ("UTC", "UTC"),
        ("Coordinated Universal Time", "UTC"),
        ("GMT Standard Time", "Europe/London"),
        ("Greenwich Standard Time", "Atlantic/Reykjavik"),
        ("W. Europe Standard Time", "Europe/Berlin"),
        ("Central Europe Standard Time", "Europe/Budapest"),
        ("Central European Standard Time", "Europe/Warsaw"),
        ("Romance Standard Time", "Europe/Paris"),
        ("E. Europe Standard Time", "Europe/Chisinau"),
        ("FLE Standard Time", "Europe/Kiev"),
        ("GTB Standard Time", "Europe/Bucharest"),
        ("Kaliningrad Standard Time", "Europe/Kaliningrad"),
        ("Russian Standard Time", "Europe/Moscow"),
        ("Belarus Standard Time", "Europe/Minsk"),
        ("Volgograd Standard Time", "Europe/Volgograd"),
        ("Russia Time Zone 3", "Europe/Samara"),
        ("Ekaterinburg Standard Time", "Asia/Yekaterinburg"),
        ("Omsk Standard Time", "Asia/Omsk"),
        ("N. Central Asia Standard Time", "Asia/Novosibirsk"),
        ("North Asia Standard Time", "Asia/Krasnoyarsk"),
        ("North Asia East Standard Time", "Asia/Irkutsk"),
        ("Yakutsk Standard Time", "Asia/Yakutsk"),
        ("Vladivostok Standard Time", "Asia/Vladivostok"),
        ("Magadan Standard Time", "Asia/Magadan"),
        ("Turkey Standard Time", "Europe/Istanbul"),
        ("Israel Standard Time", "Asia/Jerusalem"),
        ("Georgian Standard Time", "Asia/Tbilisi"),
        ("Caucasus Standard Time", "Asia/Yerevan"),
        ("Azerbaijan Standard Time", "Asia/Baku"),
        ("Arabian Standard Time", "Asia/Dubai"),
        ("Arab Standard Time", "Asia/Riyadh"),
        ("Iran Standard Time", "Asia/Tehran"),
        ("West Asia Standard Time", "Asia/Tashkent"),
        ("Central Asia Standard Time", "Asia/Almaty"),
        ("Pakistan Standard Time", "Asia/Karachi"),
        ("India Standard Time", "Asia/Kolkata"),
        ("SE Asia Standard Time", "Asia/Bangkok"),
        ("China Standard Time", "Asia/Shanghai"),
        ("Singapore Standard Time", "Asia/Singapore"),
        ("Taipei Standard Time", "Asia/Taipei"),
        ("Tokyo Standard Time", "Asia/Tokyo"),
        ("Korea Standard Time", "Asia/Seoul"),
        ("AUS Eastern Standard Time", "Australia/Sydney"),
        ("E. Australia Standard Time", "Australia/Brisbane"),
        ("Cen. Australia Standard Time", "Australia/Adelaide"),
        ("W. Australia Standard Time", "Australia/Perth"),
        ("New Zealand Standard Time", "Pacific/Auckland"),
        ("Egypt Standard Time", "Africa/Cairo"),
        ("South Africa Standard Time", "Africa/Johannesburg"),
        ("Morocco Standard Time", "Africa/Casablanca"),
        ("W. Central Africa Standard Time", "Africa/Lagos"),
        ("E. Africa Standard Time", "Africa/Nairobi"),
        ("Eastern Standard Time", "America/New_York"),
        ("Central Standard Time", "America/Chicago"),
        ("Mountain Standard Time", "America/Denver"),
        ("US Mountain Standard Time", "America/Phoenix"),
        ("Pacific Standard Time", "America/Los_Angeles"),
        ("Alaskan Standard Time", "America/Anchorage"),
        ("Hawaiian Standard Time", "Pacific/Honolulu"),
        ("Atlantic Standard Time", "America/Halifax"),
        ("Newfoundland Standard Time", "America/St_Johns"),
        ("Canada Central Standard Time", "America/Regina"),
        ("Central Standard Time (Mexico)", "America/Mexico_City"),
        ("SA Pacific Standard Time", "America/Bogota"),
        ("SA Western Standard Time", "America/La_Paz"),
        ("Pacific SA Standard Time", "America/Santiago"),
        ("Argentina Standard Time", "America/Argentina/Buenos_Aires"),
        ("E. South America Standard Time", "America/Sao_Paulo"),
    ];
    MAP.iter().find(|(w, _)| w.eq_ignore_ascii_case(name)).map(|(_, z)| *z)
}

/// A zone named by a city in a display name: "(UTC+01:00) Amsterdam, Berlin, Bern",
/// "GMT+03:00; Moscow", "(UTC-05:00) Eastern Time (US & Canada)".
fn city_zone(name: &str) -> Option<chrono_tz::Tz> {
    const REGIONS: &[(&str, &str)] = &[
        ("Eastern Time", "America/New_York"),
        ("Central Time", "America/Chicago"),
        ("Mountain Time", "America/Denver"),
        ("Pacific Time", "America/Los_Angeles"),
        ("Atlantic Time", "America/Halifax"),
    ];
    for part in name.split([',', ';', '(', ')', '&']) {
        let part = part.trim();
        if part.is_empty() || part.len() < 3 {
            continue;
        }
        if let Some((_, z)) = REGIONS.iter().find(|(r, _)| r.eq_ignore_ascii_case(part)) {
            return iana(z);
        }
        let city = chrono_tz::TZ_VARIANTS.iter().find(|t| {
            t.name().contains('/') && t.name().rsplit('/').next().is_some_and(|c| c.replace('_', " ").eq_ignore_ascii_case(part))
        });
        if let Some(tz) = city {
            return Some(*tz);
        }
    }
    None
}

/// The offset in "GMT+03:00", "(UTC-05:30) …", "UTC+3", "(UTC) Coordinated Universal Time".
fn fixed_offset(name: &str) -> Option<i32> {
    let up = name.to_ascii_uppercase();
    for tag in ["UTC", "GMT"] {
        let Some(i) = up.find(tag) else { continue };
        let rest = &up[i + tag.len()..];
        let (sign, digits) = if let Some(r) = rest.strip_prefix('+') {
            (1, r)
        } else if let Some(r) = rest.strip_prefix('-').or_else(|| rest.strip_prefix('\u{2212}')) {
            (-1, r)
        } else if rest.is_empty() || rest.starts_with([')', ' ', ';']) {
            return Some(0);
        } else {
            continue;
        };
        let num: String = digits.chars().take_while(|c| c.is_ascii_digit() || *c == ':').collect();
        let (h, m) = match num.split_once(':') {
            Some((h, m)) => (h.parse::<i32>().ok()?, m.get(..2).unwrap_or("0").parse::<i32>().unwrap_or(0)),
            None if num.len() > 2 => (num.get(..num.len() - 2)?.parse().ok()?, num.get(num.len() - 2..)?.parse().ok()?),
            None => (num.parse().ok()?, 0),
        };
        if h > 14 || m > 59 {
            return None;
        }
        return Some(sign * (h * 3600 + m * 60));
    }
    None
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

/// Builds an event (with id 0, calendar 0) from the properties of one
/// VEVENT and of the VALARMs directly inside it.
fn build_event(props: &[Prop], alarms: &[Vec<Prop>], vcal1: bool) -> Option<Event> {
    let mut title: Option<String> = None;
    let mut notes: Option<String> = None;
    let mut location: Option<String> = None;
    let mut dtstart: Option<Dt> = None;
    // DTSTART in its own zone (UTC kept as UTC), for BYDAY / COUNT.
    let mut dtstart_raw: Option<Dt> = None;
    let mut dtend: Option<Dt> = None;
    let mut duration: Option<Duration> = None;
    let mut rrule: Option<String> = None;
    let mut exdates: Vec<NaiveDate> = Vec::new();
    let mut priority: Option<Priority> = None;
    // vCalendar 1.0 DALARM / AALARM run time.
    let mut vcal_alarm: Option<Dt> = None;
    let timed = props
        .iter()
        .find(|p| p.name == "DTSTART")
        .and_then(|p| parse_dt(&p.value, p.is_date_valued(), false))
        .is_some_and(|d| matches!(d, Dt::DateTime(_)));

    for p in props {
        match p.name.as_str() {
            "SUMMARY" => {
                title.get_or_insert_with(|| prop_text(p));
            }
            "DESCRIPTION" => {
                notes.get_or_insert_with(|| prop_text(p));
            }
            "LOCATION" => {
                location.get_or_insert_with(|| prop_text(p));
            }
            "PRIORITY" => {
                priority = priority.or_else(|| parse_priority(&p.value, vcal1));
            }
            "DALARM" | "AALARM" => {
                if vcal_alarm.is_none() {
                    vcal_alarm = p.value.split(';').next().and_then(|v| parse_dt_value(v, false));
                }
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
                if rrule.is_none() {
                    rrule = if p.value.contains('=') {
                        Some(p.value.clone())
                    } else {
                        vcal_rrule(&p.value)
                    };
                }
            }
            "EXDATE" => {
                let force_date = p.is_date_valued();
                // A timed series skips the dates its occurrences have on the app's clock
                // (TZID converted like DTSTART); an all-day one, the dates as written.
                let zone = if timed { zone_of(p) } else { None };
                exdates.extend(
                    p.value
                        // vCalendar 1.0 separates the dates with ';'.
                        .split([',', ';'])
                        .filter_map(|v| parse_dt_in(v, force_date, zone))
                        .map(Dt::date),
                );
            }
            // STATUS:CANCELLED and RECURRENCE-ID (an override of one occurrence of a series)
            // are handled by `resolve_overrides`.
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
    let info = analyze_rrule(rrule.as_deref().unwrap_or(""), raw_start);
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
    // Every alarm becomes a reminder (closest to the start first, at most five). One after
    // the start only on an all-day event's own day ("on the day at 9:00", `PT9H`).
    let all: Vec<i64> = alarms
        .iter()
        .filter_map(|a| alarm_minutes(a, start))
        .chain(vcal_alarm.and_then(|at| minutes_before(start, at)))
        .filter(|m| *m >= 0 || all_day)
        .collect();

    let mut ev = Event {
        id: 0,
        title,
        notes: notes.unwrap_or_default(),
        location: location.unwrap_or_default(),
        start,
        end,
        all_day,
        calendar: 0,
        repeat,
        repeat_until,
        exdates,
        task: None,
        priority: priority.unwrap_or_default(),
        reminder: None,
        more_reminders: vec![],
        day_reminders: vec![],
    };
    ev.set_alarms(&all);
    Some(ev)
}

/// Longest reminder Mono keeps (four weeks).
const MAX_REMINDER_MIN: i64 = 4 * 7 * 24 * 60;
/// Latest reminder after the start: the last minute of an all-day event's first day.
const MAX_AFTER_START_MIN: i64 = 24 * 60 - 1;

/// Minutes from `at` until `start`, negative when `at` is later the same day (None when
/// it's further off either way).
fn minutes_before(start: NaiveDateTime, at: Dt) -> Option<i64> {
    let at = match at {
        Dt::Date(d) => d.and_time(NaiveTime::MIN),
        Dt::DateTime(dt) => dt,
    };
    let min = start.signed_duration_since(at).num_minutes();
    (-MAX_AFTER_START_MIN..=MAX_REMINDER_MIN).contains(&min).then_some(min)
}

/// Minutes before the start at which a VALARM fires, negative after it (up to a day).
/// Only triggers relative to the start (`-PT15M`, `PT0S`, `PT9H`) or absolute ones
/// (`VALUE=DATE-TIME`) are understood.
fn alarm_minutes(alarm: &[Prop], start: NaiveDateTime) -> Option<i64> {
    let trigger = alarm.iter().find(|p| p.name == "TRIGGER")?;
    if trigger.param("VALUE").is_some_and(|v| v.trim().eq_ignore_ascii_case("DATE-TIME")) {
        return minutes_before(start, parse_dt_value(&trigger.value, false)?);
    }
    if trigger.param("RELATED").is_some_and(|v| v.trim().eq_ignore_ascii_case("END")) {
        return None;
    }
    let v = trigger.value.trim();
    let (before, rest) = match v.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, v.strip_prefix('+').unwrap_or(v)),
    };
    let Some(d) = parse_duration(rest) else {
        // Some clients write the absolute time without VALUE=DATE-TIME.
        return minutes_before(start, parse_dt_value(v, false)?);
    };
    let min = d.num_minutes();
    if before || min == 0 {
        (min <= MAX_REMINDER_MIN).then_some(min)
    } else {
        (min <= MAX_AFTER_START_MIN).then_some(-min)
    }
}

/// Maps PRIORITY onto Mono's importance. RFC 5545: 1–4 high, 5 medium,
/// 6–9 low, 0 undefined. vCalendar 1.0 (phones): 1 high, 2 normal, 3+ low.
fn parse_priority(v: &str, vcal1: bool) -> Option<Priority> {
    let n: u32 = v.trim().parse().ok()?;
    Some(match (n, vcal1) {
        (0, _) => Priority::None,
        (1, true) => Priority::High,
        (2, true) => Priority::Medium,
        (_, true) => Priority::Low,
        (1..=4, false) => Priority::High,
        (5, false) => Priority::Medium,
        _ => Priority::Low,
    })
}

/// Translates a vCalendar 1.0 rule (`D1 #0`, `W1 MO TU #10`,
/// `MD1 15 20261231T000000`, `YM1 6 #0`) into the RFC 5545 form understood
/// by [`analyze_rrule`]. Anything else gives `None` (no repetition).
fn vcal_rrule(v: &str) -> Option<String> {
    let mut tokens = v.split_whitespace();
    let head = tokens.next()?.to_ascii_uppercase();
    let split = head.find(|c: char| c.is_ascii_digit()).unwrap_or(head.len());
    let (kind, num) = head.split_at(split);
    let freq = match kind {
        "D" => "DAILY",
        "W" => "WEEKLY",
        "MD" | "MP" | "M" => "MONTHLY",
        "YM" | "YD" | "Y" => "YEARLY",
        _ => return None,
    };
    let interval: u32 = if num.is_empty() { 1 } else { num.parse().ok().filter(|n| *n >= 1)? };
    let mut rule = format!("FREQ={freq};INTERVAL={interval}");
    let mut days: Vec<&str> = Vec::new();
    for tok in tokens {
        let t = tok.trim_end_matches('$');
        if let Some(n) = t.strip_prefix('#') {
            match n.parse::<u64>() {
                Ok(n) if n >= 1 => rule.push_str(&format!(";COUNT={n}")),
                _ => {} // #0 = forever
            }
        } else if freq == "WEEKLY" && parse_weekday(t).is_some() && t.len() == 2 {
            days.push(t);
        } else if parse_dt_value(t, false).is_some() {
            rule.push_str(&format!(";UNTIL={t}"));
        }
    }
    if !days.is_empty() {
        rule.push_str(&format!(";BYDAY={}", days.join(",").to_ascii_uppercase()));
    }
    Some(rule)
}

/// Builds a task (id 0) from the properties of one VTODO. To-dos without a
/// title or with `STATUS:CANCELLED` are skipped.
fn build_task(props: &[Prop], vcal1: bool, now: NaiveDateTime) -> Option<Task> {
    let first = |name: &str| props.iter().find(|p| p.name == name);
    let first_dt = |name: &str| first(name).and_then(parse_prop_dt);
    let to_dt = |d: Dt| match d {
        Dt::Date(d) => d.and_time(NaiveTime::MIN),
        Dt::DateTime(dt) => dt,
    };
    if first("RECURRENCE-ID").is_some() {
        return None;
    }
    let title = first("SUMMARY").map(prop_text).unwrap_or_default().trim().to_string();
    if title.is_empty() {
        return None;
    }
    let status = first("STATUS").map(|p| p.value.trim().to_ascii_uppercase()).unwrap_or_default();
    if status == "CANCELLED" {
        return None;
    }
    let completed = first_dt("COMPLETED").map(to_dt);
    let percent_done = first("PERCENT-COMPLETE").is_some_and(|p| p.value.trim() == "100");
    let done = status == "COMPLETED" || completed.is_some() || percent_done;
    let created = first_dt("CREATED").or_else(|| first_dt("DTSTAMP")).map(to_dt).unwrap_or(now);
    let start = first_dt("DTSTART");
    let due = first_dt("DUE");
    // Length: DURATION, else DUE − DTSTART when both carry a time.
    let length = first("DURATION").and_then(|p| parse_duration(&p.value)).or(match (start, due) {
        (Some(Dt::DateTime(s)), Some(Dt::DateTime(e))) if e > s => Some(e - s),
        _ => None,
    });
    let minutes = length
        .map(|d| d.num_minutes().clamp(5, 24 * 60) as u32)
        .unwrap_or(60);
    Some(Task {
        id: 0,
        title,
        notes: first("DESCRIPTION").map(prop_text).unwrap_or_default(),
        done,
        due: due.or(start).map(Dt::date),
        minutes,
        created,
        completed_at: done.then(|| completed.unwrap_or(created)),
        priority: first("PRIORITY").and_then(|p| parse_priority(&p.value, vcal1)).unwrap_or_default(),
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
            calendar: 0,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Default::default(),
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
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

    /// A wall time in the IANA zone `tz`, on this machine's clock (what the import gives).
    fn zoned(tz: &str, wall: NaiveDateTime) -> NaiveDateTime {
        let tz: chrono_tz::Tz = tz.parse().expect("known zone");
        local(tz.from_local_datetime(&wall).earliest().expect("a real time").naive_utc())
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
        data.migrate(&std::collections::HashMap::new());
        let mut e = ev(
            "Standup, daily",
            dt(2026, 11, 23, 10, 0),
            dt(2026, 11, 23, 10, 15),
        );
        e.id = 7;
        e.repeat = Repeat::Weekdays;
        e.repeat_until = Some(d(2026, 12, 31));
        e.exdates = vec![d(2026, 11, 25)];
        e.calendar = data.calendar_of_kind(crate::model::Category::Health).unwrap();
        e.priority = Priority::High;
        e.reminder = Some(10);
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
            "CATEGORIES:Health",
            "PRIORITY:1",
            "BEGIN:VALARM",
            "TRIGGER:-PT10M",
            // A timed series: UNTIL is a (floating) date-time like DTSTART, not a date.
            "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;UNTIL=20261231T235959\r\n",
            "EXDATE:20261125T100000",
            "UID:8@mono",
            "DTSTART;VALUE=DATE:20261201",
            "DTEND;VALUE=DATE:20261204",
            "RRULE:FREQ=WEEKLY;INTERVAL=2",
            "EXDATE;VALUE=DATE:20261215",
        ] {
            assert!(out.contains(needle), "missing {needle:?} in\n{out}");
        }
        assert_eq!(out.matches("BEGIN:VEVENT").count(), 2);
        assert_eq!(out.matches("CATEGORIES:").count(), 1, "unknown calendar -> no CATEGORIES");
        assert_eq!(out.matches("PRIORITY:").count(), 1);
        // Empty notes are omitted; the only DESCRIPTION is the alarm's text.
        assert_eq!(out.matches("DESCRIPTION:").count(), 1);
        assert!(out.contains("BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Standup\\, daily\r\n"));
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
        a.priority = Priority::Medium;
        a.reminder = Some(0);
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
        b.priority = Priority::Low;
        b.reminder = Some(24 * 60);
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
            e.priority = Priority::ALL[i % Priority::ALL.len()];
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
            assert_eq!(o.priority, s.priority);
            assert_eq!(o.reminder, s.reminder);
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
UID:standup@google.com\r\n\
CATEGORIES:Sport\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;TZID=Europe/Moscow:20261124T100000\r\n\
DTEND;TZID=Europe/Moscow:20261124T110000\r\n\
RECURRENCE-ID;TZID=Europe/Moscow:20261124T100000\r\n\
UID:standup@google.com\r\n\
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
        assert_eq!(import_ics(GOOGLE_SAMPLE, &mut data), 3, "Team sync, Standup and its moved occurrence");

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
        assert_eq!(sync.calendar, 0);
        assert_eq!(sync.reminder, Some(10), "VALARM TRIGGER:-P0DT0H10M0S");
        assert_eq!(sync.repeat, Repeat::None);

        let standup = &data.events[1];
        assert_eq!(standup.title, "Standup");
        assert_eq!(
            standup.start,
            zoned("Europe/Moscow", dt(2026, 11, 23, 10, 0)),
            "TZID times come from their own zone onto the app's clock"
        );
        assert_eq!(standup.end, zoned("Europe/Moscow", dt(2026, 11, 23, 10, 30)));
        assert_eq!(standup.repeat, Repeat::Weekdays);
        assert_eq!(
            standup.repeat_until,
            Some(local(dt(2026, 12, 31, 20, 59)).date())
        );
        let msk = |day: u32, m: u32| zoned("Europe/Moscow", dt(2026, m, day, 10, 0)).date();
        assert_eq!(
            standup.exdates,
            vec![msk(24, 11), msk(25, 11), msk(26, 11), msk(4, 12)],
            "the moved occurrence (RECURRENCE-ID) is skipped by the series"
        );
        assert_eq!(standup.reminder, None);
        let moved = &data.events[2];
        assert_eq!(moved.title, "Standup (moved)");
        assert_eq!((moved.start, moved.end), (zoned("Europe/Moscow", dt(2026, 11, 24, 10, 0)), zoned("Europe/Moscow", dt(2026, 11, 24, 11, 0))));
        assert_eq!(moved.repeat, Repeat::None);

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
    fn categories_are_ignored_on_import() {
        let text = cal("BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:x\nCATEGORIES:Misc,a\\,b\nCATEGORIES:FOCUS\nEND:VEVENT\n");
        let data = import(&text);
        assert_eq!(data.events.len(), 1);
        assert_eq!(data.events[0].calendar, 0);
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
        assert_eq!(data.events[1].start, zoned("Europe/Moscow", dt(2026, 11, 20, 10, 0)));
        assert_eq!(data.events[1].end, zoned("Europe/Moscow", dt(2026, 11, 20, 11, 0)));
        assert_eq!(data.events[2].start, dt(2026, 11, 20, 10, 0));
        assert_eq!(data.events[3].start, dt(2026, 11, 20, 10, 15));
    }

    /// Invitations from another time zone land at the right hour (Outlook / Teams / Zoom
    /// always send a TZID); only an unknown TZID stays a floating wall time.
    #[test]
    fn tzid_times_are_converted_from_their_zone() {
        let ev = |tzid: &str| format!("BEGIN:VEVENT\nDTSTART;TZID={tzid}:20261118T120000\nDTEND;TZID={tzid}:20261118T130000\nSUMMARY:x\nEND:VEVENT\n");
        let msk = zoned("Europe/Moscow", dt(2026, 11, 18, 12, 0));
        for tzid in ["Europe/Moscow", "\"Europe/Moscow\"", "europe/moscow", "/mozilla.org/20050126_1/Europe/Moscow", "Russian Standard Time", "\"(UTC+03:00) Moscow, St. Petersburg\""] {
            let data = import(&cal(&ev(tzid)));
            assert_eq!(data.events[0].start, msk, "{tzid}");
            assert_eq!(data.events[0].end, msk + Duration::hours(1), "{tzid}");
        }
        // Windows names and display names with no city: by the zone, else by the offset.
        let ny = zoned("America/New_York", dt(2026, 11, 18, 12, 0));
        assert_eq!(import(&cal(&ev("Eastern Standard Time"))).events[0].start, ny);
        assert_eq!(import(&cal(&ev("\"(UTC-05:00) Eastern Time (US & Canada)\""))).events[0].start, ny);
        assert_eq!(import(&cal(&ev("\"(UTC+04:00) Somewhere\""))).events[0].start, local(dt(2026, 11, 18, 8, 0)));
        assert_eq!(import(&cal(&ev("GMT-0330"))).events[0].start, local(dt(2026, 11, 18, 15, 30)));
        // Unknown: the wall time as written.
        assert_eq!(import(&cal(&ev("My Own Zone"))).events[0].start, dt(2026, 11, 18, 12, 0));
        // A UTC value wins over a (contradictory) TZID.
        let z = cal("BEGIN:VEVENT\nDTSTART;TZID=Europe/Moscow:20261118T120000Z\nSUMMARY:x\nEND:VEVENT\n");
        assert_eq!(import(&z).events[0].start, local(dt(2026, 11, 18, 12, 0)));
    }

    /// A series late in the evening in its own zone that is past midnight here: its exdates and
    /// moved occurrence still match the occurrences, which move to the next day with it.
    #[test]
    fn tzid_exdates_and_overrides_follow_the_conversion() {
        let text = cal("BEGIN:VEVENT\nUID:la\nDTSTART;TZID=America/Los_Angeles:20261116T200000\n\
DTEND;TZID=America/Los_Angeles:20261116T210000\nRRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=4\n\
EXDATE;TZID=America/Los_Angeles:20261123T200000\nSUMMARY:Call\nEND:VEVENT\n\
BEGIN:VEVENT\nUID:la\nRECURRENCE-ID;TZID=America/Los_Angeles:20261130T200000\n\
DTSTART;TZID=America/Los_Angeles:20261130T210000\nDTEND;TZID=America/Los_Angeles:20261130T220000\nSUMMARY:Call (moved)\nEND:VEVENT\n");
        let data = import(&text);
        let la = |m: u32, day: u32, h: u32| zoned("America/Los_Angeles", dt(2026, m, day, h, 0));
        let series = data.events.iter().find(|e| e.title == "Call").expect("series");
        assert_eq!(series.start, la(11, 16, 20));
        assert_eq!(series.repeat, Repeat::Weekly);
        assert_eq!(series.exdates, vec![la(11, 23, 20).date(), la(11, 30, 20).date()]);
        assert_eq!(series.repeat_until, Some(la(12, 7, 20).date()));
        let moved = data.events.iter().find(|e| e.title == "Call (moved)").expect("override");
        assert_eq!(moved.start, la(11, 30, 21));
    }

    #[test]
    fn zone_names() {
        assert_eq!(zone_named("Europe/Berlin"), Some(Zone::Tz(chrono_tz::Tz::Europe__Berlin)));
        assert_eq!(zone_named("W. Europe Standard Time"), Some(Zone::Tz(chrono_tz::Tz::Europe__Berlin)));
        assert_eq!(zone_named("(UTC+01:00) Amsterdam, Berlin, Bern"), Some(Zone::Tz(chrono_tz::Tz::Europe__Amsterdam)));
        assert_eq!(zone_named("GMT+03:00; Moscow"), Some(Zone::Tz(chrono_tz::Tz::Europe__Moscow)));
        assert_eq!(zone_named("(UTC+05:30) Somewhere"), Some(Zone::Fixed(5 * 3600 + 30 * 60)));
        assert_eq!(zone_named("UTC-3"), Some(Zone::Fixed(-3 * 3600)));
        let utc_like = |z: Option<Zone>| match z {
            Some(Zone::Fixed(0)) => true,
            Some(Zone::Tz(tz)) => tz.name().ends_with("UTC"),
            _ => false,
        };
        assert!(utc_like(zone_named("(UTC) Coordinated Universal Time")));
        assert!(utc_like(zone_named("UTC")));
        assert_eq!(zone_named(""), None);
        assert_eq!(zone_named("Somewhere nice"), None);
        assert_eq!(zone_named("GMT+99"), None);
    }

    #[test]
    fn cancelled_events_are_skipped_and_overrides_kept() {
        let mut data = Data::default();
        let n = import_ics(GOOGLE_SAMPLE, &mut data);
        assert_eq!(n, 3);
        assert!(data.events.iter().all(|e| e.title != "Cancelled thing"));
        assert_eq!(data.events.iter().filter(|e| e.title == "Standup (moved)").count(), 1);
        assert!(data.events.iter().all(|e| e.title != "A todo"));
        // The VALARM description did not leak into the event.
        assert!(data.events.iter().all(|e| !e.notes.contains("reminder")));
    }

    /// A weekly class with one occurrence moved and one cancelled (overrides before and after
    /// their series), an all-day series with a cancelled day (no DTSTART in the override), and
    /// a one-off event replaced by its override (UTC times).
    #[test]
    fn recurrence_overrides_move_and_cancel_occurrences() {
        let text = cal(
            "BEGIN:VEVENT\r\nUID:la@uni\r\nRECURRENCE-ID:20261130T090000\r\nDTSTART:20261130T090000\r\n\
             DTEND:20261130T103000\r\nSTATUS:CANCELLED\r\nSUMMARY:Linear algebra\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:la@uni\r\nDTSTART:20261116T090000\r\nDTEND:20261116T103000\r\n\
             RRULE:FREQ=WEEKLY;UNTIL=20261221T235959\r\nSUMMARY:Linear algebra\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:la@uni\r\nRECURRENCE-ID:20261123T090000\r\nDTSTART:20261124T140000\r\n\
             DTEND:20261124T153000\r\nSUMMARY:Linear algebra (room 2)\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:yoga\r\nDTSTART;VALUE=DATE:20261101\r\nRRULE:FREQ=DAILY;COUNT=5\r\nSUMMARY:Yoga\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:yoga\r\nRECURRENCE-ID;VALUE=DATE:20261103\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:one-off\r\nDTSTART:20261201T120000Z\r\nSUMMARY:Lunch\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:one-off\r\nRECURRENCE-ID:20261201T120000Z\r\nDTSTART:20261201T130000Z\r\nSUMMARY:Lunch (later)\r\nEND:VEVENT\r\n",
        );
        let (_, events, _) = parse_ics(&text);
        let titles: Vec<&str> = events.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["Linear algebra", "Linear algebra (room 2)", "Yoga", "Lunch (later)"]);
        let series = &events[0];
        assert_eq!(series.exdates, vec![d(2026, 11, 23), d(2026, 11, 30)]);
        let starts = |e: &Event| crate::cal::occurrences_of(e, d(2026, 11, 16), d(2026, 12, 8)).into_iter().map(|o| o.start).collect::<Vec<_>>();
        assert_eq!(starts(series), vec![dt(2026, 11, 16, 9, 0), dt(2026, 12, 7, 9, 0)], "moved and cancelled classes are gone from the series");
        assert_eq!(starts(&events[1]), vec![dt(2026, 11, 24, 14, 0)], "the moved class is at its new time");
        assert_eq!(events[1].repeat, Repeat::None);
        assert_eq!(events[2].exdates, vec![d(2026, 11, 3)]);
        assert_eq!(events[3].start, local(dt(2026, 12, 1, 13, 0)));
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
            2,
            "Team sync already exists"
        );
        assert_eq!(data.events.len(), 3);
        assert_eq!(import_ics(GOOGLE_SAMPLE, &mut data), 0);
        assert_eq!(data.events.len(), 3);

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
            "BEGIN:VEVENT\nDTSTART;VALUE=DATE:99999999\nEND:VEVENT\n",
            "BEGIN:VEVENT\nRECURRENCE-ID:20261120T100000\nSTATUS:CANCELLED\nEND:VEVENT\n",
        ];
        for s in samples {
            let mut data = Data::default();
            assert_eq!(import_ics(s, &mut data), 0, "input {s:?}");
            assert!(data.events.is_empty());
            let (_, evs, tasks) = parse_ics(s);
            assert!(evs.is_empty() && tasks.is_empty(), "input {s:?}");
        }
        // An override whose series isn't in the file (a single invited occurrence) stays.
        let (_, evs, _) = parse_ics("BEGIN:VEVENT\nDTSTART:20261120T100000\nRECURRENCE-ID:20261120T100000\nEND:VEVENT\n");
        assert_eq!(evs.len(), 1);
        // A VEVENT inside an unterminated VTODO: items never nest, so the
        // title-less to-do is dropped and the event survives.
        let (_, evs, tasks) = parse_ics("BEGIN:VTODO\nBEGIN:VEVENT\nDTSTART:20261120T100000\nEND:VEVENT\nEND:VTODO\n");
        assert_eq!((evs.len(), tasks.len()), (1, 0));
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
        // "GMT+03:00; Moscow" (Apple): the city names the zone.
        assert_eq!(e.start, zoned("Europe/Moscow", dt(2026, 11, 20, 10, 0)));
        assert_eq!(e.end, zoned("Europe/Moscow", dt(2026, 11, 20, 12, 0)));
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

    /// A wall time in the IANA zone `tz`, on this machine's clock (what the import gives).
    fn zoned(tz: &str, wall: NaiveDateTime) -> NaiveDateTime {
        let tz: chrono_tz::Tz = tz.parse().expect("known zone");
        local(tz.from_local_datetime(&wall).earliest().expect("a real time").naive_utc())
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
        assert_eq!(dinner.start, zoned("Europe/Berlin", dt(2026, 11, 26, 18, 30)));
        assert_eq!(dinner.end, zoned("Europe/Berlin", dt(2026, 11, 26, 20, 0)));
        assert_eq!(dinner.location, "Ресторан «Пушкин»\nТверской бульвар, 26А");
        assert_eq!(dinner.reminder, Some(30));
        assert_eq!(dinner.notes, "", "VALARM description must not leak");
        let xmas = &data.events[1];
        assert!(xmas.all_day);
        assert_eq!(xmas.end, dt(2026, 12, 27, 0, 0));
        assert_eq!(xmas.repeat, Repeat::Yearly);
        let one = &data.events[2];
        assert_eq!(one.repeat, Repeat::Biweekly);
        // Nov 2, 16, 30, Dec 14.
        assert_eq!(one.repeat_until, Some(zoned("Europe/Berlin", dt(2026, 12, 14, 8, 0)).date()));
        assert_eq!(one.exdates, vec![zoned("Europe/Berlin", dt(2026, 11, 16, 8, 0)).date()]);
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
        // "(UTC+01:00) Amsterdam, Berlin, Bern": Amsterdam names the zone.
        assert_eq!(e.start, zoned("Europe/Amsterdam", dt(2026, 11, 24, 14, 0)));
        assert_eq!(e.end, zoned("Europe/Amsterdam", dt(2026, 11, 24, 15, 0)));
        assert_eq!(e.repeat, Repeat::Weekly);
        assert_eq!(e.repeat_until, Some(d(2026, 12, 8)));
        assert_eq!(e.priority, Priority::Medium, "PRIORITY:5");
        assert_eq!(e.reminder, Some(15));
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
                calendar: 0,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                task: None,
                priority: Default::default(),
                reminder: None,
                more_reminders: vec![],
                day_reminders: vec![],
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
        let paris = |day: u32| zoned("Europe/Paris", dt(2026, 11, day, 9, 0)).date();
        assert_eq!(e.start, zoned("Europe/Paris", dt(2026, 11, 2, 9, 0)));
        assert_eq!(e.repeat_until, Some(zoned("Europe/Paris", dt(2026, 12, 1, 9, 0)).date()));
        let mut want = vec![paris(3), paris(4), d(2026, 11, 5), d(2026, 11, 6), paris(7), d(2026, 11, 3)];
        want.sort();
        want.dedup();
        assert_eq!(e.exdates, want);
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
                    a.calendar
                ),
                (
                    b.start,
                    b.end,
                    b.repeat,
                    b.repeat_until,
                    &b.exdates,
                    b.calendar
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

/// VTODO, VALARM, PRIORITY, several calendars and vCalendar 1.0.
#[cfg(test)]
mod parse_tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
    }

    fn dt(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_hms_opt(h, min, 0).expect("valid time")
    }

    fn now() -> NaiveDateTime {
        dt(2026, 11, 16, 12, 0)
    }

    #[test]
    fn vtodo_becomes_task() {
        let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Apple Inc.//Reminders//EN\r\nX-WR-CALNAME:Errands\r\n\
BEGIN:VTODO\r\nUID:1\r\nCREATED:20261101T090000Z\r\nDTSTAMP:20261102T090000Z\r\nSUMMARY:Buy milk\\, eggs\r\n\
DESCRIPTION:2%\\nfree range\r\nDUE;VALUE=DATE:20261120\r\nPRIORITY:1\r\nBEGIN:VALARM\r\nTRIGGER:-PT1H\r\nEND:VALARM\r\nEND:VTODO\r\n\
BEGIN:VTODO\r\nSUMMARY:Pay rent\r\nDTSTART:20261201T100000\r\nDUE:20261201T103000\r\nSTATUS:COMPLETED\r\nCOMPLETED:20261201T080000\r\nPRIORITY:5\r\nEND:VTODO\r\n\
BEGIN:VTODO\r\nSUMMARY:Old idea\r\nPERCENT-COMPLETE:100\r\nPRIORITY:9\r\nEND:VTODO\r\n\
BEGIN:VTODO\r\nSUMMARY:Dropped\r\nSTATUS:CANCELLED\r\nEND:VTODO\r\n\
BEGIN:VTODO\r\nSUMMARY:  \r\nEND:VTODO\r\n\
BEGIN:VTODO\r\nSUMMARY:Stretch\r\nDTSTART;VALUE=DATE:20261118\r\nDURATION:PT15M\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\n\
END:VCALENDAR\r\n";
        let (name, events, tasks) = parse_ics_at(text, now());
        assert_eq!(name.as_deref(), Some("Errands"));
        assert!(events.is_empty());
        let titles: Vec<_> = tasks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["Buy milk, eggs", "Pay rent", "Old idea", "Stretch"]);

        let milk = &tasks[0];
        assert_eq!(milk.id, 0);
        assert_eq!(milk.notes, "2%\nfree range");
        assert_eq!(milk.due, Some(d(2026, 11, 20)));
        assert_eq!(milk.priority, Priority::High);
        assert!(!milk.done && milk.completed_at.is_none());
        assert_eq!(milk.created, Local.from_utc_datetime(&dt(2026, 11, 1, 9, 0)).naive_local());
        assert_eq!(milk.minutes, 60);

        let rent = &tasks[1];
        assert!(rent.done);
        assert_eq!(rent.completed_at, Some(dt(2026, 12, 1, 8, 0)));
        assert_eq!(rent.due, Some(d(2026, 12, 1)), "DUE wins over DTSTART");
        assert_eq!(rent.minutes, 30, "DUE - DTSTART");
        assert_eq!(rent.priority, Priority::Medium);
        assert_eq!(rent.created, now(), "no CREATED / DTSTAMP -> now");

        let idea = &tasks[2];
        assert!(idea.done);
        assert_eq!(idea.completed_at, Some(now()));
        assert_eq!(idea.priority, Priority::Low);
        assert_eq!(idea.due, None);

        let stretch = &tasks[3];
        assert_eq!(stretch.due, Some(d(2026, 11, 18)), "DTSTART when there is no DUE");
        assert_eq!(stretch.minutes, 15);
        assert!(!stretch.done);
    }

    #[test]
    fn vevent_priority_and_alarms() {
        let text = "BEGIN:VCALENDAR\nVERSION:2.0\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:a\nPRIORITY:3\n\
BEGIN:VALARM\nTRIGGER:-P1D\nEND:VALARM\nBEGIN:VALARM\nTRIGGER;RELATED=START:-PT5M\nEND:VALARM\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:b\nPRIORITY:0\n\
BEGIN:VALARM\nTRIGGER;VALUE=DATE-TIME:20261120T094000\nEND:VALARM\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:c\nPRIORITY:7\n\
BEGIN:VALARM\nTRIGGER;RELATED=END:-PT5M\nEND:VALARM\nBEGIN:VALARM\nTRIGGER:PT10M\nEND:VALARM\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:d\nPRIORITY:abc\n\
BEGIN:VALARM\nTRIGGER:PT0S\nEND:VALARM\nBEGIN:VALARM\nTRIGGER:garbage\nEND:VALARM\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:e\nBEGIN:VALARM\nTRIGGER:-P400D\nEND:VALARM\nEND:VEVENT\n\
END:VCALENDAR\n";
        let (_, events, _) = parse_ics(text);
        let got: Vec<_> = events.iter().map(|e| (e.title.as_str(), e.priority, e.reminder)).collect();
        assert_eq!(
            got,
            vec![
                ("a", Priority::High, Some(5)),
                ("b", Priority::None, Some(20)),
                ("c", Priority::Low, None),
                ("d", Priority::None, Some(0)),
                ("e", Priority::None, None),
            ]
        );
    }

    #[test]
    fn several_vcalendar_blocks_in_one_file() {
        let text = "BEGIN:VCALENDAR\nX-WR-CALNAME:First\nBEGIN:VEVENT\nDTSTART:20261120T100000\nSUMMARY:A\nEND:VEVENT\nEND:VCALENDAR\n\
BEGIN:VCALENDAR\nX-WR-CALNAME:Second\nBEGIN:VEVENT\nDTSTART:20261121T100000\nSUMMARY:B\nEND:VEVENT\n\
BEGIN:VTODO\nSUMMARY:T\nEND:VTODO\nEND:VCALENDAR\n";
        let (name, events, tasks) = parse_ics(text);
        assert_eq!(name.as_deref(), Some("First"));
        assert_eq!(events.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["A", "B"]);
        assert_eq!(tasks.len(), 1);
        // X-WR-CALNAME inside an event is not the calendar's name.
        let (name, _, _) = parse_ics("BEGIN:VCALENDAR\nBEGIN:VEVENT\nX-WR-CALNAME:no\nDTSTART:20261120\nEND:VEVENT\nEND:VCALENDAR\n");
        assert_eq!(name, None);
        let (name, _, _) = parse_ics("BEGIN:VCALENDAR\nX-WR-CALNAME:\\, \nEND:VCALENDAR\n");
        assert_eq!(name.as_deref(), Some(","));
    }

    const NOKIA_VCS: &str = "BEGIN:VCALENDAR\r\n\
VERSION:1.0\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261120T070000Z\r\n\
DTEND:20261120T080000Z\r\n\
SUMMARY;ENCODING=QUOTED-PRINTABLE;CHARSET=UTF-8:=D0=92=D1=81=D1=82=D1=80=D0=B5=D1=87=D0=B0 =D1=81 =D0=\r\n\
=BA=D0=BB=D0=B8=D0=B5=D0=BD=D1=82=D0=BE=D0=BC\r\n\
DESCRIPTION;CHARSET=WINDOWS-1251;QUOTED-PRINTABLE:=CE=F4=E8=F1 2=0D=0A=FD=F2=E0=E6=3D\r\n\
LOCATION:Office\r\n\
RRULE:W1 MO WE #4\r\n\
EXDATE:20261125T070000Z;20261202T070000Z\r\n\
DALARM:20261120T064500Z;PT5M;2;Reminder\r\n\
PRIORITY:2\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261201T000000\r\n\
DTEND:20261201T010000\r\n\
SUMMARY:Daily forever\r\n\
RRULE:D1 #0\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261201T090000\r\n\
SUMMARY:Monthly until\r\n\
RRULE:MD1 1 20270601T000000\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261201T090000\r\n\
SUMMARY:Yearly\r\n\
RRULE:YM1 12 #3\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20261201T090000\r\n\
SUMMARY:Weird rule\r\n\
RRULE:Q7 $$ #x\r\n\
END:VEVENT\r\n\
BEGIN:VTODO\r\n\
DUE:20261130T170000\r\n\
SUMMARY;QUOTED-PRINTABLE:Caf=E9 bill\r\n\
STATUS:COMPLETED\r\n\
PRIORITY:1\r\n\
END:VTODO\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn vcalendar_1_0_with_quoted_printable() {
        let (_, events, tasks) = parse_ics_at(NOKIA_VCS, now());
        assert_eq!(events.len(), 5);
        let meet = &events[0];
        assert_eq!(meet.title, "Встреча с клиентом", "QP soft line break joined");
        assert_eq!(meet.notes, "Офис 2\nэтаж=", "CHARSET=WINDOWS-1251, =0D=0A, =3D");
        assert_eq!(meet.location, "Office");
        assert_eq!(meet.start, Local.from_utc_datetime(&dt(2026, 11, 20, 7, 0)).naive_local());
        assert_eq!(meet.repeat, Repeat::Weekly);
        assert!(meet.repeat_until.is_some(), "#4 -> COUNT=4");
        assert_eq!(meet.exdates.len(), 2, "';'-separated EXDATE");
        assert_eq!(meet.reminder, Some(15), "DALARM 15 minutes before");
        assert_eq!(meet.priority, Priority::Medium, "vCal 1.0: 2 = normal");

        assert_eq!(events[1].repeat, Repeat::Daily);
        assert_eq!(events[1].repeat_until, None, "#0 = forever");
        assert_eq!(events[2].repeat, Repeat::Monthly);
        assert_eq!(events[2].repeat_until, Some(d(2027, 6, 1)));
        assert_eq!(events[3].repeat, Repeat::Yearly);
        assert_eq!(events[3].repeat_until, Some(d(2028, 12, 1)));
        assert_eq!(events[4].repeat, Repeat::None, "unknown vCal rule is ignored");

        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].title, "Café bill", "no CHARSET -> auto (1252)");
        assert!(tasks[0].done);
        assert_eq!(tasks[0].due, Some(d(2026, 11, 30)));
        assert_eq!(tasks[0].priority, Priority::High);
    }

    #[test]
    fn vcal_rrule_translation() {
        assert_eq!(vcal_rrule("D1 #0").as_deref(), Some("FREQ=DAILY;INTERVAL=1"));
        assert_eq!(vcal_rrule("W2 TU TH #10").as_deref(), Some("FREQ=WEEKLY;INTERVAL=2;COUNT=10;BYDAY=TU,TH"));
        assert_eq!(vcal_rrule("MP1 1+ MO #0").as_deref(), Some("FREQ=MONTHLY;INTERVAL=1"));
        assert_eq!(vcal_rrule("W1 MO$ 20261231T000000Z").as_deref(), Some("FREQ=WEEKLY;INTERVAL=1;UNTIL=20261231T000000Z;BYDAY=MO"));
        assert_eq!(vcal_rrule("YD1 1 #2").as_deref(), Some("FREQ=YEARLY;INTERVAL=1;COUNT=2"));
        assert_eq!(vcal_rrule("W0 MO"), None);
        assert_eq!(vcal_rrule("Wx"), None);
        assert_eq!(vcal_rrule(""), None);
        assert_eq!(vcal_rrule("Z1 #3"), None);
    }

    #[test]
    fn quoted_printable_decoding() {
        assert_eq!(decode_quoted_printable("a=3Db= c"), b"a=b= c".to_vec());
        assert_eq!(decode_quoted_printable("=ZZ=4"), b"=ZZ=4".to_vec());
        assert_eq!(decode_quoted_printable("end="), b"end".to_vec());
        assert_eq!(decode_quoted_printable("=e9"), vec![0xE9]);
    }

    #[test]
    fn mangled_vcs_never_panics() {
        for (i, _) in NOKIA_VCS.char_indices() {
            let _ = parse_ics(&NOKIA_VCS[..i]);
            let _ = parse_ics(&NOKIA_VCS[i..]);
        }
        let _ = parse_ics("SUMMARY;QUOTED-PRINTABLE:=\n=\n=");
        let _ = parse_ics("BEGIN:VEVENT\nSUMMARY;QUOTED-PRINTABLE:a=\n");
        let _ = parse_ics("BEGIN:VEVENT\nDTSTART:20261120T100000\nRRULE:W99999999999 MO #99999999999999999999999\nDALARM:;;;\nEND:VEVENT\n");
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::*;

    #[test]
    fn several_reminders_round_trip() {
        let start = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let mut e = Event {
            id: 1,
            title: "Exam".into(),
            notes: String::new(),
            location: String::new(),
            start,
            end: start + Duration::hours(2),
            all_day: false,
            calendar: 0,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::None,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        };
        e.set_reminders(vec![1440, 10, 60, 10, 0, 5, 30]);
        assert_eq!(e.reminders(), vec![0, 5, 10, 30, 60], "sorted, unique, at most five");
        e.set_reminders(vec![1440, 10, 60]);
        assert_eq!(e.reminder, Some(10));
        let mut d = Data::default();
        d.events.push(e);
        let ics = export_ics(&d);
        assert_eq!(ics.matches("BEGIN:VALARM").count(), 3);
        let (_, evs, _) = parse_ics(&ics);
        assert_eq!(evs[0].reminders(), vec![10, 60, 1440]);
        assert_eq!(evs[0].reminder, Some(10));
        // Old data (one reminder, no list) still reads.
        let old: Event = serde_json::from_str(
            r#"{"id":3,"title":"x","start":"2026-11-20T09:00:00","end":"2026-11-20T10:00:00","calendar":0,"reminder":15}"#,
        )
        .unwrap();
        assert_eq!(old.reminders(), vec![15]);
    }

    /// Round 44 — an all-day event's reminder on its own day ("on the day at 9:00") goes out
    /// as a trigger after the start and comes back as one; a timed event's never does.
    #[test]
    fn reminders_on_an_all_day_events_own_day() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let mut e = Event {
            id: 1,
            title: "Christmas Eve".into(),
            notes: String::new(),
            location: String::new(),
            start: day.and_hms_opt(0, 0, 0).unwrap(),
            end: (day + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap(),
            all_day: true,
            calendar: 0,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::None,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        };
        e.set_alarms(&[-540, 360, -540, -2000]);
        assert_eq!(e.alarms(), vec![-540, 360], "9:00 that day, 18:00 the day before; out of the day dropped");
        assert_eq!((e.reminders(), e.day_reminders.clone()), (vec![360], vec![540]));
        let mut d = Data::default();
        d.events.push(e.clone());
        let ics = export_ics(&d);
        assert!(ics.contains("TRIGGER:PT540M") && ics.contains("TRIGGER:-PT360M"), "{ics}");
        let (_, evs, _) = parse_ics(&ics);
        assert_eq!(evs[0].alarms(), vec![-540, 360]);
        // Another app's "on the day at 9 AM" (PT9H), and a time on the day after: only the first.
        let other = ics.replace("TRIGGER:PT540M", "TRIGGER:PT9H").replace("TRIGGER:-PT360M", "TRIGGER:PT25H");
        assert_eq!(parse_ics(&other).1[0].alarms(), vec![-540]);
        // A timed event keeps no reminder after its start.
        let mut timed = e.clone();
        timed.all_day = false;
        assert_eq!(timed.alarms(), vec![360], "the on-the-day one doesn't count on a timed event");
        timed.set_alarms(&[-30, 10]);
        assert!(timed.day_reminders.is_empty());
        let mut d = Data::default();
        d.events.push(timed);
        let back = parse_ics(&export_ics(&d).replace("TRIGGER:-PT10M", "TRIGGER:PT30M")).1;
        assert!(back[0].alarms().is_empty());
        // Mono up to 0.1.3 reads the data without the field, and older data reads here.
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains(r#""day_reminders":[540]"#));
        let plain: Event = serde_json::from_str(&serde_json::to_string(&Event { day_reminders: vec![], ..e }).unwrap()).unwrap();
        assert!(plain.day_reminders.is_empty() && !serde_json::to_string(&plain).unwrap().contains("day_reminders"));
    }
}
