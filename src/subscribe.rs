//! Calendars subscribed by link: an .ics feed on the web (a university timetable, a club's
//! fixtures…) kept as a read-only calendar under "Other calendars" and read again every few
//! hours.
//!
//! * The desktop app downloads the feed with the system's `curl` (part of macOS and of
//!   Windows 10 and later) on a background thread. The web app uses `fetch()`, which only
//!   works when the feed's server lets browsers read it (CORS); when it doesn't, the user is
//!   told so in plain words.
//! * A refresh replaces the calendar's events outside undo history, like the holidays
//!   calendar: the calendar itself (name, colour, hidden / focus state) stays, and a failed
//!   refresh keeps the events of the last good one and remembers why it failed.
//! * The feed's own alarms are dropped (a timetable shouldn't ring for every class); the
//!   calendar's reminder setting — Off for a new subscription — applies to all its events.
//! * Its events are ordinary events: they are part of .ics export, backups and share links.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDateTime};
use dioxus::prelude::{ReadableExt, WritableExt};

use crate::i18n::Tr;
use crate::model::{CalReminder, Calendar, Data, Event, Id, Lang, Repeat, Subscription};
use crate::state::App;

/// The most a feed may weigh (also passed to curl).
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// The most events a feed may have.
pub const MAX_EVENTS: usize = 20_000;
/// The browser keeps all of Mono in its small local storage (about 5 MB, background photos
/// included): all subscribed calendars together may take this many characters of it.
const WEB_BUDGET: usize = 1_500_000;
/// While Mono runs, a feed is read again this long after the last attempt…
const REFRESH_HOURS: i64 = 3;
/// …a feed that failed (or, at start, one older than this) a little sooner…
const RETRY_HOURS: i64 = 1;
/// …one that couldn't be reached at all within minutes (the n-th failure in a row waits the
/// n-th of these), before it falls back to [`RETRY_HOURS`]…
const QUICK_RETRY_MIN: [i64; 3] = [2, 5, 15];
/// …and one whose server doesn't let browsers read it (web) once a day.
const CORS_RETRY_HOURS: i64 = 24;
/// Seconds a download may take.
const TIMEOUT_SECS: u32 = 30;

/// Why a feed couldn't be read. Stored in [`Subscription::error`] as its [`FeedError::code`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedError {
    /// Not an http(s) / webcal link.
    BadUrl,
    /// No connection, unknown host, connection refused.
    Network,
    Timeout,
    /// The server answered with this HTTP status.
    Http(u16),
    /// Web: the server doesn't let browsers read the feed.
    Cors,
    /// The secure (TLS) connection failed.
    Secure,
    /// Over [`MAX_BYTES`] or [`MAX_EVENTS`].
    TooBig,
    /// Web: more than the browser's storage can keep.
    TooBigForBrowser,
    /// The link answered with something that isn't a calendar (a web page, a sign-in form).
    NotCalendar,
    /// The download stopped before the end of the calendar (no END:VCALENDAR).
    Incomplete,
    /// Desktop: curl couldn't be started.
    NoDownloader,
}

impl FeedError {
    pub fn code(self) -> String {
        match self {
            FeedError::BadUrl => "bad_url".into(),
            FeedError::Network => "network".into(),
            FeedError::Timeout => "timeout".into(),
            FeedError::Http(s) => format!("http:{s}"),
            FeedError::Cors => "cors".into(),
            FeedError::Secure => "tls".into(),
            FeedError::TooBig => "too_big".into(),
            FeedError::TooBigForBrowser => "too_big_web".into(),
            FeedError::NotCalendar => "not_calendar".into(),
            FeedError::Incomplete => "cut_off".into(),
            FeedError::NoDownloader => "no_curl".into(),
        }
    }

    /// A problem that usually goes away by itself (a dropped connection, Wi-Fi not back yet
    /// after sleep): retried within minutes.
    pub fn transient(self) -> bool {
        matches!(self, FeedError::Network | FeedError::Timeout | FeedError::Incomplete)
    }

    /// Back from [`FeedError::code`]; anything unknown (a newer version's code) reads as a
    /// network problem.
    pub fn from_code(code: &str) -> FeedError {
        match code {
            "bad_url" => FeedError::BadUrl,
            "timeout" => FeedError::Timeout,
            "cors" => FeedError::Cors,
            "tls" => FeedError::Secure,
            "too_big" => FeedError::TooBig,
            "too_big_web" => FeedError::TooBigForBrowser,
            "not_calendar" => FeedError::NotCalendar,
            "cut_off" => FeedError::Incomplete,
            "no_curl" => FeedError::NoDownloader,
            c => c.strip_prefix("http:").and_then(|s| s.parse().ok()).map(FeedError::Http).unwrap_or(FeedError::Network),
        }
    }

    /// What went wrong, in plain words.
    pub fn message(self, t: &Tr) -> String {
        match self {
            FeedError::BadUrl => t.sub_err_url.into(),
            FeedError::Network => t.sub_err_network.into(),
            FeedError::Timeout => t.sub_err_timeout.into(),
            FeedError::Http(s) => {
                let text = match s {
                    401 | 403 => t.sub_err_denied,
                    404 | 410 => t.sub_err_missing,
                    500..=599 => t.sub_err_server,
                    _ => t.sub_err_http,
                };
                text.replace("{code}", &s.to_string())
            }
            FeedError::Cors => t.sub_err_cors.into(),
            FeedError::Secure => t.sub_err_secure.into(),
            FeedError::TooBig => t.sub_err_big.into(),
            FeedError::TooBigForBrowser => t.sub_err_big_web.into(),
            FeedError::NotCalendar => t.sub_err_not_cal.into(),
            FeedError::Incomplete => t.sub_err_cut.into(),
            FeedError::NoDownloader => t.sub_err_no_curl.into(),
        }
    }
}

// ---------- links ----------

/// The addresses to try for what the user typed or pasted, best first: http(s) links as they
/// are, webcal:// as https:// (then plain http://, which some old servers still need),
/// webcals:// as https://, and a bare "host/path" as https://. None when it can't be a feed.
pub fn candidates(input: &str) -> Option<Vec<String>> {
    let s = input.trim().trim_matches(|c: char| matches!(c, '<' | '>' | '"' | '\''));
    if s.is_empty() || s.len() > 4096 || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let after = |p: &str| lower.starts_with(p).then(|| &s[p.len()..]);
    let (rest, schemes): (&str, &[&str]) = if let Some(r) = after("https://") {
        (r, &["https"])
    } else if let Some(r) = after("http://") {
        (r, &["http"])
    } else if let Some(r) = after("webcals://") {
        (r, &["https"])
    } else if let Some(r) = after("webcal://") {
        (r, &["https", "http"])
    } else if lower.contains("://") {
        return None;
    } else {
        // A bare "uni.example/timetable.ics": needs a dotted host (or localhost).
        let host = host_part(s)?;
        if !host.contains('.') && !host.eq_ignore_ascii_case("localhost") {
            return None;
        }
        (s, &["https"])
    };
    host_part(rest)?;
    Some(schemes.iter().map(|sc| format!("{sc}://{rest}")).collect())
}

/// The host of `rest` (what follows "scheme://"), without user info and port.
fn host_part(rest: &str) -> Option<&str> {
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let (host, port) = if let Some(v6) = hostport.strip_prefix('[') {
        let (h, tail) = v6.split_once(']')?;
        (h, tail.strip_prefix(':'))
    } else {
        match hostport.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        }
    };
    let ok_host = !host.is_empty() && host.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    let ok_port = port.is_none_or(|p| p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0));
    (ok_host && ok_port).then_some(host)
}

/// The host of a feed link, for a default name ("timetable.uni.example").
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = host_part(rest).unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_ascii_lowercase()
}

