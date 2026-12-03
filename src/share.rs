//! Share a calendar as a link — without any server.
//!
//! The calendar (name, colour, icon, description and its events) is serialised, compressed
//! and packed into the link's `#fragment`: `https://…/web/#share=m1.<base64url>`. Browsers never
//! send the fragment to the web server, so the data goes only to whoever opens the link.
//! The recipient sees a preview and can add a read-only copy to "Other calendars".

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use crate::model::{CalIcon, Calendar, Event, Id, Priority, Repeat};

/// Version prefix of the payload.
const PREFIX: &str = "m1.";
/// Refuse absurd payloads (inflated size).
const MAX_JSON: usize = 8 * 1024 * 1024;
/// A link never needs more events than this.
const MAX_EVENTS: usize = 5000;
/// Dates outside these years are certainly not a real calendar (and could crash date maths).
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2200;
/// The longest single event a link may carry.
const MAX_DAYS: i64 = 366;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SharedEvent {
    #[serde(rename = "t")]
    pub title: String,
    #[serde(rename = "n", default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(rename = "l", default, skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(rename = "s")]
    pub start: NaiveDateTime,
    #[serde(rename = "e")]
    pub end: NaiveDateTime,
    #[serde(rename = "a", default, skip_serializing_if = "std::ops::Not::not")]
    pub all_day: bool,
    #[serde(rename = "r", default, skip_serializing_if = "is_none_repeat")]
    pub repeat: Repeat,
    #[serde(rename = "u", default, skip_serializing_if = "Option::is_none")]
    pub repeat_until: Option<NaiveDate>,
    #[serde(rename = "x", default, skip_serializing_if = "Vec::is_empty")]
    pub exdates: Vec<NaiveDate>,
    #[serde(rename = "p", default, skip_serializing_if = "is_no_priority")]
    pub priority: Priority,
}

fn is_none_repeat(r: &Repeat) -> bool {
    *r == Repeat::None
}
fn is_no_priority(p: &Priority) -> bool {
    *p == Priority::None
}

/// What a share link carries.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Shared {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub icon: CalIcon,
    /// When the link was made.
    pub made: NaiveDate,
    /// The sender's id for this calendar: opening a newer link updates the same copy.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sid: String,
    pub events: Vec<SharedEvent>,
}

impl Shared {
    /// Package a calendar. `from`: leave out events that ended before this date (None = all).
    /// `busy`: share only when you are busy — every title becomes `busy`, details are dropped.
    pub fn from_calendar(cal: &Calendar, name: String, events: &[Event], from: Option<NaiveDate>, today: NaiveDate, busy: Option<&str>) -> Shared {
        let events = events
            .iter()
            .filter(|e| e.calendar == cal.id)
            .filter(|e| match from {
                None => true,
                // Keep repeating events that still continue.
                Some(f) => e.end.date() >= f || (e.is_recurring() && e.repeat_until.map(|u| u >= f).unwrap_or(true)),
            })
            .map(|e| SharedEvent {
                title: busy.map(str::to_string).unwrap_or_else(|| e.title.clone()),
                notes: if busy.is_some() { String::new() } else { e.notes.clone() },
                location: if busy.is_some() { String::new() } else { e.location.clone() },
                start: e.start,
                end: e.end,
                all_day: e.all_day,
                repeat: e.repeat,
                repeat_until: e.repeat_until,
                exdates: e.exdates.clone(),
                // "Busy" blocks say nothing about importance either.
                priority: if busy.is_some() { Priority::None } else { e.priority },
            })
            .collect();
        let description = if busy.is_some() { String::new() } else { cal.description.clone() };
        Shared { name, description, color: cal.color, icon: cal.icon, made: today, events, sid: String::new() }
    }

