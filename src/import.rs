//! File import: turns a picked or dropped file into importable [`Source`]s.
//!
//! Supported (detected by content first, extension second):
//! * iCalendar `.ics` / `.ical` / `.icalendar` / `.ifb` and vCalendar `.vcs`
//!   (see [`crate::ics::parse_ics`]),
//! * CSV / TSV exports of Google Calendar, Outlook (in several languages),
//!   Todoist task lists and minimal `title,date[,time]` sheets,
//! * ZIP archives such as Google Takeout (`Takeout/Calendar/*.ics`),
//! * JSON: a Mono backup or a Google Tasks (Takeout) export,
//! * plain text / Markdown task lists.
//!
//! Text is accepted as UTF-8 (with or without BOM), UTF-16 with BOM, and
//! Windows-1251 / Windows-1252 as a fallback. Nothing here panics on
//! malformed input.

use std::collections::HashSet;

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

use crate::model::{Category, Data, Event, Id, Lang, Priority, Task};

/// Value for the `accept` attribute of the file picker.
/// Every extension the reader understands (the UI offers subsets per import flavour).
#[cfg_attr(not(test), allow(dead_code))]
pub const ACCEPT: &str = ".ics,.ical,.icalendar,.ifb,.vcs,.csv,.tsv,.zip,.json,.txt,.md,.markdown,text/calendar,text/csv,application/zip,application/json,text/plain";

/// One importable unit: a calendar file, one calendar inside a zip / backup, or a task list.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// Suggested calendar name: X-WR-CALNAME / backup calendar name, else the file stem ("Uni schedule").
    pub name: String,
    /// File it came from (for display), e.g. "Takeout/Calendar/Uni.ics".
    pub file: String,
    pub events: Vec<Event>, // id = 0, calendar = 0
    pub tasks: Vec<Task>,   // id = 0
    /// For a built-in calendar from a Mono backup (no custom name): its kind, so the UI can
    /// match the user's own calendar regardless of language.
    pub kind: Option<Category>,
}

/// Read one picked/dropped file. Detect the format by content first (BEGIN:VCALENDAR, PK\x03\x04, '{', CSV header…), extension second.
///
/// Sources without events and tasks are never returned, so `Ok(vec![])`
/// means "valid file, nothing to import". `Err` carries a short English
/// reason and is returned only when the file could not be understood at all.
pub fn read_file(file_name: &str, bytes: &[u8], now: NaiveDateTime) -> Result<Vec<Source>, String> {
    let mut budget = MAX_INFLATED;
    let sources = read_any(file_name, file_name, bytes, now, 0, &mut budget)?;
    Ok(sources.into_iter().filter(|s| !s.events.is_empty() || !s.tasks.is_empty()).collect())
}

/// Add a source to `data`: new ids via data.new_id(), every event gets `calendar`; skips events that already exist in that calendar with the same title + start, and tasks with the same title + due that already exist. Returns (events added, tasks added).
///
/// Duplicates inside `src` itself are added once.
pub fn apply(data: &mut Data, src: &Source, calendar: Id) -> (usize, usize) {
    let mut seen_events: HashSet<(String, NaiveDateTime)> =
        data.events.iter().filter(|e| e.calendar == calendar).map(|e| (e.title.clone(), e.start)).collect();
    let mut seen_tasks: HashSet<(String, Option<NaiveDate>)> =
        data.tasks.iter().map(|t| (t.title.clone(), t.due)).collect();
    let mut ids = IdAlloc::default();
    let mut added = (0, 0);
    for ev in &src.events {
        if !seen_events.insert((ev.title.clone(), ev.start)) {
            continue;
        }
        let id = ids.next(data);
        data.events.push(Event { id, calendar, task: None, ..ev.clone() });
        added.0 += 1;
    }
    for task in &src.tasks {
        if !seen_tasks.insert((task.title.clone(), task.due)) {
            continue;
        }
        let id = ids.next(data);
        data.tasks.push(Task { id, ..task.clone() });
        added.1 += 1;
    }
    added
}

/// Hands out ids like repeated [`Data::new_id`] calls, but only scans the
/// existing data once (`new_id` is O(n), which adds up for 10k events).
#[derive(Default)]
struct IdAlloc {
    primed: bool,
}

impl IdAlloc {
    fn next(&mut self, data: &mut Data) -> Id {
        if !self.primed {
            self.primed = true;
            // Moves next_id past every id in use; the ids handed out below
            // stay under next_id, so this stays true.
            return data.new_id();
        }
        let id = data.next_id;
        data.next_id += 1;
        id
    }
}

// ---------------------------------------------------------------------------
// Format detection
// ---------------------------------------------------------------------------

/// Total bytes a zip may inflate to (zip-bomb guard).
const MAX_INFLATED: usize = 200 * 1024 * 1024;
/// Entries of one zip that are looked at.
const MAX_ZIP_ENTRIES: usize = 10_000;
/// Lines of a text task list that become tasks.
const MAX_TEXT_TASKS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    Ics,
    Json,
    Csv,
    Text,
}

/// Reads any supported file. `path` is what is shown in [`Source::file`];
/// `depth` counts enclosing zips.
fn read_any(
    name: &str,
    path: &str,
    bytes: &[u8],
    now: NaiveDateTime,
    depth: u8,
    budget: &mut usize,
) -> Result<Vec<Source>, String> {
    if is_zip(bytes) {
        if depth >= 2 {
            return Err("Archive nested too deeply".into());
        }
        return read_zip(path, bytes, now, depth, budget);
    }
    let ext = extension(name);
    let text = decode_text(bytes);
    if text.trim().is_empty() {
        return Ok(vec![]);
    }
    if looks_binary(&text) {
        return Err(if ext == "zip" { "Damaged zip archive".into() } else { "Unsupported file format".into() });
    }
    match sniff(&text, &ext) {
        Some(Format::Ics) => Ok(read_ics(name, path, &text, now)),
        Some(Format::Json) => read_json(path, &text, now),
        Some(Format::Csv) => read_csv(name, path, &text, &ext, now),
        Some(Format::Text) => Ok(read_text(name, path, &text, now)),
        None => Err(match ext.as_str() {
            "ics" | "ical" | "icalendar" | "ifb" | "vcs" => "Not a valid calendar file".into(),
            "json" => "Not a Mono backup".into(),
            "zip" => "Damaged zip archive".into(),
            _ => "Unsupported file format".into(),
        }),
    }
}

/// Picks the parser for decoded text.
fn sniff(text: &str, ext: &str) -> Option<Format> {
    let head: String = text.chars().take(8192).collect::<String>().to_ascii_uppercase();
    if ["BEGIN:VCALENDAR", "BEGIN:VEVENT", "BEGIN:VTODO"].iter().any(|m| head.contains(m)) {
        return Some(Format::Ics);
    }
    let first = text.trim_start().chars().next();
    if first == Some('{') || (ext == "json" && first == Some('[')) {
        return Some(Format::Json);
    }
    if ext == "csv" || ext == "tsv" || csv_header_recognised(text) {
        return Some(Format::Csv);
    }
    // Only real task lists become tasks: a dropped .vcf / .html / .log would otherwise turn
    // into thousands of junk tasks.
    let looks_like_markup = head.contains("BEGIN:VCARD") || text.trim_start().starts_with('<');
    match ext {
        "txt" | "text" | "md" | "markdown" | "" if !looks_like_markup => Some(Format::Text),
        _ => None,
    }
}

fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

/// Lower-case extension of the last path component ("" if none).
fn extension(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match base.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// File name without directories and extension ("Takeout/Calendar/Uni.ics" → "Uni").
fn file_stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    let stem = stem.trim();
    if stem.is_empty() {
        "Imported".into()
    } else {
        stem.to_string()
    }
}

/// Control characters (other than whitespace) in more than 1% of the text,
/// or any NUL, mean this is not a text file.
fn looks_binary(text: &str) -> bool {
    let mut total = 0usize;
    let mut bad = 0usize;
    for c in text.chars().take(64 * 1024) {
        total += 1;
        if c == '\0' {
            return true;
        }
        if c.is_control() && !matches!(c, '\n' | '\t' | '\x0c') {
            bad += 1;
        }
    }
    bad * 100 > total
}

// ---------------------------------------------------------------------------
// Text encodings
// ---------------------------------------------------------------------------

/// Decodes a text file: UTF-8 (BOM optional), UTF-16 LE/BE (BOM, or an
/// obvious zero-byte pattern), else Windows-1251 when the high bytes look
/// Cyrillic, else Windows-1252. Line endings are normalised to `\n`.
fn decode_text(bytes: &[u8]) -> String {
    let text = if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        decode_utf16(rest, false)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        decode_utf16(rest, true)
    } else if let Some(big_endian) = utf16_without_bom(bytes) {
        decode_utf16(bytes, big_endian)
    } else {
        decode_charset(bytes, None)
    };
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}

/// Decodes bytes in the named charset (`CHARSET=` of vCalendar values);
/// unknown or missing labels are auto-detected (UTF-8, else 1251 / 1252).
pub(crate) fn decode_charset(bytes: &[u8], label: Option<&str>) -> String {
    let label = label.map(|l| l.trim().to_ascii_lowercase()).unwrap_or_default();
    match label.as_str() {
        "utf-8" | "utf8" => String::from_utf8_lossy(bytes).into_owned(),
        "windows-1251" | "cp1251" | "win-1251" | "x-cp1251" => decode_single_byte(bytes, &CP1251_HIGH),
        "windows-1252" | "cp1252" | "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" | "us-ascii" | "ascii" => {
            decode_single_byte(bytes, &CP1252_HIGH)
        }
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) if looks_cp1251(bytes) => decode_single_byte(bytes, &CP1251_HIGH),
            Err(_) => decode_single_byte(bytes, &CP1252_HIGH),
        },
    }
}

fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|c| if big_endian { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) });
    char::decode_utf16(units).map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

/// UTF-16 without a BOM: mostly-ASCII text has a zero in every other byte.
/// Returns `Some(big_endian)` when that pattern is clear.
fn utf16_without_bom(bytes: &[u8]) -> Option<bool> {
    let sample = &bytes[..bytes.len().min(4096) & !1];
    if sample.len() < 4 {
        return None;
    }
    let pairs = sample.len() / 2;
    let even_zero = sample.iter().step_by(2).filter(|b| **b == 0).count();
    let odd_zero = sample.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if odd_zero * 10 >= pairs * 7 && even_zero * 10 < pairs {
        Some(false)
    } else if even_zero * 10 >= pairs * 7 && odd_zero * 10 < pairs {
        Some(true)
    } else {
        None
    }
}

/// Russian / Ukrainian text in Windows-1251 consists of runs of high bytes
/// (whole words) that rarely touch Latin letters, while Western text has
/// accented letters inside otherwise ASCII words.
fn looks_cp1251(bytes: &[u8]) -> bool {
    let high = |b: u8| b >= 0xC0 || matches!(b, 0xA8 | 0xB8 | 0xAA | 0xBA | 0xAF | 0xBF | 0xB2 | 0xB3 | 0xA5 | 0xB4);
    let mut letters = 0usize;
    let mut in_runs = 0usize;
    let mut mixed = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if !high(b) {
            continue;
        }
        letters += 1;
        let prev = i.checked_sub(1).map(|p| bytes[p]);
        let next = bytes.get(i + 1).copied();
        if prev.is_some_and(high) || next.is_some_and(high) {
            in_runs += 1;
        }
        if prev.is_some_and(|c| c.is_ascii_alphabetic()) || next.is_some_and(|c| c.is_ascii_alphabetic()) {
            mixed += 1;
        }
    }
    letters > 0 && in_runs * 10 >= letters * 6 && mixed * 10 < letters * 3
}

fn decode_single_byte(bytes: &[u8], high: &[char; 128]) -> String {
    bytes.iter().map(|&b| if b < 0x80 { b as char } else { high[(b - 0x80) as usize] }).collect()
}