/// Pasted text that is clearly a calendar feed (not a Mono share link): webcal://, or an
/// http(s) link to an .ics / iCal file.
pub fn looks_like_feed(text: &str) -> bool {
    if crate::share::looks_like_share(text) || candidates(text).is_none() {
        return false;
    }
    let l = text.trim().to_ascii_lowercase();
    if l.starts_with("webcal://") || l.starts_with("webcals://") {
        return true;
    }
    (l.starts_with("https://") || l.starts_with("http://")) && ["ics", "ical", "icalendar", "webcal"].iter().any(|w| {
        l.match_indices(w).any(|(i, _)| {
            // A whole word: ".ics", "/ical/", "format=ics" — not "physics" or "topics".
            let before = l[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
            let after = l[i + w.len()..].chars().next().is_none_or(|c| !c.is_ascii_alphanumeric());
            before && after
        })
    })
}

/// What makes two feed links the same feed: the link without its scheme (webcal:// and
/// https:// are one feed) and without a trailing slash, the host in lower case (host names
/// ignore case; paths and queries don't, so they stay as they are).
pub fn feed_key(url: &str) -> String {
    let rest = url.trim().split_once("://").map(|(_, r)| r).unwrap_or(url.trim());
    let rest = rest.trim_end_matches('/');
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    format!("{}{}", rest[..end].to_lowercase(), &rest[end..])
}

/// The subscription that already follows this link (any of its `candidates`), if any.
pub fn existing(d: &Data, links: &[String]) -> Option<Id> {
    let wanted: Vec<String> = links.iter().map(|u| feed_key(u)).collect();
    d.calendars.iter().find(|c| c.subscription.as_ref().is_some_and(|s| wanted.contains(&feed_key(&s.url)))).map(|c| c.id)
}

// ---------- reading a feed ----------

/// The calendar in a downloaded feed: its name (X-WR-CALNAME) and events (with id 0). A web
/// page, a sign-in form or an empty answer is not a calendar; a calendar with no events is.
pub fn parse_feed(body: &[u8], now: NaiveDateTime) -> Result<(Option<String>, Vec<Event>), FeedError> {
    if body.len() > MAX_BYTES {
        return Err(FeedError::TooBig);
    }
    // A calendar starts with BEGIN:VCALENDAR (after a BOM or a few blank lines at most).
    let marker = b"BEGIN:VCALENDAR";
    let head = &body[..body.len().min(64 * 1024)];
    if !head.windows(marker.len()).any(|w| w.eq_ignore_ascii_case(marker)) {
        return Err(FeedError::NotCalendar);
    }
    // …and ends with END:VCALENDAR: a connection that closed early can look like a successful
    // download, and its first part must not replace the whole calendar.
    let end = b"END:VCALENDAR";
    let tail = &body[body.len().saturating_sub(64 * 1024)..];
    if !tail.windows(end.len()).any(|w| w.eq_ignore_ascii_case(end)) {
        return Err(FeedError::Incomplete);
    }
    let text = String::from_utf8_lossy(body);
    let (name, events, _tasks) = crate::ics::parse_ics_at(text.trim_start_matches('\u{feff}'), now);
    if events.len() > MAX_EVENTS {
        return Err(FeedError::TooBig);
    }
    Ok((name, events))
}

/// Whether `events` (replacing those of calendar `id`, if any) can be kept: not too many, and
/// in the browser, small enough for its storage together with the other subscriptions.
pub fn check(d: &Data, id: Option<Id>, events: &[Event]) -> Result<(), FeedError> {
    if events.len() > MAX_EVENTS {
        return Err(FeedError::TooBig);
    }
    if cfg!(target_arch = "wasm32") && !fits_in_browser(d, id, events) {
        return Err(FeedError::TooBigForBrowser);
    }
    Ok(())
}

/// The browser budget: all subscribed calendars' events, as stored, within [`WEB_BUDGET`].
fn fits_in_browser(d: &Data, id: Option<Id>, events: &[Event]) -> bool {
    let size = |e: &Event| serde_json::to_string(e).map(|s| s.len() + 1).unwrap_or(0);
    let subscribed: HashSet<Id> = d.calendars.iter().filter(|c| c.is_subscribed() && Some(c.id) != id).map(|c| c.id).collect();
    let mut total = 0;
    for e in d.events.iter().filter(|e| subscribed.contains(&e.calendar)).chain(events) {
        total += size(e);
        if total > WEB_BUDGET {
            return false;
        }
    }
    true
}

/// What makes two copies of an event "the same" across refreshes (the feed's own UIDs are
/// not kept in the data model).
type Key = (String, NaiveDateTime, NaiveDateTime, bool, Repeat);

fn key(e: &Event) -> Key {
    (e.title.clone(), e.start, e.end, e.all_day, e.repeat)
}

/// Put a fresh copy of the feed into subscribed calendar `id`: its events are replaced, the
/// calendar itself stays, and unchanged events keep their ids (an open event card stays open).
/// Not an undo step. Returns how many events it has now; nothing changes on an error, and
/// nothing happens to a calendar that isn't subscribed.
pub fn apply(d: &mut Data, id: Id, events: Vec<Event>, now_utc: NaiveDateTime) -> Result<usize, FeedError> {
    if !d.calendar(id).is_some_and(Calendar::is_subscribed) {
        return Ok(0);
    }
    check(d, Some(id), &events)?;
    Ok(fill(d, id, events, now_utc))
}

/// [`apply`] after [`check`].
fn fill(d: &mut Data, id: Id, events: Vec<Event>, now_utc: NaiveDateTime) -> usize {
    let reminders: Vec<u32> = d.reminder_for(id).into_iter().collect();
    let mut old: HashMap<Key, Vec<Id>> = HashMap::new();
    for e in d.events.iter().filter(|e| e.calendar == id) {
        old.entry(key(e)).or_default().push(e.id);
    }
    d.events.retain(|e| e.calendar != id);
    // One id from `new_id` (which guards against ids already in use), the rest counted on
    // from it: `new_id` looks at every id each time, too slow for thousands of events. Taken
    // only when an event is new: a refresh that changes nothing leaves `next_id` alone (it is
    // synced, and a changed counter would upload the calendar to the other devices).
    let mut next: Option<Id> = None;
    let n = events.len();
    d.events.reserve(n);
    for mut e in events {
        e.calendar = id;
        e.task = None;
        e.set_reminders(reminders.clone());
        // The feed's own alarms never count, those on an all-day event's day included.
        e.day_reminders.clear();
        e.id = match old.get_mut(&key(&e)).and_then(Vec::pop) {
            Some(same) => same,
            None => {
                let fresh = next.unwrap_or_else(|| d.new_id());
                next = Some(fresh + 1);
                fresh
            }
        };
        d.events.push(e);
    }
    if let Some(next) = next {
        d.next_id = d.next_id.max(next);
    }
    if let Some(c) = d.calendar_mut(id) {
        // Always a read-only list under "Other calendars": anything typed into it would be
        // lost at the next refresh.
        c.other = true;
        c.read_only = true;
        if let Some(s) = c.subscription.as_mut() {
            s.refreshed = Some(now_utc);
            s.tried = Some(now_utc);
            s.error = None;
            s.fails = 0;
        }
    }
    n
}

/// A refresh failed: remember why and when (the events stay as they were).
pub fn record_error(d: &mut Data, id: Id, err: FeedError, now_utc: NaiveDateTime) {
    if let Some(s) = d.calendar_mut(id).and_then(|c| c.subscription.as_mut()) {
        s.tried = Some(now_utc);
        s.error = Some(err.code());
        s.fails = s.fails.saturating_add(1);
    }
}

/// The error to show for a subscription, if any. A dropped connection after a good refresh is
/// kept quiet while the quick retries (see [`due`]) are still to come.
pub fn shown_error(s: &Subscription) -> Option<FeedError> {
    let e = FeedError::from_code(s.error.as_deref()?);
    let quiet = e.transient() && s.refreshed.is_some() && (s.fails as usize) <= QUICK_RETRY_MIN.len();
    (!quiet).then_some(e)
}

/// A new subscribed calendar holding the feed's events, after [`check`]. Returns its id.
pub fn add(d: &mut Data, url: String, name: String, color: u8, events: Vec<Event>, now_utc: NaiveDateTime) -> Id {
    let id = d.new_id();
    let icon = crate::ui::import_sheet::guess_icon(&format!("{name} {}", host_of(&url)));
    d.calendars.push(Calendar {
        id,
        name,
        color,
        icon,
        other: true,
        read_only: true,
        // A timetable shouldn't ring for every class unless asked to (calendar settings).
        reminder: CalReminder::Off,
        subscription: Some(Subscription { url, ..Default::default() }),
        ..Default::default()
    });
    fill(d, id, events, now_utc);
    id
}

/// The calendar's reminder setting changed: its feed events follow it right away.
pub fn apply_reminders(d: &mut Data, id: Id) {
    if !d.calendar(id).is_some_and(Calendar::is_subscribed) {
        return;
    }
    let r: Vec<u32> = d.reminder_for(id).into_iter().collect();
    for e in d.events.iter_mut().filter(|e| e.calendar == id) {
        e.set_reminders(r.clone());
        e.day_reminders.clear();
    }
}

// ---------- undo history ----------

/// Which subscribed calendars' events an undo snapshot keeps (see [`snapshot`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeepFeeds {
    /// None: an undo takes them from the current data ([`carry_feeds`]).
    None,
    /// This one (it is being unsubscribed: undo brings it back with its events, offline too).
    One(Id),
    /// All (the whole calendar is being replaced: erase everything, restore a backup).
    All,
}