    /// Make a decoded link safe to use: drop events with impossible dates or lengths, trim
    /// absurdly long texts and cap the number of events. A crafted link must never be able to
    /// crash or freeze the app (date maths overflow, millions of repeats).
    fn sanitize(mut self) -> Shared {
        fn ok_date(d: NaiveDate) -> bool {
            YEARS.contains(&d.year())
        }
        fn cut(s: &mut String, max: usize) {
            if s.chars().count() > max {
                *s = s.chars().take(max).collect();
            }
        }
        cut(&mut self.name, 200);
        cut(&mut self.description, 2000);
        cut(&mut self.sid, 80);
        // Ids are hex + calendar number; anything else (e.g. "holidays:…") is not a sender id.
        if !self.sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            self.sid.clear();
        }
        self.color %= crate::model::CAL_COLORS;
        if !ok_date(self.made) {
            self.made = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or_default();
        }
        self.events.retain(|e| {
            ok_date(e.start.date()) && ok_date(e.end.date()) && (e.end - e.start).num_days() <= MAX_DAYS
        });
        self.events.truncate(MAX_EVENTS);
        for e in &mut self.events {
            cut(&mut e.title, 500);
            cut(&mut e.notes, 10_000);
            cut(&mut e.location, 500);
            // An "until" far outside the range means the same as "forever".
            if e.repeat_until.is_some_and(|u| !ok_date(u)) {
                e.repeat_until = None;
            }
            e.exdates.retain(|d| ok_date(*d));
            e.exdates.truncate(2000);
        }
        self
    }

    /// The events as Mono events in calendar `cal` (ids assigned by the caller).
    pub fn to_events(&self, cal: Id) -> Vec<Event> {
        self.events
            .iter()
            .map(|s| Event {
                id: 0,
                title: s.title.clone(),
                notes: s.notes.clone(),
                location: s.location.clone(),
                start: s.start,
                end: if s.end > s.start { s.end } else { s.start.checked_add_signed(chrono::Duration::hours(1)).unwrap_or(s.start) },
                all_day: s.all_day,
                calendar: cal,
                repeat: s.repeat,
                repeat_until: s.repeat_until,
                exdates: s.exdates.clone(),
                task: None,
                priority: s.priority,
                reminder: None,
                more_reminders: vec![],
                day_reminders: vec![],
            })
            .collect()
    }
}

/// `m1.<base64url(deflate(json))>`
pub fn encode(s: &Shared) -> String {
    let json = serde_json::to_vec(s).unwrap_or_default();
    let packed = miniz_oxide::deflate::compress_to_vec(&json, 9);
    format!("{PREFIX}{}", b64url_encode(&packed))
}

/// Accepts a whole link, a `#share=` fragment or the bare code.
pub fn decode(text: &str) -> Option<Shared> {
    let code = code_in(text)?;
    let packed = b64url_decode(code)?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MAX_JSON).ok()?;
    let s: Shared = serde_json::from_slice::<Shared>(&json).ok()?.sanitize();
    (!s.name.trim().is_empty() || !s.events.is_empty()).then_some(s)
}