/// Windows-1251, bytes 0x80..=0xFF.
const CP1251_HIGH: [char; 128] = [
    'Ђ', 'Ѓ', '‚', 'ѓ', '„', '…', '†', '‡', '€', '‰', 'Љ', '‹', 'Њ', 'Ќ', 'Ћ', 'Џ', //
    'ђ', '‘', '’', '“', '”', '•', '–', '—', '\u{98}', '™', 'љ', '›', 'њ', 'ќ', 'ћ', 'џ', //
    '\u{a0}', 'Ў', 'ў', 'Ј', '¤', 'Ґ', '¦', '§', 'Ё', '©', 'Є', '«', '¬', '\u{ad}', '®', 'Ї', //
    '°', '±', 'І', 'і', 'ґ', 'µ', '¶', '·', 'ё', '№', 'є', '»', 'ј', 'Ѕ', 'ѕ', 'ї', //
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П', //
    'Р', 'С', 'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я', //
    'а', 'б', 'в', 'г', 'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п', //
    'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
];

/// Windows-1252, bytes 0x80..=0xFF (0xA0.. is Latin-1).
const CP1252_HIGH: [char; 128] = {
    let mut t = ['\0'; 128];
    let low: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', //
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    let mut i = 0;
    while i < 128 {
        t[i] = if i < 32 {
            low[i]
        } else {
            match char::from_u32(0x80 + i as u32) {
                Some(c) => c,
                None => '\u{fffd}',
            }
        };
        i += 1;
    }
    t
};

// ---------------------------------------------------------------------------
// iCalendar / vCalendar
// ---------------------------------------------------------------------------

fn read_ics(name: &str, path: &str, text: &str, now: NaiveDateTime) -> Vec<Source> {
    // Mono's own full export: one VCALENDAR, the calendar of each event in CATEGORIES.
    // Split it back into one source per calendar.
    if let Some(groups) = split_mono_export(text) {
        return groups
            .into_iter()
            .filter_map(|(cal, ics)| {
                let (_, events, tasks) = crate::ics::parse_ics_at(&ics, now);
                let src = Source { name: cal.unwrap_or_else(|| file_stem(name)), file: path.to_string(), events, tasks, kind: None };
                (!src.events.is_empty() || !src.tasks.is_empty()).then_some(src)
            })
            .collect();
    }
    let (cal_name, events, tasks) = crate::ics::parse_ics_at(text, now);
    vec![Source { name: cal_name.unwrap_or_else(|| file_stem(name)), file: path.to_string(), events, tasks, kind: None }]
}