/// The calendars whose events `snapshot` leaves out.
fn dropped_feeds(d: &Data, keep: KeepFeeds) -> HashSet<Id> {
    match keep {
        KeepFeeds::All => HashSet::new(),
        KeepFeeds::None | KeepFeeds::One(_) => {
            d.calendars.iter().filter(|c| c.is_subscribed() && keep != KeepFeeds::One(c.id)).map(|c| c.id).collect()
        }
    }
}

/// A copy of the data for the undo history. Subscribed calendars' events are left out
/// (unless `keep` says otherwise): they follow the feed, not the history ([`carry_feeds`] puts
/// the current ones back on undo), and a feed with thousands of events in each of the 120
/// undo steps would cost hundreds of megabytes.
pub fn snapshot(d: &Data, keep: KeepFeeds) -> Data {
    let dropped = dropped_feeds(d, keep);
    // Every field by name: a new one can't be forgotten here.
    let Data { version, next_id, events, tasks, calendars, trash, settings, templates } = d;
    Data {
        version: *version,
        next_id: *next_id,
        events: events.iter().filter(|e| !dropped.contains(&e.calendar)).cloned().collect(),
        tasks: tasks.clone(),
        calendars: calendars.clone(),
        trash: trash.clone(),
        settings: settings.clone(),
        templates: templates.clone(),
    }
}

/// Is `cur` the same as the undo `snap`shot, apart from subscribed calendars' events (which
/// snapshots may leave out)? Subscribing or unsubscribing changes the calendars, so it still
/// counts as a change.
pub fn same_but_feeds(cur: &Data, snap: &Data) -> bool {
    fn own(d: &Data) -> impl Iterator<Item = &Event> {
        let feeds: HashSet<Id> = d.calendars.iter().filter(|c| c.is_subscribed()).map(|c| c.id).collect();
        d.events.iter().filter(move |e| !feeds.contains(&e.calendar))
    }
    let Data { version, next_id, events: _, tasks, calendars, trash, settings, templates } = cur;
    *version == snap.version
        && *next_id == snap.next_id
        && *tasks == snap.tasks
        && *calendars == snap.calendars
        && *trash == snap.trash
        && *settings == snap.settings
        && *templates == snap.templates
        && own(cur).eq(own(snap))
}

/// Subscribed calendars follow their feed, not the undo history: before an older snapshot
/// (`into`) is restored, give every subscription it shares with the current data (`from`,
/// same calendar, same link) its current events and refresh state. A subscription that undo
/// brings back (or removes) is left as the snapshot has it — and read again soon if the
/// snapshot doesn't hold its events (see [`snapshot`]). Every subscription's events end up
/// with the reminder its calendar asks for now: settings are not part of history, so a
/// restored calendar set to "As in General" may still hold an old default.
///
/// Returns the subscriptions whose events it took from `from`: the history copy of `from`
/// can leave them out ([`crate::state::restore_step`]).
pub fn carry_feeds(into: &mut Data, from: &Data) -> HashSet<Id> {
    let mut ids: HashSet<Id> = into
        .calendars
        .iter()
        .filter(|c| {
            let theirs = from.calendar(c.id).and_then(|f| f.subscription.as_ref());
            matches!((c.subscription.as_ref(), theirs), (Some(a), Some(b)) if a.url == b.url)
        })
        .map(|c| c.id)
        .collect();
    if !ids.is_empty() {
        let carried: Vec<Event> = from.events.iter().filter(|e| ids.contains(&e.calendar)).cloned().collect();
        // Never let a carried event take the id of one that stays (only possible between
        // unrelated data, e.g. around a restored backup).
        let staying: HashSet<Id> = into.events.iter().filter(|e| !ids.contains(&e.calendar)).map(|e| e.id).collect();
        if carried.iter().any(|e| staying.contains(&e.id)) {
            ids.clear();
        } else {
            into.events.retain(|e| !ids.contains(&e.calendar));
            into.events.extend(carried);
            for id in &ids {
                let state = from.calendar(*id).and_then(|c| c.subscription.clone());
                if let (Some(c), Some(s)) = (into.calendar_mut(*id), state) {
                    c.subscription = Some(s);
                }
            }
        }
    }
    // A subscription without its events here (not carried, and the snapshot left them out):
    // due for a refresh at once.
    let with_events: HashSet<Id> = into.events.iter().map(|e| e.calendar).collect();
    for c in into.calendars.iter_mut().filter(|c| !ids.contains(&c.id) && !with_events.contains(&c.id)) {
        if let Some(s) = c.subscription.as_mut() {
            s.refreshed = None;
            s.tried = None;
            s.error = None;
            s.fails = 0;
        }
    }
    // Reminders come from the calendar's setting (part of history) and General's default.
    let subscribed: Vec<Id> = into.calendars.iter().filter(|c| c.is_subscribed()).map(|c| c.id).collect();
    for id in subscribed {
        apply_reminders(into, id);
    }
    ids
}

/// When a refresh failed: how long until the next attempt.
fn retry_wait(s: &Subscription) -> Duration {
    match s.error.as_deref().map(FeedError::from_code) {
        // Offline for a moment (Wi-Fi not back yet after sleep…): again in 2, 5, 15 minutes.
        Some(e) if e.transient() && (s.fails as usize) <= QUICK_RETRY_MIN.len() => {
            Duration::minutes(QUICK_RETRY_MIN[(s.fails as usize).max(1) - 1])
        }
        // A server that doesn't let browsers read it won't change its mind within the hour.
        Some(FeedError::Cors) => Duration::hours(CORS_RETRY_HOURS),
        _ => Duration::hours(RETRY_HOURS),
    }
}

/// Subscriptions to read now. While running: three hours after the last attempt (sooner after
/// a failure, see [`retry_wait`]); `at_start`: anything older than an hour.
pub fn due(d: &Data, now_utc: NaiveDateTime, at_start: bool) -> Vec<Id> {
    d.calendars
        .iter()
        .filter(|c| {
            let Some(s) = c.subscription.as_ref() else { return false };
            let Some(last) = s.tried.or(s.refreshed) else { return true };
            let wait = match (s.error.is_some(), at_start) {
                (true, _) => retry_wait(s),
                (false, true) => Duration::hours(RETRY_HOURS),
                (false, false) => Duration::hours(REFRESH_HOURS),
            };
            // A clock that was set back must not stop refreshes for good.
            now_utc - last >= wait || last > now_utc + Duration::minutes(5)
        })
        .map(|c| c.id)
        .collect()
}

/// How a subscription is doing, in words: "Updated 5 min ago" (or "Not updated yet"), and
/// the last error, if the last attempt failed.
pub fn status(lang: Lang, s: &Subscription, now_utc: NaiveDateTime) -> (String, Option<String>) {
    let t = crate::i18n::tr(lang);
    let updated = match s.refreshed {
        None => t.sub_never.to_string(),
        Some(at) => {
            let mins = (now_utc - at).num_minutes().max(0);
            if mins < 1 {
                t.sub_updated_now.to_string()
            } else if mins < 24 * 60 {
                let span = if mins < 60 { mins } else { mins / 60 * 60 };
                t.sub_updated_ago.replace("{t}", &crate::i18n::fmt_duration(lang, span))
            } else {
                let day = crate::platform::utc_to_clock(at).date();
                let this_year = crate::platform::utc_to_clock(now_utc).year();
                let mut d = crate::i18n::fmt_day_month(lang, day);
                if day.year() != this_year {
                    d = format!("{d} {}", day.year());
                }
                t.sub_updated_on.replace("{d}", &d)
            }
        }
    };
    (updated, shown_error(s).map(|e| e.message(t)))
}