/// Find the share code inside pasted text.
pub fn code_in(text: &str) -> Option<&str> {
    let t = text.trim();
    let start = t.find(PREFIX)?;
    let rest = &t[start + PREFIX.len()..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Whether pasted text looks like a Mono share link / code.
pub fn looks_like_share(text: &str) -> bool {
    code_in(text).is_some() && (text.contains("#share=") || text.trim_start().starts_with(PREFIX))
}

/// The full link for a code. On the web it points at this very app; the desktop app uses the
/// public website (see `crate::links::app_url`).
pub fn link(code: &str) -> String {
    format!("{}#share={code}", crate::links::app_url())
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Send to phone (round 15): one event as the VEVENT text a phone camera understands
// ("Add to calendar"), a whole day as a share link. No server either way.
// ---------------------------------------------------------------------------

/// The most an event's code carries, in bytes: at most a version-15 QR code (77 modules at
/// level M), which a phone camera still reads from a screen at arm's length.
pub const PHONE_BUDGET: usize = 380;
/// Notes go into the code only when at least this much room is left (a few words, not "…").
const NOTES_MIN: usize = 28;
/// Longest a day's share link may be for its QR code (at most version 23, 109 modules):
/// longer days go one event at a time.
pub const PHONE_LINK_MAX: usize = 800;
/// Notes of a day's events in a link: enough to recognise them, short enough for the code.
const DAY_NOTES: usize = 140;

/// What happened to the notes on their way into the code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotesFit {
    /// There were none.
    Empty,
    Whole,
    Shortened,
    /// No room left: only the .ics file has them.
    Dropped,
}

/// The text of an event's code, and whether its notes fitted.
#[derive(Clone, PartialEq, Debug)]
pub struct PhoneText {
    pub text: String,
    pub notes: NotesFit,
}

/// One occurrence of `ev` (the one on `occ_date`) as `BEGIN:VEVENT … END:VEVENT`, short
/// enough for a readable QR code. Timed events are written in UTC (`…Z`: every phone reads
/// that, no time-zone table needed); `to_utc` turns the app's wall-clock time into UTC.
/// All-day events are dates (`VALUE=DATE`, the end exclusive). `title` is what to call it
/// (the caller's "New event" for an empty one).
pub fn phone_vevent(ev: &Event, occ_date: NaiveDate, title: &str, to_utc: &dyn Fn(NaiveDateTime) -> NaiveDateTime) -> PhoneText {
    vevent_with(ev, occ_date, title, to_utc, PHONE_BUDGET)
}

fn vevent_with(ev: &Event, occ_date: NaiveDate, title: &str, to_utc: &dyn Fn(NaiveDateTime) -> NaiveDateTime, budget: usize) -> PhoneText {
    const NL: &str = "\r\n";
    let start = occ_date.and_time(ev.start.time());
    let end = start.checked_add_signed(ev.duration()).unwrap_or(start);
    let times = if ev.all_day {
        let first = start.date();
        let mut last = if end.time() == chrono::NaiveTime::MIN { end.date() } else { end.date().succ_opt().unwrap_or(end.date()) };
        if last <= first {
            last = first.succ_opt().unwrap_or(first);
        }
        format!("DTSTART;VALUE=DATE:{}{NL}DTEND;VALUE=DATE:{}{NL}", ymd(first), ymd(last))
    } else {
        let utc = |t: NaiveDateTime| to_utc(t).format("%Y%m%dT%H%M%SZ").to_string();
        format!("DTSTART:{}{NL}DTEND:{}{NL}", utc(start), utc(end))
    };
    let head = format!("BEGIN:VEVENT{NL}");
    let tail = format!("END:VEVENT{NL}");
    let mut used = head.len() + times.len() + tail.len();
    // The title first: it is what the phone shows. A line break in it would be odd.
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let summary = fit(&one_line(title), 120, budget.saturating_sub(used + "SUMMARY:".len() + NL.len()).max(16));
    used += "SUMMARY:".len() + summary.0.len() + NL.len();
    let mut out = format!("{head}SUMMARY:{}{NL}{times}", summary.0);
    let place = one_line(&ev.location);
    if !place.is_empty() {
        let room = budget.saturating_sub(used + "LOCATION:".len() + NL.len());
        if room >= 12 {
            let (loc, _) = fit(&place, 100, room);
            used += "LOCATION:".len() + loc.len() + NL.len();
            out.push_str(&format!("LOCATION:{loc}{NL}"));
        }
    }
    let notes = ev.notes.replace("\r\n", "\n").replace('\r', "\n");
    let notes = notes.trim();
    let fitted = if notes.is_empty() {
        NotesFit::Empty
    } else {
        let room = budget.saturating_sub(used + "DESCRIPTION:".len() + NL.len());
        if room < NOTES_MIN {
            NotesFit::Dropped
        } else {
            let (desc, cut) = fit(notes, 600, room);
            out.push_str(&format!("DESCRIPTION:{desc}{NL}"));
            if cut { NotesFit::Shortened } else { NotesFit::Whole }
        }
    };
    out.push_str(&tail);
    PhoneText { text: out, notes: fitted }
}

fn ymd(d: NaiveDate) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

/// One character as iCalendar TEXT (RFC 5545 §3.3.11): `\`, `;`, `,` and line breaks escaped,
/// other control characters dropped.
fn escape_char(c: char, out: &mut String) {
    match c {
        '\\' => out.push_str("\\\\"),
        ';' => out.push_str("\\;"),
        ',' => out.push_str("\\,"),
        '\n' => out.push_str("\\n"),
        c if c.is_control() => {}
        c => out.push(c),
    }
}

/// `s` escaped, in at most `max_chars` characters and `max_bytes` bytes (escapes counted);
/// when it had to be cut, it ends in "…" (true).
fn fit(s: &str, max_chars: usize, max_bytes: usize) -> (String, bool) {
    let mut whole = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        escape_char(c, &mut whole);
    }
    if s.chars().count() <= max_chars && whole.len() <= max_bytes {
        return (whole, false);
    }
    const MORE: &str = "…";
    let mut out = String::new();
    let mut piece = String::new();
    for (n, c) in s.chars().enumerate() {
        piece.clear();
        escape_char(c, &mut piece);
        if n + 1 >= max_chars || out.len() + piece.len() + MORE.len() > max_bytes {
            break;
        }
        out.push_str(&piece);
    }
    // Don't end on a half escape ("\") or on spaces / an escaped line break.
    loop {
        let before = out.len();
        let t = out.trim_end().len();
        out.truncate(t);
        if out.ends_with("\\n") && !out.ends_with("\\\\n") {
            out.truncate(out.len() - 2);
        }
        if out.len() == before {
            break;
        }
    }
    out.push_str(MORE);
    (out, true)
}

/// The events of one day as a share package: single occurrences (no repeats), notes cut
/// short, nothing personal (reminders) — for "Send day to phone" through a link.
/// `items`: (event, start of the occurrence, end of the occurrence).
pub fn day_package(name: String, color: u8, items: &[(Event, NaiveDateTime, NaiveDateTime)], made: NaiveDate) -> Shared {
    let events = items
        .iter()
        .map(|(e, s, end)| {
            let mut notes: String = e.notes.trim().chars().take(DAY_NOTES).collect();
            if e.notes.trim().chars().count() > DAY_NOTES {
                notes = format!("{}…", notes.trim_end());
            }
            SharedEvent {
                title: e.title.clone(),
                notes,
                location: e.location.clone(),
                start: *s,
                end: *end,
                all_day: e.all_day,
                repeat: Repeat::None,
                repeat_until: None,
                exdates: vec![],
                priority: e.priority,
            }
        })
        .collect();
    Shared { name, description: String::new(), color: color % crate::model::CAL_COLORS, icon: CalIcon::default(), made, sid: String::new(), events }
}

/// The share link a phone can open, or None while Mono's website isn't published (the link
/// would lead nowhere). On the web it is this very page, unless that is a local address the
/// phone can't reach: then the public site.
pub fn phone_link(code: &str) -> Option<String> {
    if crate::links::site_unset() {
        return None;
    }
    let l = link(code);
    Some(if is_local_url(&l) { format!("{}#share={code}", crate::links::web_app_url()) } else { l })
}

/// A page only this computer can open (localhost, 127.x, a LAN name, a file)?
fn is_local_url(url: &str) -> bool {
    let rest = match url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") => rest,
        _ => return true,
    };
    let host = rest.split(['/', '#', '?']).next().unwrap_or("");
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    let host = if host.starts_with('[') { host.split(']').next().unwrap_or(host).trim_start_matches('[') } else { host.split(':').next().unwrap_or(host) };
    let host = host.to_ascii_lowercase();
    host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host == "0.0.0.0"
        || !host.contains('.') && !host.contains(':')
}