/// If `text` is a Mono export holding several calendars (PRODID "-//Mono//", events tagged
/// with CATEGORIES:<calendar>), regroup its components into one small VCALENDAR per calendar.
fn split_mono_export(text: &str) -> Option<Vec<(Option<String>, String)>> {
    let head: String = text.chars().take(4096).collect();
    if !head.contains("PRODID:-//Mono//") || head.contains("X-WR-CALNAME") {
        return None;
    }
    // Unfold continuation lines first (RFC 5545 §3.1).
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let l = raw.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&l[1..]);
        } else {
            lines.push(l.to_string());
        }
    }
    let unescape = |v: &str| v.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\\\", "\\");
    let mut groups: Vec<(Option<String>, Vec<String>)> = Vec::new();
    let mut block: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut cat: Option<String> = None;
    for l in lines {
        let up = l.to_ascii_uppercase();
        if up == "BEGIN:VEVENT" || up == "BEGIN:VTODO" {
            depth += 1;
        }
        if depth > 0 {
            if depth == 1 && up.starts_with("CATEGORIES") {
                if let Some((_, v)) = l.split_once(':') {
                    let v = unescape(v.trim());
                    if !v.is_empty() {
                        cat = Some(v);
                    }
                }
            }
            if up.starts_with("BEGIN:") && up != "BEGIN:VEVENT" && up != "BEGIN:VTODO" {
                depth += 1;
            }
            block.push(l.clone());
            if up.starts_with("END:") {
                depth -= 1;
                if depth == 0 {
                    let key = cat.take();
                    match groups.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, b)) => b.append(&mut block),
                        None => groups.push((key, std::mem::take(&mut block))),
                    }
                    block.clear();
                }
            }
        }
    }
    if groups.len() < 2 {
        return None;
    }
    Some(
        groups
            .into_iter()
            .map(|(k, b)| (k, format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR\r\n", b.join("\r\n"))))
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// JSON: Mono backup, Google Tasks
// ---------------------------------------------------------------------------

fn read_json(path: &str, text: &str, now: NaiveDateTime) -> Result<Vec<Source>, String> {
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "Not a valid JSON file".to_string())?;
    if v.get("kind").and_then(|k| k.as_str()) == Some("tasks#taskLists") {
        return Ok(read_google_tasks(path, &v, now));
    }
    if !v.is_object() {
        return Err("Not a Mono backup".into());
    }
    let data = Data::from_value(v).ok_or_else(|| "Not a Mono backup".to_string())?;
    let mut sources: Vec<Source> = data
        .calendars
        .iter()
        // Public holidays are made by Mono itself: never import them as your own events.
        .filter(|c| !crate::holiday_cal::is_holidays(c))
        .map(|c| Source {
            kind: if c.name.trim().is_empty() { c.kind } else { None },
            name: crate::i18n::calendar_name(Lang::En, c),
            file: path.to_string(),
            events: data
                .events
                .iter()
                .filter(|e| e.calendar == c.id)
                .map(|e| sanitize_event(Event { id: 0, calendar: 0, task: None, ..e.clone() }))
                .collect(),
            tasks: vec![],
        })
        .filter(|s| !s.events.is_empty())
        .collect();
    if !data.tasks.is_empty() {
        sources.push(Source {
            name: "Tasks".into(),
            file: path.to_string(),
            events: vec![],
            tasks: data.tasks.iter().map(|t| Task { id: 0, ..t.clone() }).collect(),
            kind: None,
        });
    }
    Ok(sources)
}

/// Backups are trusted for every field except an end before the start.
fn sanitize_event(mut e: Event) -> Event {
    if e.end < e.start {
        let len = if e.all_day { Duration::days(1) } else { Duration::hours(1) };
        e.end = e.start.checked_add_signed(len).unwrap_or(e.start);
    }
    e
}

/// Google Takeout `Tasks.json`: `{"kind":"tasks#taskLists","items":[{"title":…,"items":[task…]}]}`.
fn read_google_tasks(path: &str, v: &serde_json::Value, now: NaiveDateTime) -> Vec<Source> {
    let str_of = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let lists = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    lists
        .iter()
        .map(|list| {
            let tasks = list
                .get("items")
                .and_then(|x| x.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter(|t| t.get("deleted").and_then(|d| d.as_bool()) != Some(true))
                        .filter_map(|t| {
                            let title = str_of(t, "title");
                            if title.is_empty() {
                                return None;
                            }
                            let stamp = |k: &str| parse_iso_datetime(&str_of(t, k));
                            let done = str_of(t, "status") == "completed";
                            let created = stamp("created").or_else(|| stamp("updated")).unwrap_or(now);
                            Some(Task {
                                id: 0,
                                title,
                                notes: str_of(t, "notes"),
                                done,
                                due: stamp("due").map(|d| d.date()),
                                minutes: 60,
                                created,
                                completed_at: done.then(|| stamp("completed").unwrap_or(created)),
                                priority: Priority::None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let name = str_of(list, "title");
            Source { name: if name.is_empty() { "Tasks".into() } else { name }, file: path.to_string(), events: vec![], tasks, kind: None }
        })
        .collect()
}

/// `2026-11-20T10:00:00.000Z` / `2026-11-20` → naive (the zone is dropped).
fn parse_iso_datetime(s: &str) -> Option<NaiveDateTime> {
    let date = NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()?;
    let time = s.get(11..19).and_then(|t| NaiveTime::parse_from_str(t, "%H:%M:%S").ok()).unwrap_or(NaiveTime::MIN);
    Some(date.and_time(time))
}

// ---------------------------------------------------------------------------
// Plain text / Markdown task lists
// ---------------------------------------------------------------------------

fn read_text(name: &str, path: &str, text: &str, now: NaiveDateTime) -> Vec<Source> {
    let tasks = parse_task_list(text, now);
    vec![Source { name: file_stem(name), file: path.to_string(), events: vec![], tasks, kind: None }]
}

/// Every meaningful line of a list becomes a task; headings, rules, tables,
/// code blocks and front matter are skipped.
fn parse_task_list(text: &str, now: NaiveDateTime) -> Vec<Task> {
    let mut tasks = Vec::new();
    let mut fence: Option<&str> = None;
    let mut front_matter = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if let Some(f) = fence {
            if line.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = Some(&line[..3]);
            continue;
        }
        if i == 0 && line == "---" {
            front_matter = true;
            continue;
        }
        if front_matter {
            front_matter = !(line == "---" || line == "...");
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with('|') || line.starts_with("<!--") || is_rule(line) {
            continue;
        }
        let line = line.trim_start_matches(['>', ' ']);
        let (done, body) = strip_list_marker(line);
        let (done, body) = match body.strip_prefix("~~").and_then(|b| b.strip_suffix("~~")) {
            Some(inner) => (true, inner.trim()),
            None => (done, body),
        };
        if body.is_empty() {
            continue;
        }
        tasks.push(text_task(body, done, now));
        if tasks.len() >= MAX_TEXT_TASKS {
            break;
        }
    }
    tasks
}

/// `---`, `***`, `___`, `===` (Markdown rules / setext underlines).
fn is_rule(line: &str) -> bool {
    let s: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    s.len() >= 3 && ['-', '*', '_', '='].iter().any(|m| s.chars().all(|c| c == *m))
}

/// Strips a bullet / number and a checkbox. Returns (done, rest).
fn strip_list_marker(line: &str) -> (bool, &str) {
    let mut s = line;
    for bullet in ["- ", "* ", "+ ", "• ", "◦ ", "▪ ", "‣ ", "– ", "— ", "· "] {
        if let Some(rest) = s.strip_prefix(bullet) {
            s = rest.trim_start();
            break;
        }
    }
    // "1. x", "12) x"
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits) {
        let rest = &s[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            s = r.trim_start();
        }
    }
    for (mark, done) in [
        ("[ ]", false),
        ("[]", false),
        ("[x]", true),
        ("[X]", true),
        ("[✓]", true),
        ("[✔]", true),
        ("☐", false),
        ("☑", true),
        ("☒", true),
        ("✅", true),
        ("✓", true),
        ("✔", true),
    ] {
        if let Some(rest) = s.strip_prefix(mark) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                return (done, rest.trim());
            }
        }
    }
    (false, s.trim())
}

/// A task from one list line, with due date / length / importance taken
/// from quick-add syntax ("Call mom tomorrow 30 min !!").
fn text_task(body: &str, done: bool, now: NaiveDateTime) -> Task {
    let p = crate::parse::parse(body, now.date());
    let title = p.title.trim();
    let title = if title.is_empty() { body.trim() } else { title };
    let length = p.duration_min.or_else(|| match (p.start, p.end) {
        (Some(s), Some(e)) if e > s => u32::try_from((e - s).num_minutes()).ok(),
        _ => None,
    });
    Task {
        id: 0,
        title: title.to_string(),
        notes: String::new(),
        done,
        due: p.date,
        minutes: length.map(|m| m.clamp(5, 24 * 60)).unwrap_or(60),
        created: now,
        completed_at: done.then_some(now),
        priority: p.priority,
    }
}

// ---------------------------------------------------------------------------
// CSV / TSV
// ---------------------------------------------------------------------------

/// Columns Mono understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    StartDate,
    StartTime,
    EndDate,
    EndTime,
    AllDay,
    Notes,
    Location,
    ReminderOn,
    ReminderDate,
    ReminderTime,
    Priority,
    Type,
    Duration,
    DurationUnit,
}

/// Known header names (normalised: lower case, `_`/`-` → space), per field.
/// The flag says whether the names are English (English sheets default to
/// month-first dates, others to day-first).
const HEADERS: &[(Field, bool, &[&str])] = &[
    (Field::Title, true, &["subject", "title", "summary", "name", "event", "event name", "event title", "task", "task name", "content"]),
    (
        Field::Title,
        false,
        &[
            "тема", "название", "заголовок", "событие", "наименование", "задача", "назва", "подія", "завдання", "betreff", "titel",
            "ereignis", "termin", "aufgabe", "objet", "titre", "sujet", "événement", "evenement", "tâche", "asunto", "título",
            "titulo", "evento", "nombre", "tarea", "onderwerp", "naam", "afspraak", "gebeurtenis", "taak",
        ],
    ),
    (Field::StartDate, true, &["start date", "start", "date", "start day", "begin", "begin date", "from", "starts", "start datetime", "start date time", "due", "due date", "when", "day"]),
    (
        Field::StartDate,
        false,
        &[
            "дата начала", "начало", "дата", "дата початку", "початок", "beginnt am", "beginn", "startdatum", "anfangsdatum",
            "datum", "date de début", "date debut", "date de debut", "date début", "début", "debut", "fecha de comienzo",
            "fecha de inicio", "fecha inicio", "fecha", "inicio", "begindatum", "begin datum",
        ],
    ),
    (Field::StartTime, true, &["start time", "time", "begin time", "from time", "starts at"]),
    (
        Field::StartTime,
        false,
        &[
            "время начала", "время", "час початку", "час", "beginnt um", "anfangszeit", "startzeit", "uhrzeit", "zeit",
            "heure de début", "heure de debut", "heure début", "heure", "hora de comienzo", "hora de inicio", "hora inicio", "hora",
            "begintijd", "starttijd", "tijd",
        ],
    ),
    (Field::EndDate, true, &["end date", "end", "finish", "finish date", "ends", "to", "until", "end datetime", "end date time"]),
    (
        Field::EndDate,
        false,
        &[
            "дата завершения", "дата окончания", "конец", "окончание", "дата завершення", "дата закінчення", "кінець", "endet am",
            "ende", "enddatum", "date de fin", "fin", "fecha de finalización", "fecha de finalizacion", "fecha de fin", "fecha fin",
            "einddatum", "eind",
        ],
    ),
    (Field::EndTime, true, &["end time", "finish time", "ends at"]),
    (
        Field::EndTime,
        false,
        &[
            "время завершения", "время окончания", "час завершення", "час закінчення", "endet um", "endzeit", "heure de fin",
            "hora de finalización", "hora de finalizacion", "hora de fin", "hora fin", "eindtijd",
        ],
    ),
    (Field::AllDay, true, &["all day event", "all day", "allday", "all day?", "is all day", "whole day", "all day events"]),
    (
        Field::AllDay,
        false,
        &[
            "целый день", "весь день", "событие на весь день", "цілий день", "ganztägiges ereignis", "ganztägig", "ganztags",
            "journée entière", "journee entiere", "toute la journée", "evento de todo el día", "todo el día", "todo el dia",
            "día completo", "gehele dag", "hele dag", "duurt hele dag",
        ],
    ),
    (Field::Notes, true, &["description", "notes", "note", "details", "comment", "comments", "body"]),
    (
        Field::Notes,
        false,
        &[
            "описание", "заметки", "примечание", "примечания", "комментарий", "опис", "нотатки", "примітка", "коментар",
            "beschreibung", "notizen", "notiz", "anmerkung", "remarques", "descripción", "descripcion", "notas", "beschrijving",
            "notities", "opmerkingen",
        ],
    ),
    (Field::Location, true, &["location", "place", "where", "venue", "address"]),
    (
        Field::Location,
        false,
        &[
            "место", "местоположение", "расположение", "адрес", "місце", "розташування", "місцезнаходження", "ort", "standort",
            "emplacement", "lieu", "ubicación", "ubicacion", "lugar", "locatie", "plaats",
        ],
    ),
    (Field::ReminderOn, true, &["reminder on/off", "reminder", "alarm"]),
    (
        Field::ReminderOn,
        false,
        &[
            "напоминание вкл/выкл", "напоминание", "нагадування увімк/вимк", "нагадування", "erinnerung ein/aus", "erinnerung",
            "rappel actif/inactif", "rappel", "aviso activado/desactivado", "recordatorio activado/desactivado", "aviso",
            "recordatorio", "herinnering aan/uit", "herinnering",
        ],
    ),
    (Field::ReminderDate, true, &["reminder date"]),
    (
        Field::ReminderDate,
        false,
        &["дата напоминания", "дата нагадування", "erinnerung am", "date du rappel", "fecha del aviso", "fecha de aviso", "fecha del recordatorio", "herinneringsdatum"],
    ),
    (Field::ReminderTime, true, &["reminder time"]),
    (
        Field::ReminderTime,
        false,
        &["время напоминания", "час нагадування", "erinnerung um", "heure du rappel", "hora del aviso", "hora de aviso", "hora del recordatorio", "herinneringstijd"],
    ),
    (Field::Priority, true, &["priority", "importance"]),
    (
        Field::Priority,
        false,
        &["важность", "приоритет", "важливість", "пріоритет", "priorität", "wichtigkeit", "priorité", "priorite", "prioridad", "importancia", "prioriteit", "urgentie"],
    ),
    (Field::Type, true, &["type"]),
    (Field::Duration, true, &["duration"]),
    (Field::DurationUnit, true, &["duration unit"]),
];

/// Where each known field sits in a row.
#[derive(Debug, Clone, Default)]
struct Columns {
    idx: Vec<(Field, usize)>,
    /// Every recognised date / title header is English.
    english: bool,
    /// Todoist export (TYPE + CONTENT columns): rows are tasks.
    todoist: bool,
    /// The first row is a header (false for headerless `title,date,time`).
    has_header: bool,
}

impl Columns {
    fn get(&self, f: Field) -> Option<usize> {
        self.idx.iter().find(|(k, _)| *k == f).map(|(_, i)| *i)
    }
    fn has(&self, f: Field) -> bool {
        self.get(f).is_some()
    }
}

fn normalise_header(h: &str) -> String {
    let h = h.trim().trim_matches(['\u{feff}', '"', '\'', '*', ':']).to_lowercase().replace(['_', '-'], " ");
    h.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Maps a header row onto fields. Returns `None` unless it has a title and
/// a start date (or is a Todoist export).
fn map_header(row: &[String]) -> Option<Columns> {
    let mut cols = Columns { english: true, has_header: true, ..Default::default() };
    let names: Vec<String> = row.iter().map(|h| normalise_header(h)).collect();
    for (i, name) in names.iter().enumerate() {
        let hit = HEADERS.iter().find(|(_, _, list)| list.contains(&name.as_str()));
        if let Some((field, english, _)) = hit {
            if cols.has(*field) {
                continue; // first column of a kind wins
            }
            cols.idx.push((*field, i));
            if !english && matches!(field, Field::Title | Field::StartDate | Field::StartTime | Field::EndDate) {
                cols.english = false;
            }
        }
    }
    cols.todoist = names.iter().any(|n| n == "type") && names.iter().any(|n| n == "content");
    (cols.has(Field::Title) && (cols.has(Field::StartDate) || cols.todoist)).then_some(cols)
}

/// Whether the first line of `text` is a CSV header Mono knows.
fn csv_header_recognised(text: &str) -> bool {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let delim = detect_delimiter(first, "");
    let rows = parse_csv(first, delim);
    rows.first().is_some_and(|r| r.len() >= 2 && map_header(r).is_some())
}

/// The most frequent of `,` `;` `\t` outside quotes on the first line.
fn detect_delimiter(text: &str, ext: &str) -> char {
    let mut counts = [(',', 0usize), (';', 0), ('\t', 0)];
    let mut in_quotes = false;
    for c in text.chars() {
        match c {
            '"' => in_quotes = !in_quotes,
            '\n' if !in_quotes => break,
            _ if !in_quotes => {
                for (d, n) in counts.iter_mut() {
                    if *d == c {
                        *n += 1;
                    }
                }
            }
            _ => {}
        }
    }
    if ext == "tsv" && counts[2].1 > 0 {
        return '\t';
    }
    // Ties go to the later (rarer in text) separator.
    counts.iter().rev().max_by_key(|(_, n)| *n).filter(|(_, n)| *n > 0).map(|(d, _)| *d).unwrap_or(if ext == "tsv" { '\t' } else { ',' })
}

/// RFC 4180 records, leniently: quoted fields with `""` escapes and
/// embedded newlines; a stray quote inside an unquoted field is literal;
/// rows with only empty fields are dropped.
fn parse_csv(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    let push_row = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| {
        if row.iter().any(|f| !f.trim().is_empty()) {
            rows.push(std::mem::take(row));
        } else {
            row.clear();
        }
    };
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.trim().is_empty() {
            field.clear();
            in_quotes = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            push_row(&mut row, &mut rows);
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        push_row(&mut row, &mut rows);
    }
    rows
}

fn read_csv(name: &str, path: &str, text: &str, ext: &str, now: NaiveDateTime) -> Result<Vec<Source>, String> {
    let mut body = text.trim_start_matches('\u{feff}');
    // Excel's "sep=;" hint line.
    let mut delim = None;
    if let Some(rest) = body.strip_prefix("sep=") {
        let mut it = rest.chars();
        delim = it.next();
        body = rest.split_once('\n').map(|(_, r)| r).unwrap_or("");
    }
    let delim = delim.unwrap_or_else(|| detect_delimiter(body, ext));
    let rows = parse_csv(body, delim);
    let Some(first) = rows.first() else {
        return Ok(vec![]);
    };
    let cols = match map_header(first) {
        Some(c) => c,
        None if headerless_minimal(first) => Columns {
            idx: vec![(Field::Title, 0), (Field::StartDate, 1), (Field::StartTime, 2)],
            english: true,
            todoist: false,
            has_header: false,
        },
        None => return Err("Unrecognised CSV columns".into()),
    };
    let data_rows = if cols.has_header { &rows[1..] } else { &rows[..] };
    let source = |events, tasks| Source { name: file_stem(name), file: path.to_string(), events, tasks, kind: None };
    if cols.todoist {
        let tasks = data_rows.iter().filter_map(|r| todoist_task(r, &cols, now)).collect();
        return Ok(vec![source(vec![], tasks)]);
    }
    let day_first = decide_day_first(data_rows, &cols);
    let events = data_rows.iter().filter_map(|r| csv_event(r, &cols, day_first, now)).collect();
    Ok(vec![source(events, vec![])])
}

/// `Dentist,2026-11-20,14:00` without a header: second cell is a date.
fn headerless_minimal(row: &[String]) -> bool {
    row.len() >= 2
        && !row[0].trim().is_empty()
        && (parse_date_cell(&row[1], false).is_some() || parse_date_cell(&row[1], true).is_some())
}

fn cell<'a>(row: &'a [String], cols: &Columns, f: Field) -> &'a str {
    cols.get(f).and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("")
}

/// Day-first when a value > 12 sits in the first position of a slashed date
/// anywhere in the date columns; month-first when one sits in the second;
/// otherwise day-first for non-English headers.
fn decide_day_first(rows: &[Vec<String>], cols: &Columns) -> bool {
    let mut first_big = false;
    let mut second_big = false;
    for row in rows {
        for f in [Field::StartDate, Field::EndDate, Field::ReminderDate] {
            let (date, _) = split_date_time(cell(row, cols, f));
            if let Some((a, b, _, sep)) = numeric_date_parts(date) {
                if sep != '.' && a.len() <= 2 {
                    first_big |= a.parse::<u32>().is_ok_and(|n| n > 12);
                    second_big |= b.parse::<u32>().is_ok_and(|n| n > 12);
                }
            }
        }
        if first_big {
            return true;
        }
    }
    if second_big {
        return false;
    }
    !cols.english
}

/// Splits `2026-11-20T10:00`, `11/20/2026 1:00 PM` into date and time parts.
fn split_date_time(s: &str) -> (&str, &str) {
    let s = s.trim();
    if let Some(i) = s.find('T') {
        if i >= 8 && s[..i].bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            return (&s[..i], s[i + 1..].trim_end_matches('Z'));
        }
    }
    match s.split_once(char::is_whitespace) {
        Some((d, t)) if numeric_date_parts(d).is_some() => (d, t.trim()),
        _ => (s, ""),
    }
}

/// `a?b?c` with `?` one of `-` `/` `.` and all parts numeric.
fn numeric_date_parts(s: &str) -> Option<(&str, &str, &str, char)> {
    let sep = s.chars().find(|c| matches!(c, '-' | '/' | '.'))?;
    let mut it = s.trim_end_matches('.').split(sep);
    let (a, b, c) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || [a, b, c].iter().any(|p| p.is_empty() || p.len() > 4 || !p.bytes().all(|x| x.is_ascii_digit())) {
        return None;
    }
    Some((a, b, c, sep))
}

/// Parses the date part of a cell: `2026-11-20`, `11/20/2026`, `20/11/26`,
/// `20.11.2026`; dotted dates are always day-first.
fn parse_date_cell(s: &str, day_first: bool) -> Option<NaiveDate> {
    let (date, _) = split_date_time(s);
    let (a, b, c, sep) = numeric_date_parts(date)?;
    let n = |p: &str| p.parse::<u32>().ok();
    if a.len() == 4 {
        return NaiveDate::from_ymd_opt(n(a)? as i32, n(b)?, n(c)?);
    }
    let year = match c.len() {
        4 => n(c)? as i32,
        2 => {
            let y = n(c)? as i32;
            if y < 70 {
                2000 + y
            } else {
                1900 + y
            }
        }
        _ => return None,
    };
    let (day, month) = if sep == '.' || day_first { (n(a)?, n(b)?) } else { (n(b)?, n(a)?) };
    NaiveDate::from_ymd_opt(year, month, day)
}

/// `13:00`, `13:00:00`, `1:00 PM`, `1 PM`, `1pm`, `13.00`, `9:30 a.m.`.
fn parse_clock(s: &str) -> Option<NaiveTime> {
    let s = s.trim().to_lowercase().replace('.', ":").replace(' ', "");
    if s.is_empty() {
        return None;
    }
    let s = s.trim_end_matches(':');
    let (body, pm) = if let Some(b) = s.strip_suffix("pm").or_else(|| s.strip_suffix("p:m")) {
        (b, Some(true))
    } else if let Some(b) = s.strip_suffix("am").or_else(|| s.strip_suffix("a:m")) {
        (b, Some(false))
    } else {
        (s, None)
    };
    let body = body.trim_end_matches(':');
    let mut parts = body.split(':');
    let mut num = |max: u32| -> Option<Option<u32>> {
        match parts.next() {
            None => Some(None),
            Some(p) if !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()) => {
                p.parse::<u32>().ok().filter(|v| *v <= max).map(Some)
            }
            Some(_) => None,
        }
    };
    let mut h = num(23)??;
    let m = num(59)?.unwrap_or(0);
    let sec = num(59)?.unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    match pm {
        Some(true) if (1..=11).contains(&h) => h += 12,
        Some(false) if h == 12 => h = 0,
        Some(_) if h == 0 || h > 12 => return None,
        _ => {}
    }
    NaiveTime::from_hms_opt(h, m, sec)
}