/// Now, in UTC (subscription times are kept in UTC).
pub fn utc_now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

// ---------- downloading ----------

/// Download a feed: in the browser with fetch(), on desktop with curl on its own thread.
pub async fn fetch(url: String) -> Result<Vec<u8>, FeedError> {
    #[cfg(target_arch = "wasm32")]
    {
        web_fetch(url).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("mono-feed".into())
            .spawn(move || {
                let _ = tx.send(curl_get(&url));
            })
            .map_err(|_| FeedError::NoDownloader)?;
        rx.await.unwrap_or(Err(FeedError::Network))
    }
}

/// The page asks for the feed and hands back its text or an error code. A server that
/// doesn't allow browsers (CORS) fails exactly like one that can't be reached; a second,
/// opaque request tells the two apart.
#[cfg(target_arch = "wasm32")]
const FETCH_JS: &str = r#"
const [url0, max, secs] = await dioxus.recv();
// An https page may not read http links: most servers answer on https too.
const url = (location.protocol === 'https:' && url0.startsWith('http:')) ? 'https:' + url0.slice(5) : url0;
const run = async () => {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), secs * 1000);
  try {
    let res;
    try {
      res = await fetch(url, { credentials: 'omit', cache: 'no-store', referrerPolicy: 'no-referrer', signal: ctl.signal });
    } catch (e) {
      if (e && e.name === 'AbortError') return { err: 'timeout' };
      if (navigator.onLine === false) return { err: 'network' };
      try {
        await fetch(url, { mode: 'no-cors', credentials: 'omit', cache: 'no-store', referrerPolicy: 'no-referrer', signal: ctl.signal });
        return { err: 'cors' };
      } catch (_) {
        return { err: 'network' };
      }
    }
    if (!res.ok) return { err: 'http:' + res.status };
    if (Number(res.headers.get('content-length') || 0) > max) { ctl.abort(); return { err: 'too_big' }; }
    const reader = res.body && res.body.getReader ? res.body.getReader() : null;
    if (!reader) {
      const text = await res.text();
      return text.length > max ? { err: 'too_big' } : { ok: text };
    }
    const parts = [];
    let n = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      n += value.length;
      if (n > max) { ctl.abort(); return { err: 'too_big' }; }
      parts.push(value);
    }
    const all = new Uint8Array(n);
    let at = 0;
    for (const p of parts) { all.set(p, at); at += p.length; }
    return { ok: new TextDecoder('utf-8').decode(all) };
  } catch (e) {
    return { err: e && e.name === 'AbortError' ? 'timeout' : 'network' };
  } finally {
    clearTimeout(timer);
  }
};
dioxus.send(await run());
"#;

#[cfg(target_arch = "wasm32")]
async fn web_fetch(url: String) -> Result<Vec<u8>, FeedError> {
    #[derive(serde::Deserialize)]
    struct Got {
        #[serde(default)]
        ok: Option<String>,
        #[serde(default)]
        err: Option<String>,
    }
    let mut ev = dioxus::prelude::document::eval(FETCH_JS);
    ev.send((url, MAX_BYTES, TIMEOUT_SECS)).map_err(|_| FeedError::Network)?;
    match ev.recv::<Got>().await {
        Ok(Got { ok: Some(text), .. }) => Ok(text.into_bytes()),
        Ok(Got { err: Some(code), .. }) => Err(FeedError::from_code(&code)),
        _ => Err(FeedError::Network),
    }
}

/// Download with the system's curl (blocking: run it off the UI thread). Only http(s), also
/// after redirects; the size is capped while reading, whatever the server claims. `-q` (first)
/// keeps the user's ~/.curlrc out of it; `-g` sends `[ ]` and `{ }` as written (feed generators
/// put them in queries: `?f[0]=…`), where curl would read them as ranges and sets of links; the
/// link — private feed links hold a secret token — goes to curl through stdin, so it never
/// shows in the process list.
#[cfg(not(target_arch = "wasm32"))]
fn curl_get(url: &str) -> Result<Vec<u8>, FeedError> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    if candidates(url).is_none_or(|c| c.first().map(String::as_str) != Some(url)) {
        return Err(FeedError::BadUrl);
    }
    let mut cmd = crate::platform::curl();
    cmd.args(["-q", "-g", "-fsSL", "--max-redirs", "10", "--proto", "=http,https", "--proto-redir", "=http,https"]);
    // The curl that comes with Windows is built without zlib and refuses --compressed.
    #[cfg(not(windows))]
    cmd.arg("--compressed");
    cmd.args(["--max-time", &TIMEOUT_SECS.to_string(), "--max-filesize", &MAX_BYTES.to_string(), "-A", "Mono calendar", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Windows: no console window flashing up for each download.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|_| FeedError::NoDownloader)?;
    if let Some(mut stdin) = child.stdin.take() {
        let quoted = url.replace(['\r', '\n'], "").replace('\\', "\\\\").replace('"', "\\\"");
        let _ = stdin.write_all(format!("url = \"{quoted}\"\n").as_bytes());
        // Dropped here: curl reads its settings to the end before it starts.
    }
    // Its messages are read on their own thread: a curl that writes a lot to stderr must not
    // block on a full pipe while the body is still being read here.
    let errors = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut head = Vec::new();
            let _ = e.by_ref().take(16 * 1024).read_to_end(&mut head);
            let _ = std::io::copy(&mut e, &mut std::io::sink());
            String::from_utf8_lossy(&head).into_owned()
        })
    });
    let mut body = Vec::new();
    if let Some(out) = child.stdout.take() {
        let _ = out.take(MAX_BYTES as u64 + 1).read_to_end(&mut body);
    }
    if body.len() > MAX_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err(FeedError::TooBig);
    }
    let status = child.wait().map_err(|_| FeedError::Network)?;
    let err = errors.and_then(|t| t.join().ok()).unwrap_or_default();
    if status.success() {
        Ok(body)
    } else {
        Err(curl_error(status.code(), &err))
    }
}

/// What a failed curl run means. HTTP errors are read from its message ("The requested URL
/// returned error: 404"): the exit code for them differs between HTTP/1 and HTTP/2.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn curl_error(code: Option<i32>, stderr: &str) -> FeedError {
    if let Some(i) = stderr.find("returned error:") {
        let digits: String = stderr[i + "returned error:".len()..].trim_start().chars().take_while(char::is_ascii_digit).collect();
        if let Ok(s) = digits.parse::<u16>() {
            return FeedError::Http(s);
        }
    }
    match code {
        Some(1 | 3) => FeedError::BadUrl,
        Some(28) => FeedError::Timeout,
        Some(63) => FeedError::TooBig,
        Some(35 | 51 | 53 | 54 | 58 | 59 | 60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91) => FeedError::Secure,
        _ => FeedError::Network,
    }
}

// ---------- in the app ----------

/// What a refresh tells the user when it is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Report {
    /// Nothing (a refresh that was due): a failure shows in the sidebar and in Settings.
    Quiet,
    /// Only a failure (the toast already on screen says what is going on).
    Errors,
    /// How it went: "Calendar updated", or why not (the user asked).
    All,
}

/// Read a subscribed calendar's feed again, in the background, and say how it went (`report`).
pub fn refresh(app: App, id: Id, report: Report) {
    let url = app.data.peek().calendar(id).and_then(|c| c.subscription.as_ref()).map(|s| s.url.clone());
    let Some(url) = url else { return };
    if app.ui.peek().feeds_busy.contains(&id) {
        return;
    }
    app.with_ui(|u| u.feeds_busy.push(id));
    dioxus::core::spawn_forever(async move {
        let got = match fetch(url.clone()).await {
            Ok(body) => parse_feed(&body, crate::platform::now()),
            Err(e) => Err(e),
        };
        app.with_ui(|u| u.feeds_busy.retain(|x| *x != id));
        // Unsubscribed (or undone) in the meantime: nothing to update.
        let same = app.data.peek().calendar(id).and_then(|c| c.subscription.as_ref()).is_some_and(|s| s.url == url);
        if !same {
            return;
        }
        let now = utc_now();
        let mut data = app.data;
        let result = got.and_then(|(_, events)| apply(&mut data.write(), id, events, now));
        if let Err(e) = result {
            record_error(&mut data.write(), id, e, now);
        }
        app.fix_selection();
        let t = app.t();
        let msg = match result {
            Ok(_) if report == Report::All => Some(t.cal_updated.to_string()),
            Err(e) if report != Report::Quiet => Some(format!("{}: {}", crate::i18n::cal_name(app.data.peek().settings.lang, &app.data.peek(), id), e.message(t))),
            _ => None,
        };
        if let Some(msg) = msg {
            app.notify(msg, false);
        }
    });
}