#[cfg(test)]
mod phone_tests {
    use super::*;
    use chrono::TimeZone;

    fn ev(title: &str, start: &str, end: &str, all_day: bool) -> Event {
        Event {
            id: 1,
            title: title.into(),
            notes: String::new(),
            location: String::new(),
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
            all_day,
            calendar: 1,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::None,
            reminder: Some(10),
            more_reminders: vec![],
            day_reminders: vec![],
        }
    }
    fn zone(tz: chrono_tz::Tz) -> impl Fn(NaiveDateTime) -> NaiveDateTime {
        move |t| tz.from_local_datetime(&t).earliest().map(|d| d.naive_utc()).unwrap_or(t)
    }
    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn timed_event_in_utc() {
        let mut e = ev("Dentist", "2026-11-20T10:00:00", "2026-11-20T10:45:00", false);
        e.location = "Main St 5".into();
        let p = phone_vevent(&e, day("2026-11-20"), &e.title, &zone(chrono_tz::Europe::Moscow));
        assert_eq!(
            p.text,
            "BEGIN:VEVENT\r\nSUMMARY:Dentist\r\nDTSTART:20261120T070000Z\r\nDTEND:20261120T074500Z\r\nLOCATION:Main St 5\r\nEND:VEVENT\r\n"
        );
        assert_eq!(p.notes, NotesFit::Empty);
        // Berlin in winter (UTC+1) and in summer (UTC+2): the zone's own offset that day.
        let w = phone_vevent(&e, day("2026-01-15"), "x", &zone(chrono_tz::Europe::Berlin));
        assert!(w.text.contains("DTSTART:20260115T090000Z\r\nDTEND:20260115T094500Z"), "{}", w.text);
        let s = phone_vevent(&e, day("2026-07-15"), "x", &zone(chrono_tz::Europe::Berlin));
        assert!(s.text.contains("DTSTART:20260715T080000Z"), "{}", s.text);
        // West of Greenwich the evening is the next day in UTC.
        let late = ev("Call", "2026-11-20T21:30:00", "2026-11-20T22:30:00", false);
        let ny = phone_vevent(&late, day("2026-11-20"), "Call", &zone(chrono_tz::America::New_York));
        assert!(ny.text.contains("DTSTART:20261121T023000Z\r\nDTEND:20261121T033000Z"), "{}", ny.text);
    }