/// Yes in the languages Outlook / Excel export in.
fn truthy(s: &str) -> bool {
    matches!(
        s.trim().to_lowercase().as_str(),
        "true" | "yes" | "y" | "1" | "x" | "on" | "✓" | "✔" | "да" | "истина" | "вкл" | "так" | "істина" | "увімк" | "ja" | "wahr" | "ein"
            | "oui" | "vrai" | "actif" | "sí" | "si" | "verdadero" | "activado" | "waar" | "aan"
    )
}

/// Outlook-style importance words.
fn priority_word(s: &str) -> Priority {
    match s.trim().to_lowercase().as_str() {
        "high" | "hoch" | "высокая" | "высокий" | "висока" | "високий" | "haute" | "élevée" | "elevee" | "alta" | "hoog" | "urgent" => {
            Priority::High
        }
        "medium" | "mittel" | "средняя" | "средний" | "середня" | "середній" | "moyenne" | "media" | "gemiddeld" => Priority::Medium,
        "low" | "niedrig" | "низкая" | "низкий" | "низька" | "низький" | "basse" | "faible" | "baja" | "laag" => Priority::Low,
        _ => Priority::None,
    }
}

/// One CSV row as an event (None when it has no title or no usable date).
fn csv_event(row: &[String], cols: &Columns, day_first: bool, now: NaiveDateTime) -> Option<Event> {
    let title = cell(row, cols, Field::Title);
    if title.is_empty() {
        return None;
    }
    let start_cell = cell(row, cols, Field::StartDate);
    let date = parse_date_cell(start_cell, day_first).or_else(|| loose_date(start_cell, now))?;
    let start_time = parse_clock(cell(row, cols, Field::StartTime)).or_else(|| parse_clock(split_date_time(start_cell).1));
    let end_cell = cell(row, cols, Field::EndDate);
    let end_date = parse_date_cell(end_cell, day_first);
    let end_time = parse_clock(cell(row, cols, Field::EndTime)).or_else(|| parse_clock(split_date_time(end_cell).1));
    let flag = cell(row, cols, Field::AllDay);
    let all_day = (!flag.is_empty() && truthy(flag)) || start_time.is_none();

    let midnight = NaiveTime::MIN;
    let (start, end) = if all_day {
        let start = date.and_time(midnight);
        let end = match (end_date, end_time) {
            // Outlook: exclusive end at midnight of the next day.
            (Some(d), Some(t)) if t == midnight && d > date => d.and_time(midnight),
            // Google & co.: the inclusive last day.
            (Some(d), _) => (d + Duration::days(1)).and_time(midnight),
            (None, _) => start + Duration::days(1),
        };
        (start, if end <= start { start + Duration::days(1) } else { end })
    } else {
        let start = date.and_time(start_time.unwrap_or(midnight));
        let end = match (end_date, end_time) {
            (Some(d), Some(t)) => d.and_time(t),
            // Only an end time: overnight events end the next day.
            (None, Some(t)) if t <= start.time() => (date + Duration::days(1)).and_time(t),
            (None, Some(t)) => date.and_time(t),
            (Some(d), None) => d.and_time(start.time()),
            (None, None) => start + Duration::hours(1),
        };
        (start, if end <= start { start + Duration::hours(1) } else { end })
    };

    let reminder = if cols.has(Field::ReminderOn) && truthy(cell(row, cols, Field::ReminderOn)) {
        let rd = parse_date_cell(cell(row, cols, Field::ReminderDate), day_first).unwrap_or(date);
        parse_clock(cell(row, cols, Field::ReminderTime))
            .map(|t| start.signed_duration_since(rd.and_time(t)).num_minutes())
            .filter(|m| (0..=4 * 7 * 24 * 60).contains(m))
            .map(|m| m as u32)
    } else {
        None
    };

    Some(Event {
        id: 0,
        title: title.to_string(),
        notes: cell(row, cols, Field::Notes).to_string(),
        location: cell(row, cols, Field::Location).to_string(),
        start,
        end,
        all_day,
        calendar: 0,
        repeat: Default::default(),
        repeat_until: None,
        exdates: vec![],
        task: None,
        priority: priority_word(cell(row, cols, Field::Priority)),
        reminder,
        more_reminders: vec![],
        day_reminders: vec![],
    })
}

/// A non-numeric date such as "Nov 20 2026" or "tomorrow", via the
/// quick-add parser. Only used when the numeric formats fail.
fn loose_date(s: &str, now: NaiveDateTime) -> Option<NaiveDate> {
    let s = s.trim();
    if s.is_empty() || s.len() > 64 {
        return None;
    }
    crate::parse::parse(s, now.date()).date
}

/// One row of a Todoist export (`TYPE,CONTENT,DESCRIPTION,PRIORITY,…,DATE,…`).
fn todoist_task(row: &[String], cols: &Columns, now: NaiveDateTime) -> Option<Task> {
    if !cell(row, cols, Field::Type).eq_ignore_ascii_case("task") {
        return None; // sections, notes, meta rows
    }
    // "* x" marks an uncompletable task.
    let title = cell(row, cols, Field::Title).trim_start_matches("* ").trim();
    if title.is_empty() {
        return None;
    }
    let date = cell(row, cols, Field::StartDate);
    let due = parse_date_cell(date, false).or_else(|| loose_date(date, now));
    let unit_minutes = match cell(row, cols, Field::DurationUnit).to_lowercase().as_str() {
        "day" | "days" => 24 * 60,
        "hour" | "hours" => 60,
        _ => 1,
    };
    let minutes = cell(row, cols, Field::Duration)
        .parse::<u32>()
        .ok()
        .filter(|m| *m > 0)
        .map(|m| m.saturating_mul(unit_minutes).clamp(5, 24 * 60))
        .unwrap_or(60);
    let priority = match cell(row, cols, Field::Priority) {
        "4" => Priority::High,
        "3" => Priority::Medium,
        "2" => Priority::Low,
        _ => Priority::None,
    };
    Some(Task {
        id: 0,
        title: title.to_string(),
        notes: cell(row, cols, Field::Notes).to_string(),
        done: false,
        due,
        minutes,
        created: now.with_nanosecond(0).unwrap_or(now),
        completed_at: None,
        priority,
    })
}

// ---------------------------------------------------------------------------
// ZIP
// ---------------------------------------------------------------------------