/// Read every feed that is due (see [`due`]): at start, and from the minute clock (which
/// costs nothing when none is due — no timers of its own).
pub fn refresh_due(app: App, at_start: bool) {
    let ids = due(&app.data.peek(), utc_now(), at_start);
    for id in ids {
        refresh(app, id, Report::Quiet);
    }
}

/// Subscribe to `url` (one of [`candidates`]) with the events just read from it: a new
/// calendar under "Other calendars", as one undo step. Returns its id.
pub fn subscribe(app: App, url: String, name: String, color: u8, events: Vec<Event>) -> Result<Id, FeedError> {
    check(&app.data.peek(), None, &events)?;
    let now = utc_now();
    let mut id = 0;
    app.commit(|d| id = add(d, url, name, color, events, now));
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(d: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, 0, 0).unwrap()
    }

    fn feed(n: usize, title: &str) -> String {
        let mut s = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Uni timetable\r\n");
        for i in 0..n {
            s.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{i}@uni\r\nSUMMARY:{title} {i}\r\nDTSTART:202611{:02}T090000\r\nDTEND:202611{:02}T103000\r\n\
                 BEGIN:VALARM\r\nTRIGGER:-PT15M\r\nACTION:DISPLAY\r\nEND:VALARM\r\nEND:VEVENT\r\n",
                1 + i % 28,
                1 + i % 28
            ));
        }
        s.push_str("END:VCALENDAR\r\n");
        s
    }

    fn subscribed(d: &mut Data, n: usize) -> Id {
        let (_, events) = parse_feed(feed(n, "Lecture").as_bytes(), at(16, 8)).unwrap();
        check(d, None, &events).unwrap();
        add(d, "https://uni.example/t.ics".into(), "Uni".into(), 3, events, at(16, 8))
    }

    #[test]
    fn links_are_normalised() {
        let c = |s: &str| candidates(s);
        assert_eq!(c("webcal://uni.example/t.ics").unwrap(), vec!["https://uni.example/t.ics", "http://uni.example/t.ics"]);
        assert_eq!(c("WEBCAL://Uni.example/T.ics").unwrap()[0], "https://Uni.example/T.ics");
        assert_eq!(c("webcals://uni.example/t.ics").unwrap(), vec!["https://uni.example/t.ics"]);
        assert_eq!(c("  <https://uni.example/t.ics?k=1>  ").unwrap(), vec!["https://uni.example/t.ics?k=1"]);
        assert_eq!(c("http://127.0.0.1:8130/t.ics").unwrap(), vec!["http://127.0.0.1:8130/t.ics"]);
        assert_eq!(c("https://[::1]:8130/t.ics").unwrap(), vec!["https://[::1]:8130/t.ics"]);
        assert_eq!(c("uni.example/t.ics").unwrap(), vec!["https://uni.example/t.ics"]);
        assert_eq!(c("localhost:8130/t.ics").unwrap(), vec!["https://localhost:8130/t.ics"]);
        for bad in ["", "hello", "ftp://uni.example/t.ics", "file:///etc/hosts", "javascript:alert(1)", "https://", "https://uni example/t.ics",
            "https://uni.example:99999/t.ics", "mailto:a@b", "-o/tmp/x"] {
            assert!(c(bad).is_none(), "{bad:?} must not be accepted");
        }
        assert_eq!(host_of("https://www.Uni.example:8443/t.ics"), "uni.example");
        assert_eq!(host_of("https://user:pw@cal.example/x"), "cal.example");
    }

    #[test]
    fn feeds_are_recognised_in_pasted_text() {
        assert!(looks_like_feed("webcal://uni.example/timetable"));
        assert!(looks_like_feed("https://calendar.example/ical/abc/basic.ics"));
        assert!(looks_like_feed("https://uni.example/export?format=ics"));
        assert!(!looks_like_feed("https://uni.example/physics/topics"));
        assert!(!looks_like_feed("lunch tomorrow 1pm"));
        assert!(!looks_like_feed("https://mono.example/web/#share=m1.abc"));
    }

    #[test]
    fn error_codes_round_trip() {
        for e in [FeedError::BadUrl, FeedError::Network, FeedError::Timeout, FeedError::Http(404), FeedError::Cors, FeedError::Secure,
            FeedError::TooBig, FeedError::TooBigForBrowser, FeedError::NotCalendar, FeedError::Incomplete, FeedError::NoDownloader] {
            assert_eq!(FeedError::from_code(&e.code()), e);
            for lang in Lang::ALL {
                let m = e.message(crate::i18n::tr(lang));
                assert!(!m.is_empty() && !m.contains("{code}"), "{lang:?} {e:?}");
            }
        }
        assert_eq!(FeedError::from_code("something new"), FeedError::Network);
        assert!(FeedError::Http(403).message(crate::i18n::tr(Lang::En)).contains("403"));
    }

    #[test]
    fn curl_failures_are_explained() {
        assert_eq!(curl_error(Some(22), "curl: (22) The requested URL returned error: 404"), FeedError::Http(404));
        assert_eq!(curl_error(Some(56), "curl: (56) The requested URL returned error: 403 Forbidden"), FeedError::Http(403));
        assert_eq!(curl_error(Some(6), "curl: (6) Could not resolve host: nope.invalid"), FeedError::Network);
        assert_eq!(curl_error(Some(7), ""), FeedError::Network);
        assert_eq!(curl_error(Some(28), "curl: (28) Operation timed out"), FeedError::Timeout);
        assert_eq!(curl_error(Some(60), ""), FeedError::Secure);
        assert_eq!(curl_error(Some(63), ""), FeedError::TooBig);
        assert_eq!(curl_error(None, ""), FeedError::Network);
    }

    #[test]
    fn only_calendars_are_accepted() {
        assert_eq!(parse_feed(b"<!doctype html><title>Sign in</title>", at(16, 8)), Err(FeedError::NotCalendar));
        assert_eq!(parse_feed(b"", at(16, 8)), Err(FeedError::NotCalendar));
        assert_eq!(parse_feed(&[0xff, 0xfe, 0x00, 0x12], at(16, 8)), Err(FeedError::NotCalendar));
        // An empty calendar is still a calendar (a timetable between semesters).
        let (name, events) = parse_feed(b"\xEF\xBB\xBFbegin:vcalendar\r\nX-WR-CALNAME:Empty\r\nEND:VCALENDAR\r\n", at(16, 8)).unwrap();
        assert_eq!((name.as_deref(), events.len()), (Some("Empty"), 0));
        let (name, events) = parse_feed(feed(3, "Lecture").as_bytes(), at(16, 8)).unwrap();
        assert_eq!((name.as_deref(), events.len()), (Some("Uni timetable"), 3));
    }

    #[test]
    fn size_caps() {
        let big = vec![b'x'; MAX_BYTES + 1];
        assert_eq!(parse_feed(&big, at(16, 8)), Err(FeedError::TooBig));
        assert_eq!(parse_feed(feed(MAX_EVENTS + 1, "E").as_bytes(), at(16, 8)).err(), Some(FeedError::TooBig));
        assert_eq!(parse_feed(feed(MAX_EVENTS, "E").as_bytes(), at(16, 8)).map(|(_, e)| e.len()), Ok(MAX_EVENTS));
        let mut d = Data::default();
        d.migrate(&Default::default());
        let one = parse_feed(feed(1, "E").as_bytes(), at(16, 8)).unwrap().1;
        let many: Vec<Event> = std::iter::repeat_n(one[0].clone(), MAX_EVENTS + 1).collect();
        assert_eq!(check(&d, None, &many), Err(FeedError::TooBig));
        // The browser budget counts every subscription together.
        assert!(fits_in_browser(&d, None, &many[..1000]));
        assert!(!fits_in_browser(&d, None, &many[..10_000]));
    }

    #[test]
    fn refresh_replaces_events_and_keeps_the_calendar() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 5);
        let c = d.calendar(id).unwrap().clone();
        assert!(c.other && c.read_only && c.is_subscribed() && c.reminder == CalReminder::Off);
        let mine: Vec<&Event> = d.events.iter().filter(|e| e.calendar == id).collect();
        assert_eq!(mine.len(), 5);
        assert!(mine.iter().all(|e| e.reminders().is_empty()), "the feed's alarms are dropped");
        // The user hides it, renames and recolours it, and turns on reminders.
        d.settings.hidden_calendars.push(id);
        d.settings.focus_calendar = Some(id);
        {
            let c = d.calendar_mut(id).unwrap();
            c.name = "My uni".into();
            c.color = 9;
            c.reminder = CalReminder::Before(10);
        }
        let kept_id = d.events.iter().find(|e| e.calendar == id && e.title == "Lecture 0").unwrap().id;
        // The feed changes: one event gone, one renamed, two new.
        let mut text = feed(6, "Lecture");
        text = text.replace("SUMMARY:Lecture 1\r\n", "SUMMARY:Seminar 1\r\n");
        let (_, events) = parse_feed(text.as_bytes(), at(16, 12)).unwrap();
        let events: Vec<Event> = events.into_iter().filter(|e| e.title != "Lecture 2").collect();
        let before = d.events.len();
        assert_eq!(apply(&mut d, id, events, at(16, 12)), Ok(5));
        assert_eq!(d.events.len(), before);
        let c = d.calendar(id).unwrap();
        assert_eq!((c.id, c.name.as_str(), c.color), (id, "My uni", 9));
        assert!(d.settings.hidden_calendars.contains(&id) && d.settings.focus_calendar == Some(id));
        let s = c.subscription.as_ref().unwrap();
        assert_eq!((s.refreshed, s.tried, s.error.as_deref()), (Some(at(16, 12)), Some(at(16, 12)), None));
        let mine: Vec<&Event> = d.events.iter().filter(|e| e.calendar == id).collect();
        assert!(mine.iter().any(|e| e.title == "Seminar 1") && !mine.iter().any(|e| e.title == "Lecture 2"));
        assert!(mine.iter().all(|e| e.reminders() == vec![10]), "the calendar's reminder applies");
        assert_eq!(d.events.iter().find(|e| e.title == "Lecture 0").unwrap().id, kept_id, "unchanged events keep their id");
        // Ids stay unique and ahead of next_id.
        let ids: HashSet<Id> = d.events.iter().map(|e| e.id).chain(d.calendars.iter().map(|c| c.id)).collect();
        assert_eq!(ids.len(), d.events.len() + d.calendars.len());
        assert!(d.events.iter().all(|e| e.id < d.next_id));
        // Other calendars are untouched; an ordinary calendar can't be "refreshed".
        let work = d.calendars[0].id;
        assert_eq!(apply(&mut d, work, vec![], at(16, 13)), Ok(0));
    }

    #[test]
    fn errors_keep_the_old_events() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 4);
        let before = d.clone();
        // A failed download / a web page instead of the calendar / too many events.
        let failed = parse_feed(b"<html>Sign in</html>", at(16, 12)).and_then(|(_, ev)| apply(&mut d, id, ev, at(16, 12)));
        assert_eq!(failed, Err(FeedError::NotCalendar));
        assert_eq!(d, before, "nothing changes until the error is recorded");
        let one = d.events.iter().find(|e| e.calendar == id).unwrap().clone();
        assert_eq!(apply(&mut d, id, std::iter::repeat_n(one, MAX_EVENTS + 1).collect(), at(16, 12)), Err(FeedError::TooBig));
        assert_eq!(d, before);
        record_error(&mut d, id, FeedError::Http(404), at(16, 12));
        assert_eq!(d.events, before.events);
        let s = d.calendar(id).unwrap().subscription.clone().unwrap();
        assert_eq!((s.refreshed, s.tried, s.error.as_deref()), (Some(at(16, 8)), Some(at(16, 12)), Some("http:404")));
        let (updated, err) = status(Lang::En, &s, at(16, 12));
        assert_eq!(updated, "Updated 4 h ago");
        assert!(err.unwrap().contains("404"));
    }

    #[test]
    fn refresh_schedule() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 1);
        assert!(due(&d, at(16, 8) + Duration::minutes(59), true).is_empty());
        assert_eq!(due(&d, at(16, 9), true), vec![id], "at start: older than an hour");
        assert!(due(&d, at(16, 10), false).is_empty(), "while running: every three hours");
        assert_eq!(due(&d, at(16, 11), false), vec![id]);
        let mins = |m: i64| at(16, 11) + Duration::minutes(m);
        record_error(&mut d, id, FeedError::Http(500), at(16, 11));
        assert!(due(&d, mins(30), false).is_empty());
        assert_eq!(due(&d, at(16, 12), false), vec![id], "a failed feed is retried after an hour");
        assert_eq!(due(&d, at(15, 12), false), vec![id], "a clock set back doesn't block refreshes");
        assert!(shown_error(d.calendar(id).unwrap().subscription.as_ref().unwrap()).is_some());
        // No connection (e.g. right after waking from sleep): again after 2, 5 and 15 minutes,
        // quietly while the last refresh was good, then hourly and shown.
        let id2 = {
            let (_, events) = parse_feed(feed(1, "Other").as_bytes(), at(16, 8)).unwrap();
            add(&mut d, "https://club.example/c.ics".into(), "Club".into(), 4, events, at(16, 8))
        };
        let sub = |d: &Data| d.calendar(id2).unwrap().subscription.clone().unwrap();
        let mut t = 0;
        for (n, wait) in [(1, 2), (2, 5), (3, 15)] {
            record_error(&mut d, id2, FeedError::Network, mins(t));
            assert_eq!(sub(&d).fails, n);
            assert!(!due(&d, mins(t + wait - 1), false).contains(&id2), "failure {n}");
            assert!(due(&d, mins(t + wait), false).contains(&id2), "failure {n}");
            assert_eq!(shown_error(&sub(&d)), None, "not reported yet");
            assert_eq!(status(Lang::En, &sub(&d), mins(t)).1, None);
            t += wait;
        }
        record_error(&mut d, id2, FeedError::Timeout, mins(t));
        assert!(!due(&d, mins(t + 59), false).contains(&id2));
        assert!(due(&d, mins(t + 60), false).contains(&id2));
        assert_eq!(shown_error(&sub(&d)), Some(FeedError::Timeout));
        // A good refresh starts over.
        apply(&mut d, id2, vec![], mins(t + 60)).unwrap();
        assert_eq!((sub(&d).fails, sub(&d).error), (0, None));
        // A feed that never worked says so at once; one browsers may not read waits a day.
        record_error(&mut d, id2, FeedError::Cors, mins(t + 61));
        assert!(!due(&d, mins(t + 61) + Duration::hours(23), false).contains(&id2));
        assert!(!due(&d, mins(t + 61) + Duration::hours(23), true).contains(&id2), "not at every start either");
        assert!(due(&d, mins(t + 61) + Duration::hours(24), false).contains(&id2));
        let never = Subscription { url: "https://x.example/a.ics".into(), error: Some("network".into()), fails: 1, ..Default::default() };
        assert_eq!(shown_error(&never), Some(FeedError::Network));
        let s = Subscription { url: "https://x.example/a.ics".into(), ..Default::default() };
        assert_eq!(status(Lang::En, &s, at(16, 8)).0, "Not updated yet");
        let s = Subscription { refreshed: Some(at(16, 8)), ..s };
        assert_eq!(status(Lang::En, &s, at(16, 8)).0, "Updated just now");
        assert_eq!(status(Lang::En, &s, at(16, 8) + Duration::minutes(5)).0, "Updated 5 min ago");
    }

    #[test]
    fn undo_keeps_the_latest_feed() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 3);
        let snapshot = d.clone();
        // Later: the feed was refreshed (new events) and the user turned reminders on.
        let (_, events) = parse_feed(feed(4, "New").as_bytes(), at(16, 12)).unwrap();
        apply(&mut d, id, events, at(16, 12)).unwrap();
        let mut older = snapshot.clone();
        carry_feeds(&mut older, &d);
        let titles = |d: &Data| {
            let mut v: Vec<String> = d.events.iter().filter(|e| e.calendar == id).map(|e| e.title.clone()).collect();
            v.sort();
            v
        };
        assert_eq!(titles(&older), titles(&d), "undo doesn't bring an older copy of the feed back");
        assert_eq!(older.calendar(id).unwrap().subscription, d.calendar(id).unwrap().subscription);
        // Undoing the subscription itself still removes it; undoing its deletion brings it back.
        let mut before_sub = Data::default();
        before_sub.migrate(&Default::default());
        carry_feeds(&mut before_sub, &d);
        assert!(before_sub.calendar(id).is_none() && !before_sub.events.iter().any(|e| e.calendar == id));
        let mut gone = d.clone();
        gone.calendars.retain(|c| c.id != id);
        gone.events.retain(|e| e.calendar != id);
        let mut back = d.clone();
        carry_feeds(&mut back, &gone);
        assert_eq!(back, d);
    }

    #[test]
    fn old_data_still_loads() {
        let raw = r#"{"calendars":[{"id":7,"name":"Uni","other":true,"read_only":true}],"events":[]}"#;
        let d = Data::from_json(raw).unwrap();
        assert!(!d.calendar(7).unwrap().is_subscribed());
        let mut d2 = d.clone();
        let id = subscribed(&mut d2, 1);
        let json = serde_json::to_string(&d2).unwrap();
        assert!(!json.contains("\"subscription\":null"), "unsubscribed calendars store nothing new");
        let back = Data::from_json(&json).unwrap();
        assert_eq!(back.calendar(id).unwrap().subscription, d2.calendar(id).unwrap().subscription);
    }

    #[test]
    fn cut_off_downloads_are_not_taken() {
        let full = feed(3, "Lecture");
        // The connection closed inside the third event: the old events must stay.
        let cut = &full[..full.find("SUMMARY:Lecture 2").unwrap()];
        assert_eq!(parse_feed(cut.as_bytes(), at(16, 8)), Err(FeedError::Incomplete));
        assert_eq!(parse_feed(full.trim_end().to_lowercase().as_bytes(), at(16, 8)).map(|(_, e)| e.len()), Ok(3));
        assert!(FeedError::Incomplete.transient());
    }

    #[test]
    fn the_same_feed_whatever_the_case_of_its_host() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let (_, events) = parse_feed(feed(1, "E").as_bytes(), at(16, 8)).unwrap();
        let id = add(&mut d, "https://Uni.Example/t.ics".into(), "Uni".into(), 3, events, at(16, 8));
        assert_eq!(existing(&d, &candidates("https://uni.example/t.ics").unwrap()), Some(id));
        assert_eq!(existing(&d, &candidates("webcal://UNI.example/t.ics/").unwrap()), Some(id));
        // Paths and queries keep their case: another file is another feed.
        assert_eq!(existing(&d, &candidates("https://uni.example/T.ics").unwrap()), None);
        assert_eq!(feed_key("https://User@Cal.Example:8443/A/b?K=V"), "user@cal.example:8443/A/b?K=V");
    }

    /// A refresh that changes nothing changes nothing: no new ids, no new `next_id` (it is
    /// synced, so a moved counter would upload the whole calendar to the other devices).
    #[test]
    fn a_refresh_without_changes_leaves_the_data_alone() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 5);
        let (_, events) = parse_feed(feed(5, "Lecture").as_bytes(), at(16, 12)).unwrap();
        let before = d.clone();
        apply(&mut d, id, events, at(16, 12)).unwrap();
        assert_eq!(d.next_id, before.next_id);
        assert_eq!(d.events, before.events);
        assert_eq!(crate::sync::Doc::from_data(&d), crate::sync::Doc::from_data(&before), "nothing new to sync");
        // A new event takes one fresh id.
        let (_, events) = parse_feed(feed(6, "Lecture").as_bytes(), at(16, 15)).unwrap();
        apply(&mut d, id, events, at(16, 15)).unwrap();
        assert_eq!(d.next_id, before.next_id + 1);
    }

    /// A timetable kept in Google / Outlook: a weekly class, one moved and one cancelled.
    #[test]
    fn moved_and_cancelled_classes_follow_the_feed() {
        let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
            BEGIN:VEVENT\r\nUID:la@uni\r\nDTSTART:20261116T090000\r\nDTEND:20261116T103000\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Linear algebra\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:la@uni\r\nRECURRENCE-ID:20261123T090000\r\nDTSTART:20261124T140000\r\nDTEND:20261124T153000\r\nSUMMARY:Linear algebra\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:la@uni\r\nRECURRENCE-ID:20261130T090000\r\nDTSTART:20261130T090000\r\nSTATUS:CANCELLED\r\nSUMMARY:Linear algebra\r\nEND:VEVENT\r\n\
            END:VCALENDAR\r\n";
        let mut d = Data::default();
        d.migrate(&Default::default());
        let (_, events) = parse_feed(text.as_bytes(), at(16, 8)).unwrap();
        let id = add(&mut d, "https://uni.example/t.ics".into(), "Uni".into(), 3, events, at(16, 8));
        let day = |n: u32| NaiveDate::from_ymd_opt(2026, 11, n).unwrap();
        let starts: Vec<NaiveDateTime> = d
            .events
            .iter()
            .filter(|e| e.calendar == id)
            .flat_map(|e| crate::cal::occurrences_of(e, day(23), NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()))
            .map(|o| o.start)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(starts, vec![at(24, 14), NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(9, 0, 0).unwrap()]);
    }

    /// What App::commit_keeping / do_undo / do_redo do with the history, without the signals.
    struct History {
        undo: Vec<Data>,
        redo: Vec<Data>,
    }

    impl History {
        fn new() -> History {
            History { undo: vec![], redo: vec![] }
        }
        fn commit(&mut self, d: &mut Data, keep: KeepFeeds, f: impl FnOnce(&mut Data)) {
            let snap = snapshot(d, keep);
            f(d);
            if !same_but_feeds(d, &snap) {
                self.undo.push(snap);
                self.redo.clear();
            }
        }
        fn undo(&mut self, d: &mut Data) {
            let prev = self.undo.pop().unwrap();
            self.redo.push(crate::state::restore_step(d, prev));
        }
        fn redo(&mut self, d: &mut Data) {
            let next = self.redo.pop().unwrap();
            self.undo.push(crate::state::restore_step(d, next));
        }
        /// Events of calendar `id` held anywhere in the history.
        fn copies(&self, id: Id) -> usize {
            self.undo.iter().chain(&self.redo).map(|s| s.events.iter().filter(|e| e.calendar == id).count()).sum()
        }
    }

    /// Undo history leaves feed events out (a big feed in each of 120 steps would cost
    /// hundreds of MB), also after undo / redo; undo still shows the latest feed, and undoing
    /// an unsubscribe (or redoing a subscribe) brings the calendar back with its events.
    #[test]
    fn undo_history_holds_no_copies_of_feeds() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 500);
        let mut h = History::new();
        let own = d.calendars[0].id;
        let mine = |i: usize| {
            move |d: &mut Data| {
                let e = Event { id: d.new_id(), calendar: own, title: format!("Mine {i}"), ..d.events.iter().find(|e| e.calendar == id).unwrap().clone() };
                d.events.push(e);
            }
        };
        for i in 0..10 {
            h.commit(&mut d, KeepFeeds::None, mine(i));
        }
        // A change that changes nothing is no step; feed events alone don't count either.
        h.commit(&mut d, KeepFeeds::None, |_: &mut Data| {});
        assert_eq!(h.undo.len(), 10);
        assert_eq!(h.copies(id), 0, "no feed events in history");
        // Undo / redo back and forth: neither stack takes a copy of the feed, and nothing is lost.
        let by_id = |d: &Data| {
            let mut d = d.clone();
            d.events.sort_by_key(|e| e.id);
            d
        };
        let before = by_id(&d);
        for _ in 0..10 {
            h.undo(&mut d);
        }
        assert_eq!((h.undo.len(), h.redo.len(), h.copies(id)), (0, 10, 0));
        assert_eq!(d.events.iter().filter(|e| e.calendar == id).count(), 500, "the feed stays");
        for _ in 0..10 {
            h.redo(&mut d);
        }
        assert_eq!((h.undo.len(), h.redo.len(), h.copies(id)), (10, 0, 0));
        assert_eq!(by_id(&d), before);
        for _ in 0..3 {
            h.undo(&mut d);
            h.redo(&mut d);
        }
        h.undo(&mut d);
        h.undo(&mut d);
        h.redo(&mut d);
        assert_eq!(h.copies(id), 0);
        // A new step after that: still none (commit clears only redo).
        h.commit(&mut d, KeepFeeds::None, mine(10));
        assert_eq!((h.undo.len(), h.redo.len(), h.copies(id)), (10, 0, 0));
        // The feed is refreshed meanwhile (outside history); then the user unsubscribes.
        let (_, events) = parse_feed(feed(3, "New").as_bytes(), at(16, 12)).unwrap();
        apply(&mut d, id, events, at(16, 12)).unwrap();
        h.commit(&mut d, KeepFeeds::One(id), |d: &mut Data| {
            d.calendars.retain(|c| c.id != id);
            d.events.retain(|e| e.calendar != id);
        });
        assert_eq!(h.undo.len(), 11);
        assert_eq!(h.undo[10].events.iter().filter(|e| e.calendar == id).count(), 3, "the unsubscribe step keeps them");
        let titles = |d: &Data| {
            let mut v: Vec<String> = d.events.iter().filter(|e| e.calendar == id).map(|e| e.title.clone()).collect();
            v.sort();
            v
        };
        // Undo the unsubscribe: back, with the latest feed (offline: nothing to download).
        h.undo(&mut d);
        assert!(d.calendar(id).is_some_and(|c| c.is_subscribed()));
        assert_eq!(titles(&d), vec!["New 0", "New 1", "New 2"]);
        assert!(d.calendar(id).unwrap().subscription.as_ref().unwrap().refreshed.is_some(), "no need to read it again");
        assert_eq!(h.copies(id), 0, "nothing to keep: the live data has it");
        // Redo it, then undo it again: the step that can bring it back keeps it.
        h.redo(&mut d);
        assert!(d.calendar(id).is_none());
        assert_eq!(h.copies(id), 3);
        h.undo(&mut d);
        assert_eq!(titles(&d), vec!["New 0", "New 1", "New 2"]);
        assert_eq!(h.copies(id), 0);
        // Further back: still the latest feed, not the one of that time.
        h.undo(&mut d);
        h.undo(&mut d);
        assert_eq!(titles(&d), vec!["New 0", "New 1", "New 2"]);
        assert_eq!(d.events.iter().filter(|e| e.calendar == own && e.title.starts_with("Mine")).count(), 8);
        assert_eq!(h.copies(id), 0);
        // Undoing a subscribe keeps that feed for redo (offline too), and only that one.
        let (_, events) = parse_feed(feed(4, "Club").as_bytes(), at(16, 13)).unwrap();
        let mut club = 0;
        h.commit(&mut d, KeepFeeds::None, |d: &mut Data| club = add(d, "https://club.example/c.ics".into(), "Club".into(), 4, events, at(16, 13)));
        assert_eq!(h.copies(club), 0);
        h.undo(&mut d);
        assert!(d.calendar(club).is_none());
        assert_eq!((h.copies(club), h.copies(id)), (4, 0));
        h.redo(&mut d);
        assert_eq!(d.events.iter().filter(|e| e.calendar == club).count(), 4);
        assert!(!due(&d, at(16, 13), false).contains(&club), "no need to read it again");
        assert_eq!((h.copies(club), h.copies(id)), (0, 0));
        // A snapshot that brings back a subscription without its events: read again soon.
        let mut gone = d.clone();
        gone.calendars.retain(|c| c.id != id);
        gone.events.retain(|e| e.calendar != id);
        let mut stripped = snapshot(&d, KeepFeeds::None);
        carry_feeds(&mut stripped, &gone);
        assert!(due(&stripped, at(16, 12), false).contains(&id));
        // Whole-data replacements keep everything.
        assert_eq!(snapshot(&d, KeepFeeds::All), d);
    }

    /// Settings are not part of history: a subscription that undo or redo brings back takes
    /// General's current default reminder, not the one it had when it left.
    #[test]
    fn restored_feeds_follow_the_reminder_settings() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let id = subscribed(&mut d, 3);
        let mut h = History::new();
        h.commit(&mut d, KeepFeeds::None, |d: &mut Data| {
            d.calendar_mut(id).unwrap().reminder = CalReminder::Inherit;
            apply_reminders(d, id);
        });
        // General → default reminder, as settings.rs does it (outside history).
        let set_default = |d: &mut Data, r: Option<u32>| {
            d.settings.default_reminder = r;
            let inherit: Vec<Id> = d.calendars.iter().filter(|c| c.is_subscribed() && c.reminder == CalReminder::Inherit).map(|c| c.id).collect();
            for id in inherit {
                apply_reminders(d, id);
            }
        };
        let reminders = |d: &Data| -> Vec<Vec<u32>> { d.events.iter().filter(|e| e.calendar == id).map(Event::reminders).collect() };
        set_default(&mut d, Some(10));
        assert_eq!(reminders(&d), vec![vec![10]; 3]);
        h.commit(&mut d, KeepFeeds::One(id), |d: &mut Data| {
            d.calendars.retain(|c| c.id != id);
            d.events.retain(|e| e.calendar != id);
        });
        set_default(&mut d, None);
        h.undo(&mut d);
        assert_eq!(d.reminder_for(id), None);
        assert_eq!(reminders(&d), vec![Vec::<u32>::new(); 3], "undo of the unsubscribe");
        h.redo(&mut d);
        set_default(&mut d, Some(30));
        h.undo(&mut d);
        assert_eq!(reminders(&d), vec![vec![30]; 3], "undo after a redo");
        // Further back, to before "As in General": the calendar's own setting (Off) again.
        h.undo(&mut d);
        assert_eq!(reminders(&d), vec![Vec::<u32>::new(); 3]);
        h.redo(&mut d);
        assert_eq!(reminders(&d), vec![vec![30]; 3]);
    }

    /// The real curl against a tiny local server: arguments, HTTP errors and the size cap.
    #[test]
    fn curl_downloads() {
        use std::io::{Read, Write};
        if crate::platform::curl().arg("--version").output().is_err() {
            return; // no curl on this machine
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = feed(2, "Lecture");
        let expected = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(4) {
                let Ok(mut s) = stream else { continue };
                let mut req = [0u8; 2048];
                let n = s.read(&mut req).unwrap_or(0);
                let req = String::from_utf8_lossy(&req[..n]).to_string();
                // Brackets and braces reach the server as written (not as curl's URL globs).
                let reply = if req.starts_with("GET /t.ics ") || req.starts_with("GET /t.ics?f[0]=x&g={a}&r=[1-3] ") {
                    assert!(req.contains("User-Agent: Mono calendar"));
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/calendar\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                } else if req.starts_with("GET /big.ics ") {
                    // No length announced: the cap applies while reading.
                    let mut r = String::from("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                    r.push_str(&"x".repeat(MAX_BYTES + 10));
                    r
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                };
                let _ = s.write_all(reply.as_bytes());
            }
        });
        let got = curl_get(&format!("http://127.0.0.1:{port}/t.ics")).unwrap();
        assert_eq!(parse_feed(&got, at(16, 8)).unwrap().1.len(), 2);
        // Drupal / PHP-style queries: one download of this very link, not "not a link".
        let got = curl_get(&format!("http://127.0.0.1:{port}/t.ics?f[0]=x&g={{a}}&r=[1-3]")).unwrap();
        assert_eq!(got, expected.as_bytes(), "a single copy of the feed");
        assert_eq!(curl_get(&format!("http://127.0.0.1:{port}/missing.ics")), Err(FeedError::Http(404)));
        assert_eq!(curl_get(&format!("http://127.0.0.1:{port}/big.ics")), Err(FeedError::TooBig));
        assert_eq!(curl_get("file:///etc/hosts"), Err(FeedError::BadUrl));
    }
}