    #[test]
    fn the_occurrence_not_the_series() {
        let mut e = ev("Standup", "2026-11-02T09:00:00", "2026-11-02T09:15:00", false);
        e.repeat = Repeat::Daily;
        let p = phone_vevent(&e, day("2026-11-18"), "Standup", &|t| t);
        assert!(p.text.contains("DTSTART:20261118T090000Z\r\nDTEND:20261118T091500Z"));
        assert!(!p.text.contains("RRULE") && !p.text.contains("VALARM"));
    }

    #[test]
    fn all_day_is_dates() {
        let one = ev("Holiday", "2026-11-20T00:00:00", "2026-11-21T00:00:00", true);
        let p = phone_vevent(&one, day("2026-11-20"), "Holiday", &|_| panic!("all-day needs no zone"));
        assert!(p.text.contains("DTSTART;VALUE=DATE:20261120\r\nDTEND;VALUE=DATE:20261121\r\n"), "{}", p.text);
        let three = ev("Trip", "2026-12-30T00:00:00", "2027-01-02T00:00:00", true);
        let p = phone_vevent(&three, day("2026-12-30"), "Trip", &|t| t);
        assert!(p.text.contains("DTSTART;VALUE=DATE:20261230\r\nDTEND;VALUE=DATE:20270102\r\n"), "{}", p.text);
        // A zero-length all-day event still covers its day.
        let zero = ev("Odd", "2026-11-20T00:00:00", "2026-11-20T00:00:00", true);
        assert!(phone_vevent(&zero, day("2026-11-20"), "Odd", &|t| t).text.contains("DTEND;VALUE=DATE:20261121"));
    }

    #[test]
    fn text_is_escaped() {
        let mut e = ev("Lunch; Anna, Ben \\ co", "2026-11-20T12:00:00", "2026-11-20T13:00:00", false);
        e.location = "Café «Луна», 2nd floor; room 4".into();
        e.notes = "Bring:\r\n- cake, tea\n- plates\u{7}".into();
        let p = phone_vevent(&e, day("2026-11-20"), &e.title, &|t| t);
        assert!(p.text.contains("SUMMARY:Lunch\\; Anna\\, Ben \\\\ co\r\n"), "{}", p.text);
        assert!(p.text.contains("LOCATION:Café «Луна»\\, 2nd floor\\; room 4\r\n"), "{}", p.text);
        assert!(p.text.contains("DESCRIPTION:Bring:\\n- cake\\, tea\\n- plates\r\n"), "{}", p.text);
        assert_eq!(p.notes, NotesFit::Whole);
        // Line breaks in a title become spaces; each value stays on one line.
        let e2 = ev("Two\nlines", "2026-11-20T12:00:00", "2026-11-20T13:00:00", false);
        let p2 = phone_vevent(&e2, day("2026-11-20"), &e2.title, &|t| t);
        assert!(p2.text.contains("SUMMARY:Two lines\r\n"));
        assert_eq!(p2.text.lines().count(), 5);
        assert!(p2.text.starts_with("BEGIN:VEVENT\r\n") && p2.text.ends_with("END:VEVENT\r\n"));
    }