/// One file inside an archive.
#[derive(Debug, Clone)]
struct ZipEntry {
    name: String,
    method: u16,
    flags: u16,
    compressed: usize,
    size: usize,
    /// Offset of the local file header.
    local: usize,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn read_zip(path: &str, bytes: &[u8], now: NaiveDateTime, depth: u8, budget: &mut usize) -> Result<Vec<Source>, String> {
    let entries = central_directory(bytes).unwrap_or_else(|| scan_local_headers(bytes));
    if entries.is_empty() {
        return if bytes.starts_with(b"PK\x05\x06") { Ok(vec![]) } else { Err("Damaged zip archive".into()) };
    }
    let mut sources = Vec::new();
    let mut failed = false;
    for entry in entries.iter().take(MAX_ZIP_ENTRIES) {
        let name = entry.name.replace('\\', "/");
        if !wanted_zip_entry(&name, depth) {
            continue;
        }
        let Some(data) = inflate_entry(bytes, entry, budget) else {
            failed = true;
            continue;
        };
        // Text files inside archives only count when they are calendars;
        // a README is not a task list.
        let ext = extension(&name);
        if matches!(ext.as_str(), "txt" | "md" | "markdown" | "") && sniff(&decode_text(&data), &ext) != Some(Format::Ics) {
            continue;
        }
        let inner_path = if depth == 0 { name.clone() } else { format!("{path}/{name}") };
        match read_any(&name, &inner_path, &data, now, depth + 1, budget) {
            Ok(found) => sources.extend(found),
            Err(_) => failed = true,
        }
    }
    if sources.is_empty() && failed {
        return Err("Could not read the zip archive".into());
    }
    Ok(sources)
}

/// Directories, macOS metadata, dot files and unsupported types are skipped.
fn wanted_zip_entry(name: &str, depth: u8) -> bool {
    if name.ends_with('/') || name.split('/').any(|part| part.starts_with('.') || part == "__MACOSX") {
        return false;
    }
    match extension(name).as_str() {
        "ics" | "ical" | "icalendar" | "ifb" | "vcs" | "csv" | "tsv" | "json" | "txt" | "md" | "markdown" => true,
        "zip" => depth == 0,
        _ => false,
    }
}

/// Entries listed in the central directory (None if it is missing or damaged).
fn central_directory(b: &[u8]) -> Option<Vec<ZipEntry>> {
    // End of central directory: 22 bytes + up to 64 KiB of comment.
    let min = b.len().saturating_sub(22 + 65_535);
    let eocd = (min..=b.len().saturating_sub(22)).rev().find(|&i| b.get(i..i + 4) == Some(b"PK\x05\x06"))?;
    let count = u16_at(b, eocd + 10)? as usize;
    let mut at = u32_at(b, eocd + 16)?;
    let mut entries = Vec::with_capacity(count.min(MAX_ZIP_ENTRIES));
    for _ in 0..count.min(MAX_ZIP_ENTRIES) {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return None;
        }
        let name_len = u16_at(b, at + 28)? as usize;
        let extra_len = u16_at(b, at + 30)? as usize;
        let comment_len = u16_at(b, at + 32)? as usize;
        let name = b.get(at + 46..at + 46 + name_len)?;
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(name).into_owned(),
            flags: u16_at(b, at + 8)?,
            method: u16_at(b, at + 10)?,
            compressed: u32_at(b, at + 20)?,
            size: u32_at(b, at + 24)?,
            local: u32_at(b, at + 42)?,
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Some(entries)
}

/// Fallback for archives without a (readable) central directory, e.g.
/// truncated downloads: walk the local file headers.
fn scan_local_headers(b: &[u8]) -> Vec<ZipEntry> {
    let mut entries = Vec::new();
    let mut i = 0;
    while entries.len() < MAX_ZIP_ENTRIES {
        let Some(pos) = b.get(i..).and_then(|rest| rest.windows(4).position(|w| w == b"PK\x03\x04")) else {
            break;
        };
        let at = i + pos;
        let header = || -> Option<ZipEntry> {
            let name_len = u16_at(b, at + 26)? as usize;
            Some(ZipEntry {
                name: String::from_utf8_lossy(b.get(at + 30..at + 30 + name_len)?).into_owned(),
                flags: u16_at(b, at + 6)?,
                method: u16_at(b, at + 8)?,
                compressed: u32_at(b, at + 18)?,
                size: u32_at(b, at + 22)?,
                local: at,
            })
        };
        if let Some(e) = header() {
            entries.push(e);
        }
        i = at + 4;
    }
    entries
}

/// The uncompressed bytes of an entry, within the remaining `budget`.
fn inflate_entry(b: &[u8], e: &ZipEntry, budget: &mut usize) -> Option<Vec<u8>> {
    if e.flags & 1 != 0 {
        return None; // encrypted
    }
    if b.get(e.local..e.local + 4) != Some(b"PK\x03\x04") {
        return None;
    }
    let name_len = u16_at(b, e.local + 26)? as usize;
    let extra_len = u16_at(b, e.local + 28)? as usize;
    let start = e.local + 30 + name_len + extra_len;
    // Sizes may be missing (data descriptor) or wrong: deflate finds its own
    // end, so give it everything up to the end of the file then.
    if e.compressed == 0 && e.size == 0 && e.method == 0 {
        return Some(Vec::new()); // an empty file
    }
    let raw = match b.get(start..start.checked_add(e.compressed)?) {
        Some(r) if e.compressed > 0 => r,
        _ if e.method == 8 => b.get(start..)?,
        _ => return None,
    };
    let out = match e.method {
        0 => {
            if raw.len() > *budget || (e.size != 0 && raw.len() != e.size) {
                return None;
            }
            raw.to_vec()
        }
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, *budget).ok()?,
        _ => return None,
    };
    *budget = budget.saturating_sub(out.len());
    Some(out)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Repeat;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
    }

    fn dt(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_hms_opt(h, min, 0).expect("valid time")
    }

    /// Sunday, like the quick-add parser's tests.
    fn now() -> NaiveDateTime {
        dt(2026, 11, 15, 12, 0)
    }

    fn read(name: &str, bytes: &[u8]) -> Vec<Source> {
        read_file(name, bytes, now()).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn one(name: &str, bytes: &[u8]) -> Source {
        let mut v = read(name, bytes);
        assert_eq!(v.len(), 1, "{name}: {v:?}");
        v.remove(0)
    }

    fn titles(src: &Source) -> Vec<&str> {
        src.events.iter().map(|e| e.title.as_str()).collect()
    }

    fn task_titles(src: &Source) -> Vec<&str> {
        src.tasks.iter().map(|t| t.title.as_str()).collect()
    }

    fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
        let mut out = if big_endian { vec![0xFE, 0xFF] } else { vec![0xFF, 0xFE] };
        for u in text.encode_utf16() {
            out.extend(if big_endian { u.to_be_bytes() } else { u.to_le_bytes() });
        }
        out
    }

    /// Encodes text as Windows-1251 / 1252 (only the characters the tests use).
    fn single_byte(text: &str, table: &[char; 128]) -> Vec<u8> {
        text.chars()
            .map(|c| {
                if (c as u32) < 0x80 {
                    c as u8
                } else {
                    0x80 + table.iter().position(|t| *t == c).expect("encodable") as u8
                }
            })
            .collect()
    }

    /// A minimal zip writer: (name, data, deflate?).
    fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in files {
            let body = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            out.extend(b"PK\x03\x04");
            out.extend(20u16.to_le_bytes()); // version
            out.extend(0u16.to_le_bytes()); // flags
            out.extend(method.to_le_bytes());
            out.extend([0u8; 8]); // time, date, crc (not checked)
            out.extend((body.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(&body);

            central.extend(b"PK\x01\x02");
            central.extend(20u16.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(0u16.to_le_bytes());
            central.extend(method.to_le_bytes());
            central.extend([0u8; 8]);
            central.extend((body.len() as u32).to_le_bytes());
            central.extend((data.len() as u32).to_le_bytes());
            central.extend((name.len() as u16).to_le_bytes());
            central.extend([0u8; 12]); // extra, comment, disk, attrs
            central.extend(offset.to_le_bytes());
            central.extend(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend(&central);
        out.extend(b"PK\x05\x06");
        out.extend([0u8; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend(cd_offset.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    fn ics(name: Option<&str>, body: &str) -> String {
        let name = name.map(|n| format!("X-WR-CALNAME:{n}\r\n")).unwrap_or_default();
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{name}{body}END:VCALENDAR\r\n")
    }

    fn vevent(title: &str, start: &str) -> String {
        format!("BEGIN:VEVENT\r\nDTSTART:{start}\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n")
    }

    // --- detection & errors ------------------------------------------------

    #[test]
    fn ics_by_content_and_name() {
        let text = ics(Some("Uni schedule"), &vevent("Lecture", "20261120T100000"));
        let src = one("export.ics", text.as_bytes());
        assert_eq!(src.name, "Uni schedule");
        assert_eq!(src.file, "export.ics");
        assert_eq!(titles(&src), vec!["Lecture"]);
        assert_eq!((src.events[0].id, src.events[0].calendar), (0, 0));

        // No X-WR-CALNAME: the file stem; content wins over a misleading extension.
        let text = ics(None, &vevent("Lecture", "20261120T100000"));
        for name in ["Uni.ics", "Uni.ical", "Uni.icalendar", "Uni.ifb", "Uni.txt", "Uni.csv", "Uni"] {
            let src = one(name, text.as_bytes());
            assert_eq!(src.name, "Uni", "{name}");
            assert_eq!(src.events.len(), 1, "{name}");
        }
        // A VTODO-only file gives tasks.
        let src = one("todo.ics", ics(None, "BEGIN:VTODO\r\nSUMMARY:Thing\r\nEND:VTODO\r\n").as_bytes());
        assert_eq!(task_titles(&src), vec!["Thing"]);
    }

    #[test]
    fn empty_and_invalid_files() {
        assert_eq!(read("empty.ics", b""), vec![]);
        assert_eq!(read("blank.txt", b"  \n\n\t\r\n"), vec![]);
        assert_eq!(read("bom.csv", b"\xEF\xBB\xBF"), vec![]);
        assert_eq!(read("cal.ics", ics(Some("Empty"), "").as_bytes()), vec![], "valid but empty");
        assert_eq!(read("headers.md", b"# Title\n\n## Sub\n---\n"), vec![]);
        assert_eq!(read("only-header.csv", b"Subject,Start Date\n"), vec![]);
        assert_eq!(read("empty.zip", &zip(&[])), vec![]);
        assert_eq!(read("photos.zip", &zip(&[("a.jpg", b"\xFF\xD8", false)])), vec![]);
        assert_eq!(read("blank.zip", &zip(&[("empty.ics", b"", false)])), vec![]);
        assert_eq!(read("backup.json", b"{}"), vec![]);

        let err = |name: &str, bytes: &[u8]| read_file(name, bytes, now()).expect_err(name);
        assert_eq!(err("cal.ics", b"hello world"), "Not a valid calendar file");
        assert_eq!(err("cal.vcs", b"just text"), "Not a valid calendar file");
        assert_eq!(err("backup.json", b"{ not json"), "Not a valid JSON file");
        assert_eq!(err("list.json", b"[1, 2]"), "Not a Mono backup");
        assert_eq!(err("data.json", b"just text"), "Not a Mono backup");
        assert_eq!(err("backup.json", br#"{"events": 5}"#), "Not a Mono backup");
        assert_eq!(err("x.csv", b"foo,bar\n1,2\n"), "Unrecognised CSV columns");
        assert_eq!(err("image.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0"), "Unsupported file format");
        assert_eq!(err("broken.zip", b"PK\x03\x04\x14"), "Damaged zip archive");
    }

    #[test]
    fn accept_lists_every_extension() {
        for ext in ["ics", "ical", "icalendar", "ifb", "vcs", "csv", "tsv", "zip", "json", "txt", "md", "markdown"] {
            assert!(ACCEPT.split(',').any(|a| a == format!(".{ext}")), "{ext}");
        }
    }

    // --- encodings -----------------------------------------------------------

    #[test]
    fn text_encodings() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFa\r\nb\rc"), "a\nb\nc");
        assert_eq!(decode_text(&utf16("Привет\r\nмир", false)), "Привет\nмир");
        assert_eq!(decode_text(&utf16("Grüße", true)), "Grüße");
        // UTF-16 LE without a BOM.
        let no_bom: Vec<u8> = "Subject,Start Date".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(decode_text(&no_bom), "Subject,Start Date");
        let ru = single_byte("Встреча в офисе, Ёлка; Київ — їжа", &CP1251_HIGH);
        assert_eq!(decode_text(&ru), "Встреча в офисе, Ёлка; Київ — їжа");
        let fr = single_byte("Réunion à côté – café “noir” €", &CP1252_HIGH);
        assert_eq!(decode_text(&fr), "Réunion à côté – café “noir” €");
        let de = single_byte("Größe Übung", &CP1252_HIGH);
        assert_eq!(decode_text(&de), "Größe Übung");
        let fr = single_byte("Rendez-vous à 10h", &CP1252_HIGH);
        assert_eq!(decode_text(&fr), "Rendez-vous à 10h");
        let ru = single_byte("Тема,Дата\nОбед,20.11.2026", &CP1251_HIGH);
        assert_eq!(decode_text(&ru), "Тема,Дата\nОбед,20.11.2026");
        assert_eq!(decode_charset(&[0xC4, 0xE0], Some("windows-1251")), "Да");
        assert_eq!(decode_charset(&[0xC4, 0xE0], Some("ISO-8859-1")), "Äà");
        assert_eq!(decode_charset("ж".as_bytes(), Some("bogus")), "ж");
        // Odd UTF-16 lengths and lone surrogates do not panic.
        let _ = decode_text(&[0xFF, 0xFE, 0x00, 0xD8, 0x41]);
        let _ = decode_text(&[0xFE, 0xFF, 0xDC]);
    }

    // --- CSV -------------------------------------------------------------------

    const GOOGLE_CSV: &str = "Subject,Start Date,Start Time,End Date,End Time,All Day Event,Description,Location,Private\r\n\
Final exam,05/12/20,07:10:00 PM,05/12/20,10:00:00 PM,False,\"Two essay questions, one \"\"long\"\"\nBring pens\",\"Columbia, Schermerhorn 614\",True\r\n\
Conference,11/20/2026,,11/22/2026,,True,,,False\r\n\
Lunch,11/21/2026,12 PM,,,False,,,\r\n\
Early,11/23/2026,12:30 AM,11/23/2026,1:15 AM,False,,,\r\n\
,11/24/2026,10:00 AM,,,False,no title,,\r\n\
No date,,10:00 AM,,,False,,,\r\n";

    #[test]
    fn google_calendar_csv() {
        let src = one("Google.csv", GOOGLE_CSV.as_bytes());
        assert_eq!(src.name, "Google");
        assert_eq!(titles(&src), vec!["Final exam", "Conference", "Lunch", "Early"]);
        let exam = &src.events[0];
        assert_eq!(exam.start, dt(2020, 5, 12, 19, 10), "2-digit year, PM");
        assert_eq!(exam.end, dt(2020, 5, 12, 22, 0));
        assert_eq!(exam.notes, "Two essay questions, one \"long\"\nBring pens");
        assert_eq!(exam.location, "Columbia, Schermerhorn 614");
        assert!(!exam.all_day);
        let conf = &src.events[1];
        assert!(conf.all_day);
        assert_eq!(conf.start, dt(2026, 11, 20, 0, 0));
        assert_eq!(conf.end, dt(2026, 11, 23, 0, 0), "inclusive end date -> exclusive");
        let lunch = &src.events[2];
        assert_eq!((lunch.start, lunch.end), (dt(2026, 11, 21, 12, 0), dt(2026, 11, 21, 13, 0)), "missing end -> +1h");
        assert_eq!(src.events[3].start, dt(2026, 11, 23, 0, 30), "12:30 AM");
        assert_eq!(src.events[3].end, dt(2026, 11, 23, 1, 15));
    }

    #[test]
    fn outlook_english_csv() {
        let csv = "\"Subject\",\"Start Date\",\"Start Time\",\"End Date\",\"End Time\",\"All day event\",\"Reminder on/off\",\"Reminder Date\",\"Reminder Time\",\"Meeting Organizer\",\"Required Attendees\",\"Categories\",\"Description\",\"Location\",\"Priority\",\"Private\",\"Sensitivity\",\"Show time as\"\r\n\
\"Budget review\",\"11/24/2026\",\"2:00:00 PM\",\"11/24/2026\",\"3:30:00 PM\",\"False\",\"True\",\"11/24/2026\",\"1:45:00 PM\",\"Anna\",\"\",\"Work\",\"Bring Q3 numbers\r\nand the deck\",\"Room 4\",\"High\",\"False\",\"Normal\",\"2\"\r\n\
\"Holiday\",\"12/25/2026\",\"12:00:00 AM\",\"12/26/2026\",\"12:00:00 AM\",\"True\",\"False\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"Normal\",\"False\",\"Normal\",\"3\"\r\n\
\"Trip\",\"12/28/2026\",\"12:00:00 AM\",\"12/31/2026\",\"12:00:00 AM\",\"True\",\"True\",\"12/27/2026\",\"6:00:00 PM\",\"\",\"\",\"\",\"\",\"\",\"Low\",\"False\",\"Normal\",\"3\"\r\n";
        let src = one("Calendar.CSV", csv.as_bytes());
        let review = &src.events[0];
        assert_eq!((review.start, review.end), (dt(2026, 11, 24, 14, 0), dt(2026, 11, 24, 15, 30)));
        assert_eq!(review.reminder, Some(15));
        assert_eq!(review.priority, Priority::High);
        assert_eq!(review.notes, "Bring Q3 numbers\nand the deck");
        assert_eq!(review.location, "Room 4");
        let holiday = &src.events[1];
        assert!(holiday.all_day);
        assert_eq!((holiday.start, holiday.end), (dt(2026, 12, 25, 0, 0), dt(2026, 12, 26, 0, 0)), "exclusive midnight end kept");
        assert_eq!(holiday.reminder, None);
        assert_eq!(holiday.priority, Priority::None, "Normal");
        let trip = &src.events[2];
        assert_eq!(trip.end, dt(2026, 12, 31, 0, 0));
        assert_eq!(trip.reminder, Some(6 * 60));
        assert_eq!(trip.priority, Priority::Low);
    }

    #[test]
    fn russian_outlook_csv_in_windows_1251() {
        let csv = "\"Тема\";\"Дата начала\";\"Время начала\";\"Дата завершения\";\"Время завершения\";\"Целый день\";\"Напоминание вкл/выкл\";\"Дата напоминания\";\"Время напоминания\";\"Описание\";\"Место\";\"Важность\"\r\n\
\"Встреча с клиентом\";\"03.12.2026\";\"10:00:00\";\"03.12.2026\";\"11:30:00\";\"Ложь\";\"Истина\";\"03.12.2026\";\"9:50:00\";\"Обсудить договор; сроки\";\"Офис, 5 этаж\";\"Высокая\"\r\n\
\"Отпуск\";\"05.01.2027\";\"0:00:00\";\"10.01.2027\";\"0:00:00\";\"Истина\";\"Ложь\";\"\";\"\";\"\";\"\";\"Обычная\"\r\n";
        let bytes = single_byte(csv, &CP1251_HIGH);
        let src = one("Календарь.csv", &bytes);
        assert_eq!(src.name, "Календарь");
        assert_eq!(titles(&src), vec!["Встреча с клиентом", "Отпуск"]);
        let meet = &src.events[0];
        assert_eq!((meet.start, meet.end), (dt(2026, 12, 3, 10, 0), dt(2026, 12, 3, 11, 30)));
        assert_eq!(meet.notes, "Обсудить договор; сроки");
        assert_eq!(meet.location, "Офис, 5 этаж");
        assert_eq!(meet.reminder, Some(10));
        assert_eq!(meet.priority, Priority::High);
        let off = &src.events[1];
        assert!(off.all_day);
        assert_eq!((off.start, off.end), (dt(2027, 1, 5, 0, 0), dt(2027, 1, 10, 0, 0)));

        // The same file saved by Excel as UTF-16 ("Unicode text", tabs).
        let tsv = csv.replace("\";\"", "\"\t\"");
        let src = one("Календарь.txt", &utf16(&tsv, false));
        assert_eq!(titles(&src), vec!["Встреча с клиентом", "Отпуск"]);
    }

    #[test]
    fn other_languages_map_their_headers() {
        let cases = [
            ("Betreff;Beginnt am;Beginnt um;Endet am;Endet um;Ganztägiges Ereignis;Beschreibung;Ort\nZahnarzt;04.12.2026;08:15:00;04.12.2026;09:00:00;Falsch;Kontrolle;Praxis\n", "Zahnarzt"),
            ("Objet,Début,Heure de début,Fin,Heure de fin,Journée entière,Description,Emplacement\nDentiste,04/12/2026,08:15:00,04/12/2026,09:00:00,Faux,Contrôle,Cabinet\n", "Dentiste"),
            ("Asunto,Fecha de comienzo,Hora de comienzo,Fecha de finalización,Hora de finalización,Todo el día,Descripción,Ubicación\nDentista,04/12/2026,08:15:00,04/12/2026,09:00:00,Falso,Control,Consulta\n", "Dentista"),
            ("Onderwerp,Begindatum,Begintijd,Einddatum,Eindtijd,Gehele dag,Beschrijving,Locatie\nTandarts,04-12-2026,08:15:00,04-12-2026,09:00:00,Onwaar,Controle,Praktijk\n", "Tandarts"),
            ("Тема,Дата початку,Час початку,Дата завершення,Час завершення,Цілий день,Опис,Розташування\nСтоматолог,04/12/2026,08:15,04/12/2026,09:00,Хибність,Огляд,Клініка\n", "Стоматолог"),
        ];
        for (csv, title) in cases {
            let src = one("x.csv", csv.as_bytes());
            assert_eq!(titles(&src), vec![title], "{csv}");
            let e = &src.events[0];
            // Non-English headers: 04/12 is the 4th of December.
            assert_eq!((e.start, e.end), (dt(2026, 12, 4, 8, 15), dt(2026, 12, 4, 9, 0)), "{csv}");
            assert!(!e.all_day, "{csv}");
            assert!(!e.notes.is_empty() && !e.location.is_empty(), "{csv}");
        }
        // German Outlook all-day flag.
        let src = one("x.csv", "Betreff;Beginnt am;Ganztägiges Ereignis\nUrlaub;24.12.2026;Wahr\n".as_bytes());
        assert!(src.events[0].all_day);
    }

    #[test]
    fn day_first_detection() {
        // Ambiguous English sheet: month first.
        let src = one("a.csv", b"Subject,Start Date\nA,04/12/2026\n");
        assert_eq!(src.events[0].start.date(), d(2026, 4, 12));
        // A value > 12 in the first position anywhere in the column: day first.
        let src = one("a.csv", b"Subject,Start Date,End Date\nA,04/12/2026,\nB,03/01/2027,25/01/2027\n");
        assert_eq!(src.events[0].start.date(), d(2026, 12, 4));
        assert_eq!(src.events[1].end, dt(2027, 1, 26, 0, 0));
        // A value > 12 in the second position: month first even with Russian headers.
        let src = one("a.csv", "Тема,Дата\nA,04/12/2026\nB,01/25/2027\n".as_bytes());
        assert_eq!(src.events[0].start.date(), d(2026, 4, 12));
        // ISO and dotted dates are unambiguous.
        let src = one("a.csv", b"Subject,Start Date\nA,2026-04-12\nB,04.12.2026\nC,2026/04/12\n");
        let dates: Vec<_> = src.events.iter().map(|e| e.start.date()).collect();
        assert_eq!(dates, vec![d(2026, 4, 12), d(2026, 12, 4), d(2026, 4, 12)]);
    }

    #[test]
    fn times_and_combined_cells() {
        for (s, h, m) in [("13:00", 13, 0), ("13:00:00", 13, 0), ("1:00 PM", 13, 0), ("1 PM", 13, 0), ("1pm", 13, 0), ("12 AM", 0, 0), ("12:15 pm", 12, 15), ("9:30 a.m.", 9, 30), ("13.45", 13, 45), ("7", 7, 0)] {
            assert_eq!(parse_clock(s), NaiveTime::from_hms_opt(h, m, 0), "{s}");
        }
        for bad in ["", "25:00", "13 PM", "0 AM", "noon", "1:2:3:4", "12:60", "１２:００", "-1:00"] {
            assert_eq!(parse_clock(bad), None, "{bad}");
        }
        let csv = "title,start,end\nISO,2026-11-20T10:00:00,2026-11-20T11:15:00\nSpace,2026-11-21 09:30,\nSlash,11/22/2026 2:00 PM,11/22/2026 4:00 PM\nWords,Nov 25 2026,\n";
        let src = one("x.csv", csv.as_bytes());
        let got: Vec<_> = src.events.iter().map(|e| (e.start, e.end, e.all_day)).collect();
        assert_eq!(
            got,
            vec![
                (dt(2026, 11, 20, 10, 0), dt(2026, 11, 20, 11, 15), false),
                (dt(2026, 11, 21, 9, 30), dt(2026, 11, 21, 10, 30), false),
                (dt(2026, 11, 22, 14, 0), dt(2026, 11, 22, 16, 0), false),
                (dt(2026, 11, 25, 0, 0), dt(2026, 11, 26, 0, 0), true),
            ]
        );
        // Only an end time that is before the start: overnight.
        let src = one("x.csv", b"Subject,Start Date,Start Time,End Time\nNight shift,2026-11-20,22:00,06:00\nBackwards,2026-11-20,10:00,\n");
        assert_eq!(src.events[0].end, dt(2026, 11, 21, 6, 0));
        // End before start with explicit dates: +1h.
        let src = one("x.csv", b"Subject,Start Date,Start Time,End Date,End Time\nOops,2026-11-20,10:00,2026-11-19,09:00\n");
        assert_eq!(src.events[0].end, dt(2026, 11, 20, 11, 0));
    }

    #[test]
    fn minimal_csv_with_and_without_header() {
        let src = one("dates.csv", b"title,date,time\nDentist,2026-11-20,14:00\nBirthday,2026-11-21\n");
        assert_eq!(titles(&src), vec!["Dentist", "Birthday"]);
        assert_eq!(src.events[0].start, dt(2026, 11, 20, 14, 0));
        assert!(src.events[1].all_day);
        let src = one("dates.csv", b"Dentist,2026-11-20,14:00\nBirthday,21.11.2026\n");
        assert_eq!(titles(&src), vec!["Dentist", "Birthday"]);
        assert_eq!(src.events[1].start, dt(2026, 11, 21, 0, 0));
        // Headerless .txt is not mistaken for a CSV: it is a task list.
        let src = one("notes.txt", b"Dentist,2026-11-20\n");
        assert_eq!(src.events.len(), 0);
        assert_eq!(src.tasks.len(), 1);
    }

    #[test]
    fn delimiters_quotes_and_excel_hint() {
        let tsv = "Subject\tStart Date\tDescription\nA\t2026-11-20\t\"multi\nline, with; separators\"\nB\t2026-11-21\tplain\n";
        let src = one("x.tsv", tsv.as_bytes());
        assert_eq!(titles(&src), vec!["A", "B"]);
        assert_eq!(src.events[0].notes, "multi\nline, with; separators");
        let semi = "sep=;\nSubject;Start Date;Location\n\"Say \"\"hi\"\"\";2026-11-20;\"A, B\"\n";
        let src = one("x.csv", semi.as_bytes());
        assert_eq!(src.events[0].title, "Say \"hi\"");
        assert_eq!(src.events[0].location, "A, B");
        // Header sniffed in a .txt file.
        let src = one("export.txt", b"Subject,Start Date\nA,2026-11-20\n");
        assert_eq!(titles(&src), vec!["A"]);
        assert_eq!(parse_csv("a,\"b\nc\",d\n\n,,\ne", ','), vec![vec!["a", "b\nc", "d"], vec!["e"]]);
        assert_eq!(parse_csv("a,b\"c,\"unterminated", ','), vec![vec!["a", "b\"c", "unterminated"]]);
    }

    #[test]
    fn todoist_csv_gives_tasks() {
        let csv = "TYPE,CONTENT,DESCRIPTION,PRIORITY,INDENT,AUTHOR,RESPONSIBLE,DATE,DATE_LANG,TIMEZONE,DURATION,DURATION_UNIT\n\
section,Errands,,,,,,,,,,\n\
task,Buy milk,2%,4,1,Me (1),,2026-11-20,en,Europe/Berlin,,\n\
task,Write report,,3,1,Me (1),,tomorrow,en,Europe/Berlin,90,minute\n\
task,* Ideas,,1,1,Me (1),,,en,,,\n\
task,Plan trip,,2,2,Me (1),,,en,,1,day\n\
note,just a note,,,,,,,,,,\n\
,,,,,,,,,,,\n";
        let src = one("Inbox.csv", csv.as_bytes());
        assert!(src.events.is_empty());
        assert_eq!(task_titles(&src), vec!["Buy milk", "Write report", "Ideas", "Plan trip"]);
        let t = &src.tasks;
        assert_eq!((t[0].due, t[0].priority, t[0].notes.as_str()), (Some(d(2026, 11, 20)), Priority::High, "2%"));
        assert_eq!((t[1].due, t[1].priority, t[1].minutes), (Some(d(2026, 11, 16)), Priority::Medium, 90));
        assert_eq!((t[2].due, t[2].priority), (None, Priority::None));
        assert_eq!((t[3].priority, t[3].minutes), (Priority::Low, 24 * 60));
        assert!(t.iter().all(|t| t.id == 0 && !t.done && t.created == now()));
    }

    // --- ZIP -------------------------------------------------------------------

    #[test]
    fn takeout_zip() {
        let uni = ics(Some("Uni"), &vevent("Lecture", "20261120T100000"));
        let personal = ics(Some("someone@example.com"), &format!("{}{}", vevent("Gym", "20261121T180000"), vevent("Dinner", "20261122T190000")));
        let bytes = zip(&[
            ("Takeout/", b"", false),
            ("Takeout/archive_browser.html", b"<html>", true),
            ("Takeout/Calendar/Uni.ics", uni.as_bytes(), true),
            ("Takeout/Calendar/someone@example.com.ics", personal.as_bytes(), false),
            ("Takeout/Calendar/README.txt", b"This folder contains your calendars", false),
            ("__MACOSX/Takeout/Calendar/._Uni.ics", b"\0\0junk", false),
            ("Takeout/Calendar/.hidden.ics", uni.as_bytes(), false),
            ("Takeout/Calendar/Empty.ics", ics(None, "").as_bytes(), true),
            ("Takeout/Tasks/Tasks.json", br#"{"kind":"tasks#taskLists","items":[{"title":"My Tasks","items":[{"title":"Call bank","status":"needsAction","due":"2026-11-20T00:00:00.000Z"},{"title":"Done one","status":"completed","completed":"2026-11-10T08:00:00.000Z","created":"2026-11-01T08:00:00.000Z"},{"title":"Gone","deleted":true},{"title":""}]}]}"#, true),
        ]);
        let sources = read("takeout-20261115.zip", &bytes);
        let names: Vec<_> = sources.iter().map(|s| (s.name.as_str(), s.file.as_str())).collect();
        assert_eq!(
            names,
            vec![
                ("Uni", "Takeout/Calendar/Uni.ics"),
                ("someone@example.com", "Takeout/Calendar/someone@example.com.ics"),
                ("My Tasks", "Takeout/Tasks/Tasks.json"),
            ]
        );
        assert_eq!(titles(&sources[1]), vec!["Gym", "Dinner"]);
        let tasks = &sources[2].tasks;
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].due, Some(d(2026, 11, 20)));
        assert!(tasks[1].done);
        assert_eq!(tasks[1].completed_at, Some(dt(2026, 11, 10, 8, 0)));
        assert_eq!(tasks[1].created, dt(2026, 11, 1, 8, 0));
    }

    #[test]
    fn nested_zip_one_level_and_mixed_formats() {
        let inner = zip(&[
            ("work.ics", ics(None, &vevent("Standup", "20261123T100000")).as_bytes(), true),
            ("deeper.zip", &zip(&[("x.ics", ics(None, &vevent("Too deep", "20261123T100000")).as_bytes(), false)]), false),
        ]);
        let outer = zip(&[
            ("inner.zip", &inner, true),
            ("sheet.csv", b"Subject,Start Date\nCSV event,2026-11-20\n", true),
            ("phone.vcs", b"BEGIN:VCALENDAR\r\nVERSION:1.0\r\nBEGIN:VEVENT\r\nDTSTART:20261120T100000\r\nSUMMARY:From phone\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", false),
        ]);
        let sources = read("all.zip", &outer);
        let got: Vec<_> = sources.iter().map(|s| (s.file.as_str(), titles(s))).collect();
        assert_eq!(
            got,
            vec![
                ("inner.zip/work.ics", vec!["Standup"]),
                ("sheet.csv", vec!["CSV event"]),
                ("phone.vcs", vec!["From phone"]),
            ]
        );
        assert_eq!(sources[0].name, "work");
    }

    #[test]
    fn truncated_and_hostile_zips() {
        let a = ics(Some("A"), &vevent("First", "20261120T100000"));
        let b = ics(Some("B"), &vevent("Second", "20261121T100000"));
        let bytes = zip(&[("a.ics", a.as_bytes(), true), ("b.ics", b.as_bytes(), true)]);
        // Cut inside the second entry: the central directory is gone, the
        // first entry is still recovered from its local header.
        let cut = bytes.len() / 2 + 40;
        let first_len = 30 + 5 + miniz_oxide::deflate::compress_to_vec(a.as_bytes(), 6).len();
        assert!(cut > first_len + 10);
        let sources = read("cut.zip", &bytes[..cut]);
        assert_eq!(sources.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["A"]);
        // Every truncation point: never panics, never returns garbage events.
        for i in 0..bytes.len() {
            if let Ok(found) = read_file("t.zip", &bytes[..i], now()) {
                for s in found {
                    assert!(s.events.iter().all(|e| e.title == "First" || e.title == "Second"));
                }
            }
        }
        // Corrupt deflate data.
        let mut bad = zip(&[("a.ics", a.as_bytes(), true)]);
        for b in bad.iter_mut().skip(40).take(20) {
            *b ^= 0x5A;
        }
        let _ = read_file("bad.zip", &bad, now());
        // Unsupported method / encrypted entry.
        let mut weird = zip(&[("a.ics", a.as_bytes(), false)]);
        weird[8] = 14; // LZMA in the local header
        let cd = weird.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        weird[cd + 10] = 14;
        assert_eq!(read_file("w.zip", &weird, now()), Err("Could not read the zip archive".to_string()));
        weird[cd + 10] = 0;
        weird[8] = 0;
        weird[cd + 8] = 1; // encrypted
        weird[6] = 1;
        assert!(read_file("w.zip", &weird, now()).is_err());
    }

    #[test]
    fn zip_bomb_is_capped() {
        let zeros = vec![b' '; 4 * 1024 * 1024];
        let bytes = zip(&[("bomb.ics", &zeros, true), ("ok.ics", ics(None, &vevent("Fine", "20261120T100000")).as_bytes(), true)]);
        assert!(bytes.len() < 64 * 1024, "highly compressible");
        // With a small budget the big entry is refused, the rest still read
        // until the budget is used up.
        let mut budget = 1024 * 1024;
        let res = read_any("b.zip", "b.zip", &bytes, now(), 0, &mut budget);
        let sources = res.expect("ok entry survives");
        assert_eq!(sources.iter().flat_map(|s| titles(s)).collect::<Vec<_>>(), vec!["Fine"]);
        let mut budget = 10;
        assert!(read_any("b.zip", "b.zip", &bytes, now(), 0, &mut budget).is_err());
        // Entry count far above the limit in the central directory.
        let mut many = zip(&[("a.ics", b"x", false)]);
        let eocd = many.len() - 22;
        many[eocd + 10] = 0xFF;
        many[eocd + 11] = 0xFF;
        let _ = read_file("many.zip", &many, now());
    }

    // --- JSON ------------------------------------------------------------------

    #[test]
    fn mono_backup_json() {
        let mut backup = Data::demo(now());
        let work = backup.calendars[0].id;
        backup.calendars[1].name = "Family".into();
        let mut ev = backup.events[0].clone();
        ev.reminder = Some(10);
        ev.priority = Priority::High;
        ev.task = Some(999);
        ev.id = 4242;
        backup.events.push(ev);
        backup.tasks[0].done = true;
        backup.tasks[0].completed_at = Some(now());
        let json = serde_json::to_string_pretty(&backup).unwrap();
        let sources = read("mono-backup.json", json.as_bytes());
        let names: Vec<_> = sources.iter().map(|s| s.name.as_str()).collect();
        // "Other" held only the all-day "Day off" example, which the demo no longer has.
        assert_eq!(names, vec!["Work", "Family", "Focus", "Health", "Social", "Tasks"]);
        let total: usize = sources.iter().map(|s| s.events.len()).sum();
        assert_eq!(total, backup.events.len());
        assert!(sources.iter().flat_map(|s| &s.events).all(|e| e.id == 0 && e.calendar == 0 && e.task.is_none()));
        let copy = sources.iter().flat_map(|s| &s.events).find(|e| e.reminder == Some(10)).unwrap();
        assert_eq!(copy.priority, Priority::High);
        assert_eq!(sources[0].events.len(), backup.events.iter().filter(|e| e.calendar == work).count());
        let tasks = &sources.last().unwrap().tasks;
        assert_eq!(tasks.len(), backup.tasks.len());
        assert!(tasks.iter().all(|t| t.id == 0));
        assert!(tasks[0].done && tasks[0].completed_at.is_some());
        assert!(sources.iter().all(|s| s.file == "mono-backup.json"));

        // An old backup with categories instead of calendars.
        let old = r#"{"version":1,"next_id":3,"events":[{"id":1,"title":"Gym","start":"2026-11-20T18:00:00","end":"2026-11-20T19:00:00","category":"Health"}],"tasks":[{"id":2,"title":"Stretch","created":"2026-11-01T08:00:00"}]}"#;
        let sources = read("old.json", old.as_bytes());
        assert_eq!(sources.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Health", "Tasks"]);
    }

    // --- text task lists -------------------------------------------------------------

    #[test]
    fn markdown_task_list() {
        let md = "---\ntitle: Groceries\ndate: 2026-11-15\n---\n\
# Shopping\n\
\n\
- [ ] Buy milk\n\
- [x] Bake bread\n\
* [X] Pay electricity\n\
+ Call plumber tomorrow\n\
• Water plants\n\
1. Book flights !!!\n\
2) Renew passport\n\
   - [ ] nested item\n\
> - [ ] quoted item\n\
- [ ]\n\
- ~~Old thing~~\n\
☑ Unicode done\n\
☐ Unicode open\n\
***\n\
| a | b |\n\
```\n- [ ] inside code\n```\n\
~~~sh\necho hi\n~~~\n\
Plain line 1h\n";
        let src = one("Groceries.md", md.as_bytes());
        assert_eq!(src.name, "Groceries");
        assert_eq!(
            task_titles(&src),
            vec![
                "Buy milk",
                "Bake bread",
                "Pay electricity",
                "Call plumber",
                "Water plants",
                "Book flights",
                "Renew passport",
                "nested item",
                "quoted item",
                "Old thing",
                "Unicode done",
                "Unicode open",
                "Plain line",
            ]
        );
        let done: Vec<_> = src.tasks.iter().filter(|t| t.done).map(|t| t.title.as_str()).collect();
        assert_eq!(done, vec!["Bake bread", "Pay electricity", "Old thing", "Unicode done"]);
        assert!(src.tasks.iter().filter(|t| t.done).all(|t| t.completed_at == Some(now())));
        let by = |t: &str| src.tasks.iter().find(|x| x.title == t).unwrap();
        assert_eq!(by("Call plumber").due, Some(d(2026, 11, 16)));
        assert_eq!(by("Book flights").priority, Priority::High);
        assert_eq!(by("Plain line").minutes, 60);
        assert!(src.tasks.iter().all(|t| t.created == now() && t.id == 0));

        // Not list markers.
        assert_eq!(strip_list_marker("-5 degrees"), (false, "-5 degrees"));
        assert_eq!(strip_list_marker("1.5 kg flour"), (false, "1.5 kg flour"));
        assert_eq!(strip_list_marker("[x]ray"), (false, "[x]ray"));
        assert_eq!(strip_list_marker("- [x] "), (true, ""));
        // A line that is only a date keeps its raw text as the title.
        let src = one("list.txt", "Tomorrow\nКупить хлеб завтра\n".as_bytes());
        assert_eq!(task_titles(&src), vec!["Tomorrow", "Купить хлеб"]);
        assert_eq!(src.tasks[1].due, Some(d(2026, 11, 16)));
        assert_eq!(src.tasks[0].due, Some(d(2026, 11, 16)));

        // Windows-1252 text file with CRLF.
        let src = one("todo.txt", &single_byte("- Café visit\r\n- Résumé\r\n", &CP1252_HIGH));
        assert_eq!(task_titles(&src), vec!["Café visit", "Résumé"]);
    }

    // --- apply -----------------------------------------------------------------

    #[test]
    fn apply_assigns_ids_and_skips_duplicates() {
        let mut data = Data::demo(now());
        let cal_a = data.calendars[0].id;
        let cal_b = data.calendars[1].id;
        let existing = data.events.iter().find(|e| e.calendar == cal_a).cloned().unwrap();
        let existing_task = data.tasks[0].clone();
        let max_before = data.events.iter().map(|e| e.id).chain(data.tasks.iter().map(|t| t.id)).max().unwrap();

        let mut dup = existing.clone();
        dup.id = 0;
        dup.calendar = 0;
        dup.notes = "different notes still count as the same event".into();
        let mut fresh = dup.clone();
        fresh.title = "Brand new".into();
        let mut t_dup = existing_task.clone();
        t_dup.id = 0;
        let mut t_new = t_dup.clone();
        t_new.due = Some(d(2030, 1, 1));
        let src = Source {
            name: "x".into(),
            file: "x.ics".into(),
            events: vec![dup.clone(), fresh.clone(), fresh.clone()],
            tasks: vec![t_dup, t_new.clone(), t_new],
            kind: None,
        };
        let before = (data.events.len(), data.tasks.len());
        assert_eq!(apply(&mut data, &src, cal_a), (1, 1));
        assert_eq!((data.events.len(), data.tasks.len()), (before.0 + 1, before.1 + 1));
        let added = data.events.last().unwrap();
        assert_eq!((added.title.as_str(), added.calendar), ("Brand new", cal_a));
        assert!(added.id > max_before);
        assert!(data.tasks.last().unwrap().id > added.id);
        // Same event into another calendar is not a duplicate there.
        assert_eq!(apply(&mut data, &src, cal_b), (2, 0));
        // Applying again changes nothing.
        assert_eq!(apply(&mut data, &src, cal_b), (0, 0));
        let mut ids: Vec<_> = data.events.iter().map(|e| e.id).chain(data.tasks.iter().map(|t| t.id)).chain(data.calendars.iter().map(|c| c.id)).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "ids are unique");
        assert!(data.next_id > *ids.last().unwrap());
        // New ids keep coming from data.new_id() afterwards.
        let next = data.new_id();
        assert!(next > *ids.last().unwrap());
    }

    #[test]
    fn large_files_are_fast() {
        let mut csv = String::from("Subject,Start Date,Start Time,End Date,End Time,All Day Event,Description,Location\n");
        let mut text = String::from("BEGIN:VCALENDAR\r\n");
        for i in 0..10_000u32 {
            let day = d(2026, 1, 1) + Duration::days(i64::from(i % 700));
            csv.push_str(&format!("\"Event {i}, quoted\",{},{}:00 PM,,,False,\"note {i}\",Room {}\n", day.format("%m/%d/%Y"), 1 + i % 11, i % 9));
            text.push_str(&vevent(&format!("Event {i}"), &format!("{}T{:02}0000", day.format("%Y%m%d"), i % 24)));
        }
        text.push_str("END:VCALENDAR\r\n");
        let started = std::time::Instant::now();
        let csv_src = one("big.csv", csv.as_bytes());
        let ics_src = one("big.ics", text.as_bytes());
        let zipped = read("big.zip", &zip(&[("big.ics", text.as_bytes(), true), ("big.csv", csv.as_bytes(), true)]));
        assert_eq!(csv_src.events.len(), 10_000);
        assert_eq!(ics_src.events.len(), 10_000);
        assert_eq!(zipped.len(), 2);
        let mut data = Data::default();
        assert_eq!(apply(&mut data, &csv_src, 1), (10_000, 0));
        assert_eq!(apply(&mut data, &ics_src, 1), (10_000, 0));
        assert_eq!(apply(&mut data, &ics_src, 1), (0, 0));
        assert!(started.elapsed().as_secs() < 30, "took {:?}", started.elapsed());
    }

    // --- fuzz ------------------------------------------------------------------

    fn rng(mut seed: u64) -> impl FnMut() -> u64 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }
    }

    #[test]
    fn garbage_never_panics() {
        let mut next = rng(0x9E37_79B9_7F4A_7C15);
        let names = ["x.ics", "x.vcs", "x.csv", "x.tsv", "x.zip", "x.json", "x.txt", "x.md", "x", "x.png"];
        for i in 0..400 {
            let len = (next() % 600) as usize;
            let mut bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let prefix: &[u8] = match i % 5 {
                0 => b"PK\x03\x04",
                1 => b"\xFF\xFE",
                2 => b"BEGIN:VCALENDAR\n",
                3 => b"{\"events\":",
                _ => b"",
            };
            bytes.splice(0..0, prefix.iter().copied());
            let _ = read_file(names[i % names.len()], &bytes, now());
        }
        // Mutations of real samples in every format.
        let samples: Vec<(&str, Vec<u8>)> = vec![
            ("g.csv", GOOGLE_CSV.as_bytes().to_vec()),
            ("t.csv", b"TYPE,CONTENT,PRIORITY,DATE\ntask,A,4,tomorrow\n".to_vec()),
            ("a.md", b"- [ ] a tomorrow\n- [x] b !!\n```\nx\n".to_vec()),
            ("b.json", serde_json::to_vec(&Data::demo(now())).unwrap()),
            ("z.zip", zip(&[("a.ics", ics(None, &vevent("A", "20261120T100000")).as_bytes(), true)])),
            ("h.ics", ics(Some("Half"), &vevent("A", "20261120T100000")).as_bytes()[..60].to_vec()),
        ];
        let alphabet = b",;\t\"\n\r:/.-0123456789PK\x03\x04{}[]#*- xX\xd0\xff";
        for (name, base) in &samples {
            for _ in 0..150 {
                let mut bytes = base.clone();
                for _ in 0..(next() % 12 + 1) {
                    let pos = (next() as usize) % bytes.len().max(1);
                    match next() % 3 {
                        0 if !bytes.is_empty() => {
                            bytes.remove(pos.min(bytes.len() - 1));
                        }
                        1 => bytes.insert(pos.min(bytes.len()), alphabet[(next() as usize) % alphabet.len()]),
                        _ if pos < bytes.len() => bytes[pos] = alphabet[(next() as usize) % alphabet.len()],
                        _ => {}
                    }
                }
                if let Ok(sources) = read_file(name, &bytes, now()) {
                    let mut data = Data::default();
                    for s in &sources {
                        let (e, t) = apply(&mut data, s, 1);
                        assert!(e <= s.events.len() && t <= s.tasks.len());
                        assert!(s.events.iter().all(|e| e.end >= e.start), "{name}");
                    }
                }
            }
            for cut in 0..base.len().min(400) {
                let _ = read_file(name, &base[..cut], now());
            }
        }
    }

    #[test]
    fn repeat_survives_backup_and_ics_round_trip() {
        let mut data = Data::default();
        let src = one("x.ics", ics(None, "BEGIN:VEVENT\r\nDTSTART:20261123T090000\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nSUMMARY:Weekly\r\nEND:VEVENT\r\n").as_bytes());
        assert_eq!(src.events[0].repeat, Repeat::Weekly);
        data.migrate(&std::collections::HashMap::new());
        let cal = data.calendars[2].id;
        apply(&mut data, &src, cal);
        let back = one("again.ics", crate::ics::export_ics(&data).as_bytes());
        assert_eq!(back.events[0].repeat, Repeat::Weekly);
        assert_eq!(back.events[0].repeat_until, Some(d(2026, 12, 7)));
    }

    #[test]
    fn mono_export_splits_back_into_calendars() {
        let mut data = Data::default();
        data.migrate(&Default::default());
        let work = data.calendar_of_kind(Category::Work).unwrap();
        let health = data.calendar_of_kind(Category::Health).unwrap();
        for (title, cal, h) in [("Standup", work, 10), ("Run", health, 7), ("Review", work, 14)] {
            let id = data.new_id();
            data.events.push(Event {
                id,
                title: title.into(),
                notes: String::new(),
                location: String::new(),
                start: dt(2026, 11, 16, h, 0),
                end: dt(2026, 11, 16, h + 1, 0),
                all_day: false,
                calendar: cal,
                repeat: Default::default(),
                repeat_until: None,
                exdates: vec![],
                task: None,
                priority: Default::default(),
                reminder: None,
                more_reminders: vec![],
                day_reminders: vec![],
            });
        }
        let ics = crate::ics::export_ics(&data);
        let mut srcs = read("mono.ics", ics.as_bytes());
        srcs.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(srcs.len(), 2, "{srcs:?}");
        assert_eq!(srcs[0].name, "Health");
        assert_eq!(titles(&srcs[0]), vec!["Run"]);
        assert_eq!(srcs[1].name, "Work");
        assert_eq!(srcs[1].events.len(), 2);
    }

    #[test]
    fn contact_cards_and_html_are_not_task_lists() {
        let vcf = b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Alex\r\nEND:VCARD\r\n";
        assert!(read_file("contacts.vcf", vcf, now()).is_err());
        assert!(read_file("page.html", b"<html><body>hi</body></html>", now()).is_err());
        assert!(read_file("notes.txt", b"<p>not a list</p>", now()).is_err());
        assert_eq!(read("todo.txt", b"- [ ] Buy milk\n- [x] Call bank\n")[0].tasks.len(), 2);
    }

}