    #[test]
    fn long_texts_are_trimmed_to_a_readable_code() {
        let long_title = "Quarterly planning ".repeat(20);
        let mut e = ev(&long_title, "2026-11-20T12:00:00", "2026-11-20T13:00:00", false);
        e.notes = "word, ".repeat(30);
        let p = phone_vevent(&e, day("2026-11-20"), &e.title, &|t| t);
        assert!(p.text.len() <= PHONE_BUDGET, "{} bytes", p.text.len());
        let summary = p.text.lines().find(|l| l.starts_with("SUMMARY:")).unwrap();
        assert!(summary.ends_with('…') && summary.chars().count() <= "SUMMARY:".len() + 120, "{summary}");
        assert!(!summary.contains("  ") && !summary.ends_with(" …"));
        assert_eq!(p.notes, NotesFit::Shortened);
        let desc = p.text.lines().find(|l| l.starts_with("DESCRIPTION:")).unwrap();
        assert!(desc.ends_with('…') && !desc.ends_with("\\…"), "{desc}");
        // Cyrillic is two bytes a letter: still within the budget, cut on a whole letter.
        let mut ru = ev(&"Встреча с командой ".repeat(12), "2026-11-20T12:00:00", "2026-11-20T13:00:00", false);
        ru.location = "Москва, ".repeat(20);
        ru.notes = "Повестка: бюджет, найм, планы.\n".repeat(20);
        let p = phone_vevent(&ru, day("2026-11-20"), &ru.title, &|t| t);
        assert!(p.text.len() <= PHONE_BUDGET, "{} bytes", p.text.len());
        assert!(p.text.contains("END:VEVENT"));
        // Not even a few words fit: the notes are left out, not cut to "…".
        assert_eq!(p.notes, NotesFit::Dropped);
        assert!(!p.text.contains("DESCRIPTION"));
        // The QR code is made for it.
        assert!(crate::sync::qr_svg(&p.text).is_some());
    }

    #[test]
    fn cutting_never_leaves_half_an_escape() {
        for n in 3..24 {
            let (s, cut) = fit("a,b;c\\d\ne f,g;h\\i\nj", 40, n + 3);
            assert!(cut);
            let body = s.trim_end_matches('…');
            // An odd run of backslashes at the end would escape the "…".
            let tail = body.chars().rev().take_while(|c| *c == '\\').count();
            assert_eq!(tail % 2, 0, "{s}");
            assert!(!body.ends_with("\\n") || body.ends_with("\\\\n"), "{s}");
            assert!(s.len() <= n + 3);
        }
    }

    #[test]
    fn day_package_and_links() {
        let mut a = ev("Standup", "2026-11-02T09:00:00", "2026-11-02T09:15:00", false);
        a.repeat = Repeat::Daily;
        a.notes = "n".repeat(500);
        let at = |s: &str| s.parse::<NaiveDateTime>().unwrap();
        let s = day_package("Wed 18".into(), 99, &[(a, at("2026-11-18T09:00:00"), at("2026-11-18T09:15:00"))], day("2026-11-17"));
        assert_eq!(s.events.len(), 1);
        assert_eq!(s.events[0].repeat, Repeat::None);
        assert_eq!(s.events[0].start, at("2026-11-18T09:00:00"));
        assert!(s.events[0].notes.chars().count() <= DAY_NOTES + 1);
        assert!(s.color < crate::model::CAL_COLORS);
        assert_eq!(decode(&encode(&s)).unwrap(), s);
        // The website is still a placeholder: no link a phone could open.
        assert_eq!(phone_link("abc").is_none(), crate::links::site_unset());
        // Round 41: links lead to the web app at /web/ (no longer /app/).
        assert_eq!(link("abc"), format!("{}#share=abc", crate::links::web_app_url()));
        if !crate::links::site_unset() {
            assert_eq!(phone_link("abc").unwrap(), format!("{}/web/#share=abc", crate::links::SITE));
        }
        for local in ["http://127.0.0.1:8155/", "http://localhost/web/", "https://[::1]:80/", "file:///Users/x/dist/index.html", "http://mono.local/", "http://192.168.1.4:8080/#x", "http://devbox/"] {
            assert!(is_local_url(local), "{local}");
        }
        for public in ["https://mono.example.org/web/", "https://user@cal.example.com:8443/web/#share=m1.x"] {
            assert!(!is_local_url(public), "{public}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn base64_round_trip() {
        for len in 0..40 {
            let v: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(b64url_decode(&b64url_encode(&v)).unwrap(), v);
        }
    }

    #[test]
    fn share_round_trip_and_parsing() {
        let cal = Calendar { id: 7, name: "Uni".into(), color: 6, icon: CalIcon::Cap, description: "Lectures".into(), ..Default::default() };
        let at = |h| d(2026, 11, 17).and_hms_opt(h, 0, 0).unwrap();
        let ev = Event {
            id: 1,
            title: "Linear algebra «A»".into(),
            notes: String::new(),
            location: "Room 204".into(),
            start: at(9),
            end: at(10),
            all_day: false,
            calendar: 7,
            repeat: Repeat::Weekly,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::High,
            reminder: Some(10),
            more_reminders: vec![],
            day_reminders: vec![],
        };
        let other = Event { id: 2, calendar: 8, ..ev.clone() };
        let s = Shared::from_calendar(&cal, "Uni".into(), &[ev.clone(), other.clone()], None, d(2026, 11, 16), None);
        let busy = Shared::from_calendar(&cal, "Uni".into(), &[ev.clone(), other], None, d(2026, 11, 16), Some("Busy"));
        assert_eq!(busy.events[0].title, "Busy");
        assert!(busy.events[0].location.is_empty() && busy.description.is_empty());
        assert_eq!(s.events.len(), 1);
        let code = encode(&s);
        assert!(code.starts_with("m1."));
        let link = format!("https://example.org/web/#share={code}");
        assert!(looks_like_share(&link));
        assert_eq!(decode(&link).unwrap(), s);
        assert_eq!(decode(&code).unwrap(), s);
        assert_eq!(decode(&format!("see {link} thanks")).unwrap(), s);
        let back = s.to_events(42);
        assert_eq!(back[0].calendar, 42);
        assert_eq!(back[0].title, ev.title);
        assert_eq!(back[0].repeat, Repeat::Weekly);
        assert_eq!(back[0].reminder, None, "reminders are personal, not shared");
        assert_eq!(busy.events[0].priority, Priority::None, "busy blocks carry no importance");
        assert!(decode("m1.!!!").is_none());
        assert!(decode("hello").is_none());
        assert!(!looks_like_share("v1. just text m1"));
    }

    #[test]
    fn crafted_links_are_made_safe() {
        let ev = |s: &str, e: &str, r: Repeat| SharedEvent {
            title: "x".repeat(2000),
            notes: String::new(),
            location: String::new(),
            start: s.parse().unwrap(),
            end: e.parse().unwrap(),
            all_day: false,
            repeat: r,
            repeat_until: Some(d(9999, 1, 1)),
            exdates: vec![d(1, 1, 1), d(2026, 11, 20)],
            priority: Priority::None,
        };
        let s = Shared {
            name: "Evil".into(),
            description: String::new(),
            color: 250,
            icon: CalIcon::default(),
            made: d(2026, 11, 16),
            sid: String::new(),
            events: vec![
                ev("+262142-12-31T23:30:00", "+262142-12-31T23:30:00", Repeat::None),
                ev("-200000-01-01T00:00:00", "+200000-01-01T00:00:00", Repeat::Daily),
                ev("1950-01-01T00:00:00", "2026-11-16T00:00:00", Repeat::Daily),
                ev("2026-11-17T09:00:00", "2026-11-17T10:00:00", Repeat::Weekly),
            ],
        };
        let back = decode(&encode(&s)).unwrap();
        assert_eq!(back.events.len(), 1, "only the sane event survives");
        let e = &back.events[0];
        assert_eq!(e.title.chars().count(), 500);
        assert_eq!(e.repeat_until, None);
        assert_eq!(e.exdates, vec![d(2026, 11, 20)]);
        assert!(back.color < crate::model::CAL_COLORS);
        let evs = back.to_events(1);
        let occ = crate::cal::occurrences_of(&evs[0], d(2026, 11, 16), d(2026, 11, 23));
        assert_eq!(occ.len(), 1);
    }
}
