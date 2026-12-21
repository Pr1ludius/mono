//! Reminders and the morning summary as real macOS notifications. They are handed to the
//! system ahead of time (UserNotifications), so they arrive while Mono is closed or quit.
//!
//! The pure part — which notifications to schedule for given data at a given time — is plain
//! Rust and unit-tested. The framework part ([`sys`]) only runs inside an app bundle: outside
//! one (`cargo run`, `cargo test`) UNUserNotificationCenter aborts the process, so there is
//! nothing to do and the old path (`platform::notify`) stays in charge.
//!
//! The plan is replaced 2 s after the last change to the data or settings (at once when Mono's
//! window is left, and before Mono quits), once a day, when the clock's time zone offset
//! changes, and when Mono's window comes to the front (permission may have changed in System
//! Settings).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::model::{Data, Id, Settings, SoundPack, SoundSource};
use crate::platform;
use crate::state::App;

/// Every request Mono adds has an identifier starting with this.
const PREFIX: &str = "mono.";
/// How far ahead reminders are handed to the system.
const LOOKAHEAD_DAYS: i64 = 7;
/// At most this many reminders at a time, nearest first (macOS keeps 64 pending requests per
/// app; the morning summaries take two more).
const MAX_REMINDERS: usize = 60;
/// Morning summaries scheduled ahead.
const SUMMARY_DAYS: usize = 2;
/// Wait this long after the last change before rescheduling (typing a title is many changes).
const DEBOUNCE_MS: u32 = 2000;

// ---------------------------------------------------------------------------
// What to schedule (pure)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Reminder,
    Summary,
}

/// One notification for the system to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub id: String,
    /// When it appears, as wall-clock time in the clock's time zone.
    pub at: NaiveDateTime,
    pub title: String,
    pub body: String,
    pub kind: Kind,
    /// The sound it comes with.
    pub tone: Tone,
}

/// The sound of a notification the system shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// macOS's own notification sound.
    System,
    Silent,
    /// A pack's version, from the app bundle (`assets/sounds/`, see [`pack_file`]).
    Pack(SoundPack),
    /// Your own reminder sound, made into ~/Library/Sounds/[`YOURS_FILE`].
    Yours,
}

/// The bundled notification sound of a pack: "mono-crystal-reminder.caf".
pub fn pack_file(p: SoundPack, kind: Kind) -> String {
    let k = match kind {
        Kind::Reminder => "reminder",
        Kind::Summary => "summary",
    };
    format!("mono-{}-{k}.caf", p.key())
}

/// What a reminder or the morning summary sounds like when the system shows it: the sound
/// chosen in Settings → Customization (the system's own while Mono's sounds are switched off,
/// as before there was a choice). `yours`: your own reminder sound is ready in ~/Library/Sounds;
/// until then, and for a file chosen for the summary, the system's sound.
pub fn tone(s: &Settings, kind: Kind, yours: bool) -> Tone {
    if !s.sound {
        return Tone::System;
    }
    let name = match kind {
        Kind::Reminder => "reminder",
        Kind::Summary => "summary",
    };
    if s.sounds.gain(name) <= 0.0 {
        return Tone::Silent;
    }
    match s.sounds.source(name) {
        SoundSource::Off => Tone::Silent,
        SoundSource::Pack(p) => Tone::Pack(p),
        SoundSource::File(_) if kind == Kind::Reminder && yours => Tone::Yours,
        SoundSource::File(_) => Tone::System,
    }
}

/// "mono.rem.<event>.<occurrence start>.<minutes before>" — one per reminder of an occurrence,
/// so rescheduling replaces it instead of adding a second one.
pub fn reminder_id(event: Id, start: NaiveDateTime, minutes: i64) -> String {
    format!("{PREFIX}rem.{event}.{}.{minutes}", start.and_utc().timestamp())
}

/// "mono.sum.20261117"
pub fn summary_id(day: NaiveDate) -> String {
    format!("{PREFIX}sum.{}", day.format("%Y%m%d"))
}

/// The event and occurrence date a reminder identifier points at.
fn parse_reminder_id(id: &str) -> Option<(Id, NaiveDate)> {
    let mut it = id.strip_prefix(PREFIX)?.strip_prefix("rem.")?.split('.');
    let event = it.next()?.parse().ok()?;
    let start = chrono::DateTime::from_timestamp(it.next()?.parse().ok()?, 0)?.naive_utc();
    Some((event, start.date()))
}

/// Everything to hand to the system now: the nearest reminders, then the morning summaries.
pub fn plan(d: &Data, now: NaiveDateTime) -> Vec<Planned> {
    let mut v = reminders(d, now);
    v.extend(summaries(d, now));
    v
}

/// Reminders that fire within the next week, nearest first, at most [`MAX_REMINDERS`].
/// The holidays calendar is left out (it never has reminders of its own).
fn reminders(d: &Data, now: NaiveDateTime) -> Vec<Planned> {
    let s = &d.settings;
    if !s.notifications {
        return vec![];
    }
    let until = now + Duration::days(LOOKAHEAD_DAYS);
    let untitled = tr(s.lang).new_event;
    let holidays: HashSet<Id> = d.calendars.iter().filter(|c| crate::holiday_cal::is_holidays(c)).map(|c| c.id).collect();
    let sound = tone(s, Kind::Reminder, yours_ready(s));
    // A reminder days before its event: look that much further for occurrences.
    let to = until.date() + Duration::days(crate::state::data_reminder_horizon(d));
    // (Round 15 perf: only events with a reminder are expanded.)
    let mut v: Vec<Planned> = crate::cal::occurrences_where(d, now.date(), to, |e| e.has_reminders())
        .into_iter()
        .map(|(o, e)| (e, o))
        .filter(|(e, _)| !holidays.contains(&e.calendar))
        .flat_map(|(e, o)| {
            let title = if e.title.trim().is_empty() { untitled.to_string() } else { e.title.clone() };
            // (Negative: later on an all-day event's own day.)
            e.alarms().into_iter().filter_map(move |r| {
                let at = o.start - Duration::minutes(r);
                (at > now && at <= until).then(|| Planned {
                    id: reminder_id(o.id, o.start, r),
                    at,
                    title: title.clone(),
                    body: crate::state::reminder_when(s.lang, r, o.start, o.all_day, at.date(), s.use_24h),
                    kind: Kind::Reminder,
                    tone: sound,
                })
            })
        })
        .collect();
    v.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    v.truncate(MAX_REMINDERS);
    v
}

/// When the morning summary of `day` goes out.
fn summary_time(s: &Settings, day: NaiveDate) -> NaiveDateTime {
    let mins = (s.summary_at as u32).min(24 * 60 - 1);
    day.and_time(NaiveTime::from_hms_opt(mins / 60, mins % 60, 0).unwrap_or_default())
}

/// The next [`SUMMARY_DAYS`] morning summaries, each with the plan of its own day.
fn summaries(d: &Data, now: NaiveDateTime) -> Vec<Planned> {
    let s = &d.settings;
    if !(s.onboarded && s.morning_summary && s.notifications) {
        return vec![];
    }
    let untitled = tr(s.lang).new_event;
    (0..=SUMMARY_DAYS as i64)
        .map(|i| now.date() + Duration::days(i))
        // Today's has gone out already when it was sent while Mono was open.
        .filter(|day| s.summary_sent != Some(*day))
        .map(|day| summary_time(s, day))
        .filter(|at| *at > now)
        .take(SUMMARY_DAYS)
        .map(|at| {
            let (title, body) = crate::summary::notification(s.lang, d, at, untitled);
            Planned { id: summary_id(at.date()), at, title, body, kind: Kind::Summary, tone: tone(s, Kind::Summary, false) }
        })
        .collect()
}

/// When the system shows a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// At this wall-clock time in whatever time zone the Mac is in by then (a calendar trigger
    /// without a time zone): stays right when the Mac changes zone, even while Mono is quit.
    Floating(NaiveDateTime),
    /// At this moment (UTC seconds since 1970).
    At(i64),
}

/// How to hand over a request that fires at clock time `at` (the moment `utc`). `floating`:
/// Mono's clock follows the system time zone, so its events are wall-clock times that move
/// along when the Mac changes zone — and so do their reminders. With a zone chosen in
/// Settings events are fixed moments, and so are the requests. (Not floating either when the
/// Mac's calendar isn't the Gregorian one: the system reads the date in that calendar.)
fn trigger_for(at: NaiveDateTime, utc: NaiveDateTime, floating: bool) -> Trigger {
    if floating {
        Trigger::Floating(at)
    } else {
        Trigger::At(utc.and_utc().timestamp())
    }
}

/// A planned notification as handed to the system.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    p: Planned,
    trigger: Trigger,
    /// Seconds from now (for [`Trigger::At`]).
    secs: f64,
}

/// The plan as requests. One due in under a second is left to the clock loop.
fn requests(planned: Vec<Planned>, now_utc: NaiveDateTime, to_utc: impl Fn(NaiveDateTime) -> NaiveDateTime, floating: bool) -> Vec<Request> {
    planned
        .into_iter()
        .filter_map(|p| {
            let utc = to_utc(p.at);
            let secs = (utc - now_utc).num_milliseconds() as f64 / 1000.0;
            (secs >= 1.0).then(|| Request { trigger: trigger_for(p.at, utc, floating), p, secs })
        })
        .collect()
}

/// What a request looks like to the system: identifier, trigger, title, body and sound.
type Sig = (String, Trigger, String, String, Tone);

fn sig(r: &Request) -> Sig {
    (r.p.id.clone(), r.trigger, r.p.title.clone(), r.p.body.clone(), r.p.tone)
}

/// Compared with what was handed over last: the identifiers to take back, and the requests
/// that are new or changed.
fn diff<'a>(last: &[Sig], next: &'a [Request]) -> (Vec<String>, Vec<&'a Request>) {
    let keep: HashSet<&str> = next.iter().map(|r| r.p.id.as_str()).collect();
    let gone = last.iter().filter(|s| !keep.contains(s.0.as_str())).map(|s| s.0.clone()).collect();
    let before: HashMap<&str, &Sig> = last.iter().map(|s| (s.0.as_str(), s)).collect();
    let changed = next.iter().filter(|r| before.get(r.p.id.as_str()).is_none_or(|s| **s != sig(r))).collect();
    (gone, changed)
}

/// Should a request that fired at `at` still count as shown by the system at `now`? As long
/// as the clock loop may still look at it: a reminder for 2 minutes, the morning summary for
/// up to 2 hours (`summary::notification_due`). Forgotten earlier, Mono would post it again.
fn remember(id: &str, at: NaiveDateTime, now: NaiveDateTime) -> bool {
    let summary = id.starts_with(&format!("{PREFIX}sum."));
    let keep = Duration::minutes(if summary { crate::summary::NOTIFY_LATE_MIN } else { 0 } + 10);
    at <= now && now - at < keep
}

/// Minutes the clock is ahead of UTC.
fn offset_min(clock: NaiveDateTime, utc: NaiveDateTime) -> i64 {
    ((clock - utc).num_seconds() as f64 / 60.0).round() as i64
}

/// How a notification is shown while Mono is the active app (otherwise the system shows it
/// as usual: banner, Notification Center, sound).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Present {
    /// Banner, Notification Center and sound.
    Full,
    /// Only into Notification Center: Mono's own banner and sound are on screen.
    Quiet,
}

/// Up to this many seconds after its time, a reminder shown while Mono's window is in front
/// is sure to get Mono's own banner and chime: the clock loop looks at least once a minute,
/// and still takes a reminder up to 2 minutes late (`App::check_reminders`).
const QUIET_LATE_SECS: i64 = 60;

fn is_reminder(id: &str) -> bool {
    id.starts_with(&format!("{PREFIX}rem."))
}

/// `late`: seconds since the request's time (None: not known — it fired long ago). Delivered
/// late — the Mac was asleep at the time, say — Mono's own banner would not come any more, so
/// the system shows it in full even with Mono in front. `mono_first`: Mono's banner and chime
/// for this reminder came already.
fn presentation(id: &str, window_in_front: bool, late: Option<i64>, mono_first: bool) -> Present {
    let on_time = late.is_some_and(|s| s < QUIET_LATE_SECS);
    if is_reminder(id) && (mono_first || (window_in_front && on_time)) {
        Present::Quiet
    } else {
        Present::Full
    }
}

/// Whose sound a reminder gets (one sound per reminder).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// The system's: it showed the reminder in full (see [`presentation`]).
    System,
    /// Mono's chime: its banner came first, or the system showed the reminder quietly.
    Mono,
}

/// The system is about to show `id`: how, given whose sound each reminder got (`sounded`).
fn present(sounded: &mut HashMap<String, By>, id: &str, window_in_front: bool, late: Option<i64>) -> Present {
    let p = presentation(id, window_in_front, late, sounded.get(id) == Some(&By::Mono));
    if is_reminder(id) {
        sounded.entry(id.to_string()).or_insert(if p == Present::Full { By::System } else { By::Mono });
    }
    p
}

/// Mono shows its own banner for reminder `id`, which the system shows too: does the system
/// play the sound (Mono doesn't chime then)? Behind Mono's window in front the system shows a
/// reminder that is on time without sound, and Mono's chime is the one.
fn system_sounds(sounded: &mut HashMap<String, By>, id: &str, window_in_front: bool) -> bool {
    match sounded.get(id) {
        Some(by) => *by == By::System,
        None if window_in_front => {
            sounded.insert(id.to_string(), By::Mono);
            false
        }
        None => true,
    }
}

// ---------------------------------------------------------------------------
// State shared with the clock loop and the framework's callbacks
// ---------------------------------------------------------------------------

/// What macOS says about Mono's notifications (for Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// Not known yet, or not running as an app bundle.
    Unknown,
    /// Never asked.
    NotAsked,
    Denied,
    Allowed,
}

/// For Settings: redraws when the answer changes.
static AUTH: GlobalSignal<Auth> = Signal::global(|| Auth::Unknown);

/// Round 45 — how macOS shows Mono's notifications once allowed, as chosen in System Settings →
/// Notifications → Mono. Allowed is not enough for a reminder to pop up: with the style "None"
/// they only go to Notification Center, and a scheduled summary holds them back for later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Not known (not allowed, or not asked yet).
    Unknown,
    /// As banners or alerts: they pop up.
    PopUp,
    /// Only into Notification Center: nothing pops up.
    CenterOnly,
    /// Held for a scheduled summary: they come later, gathered.
    Summary,
    /// Nowhere at all: no banner, and not in Notification Center.
    Nowhere,
}

/// What macOS's settings for Mono mean (the values of UNAlertStyle and UNNotificationSetting:
/// style 0 none, 1 banners, 2 alerts; a setting 0 not supported, 1 off, 2 on).
fn shown_of(style: isize, alerts: isize, center: isize, scheduled: isize) -> Shown {
    if scheduled == 2 {
        Shown::Summary
    } else if style != 0 && alerts != 1 {
        Shown::PopUp
    } else if center != 1 {
        Shown::CenterOnly
    } else {
        Shown::Nowhere
    }
}

static SHOWN: GlobalSignal<Shown> = Signal::global(|| Shown::Unknown);

/// How macOS shows Mono's notifications (for Settings).
pub fn shown() -> Shown {
    *SHOWN.read()
}

/// Round 45 — Settings' "Send a test notification", and how it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestNote {
    Idle,
    Sending,
    /// Handed to macOS: it shows in a second.
    Sent,
    /// Not allowed (or the prompt was not answered).
    NotAllowed,
    /// macOS didn't take it (its reason).
    Failed(String),
}

static TEST_NOTE: GlobalSignal<TestNote> = Signal::global(|| TestNote::Idle);

pub fn test_note() -> TestNote {
    TEST_NOTE.read().clone()
}

/// Send one notification now (in a second), shown in full even with Mono in front, with the
/// reminders' sound: what a reminder looks and sounds like when it comes. Asks for permission
/// first if it never was.
pub fn send_test(app: App) {
    dioxus::core::spawn_forever(async move {
        *TEST_NOTE.write() = TestNote::Sending;
        let note = test_once(app).await;
        if crate::update::test_window() {
            eprintln!("test notification: {note:?}");
        }
        *TEST_NOTE.write() = note;
    });
}

async fn test_once(app: App) -> TestNote {
    if sys::center().is_none() {
        return TestNote::Failed(String::new());
    }
    let Some(mut auth) = sys::status().await.map(|s| s.0) else { return TestNote::Failed(String::new()) };
    if auth == Auth::NotAsked && !crate::update::test_window() {
        ASKED.store(true, Ordering::Relaxed);
        sys::request();
        // The prompt waits for the user: look again now and then, for a minute. (Not on
        // `answered_signal`: it wakes one waiter, and the scheduler must get it.)
        for _ in 0..120 {
            platform::sleep_ms(500).await;
            auth = sys::status().await.map(|s| s.0).unwrap_or(Auth::Unknown);
            if auth != Auth::NotAsked {
                break;
            }
        }
    }
    if auth != Auth::Allowed {
        return TestNote::NotAllowed;
    }
    let s = app.data.peek().settings.clone();
    let t = tr(s.lang);
    let p = Planned {
        // Not under PREFIX: the scheduler takes back pending "mono." requests it didn't plan,
        // and this one is due in a second. Not a reminder either, so it shows in full even with
        // Mono in front (see `presentation`).
        id: format!("mono-test.{}", chrono::Utc::now().timestamp_millis()),
        at: platform::now(),
        title: t.notif_test_title.to_string(),
        body: t.notif_test_body.to_string(),
        kind: Kind::Reminder,
        tone: tone(&s, Kind::Reminder, yours_ready(&s)),
    };
    let r = Request { p, trigger: Trigger::At(0), secs: 1.0 };
    match sys::add_now(&r).await {
        Some(None) => TestNote::Sent,
        Some(Some(e)) => TestNote::Failed(e),
        None => TestNote::Failed(String::new()),
    }
}
/// The same, readable from anywhere: notifications are being scheduled with the system…
static ALLOWED: AtomicBool = AtomicBool::new(false);
/// …or are not wanted at all.
static DENIED: AtomicBool = AtomicBool::new(false);
/// Asked for permission in this run already (macOS remembers the answer; ask once).
static ASKED: AtomicBool = AtomicBool::new(false);
/// Mono's main window is the key window (its own banner is in sight).
static FRONT: AtomicBool = AtomicBool::new(false);
/// When this run of Mono started (UTC: still right after the Mac changes time zone).
static STARTED: OnceLock<NaiveDateTime> = OnceLock::new();
/// Requests handed to the system, with when they fire (kept a little past that, for the
/// clock loop that checks the same minute).
static SCHEDULED: Mutex<Option<HashMap<String, NaiveDateTime>>> = Mutex::new(None);
/// Reminders whose sound has been played, and by whom (see [`present`], [`system_sounds`]);
/// kept as long as [`SCHEDULED`] knows them. Locked only after `SCHEDULED`, never before.
static SOUNDED: Mutex<Option<HashMap<String, By>>> = Mutex::new(None);
/// Notifications clicked in Notification Center, waiting for the main thread.
static CLICKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn clicked_signal() -> &'static tokio::sync::Notify {
    static N: OnceLock<tokio::sync::Notify> = OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// The permission prompt was answered.
fn answered_signal() -> &'static tokio::sync::Notify {
    static N: OnceLock<tokio::sync::Notify> = OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// Mono's permission as macOS reports it.
pub fn auth() -> Auth {
    *AUTH.read()
}

/// Is Mono's main window in front (so its own reminder banner is seen)?
pub fn window_in_front() -> bool {
    FRONT.load(Ordering::Relaxed)
}

/// The user turned Mono's notifications off in System Settings: Mono doesn't post any of its
/// own either (its banner and sound inside the window stay).
pub fn denied() -> bool {
    DENIED.load(Ordering::Relaxed)
}

/// Was this reminder handed to the system (which then shows it itself)?
pub fn covers_reminder(event: Id, start: NaiveDateTime, minutes: i64) -> bool {
    covers(&reminder_id(event, start, minutes), start - Duration::minutes(minutes))
}

/// Mono shows its own banner for a reminder the system shows too ([`covers_reminder`]): does
/// the system play the sound, so Mono doesn't chime as well? Not when the system showed it
/// quietly, nor while Mono's window is in front — unless it came late and the system showed
/// it in full.
pub fn system_sounds_reminder(event: Id, start: NaiveDateTime, minutes: i64) -> bool {
    let id = reminder_id(event, start, minutes);
    match SOUNDED.lock() {
        Ok(mut s) => system_sounds(s.get_or_insert_with(HashMap::new), &id, window_in_front()),
        Err(_) => !window_in_front(),
    }
}

/// How the system shows `id`, which it is about to (from the delegate, on a queue of the
/// system's: only thread-safe state).
fn present_now(id: &str) -> Present {
    let at = SCHEDULED.lock().ok().and_then(|s| s.as_ref()?.get(id).copied());
    // As moments: right after a change of zone, and for either kind of trigger.
    let late = at.map(|at| (chrono::Utc::now().naive_utc() - platform::clock_to_utc(at)).num_seconds());
    let front = window_in_front();
    match SOUNDED.lock() {
        Ok(mut s) => present(s.get_or_insert_with(HashMap::new), id, front, late),
        Err(_) => presentation(id, front, late, false),
    }
}

/// Was the morning summary of `day` handed to the system?
pub fn covers_summary(s: &Settings, day: NaiveDate) -> bool {
    covers(&summary_id(day), summary_time(s, day))
}

fn covers(id: &str, at: NaiveDateTime) -> bool {
    if !ALLOWED.load(Ordering::Relaxed) {
        return false;
    }
    if SCHEDULED.lock().ok().is_some_and(|s| s.as_ref().is_some_and(|m| m.contains_key(id))) {
        return true;
    }
    // Due before this run started: the run before had scheduled it, and the system showed it.
    // (Compared as moments: after a trip west the clock reads earlier than at the start, and
    // a reminder still to come must not count as shown.)
    STARTED.get().is_some_and(|s| platform::clock_to_utc(at) < *s)
}

/// A request could not be added after all: let the clock loop notify the old way.
fn forget(id: &str) {
    if let Ok(mut s) = SCHEDULED.lock() {
        if let Some(m) = s.as_mut() {
            m.remove(id);
        }
    }
}

/// These requests are now with the system (what fired a moment ago stays known to the clock
/// loop, see [`remember`]).
fn record(reqs: &[Request], now: NaiveDateTime) {
    if let Ok(mut s) = SCHEDULED.lock() {
        let m = s.get_or_insert_with(HashMap::new);
        m.retain(|id, at| remember(id, *at, now));
        m.extend(reqs.iter().map(|r| (r.p.id.clone(), r.p.at)));
        // Who sounded a reminder only matters while it is known here.
        if let Ok(mut d) = SOUNDED.lock() {
            if let Some(d) = d.as_mut() {
                d.retain(|id, _| m.contains_key(id));
            }
        }
    }
}

/// Calls to the system whose answer hasn't come yet (counted so quitting can wait for them).
static IN_FLIGHT: Mutex<usize> = Mutex::new(0);
static ANSWERED: Condvar = Condvar::new();

fn in_flight() -> std::sync::MutexGuard<'static, usize> {
    IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner())
}

/// A call went out to the system…
fn begin() {
    *in_flight() += 1;
}

/// …and its answer came (on a queue of the system's).
fn answered() {
    let mut n = in_flight();
    *n = n.saturating_sub(1);
    ANSWERED.notify_all();
}

/// Block until every call has been answered, or `max` has passed.
fn wait_answered(max: std::time::Duration) {
    let n = in_flight();
    let _ = ANSWERED.wait_timeout_while(n, max, |n| *n > 0);
}

fn set_auth(a: Auth) {
    ALLOWED.store(a == Auth::Allowed, Ordering::Relaxed);
    DENIED.store(a == Auth::Denied, Ordering::Relaxed);
    if *AUTH.peek() != a {
        *AUTH.write() = a;
    }
}

/// What was last handed to the system, to skip work when nothing changed.
struct Last {
    day: NaiveDate,
    at_ms: f64,
    /// Minutes the clock was ahead of UTC (see [`tick`]).
    offset: i64,
    sig: Vec<Sig>,
    /// More reminders were due than could be scheduled: top up regularly.
    capped: bool,
}

thread_local! {
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    /// A run with `ask` came in while another was busy.
    static ASK_AGAIN: Cell<bool> = const { Cell::new(false) };
    static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    /// Counts changes to the data; a debounced run only goes ahead while it is the latest.
    static GEN: Cell<u64> = const { Cell::new(0) };
    /// A change hasn't reached the plan yet (its run is waiting out the debounce).
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

/// One run at a time: held while a run goes on. Dropping it — also when the run's task is
/// dropped half-way through an await — lets the next one start.
struct Busy;

impl Busy {
    fn take() -> Option<Busy> {
        (!RUNNING.with(|r| r.replace(true))).then_some(Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let _ = RUNNING.try_with(|r| r.set(false));
    }
}

/// Can requests float with the system time zone (see [`trigger_for`])?
fn floating() -> bool {
    platform::follows_system_zone() && sys::gregorian()
}

// ---------------------------------------------------------------------------
// Hooks and entry points (main thread, inside the Dioxus runtime)
// ---------------------------------------------------------------------------

/// Called once from the main window: keeps the system's schedule in step with the data.
pub fn use_notifications(app: App) {
    use dioxus::desktop::tao::event::{Event, WindowEvent};

    use_hook(|| {
        let _ = STARTED.set(chrono::Utc::now().naive_utc());
        sys::install_delegate();
    });

    // Data or settings changed: hand the new plan over 2 s after the last change (at once
    // on start, so the permission is known before the clock loop first looks). Leaving the
    // window or quitting doesn't wait for the 2 s (see `flush_soon`, `flush_on_quit`).
    let first = use_hook(|| Rc::new(Cell::new(true)));
    use_effect(move || {
        let _ = app.data.read();
        let g = GEN.with(|x| {
            x.set(x.get() + 1);
            x.get()
        });
        PENDING.with(|p| p.set(true));
        let wait = !first.replace(false);
        spawn(async move {
            if wait {
                platform::sleep_ms(DEBOUNCE_MS).await;
            }
            if GEN.with(|x| x.get()) == g {
                run(app, false).await;
            }
        });
    });

    // The permission prompt was answered: schedule (or clear) right away.
    use_hook(move || {
        spawn(async move {
            loop {
                answered_signal().notified().await;
                run(app, false).await;
            }
        });
    });

    // Clicked in Notification Center: show the event (or today's plan).
    use_hook(move || {
        spawn(async move {
            loop {
                clicked_signal().notified().await;
                let ids = CLICKED.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default();
                for id in ids {
                    open_clicked(app, &id);
                }
            }
        });
    });

    // Is the main window in front? Coming back to it may follow a visit to System Settings.
    let main_id = use_hook(|| dioxus::desktop::window().window.id());
    dioxus::desktop::use_wry_event_handler(move |e, _| {
        if let Event::WindowEvent { window_id, event: WindowEvent::Focused(f), .. } = e {
            if *window_id == main_id {
                FRONT.store(*f, Ordering::Relaxed);
                if *f && LAST.with(|l| l.borrow().is_some()) {
                    sync(app, false);
                }
            }
        }
    });
}

/// From the clock loop: top the schedule up once a day (and hourly while it is full), and
/// redo it when the clock's offset from UTC changed — the Mac moved to another time zone
/// (or daylight saving began or ended). Floating requests follow the zone by themselves;
/// fixed ones (a non-Gregorian calendar) and the plan's "what is past" need the new zone.
pub fn tick(app: App, now: NaiveDateTime) {
    let offset = offset_min(now, chrono::Utc::now().naive_utc());
    let due = LAST.with(|l| {
        l.borrow().as_ref().is_some_and(|l| {
            l.day != now.date() || l.offset != offset || (l.capped && platform::mono_ms() - l.at_ms > 3_600_000.0)
        })
    });
    if due {
        sync(app, false);
    }
}

/// Bring the system's schedule up to date. `ask`: the user just asked for notifications —
/// show macOS's permission prompt if it was never answered. (Not tied to the caller's
/// component: closing Settings mid-run must not cut it short.)
pub fn sync(app: App, ask: bool) {
    dioxus::core::spawn_forever(async move { run(app, ask).await });
}

/// Mono's window was left (hidden, closed to the Dock, another app in front): a change still
/// waiting out its 2 s goes to the system now.
pub fn flush_soon(app: App) {
    if PENDING.with(|p| p.get()) && sys::center().is_some() {
        // The debounced run stands down; this one takes its place.
        GEN.with(|g| g.set(g.get() + 1));
        sync(app, false);
    }
}

/// Mono quits: no task gets to run after this, so hand over whatever changed since the last
/// run right here, without waiting for the system's answers to the usual questions, and
/// then give it up to a second to take everything in (like `ui::flush_save` for the data).
pub fn flush_on_quit(app: App) {
    let Some(center) = sys::center() else { return };
    // Only while notifications are allowed: then the last run planned everything Mono wants
    // with the system, and only the difference since then is missing.
    if ALLOWED.load(Ordering::Relaxed) {
        let now = platform::now();
        let now_utc = chrono::Utc::now().naive_utc();
        let reqs = requests(plan(&app.data.peek(), now), now_utc, platform::clock_to_utc, floating());
        let last = LAST.with(|l| l.borrow().as_ref().map(|l| l.sig.clone())).unwrap_or_default();
        let (gone, changed) = diff(&last, &reqs);
        if !gone.is_empty() || !changed.is_empty() {
            sys::remove(&center, &gone);
            record(&reqs, now);
            for r in changed {
                sys::add(&center, r);
            }
            // Answered only once the removals before it have gone through too.
            sys::round_trip(&center);
            let sig = reqs.iter().map(sig).collect();
            LAST.with(|l| {
                if let Some(l) = l.borrow_mut().as_mut() {
                    l.sig = sig;
                }
            });
        }
    }
    PENDING.with(|p| p.set(false));
    // The answers come on a queue of the system's, not this (main) thread.
    wait_answered(std::time::Duration::from_secs(1));
}

/// System Settings → Notifications (where Mono's permission is changed).
pub fn open_system_settings() {
    let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.notifications").spawn();
}

async fn run(app: App, ask: bool) {
    let Some(_busy) = Busy::take() else {
        // One at a time; the one running goes round once more.
        AGAIN.with(|a| a.set(true));
        ASK_AGAIN.with(|a| a.set(a.get() || ask));
        return;
    };
    let mut ask = ask;
    loop {
        AGAIN.with(|a| a.set(false));
        step(app, ask).await;
        ask = ASK_AGAIN.with(|a| a.replace(false));
        if !AGAIN.with(|a| a.get()) {
            break;
        }
    }
}

async fn step(app: App, ask: bool) {
    let Some(center) = sys::center() else { return };
    // No answer (it never fails in practice): leave the schedule as it is.
    let Some((auth, shown)) = sys::status().await else { return };
    let (on, onboarded) = {
        let s = &app.data.peek().settings;
        (s.notifications, s.onboarded)
    };
    // Asked once, the first time Mono runs with notifications on (after the welcome screens).
    // The prompt waits for the user; their answer starts another round.
    // (Never a test window's: macOS's prompt is the user's to answer, about the real Mono.)
    if auth == Auth::NotAsked && on && onboarded && (ask || !ASKED.load(Ordering::Relaxed)) && !crate::update::test_window() {
        ASKED.store(true, Ordering::Relaxed);
        sys::request();
    }
    set_auth(auth);
    if *SHOWN.peek() != shown {
        *SHOWN.write() = shown;
    }
    // Your own reminder sound, ready (or tidied away) before the plan names it.
    prepare_yours(app, auth == Auth::Allowed).await;

    // From here the plan has every change made so far (a later one sets this again).
    PENDING.with(|p| p.set(false));
    let now = platform::now();
    let planned = if auth == Auth::Allowed { plan(&app.data.peek(), now) } else { vec![] };
    let capped = planned.iter().filter(|p| p.kind == Kind::Reminder).count() >= MAX_REMINDERS;
    // Fire times: floating wall-clock times while Mono follows the system zone, else the real
    // (UTC) moment — right across daylight-saving changes and with a zone chosen in Settings.
    let now_utc = chrono::Utc::now().naive_utc();
    let reqs = requests(planned, now_utc, platform::clock_to_utc, floating());
    let sig: Vec<Sig> = reqs.iter().map(sig).collect();
    let unchanged = LAST.with(|l| l.borrow().as_ref().is_some_and(|l| l.sig == sig));
    if !unchanged {
        // Mono's requests that are no longer wanted go; the rest are replaced (same identifier).
        let keep: HashSet<&str> = reqs.iter().map(|r| r.p.id.as_str()).collect();
        let stale: Vec<String> = sys::pending_ids()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|id| id.starts_with(PREFIX) && !keep.contains(id.as_str()))
            .collect();
        sys::remove(&center, &stale);
        record(&reqs, now);
        for r in &reqs {
            sys::add(&center, r);
        }
    }
    let offset = offset_min(now, now_utc);
    LAST.with(|l| *l.borrow_mut() = Some(Last { day: now.date(), at_ms: platform::mono_ms(), offset, sig, capped }));
}

/// Show what a clicked notification was about.
fn open_clicked(app: App, id: &str) {
    crate::desktop::open_main_app();
    crate::ui::sync_now(app);
    if let Some((event, date)) = parse_reminder_id(id) {
        if app.data.peek().event(event).is_some() {
            let v = app.ui.peek().view;
            app.go(date, if v.is_grid() { v } else { crate::model::View::Day });
            app.select(event, date);
        }
    } else if id.starts_with(&format!("{PREFIX}sum.")) {
        app.with_ui(|u| u.summary = true);
    }
}

// ---------------------------------------------------------------------------
// Your own reminder sound for the system
// ---------------------------------------------------------------------------

/// The system finds notification sounds in ~/Library/Sounds (besides the app bundle, which
/// can't change: that would break its signature). Mono keeps one file there, made from your
/// reminder sound, and takes it away again when the reminder goes back to a pack sound.
pub const YOURS_FILE: &str = "Mono Reminder.caf";
/// Remembers which of your files `YOURS_FILE` was made from (its tag), beside the data. Also
/// the mark that Mono made it: without this, a file of that name is left alone.
const YOURS_SIDE: &str = "sound.tone";
/// macOS plays notification sounds of up to 30 s.
const YOURS_SECS: usize = 30;
const YOURS_RATE: u32 = 44_100;

/// How your reminder sound is doing with the system (for Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yours {
    /// Not wanted, or not looked at yet.
    Idle,
    Ready,
    /// macOS can't use the file: reminders while Mono is closed get the system's sound.
    Failed,
}

static YOURS_STATE: GlobalSignal<Yours> = Signal::global(|| Yours::Idle);
/// The tag of the file `YOURS_FILE` was made from (0 = none), and of one that failed.
static YOURS_REV: Mutex<(u32, u32)> = Mutex::new((0, 0));

pub fn yours_state() -> Yours {
    *YOURS_STATE.read()
}

fn set_yours(y: Yours) {
    if *YOURS_STATE.peek() != y {
        *YOURS_STATE.write() = y;
    }
}

fn sounds_dir() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join("Library").join("Sounds"))
}

/// Is `YOURS_FILE` made from the reminder file chosen now?
fn yours_ready(s: &Settings) -> bool {
    let want = match s.sounds.source("reminder") {
        SoundSource::File(rev) => rev,
        _ => return false,
    };
    YOURS_REV.lock().is_ok_and(|r| r.0 == want) && sounds_dir().is_some_and(|d| d.join(YOURS_FILE).is_file())
}

/// Make `YOURS_FILE` from the reminder file (when notifications are `allowed`), or take it away
/// when it isn't wanted any more.
async fn prepare_yours(app: App, allowed: bool) {
    let want = {
        let s = &app.data.peek().settings;
        match s.sounds.source("reminder") {
            SoundSource::File(rev) if s.sound => Some(rev),
            _ => None,
        }
    };
    let Some(dir) = sounds_dir() else { return };
    // After a restart: which file was made last time.
    let made: u32 = platform::load_side(YOURS_SIDE).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    if let Ok(mut r) = YOURS_REV.lock() {
        if r.0 == 0 {
            r.0 = made;
        }
    }
    let Some(rev) = want else {
        if made != 0 {
            let _ = std::fs::remove_file(dir.join(YOURS_FILE));
            platform::remove_side(YOURS_SIDE);
        }
        if let Ok(mut r) = YOURS_REV.lock() {
            *r = (0, 0);
        }
        set_yours(Yours::Idle);
        return;
    };
    let (have, failed) = YOURS_REV.lock().map(|r| *r).unwrap_or((0, 0));
    if have == rev && dir.join(YOURS_FILE).is_file() {
        set_yours(Yours::Ready);
        return;
    }
    if failed == rev {
        set_yours(Yours::Failed);
        return;
    }
    if !allowed {
        return;
    }
    let src = platform::media_file("snd-reminder");
    let work = platform::data_dir();
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(make_yours(&src, &dir, &work));
    });
    let ok = matches!(rx.await, Ok(Ok(())));
    if let Ok(mut r) = YOURS_REV.lock() {
        *r = if ok { (rev, 0) } else { (0, rev) };
    }
    if ok {
        platform::save_side(YOURS_SIDE, &rev.to_string());
    } else if made != 0 {
        platform::remove_side(YOURS_SIDE);
    }
    set_yours(if ok { Yours::Ready } else { Yours::Failed });
}

/// `src` (any sound macOS reads) → `dir`/[`YOURS_FILE`]: mono, the first 30 s with a short
/// fade, levelled like macOS's alert sounds, IMA4 CAF. `work`: a folder for the steps.
fn make_yours(src: &std::path::Path, dir: &std::path::Path, work: &std::path::Path) -> Result<(), String> {
    let wav_in = work.join("tone-in.tmp.wav");
    let wav_out = work.join("tone-out.tmp.wav");
    let caf = work.join("tone.tmp.caf");
    let result = (|| {
        afconvert(&["-f", "WAVE", "-d", &format!("LEI16@{YOURS_RATE}"), "-c", "1"], src, &wav_in)?;
        let pcm = read_wav_i16(&wav_in, YOURS_SECS * YOURS_RATE as usize + YOURS_RATE as usize)?;
        let shaped = shape_tone(&pcm, YOURS_RATE).ok_or("silent")?;
        std::fs::write(&wav_out, wav_i16(&shaped, YOURS_RATE)).map_err(|e| e.to_string())?;
        afconvert(&["-f", "caff", "-d", "ima4"], &wav_out, &caf)?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // Moved in whole: the system never finds half a file.
        std::fs::rename(&caf, dir.join(YOURS_FILE)).or_else(|_| std::fs::copy(&caf, dir.join(YOURS_FILE)).map(|_| ())).map_err(|e| e.to_string())
    })();
    for f in [&wav_in, &wav_out, &caf] {
        let _ = std::fs::remove_file(f);
    }
    result
}

fn afconvert(args: &[&str], from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    let out = std::process::Command::new("/usr/bin/afconvert").args(args).arg(from).arg(to).output().map_err(|e| e.to_string())?;
    if out.status.success() && to.is_file() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// The samples of a 16-bit mono PCM WAV (as afconvert writes it), at most `max` of them.
fn read_wav_i16(path: &std::path::Path, max: usize) -> Result<Vec<i16>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return Err("not a WAV".into());
    }
    let mut format_ok = false;
    loop {
        let mut ch = [0u8; 8];
        f.read_exact(&mut ch).map_err(|_| "no data")?;
        let len = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
        match &ch[0..4] {
            b"fmt " => {
                let mut fmt = vec![0u8; len.min(64) as usize];
                f.read_exact(&mut fmt).map_err(|e| e.to_string())?;
                let tag = u16::from_le_bytes([fmt[0], fmt[1]]);
                let chans = u16::from_le_bytes([fmt[2], fmt[3]]);
                let bits = u16::from_le_bytes([fmt[14], fmt[15]]);
                format_ok = (tag == 1 || tag == 0xFFFE) && chans == 1 && bits == 16;
                f.seek(SeekFrom::Current(len as i64 - fmt.len() as i64 + (len & 1) as i64)).map_err(|e| e.to_string())?;
            }
            b"data" => {
                if !format_ok {
                    return Err("not 16-bit mono".into());
                }
                let n = (len as usize / 2).min(max);
                let mut raw = vec![0u8; n * 2];
                f.read_exact(&mut raw).map_err(|e| e.to_string())?;
                return Ok(raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect());
            }
            _ => {
                f.seek(SeekFrom::Current(len as i64 + (len & 1) as i64)).map_err(|e| e.to_string())?;
            }
        }
    }
}

/// A 16-bit mono PCM WAV file.
fn wav_i16(pcm: &[i16], rate: u32) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for s in pcm {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// The first 30 s (the last 0.6 s fading out when it was longer), levelled so its loudest
/// 400 ms are about as loud as macOS's alert sounds (−25 dB RMS), never boosted more than 12 dB,
/// peaks at most −1 dB. None for a silent file.
fn shape_tone(pcm: &[i16], rate: u32) -> Option<Vec<i16>> {
    let cap = YOURS_SECS * rate as usize;
    let n = pcm.len().min(cap);
    let mut x: Vec<f32> = pcm[..n].iter().map(|s| *s as f32 / 32768.0).collect();
    if pcm.len() > cap {
        let fade = (rate as usize * 6 / 10).min(n);
        for i in 0..fade {
            x[n - fade + i] *= 0.5 + 0.5 * (std::f32::consts::PI * i as f32 / fade as f32).cos();
        }
    }
    let peak = x.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak <= 1e-4 {
        return None;
    }
    let win = (rate as usize * 4 / 10).max(1);
    let hop = (rate as usize / 100).max(1);
    let mut loudest = 0f64;
    let mut start = 0;
    loop {
        let end = (start + win).min(n);
        let sum: f64 = x[start..end].iter().map(|s| (*s as f64) * (*s as f64)).sum();
        loudest = loudest.max(sum / win as f64);
        if end == n {
            break;
        }
        start += hop;
    }
    let rms = loudest.sqrt() as f32;
    let target = 10f32.powf(-25.0 / 20.0);
    let gain = (target / rms).min(4.0).min(0.89 / peak);
    Some(x.iter().map(|s| (s * gain * 32767.0).round().clamp(-32768.0, 32767.0) as i16).collect())
}

// ---------------------------------------------------------------------------
// The framework
// ---------------------------------------------------------------------------

mod sys {
    use std::cell::{Cell, RefCell};
    use std::ptr::NonNull;
    use std::sync::Mutex;

    use block2::RcBlock;
    use chrono::{Datelike, Timelike};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, MainThreadMarker};
    use objc2_foundation::{NSArray, NSBundle, NSCalendar, NSDateComponents, NSError, NSObject, NSObjectProtocol, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNAuthorizationStatus, UNCalendarNotificationTrigger, UNMutableNotificationContent,
        UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
        UNNotificationSettings, UNNotificationSound, UNNotificationTrigger, UNTimeIntervalNotificationTrigger,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };

    use super::{Auth, Kind, Present, Request, Shown, Trigger};

    /// A framework call that never answers must not hold up the schedule forever.
    const ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

    thread_local! {
        static BUNDLED: Cell<Option<bool>> = const { Cell::new(None) };
        /// The center only keeps a weak reference to its delegate.
        static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
    }

    /// The notification center — only on the main thread of an app bundle (outside a bundle
    /// the framework aborts the process).
    pub fn center() -> Option<Retained<UNUserNotificationCenter>> {
        MainThreadMarker::new()?;
        let bundled = BUNDLED.with(|b| *b.get().get_or_insert_with(|| NSBundle::mainBundle().bundleIdentifier().is_some()));
        bundled.then(UNUserNotificationCenter::currentNotificationCenter)
    }

    /// Wait (without blocking the main thread) for a completion handler, which the system
    /// calls on a queue of its own.
    fn channel<T: Send + 'static>() -> (impl Fn(T) + Send + Sync + 'static, impl std::future::Future<Output = Option<T>>) {
        let (tx, rx) = tokio::sync::oneshot::channel::<T>();
        let tx = Mutex::new(Some(tx));
        let send = move |v: T| {
            if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                let _ = tx.send(v);
            }
        };
        (send, async move { tokio::time::timeout(ANSWER_WITHIN, rx).await.ok()?.ok() })
    }

    /// Mono's permission, and (Round 45) how macOS shows its notifications once allowed.
    pub async fn status() -> Option<(Auth, Shown)> {
        let center = center()?;
        let (send, answer) = channel();
        let block = RcBlock::new(move |s: NonNull<UNNotificationSettings>| {
            // SAFETY: the framework passes a valid settings object for the duration of the call.
            let s = unsafe { s.as_ref() };
            send((s.authorizationStatus(), s.alertStyle().0, s.alertSetting().0, s.notificationCenterSetting().0, s.scheduledDeliverySetting().0));
        });
        center.getNotificationSettingsWithCompletionHandler(&block);
        let (st, style, alerts, nc, sched) = answer.await?;
        let auth = match st {
            UNAuthorizationStatus::NotDetermined => Auth::NotAsked,
            UNAuthorizationStatus::Denied => Auth::Denied,
            // Authorized, Provisional, Ephemeral.
            _ => Auth::Allowed,
        };
        let shown = if auth == Auth::Allowed { super::shown_of(style, alerts, nc, sched) } else { Shown::Unknown };
        Some((auth, shown))
    }

    /// Show macOS's permission prompt (banners and sound). The answer — whenever the user
    /// gives it — wakes the scheduler, which reads the new status.
    pub fn request() {
        let Some(center) = center() else { return };
        let block = RcBlock::new(|_granted: Bool, _err: *mut NSError| super::answered_signal().notify_one());
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &block);
    }

    /// Identifiers of the requests waiting to be shown.
    pub async fn pending_ids() -> Option<Vec<String>> {
        let center = center()?;
        let (send, answer) = channel();
        let block = RcBlock::new(move |list: NonNull<NSArray<UNNotificationRequest>>| {
            // SAFETY: as above, a valid array for the duration of the call.
            let list = unsafe { list.as_ref() };
            send(list.to_vec().iter().map(|r| r.identifier().to_string()).collect::<Vec<_>>());
        });
        center.getPendingNotificationRequestsWithCompletionHandler(&block);
        answer.await
    }

    pub fn remove(center: &UNUserNotificationCenter, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let ids: Vec<Retained<NSString>> = ids.iter().map(|s| NSString::from_str(s)).collect();
        center.removePendingNotificationRequestsWithIdentifiers(&NSArray::from_retained_slice(&ids));
    }

    /// Is the Mac's calendar the Gregorian one? A calendar trigger's date is read in it (in a
    /// Buddhist or Japanese calendar, 2026 is another year).
    pub fn gregorian() -> bool {
        NSCalendar::currentCalendar().calendarIdentifier().to_string() == "gregorian"
    }

    /// Ask the system something harmless and count the answer as outstanding: when it is in,
    /// what was sent before it (removals have no answer of their own) has arrived too.
    pub fn round_trip(center: &UNUserNotificationCenter) {
        super::begin();
        let block = RcBlock::new(|_list: NonNull<NSArray<UNNotificationRequest>>| super::answered());
        center.getPendingNotificationRequestsWithCompletionHandler(&block);
    }

    /// Hand `r` to the system (an existing request with its identifier is replaced).
    pub fn add(center: &UNUserNotificationCenter, r: &Request) {
        let request = build(r);
        let id = r.p.id.clone();
        let done = RcBlock::new(move |err: *mut NSError| {
            if !err.is_null() {
                super::forget(&id);
            }
            super::answered();
        });
        super::begin();
        center.addNotificationRequest_withCompletionHandler(&request, Some(&done));
    }

    /// Round 45 — hand `r` over and wait for the system's answer: None when it took it, else
    /// its reason (Settings' test notification).
    pub async fn add_now(r: &Request) -> Option<Option<String>> {
        let center = center()?;
        let request = build(r);
        let (send, answer) = channel::<Option<String>>();
        let done = RcBlock::new(move |err: *mut NSError| {
            // SAFETY: a non-null error is a valid NSError for the duration of the call.
            send((!err.is_null()).then(|| unsafe { &*err }.localizedDescription().to_string()));
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&done));
        answer.await
    }

    fn build(r: &Request) -> Retained<UNNotificationRequest> {
        let p = &r.p;
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&p.title));
        content.setBody(&NSString::from_str(&p.body));
        let sound = match p.tone {
            super::Tone::Silent => None,
            super::Tone::System => Some(UNNotificationSound::defaultSound()),
            // Looked up in the app bundle's Resources, then in ~/Library/Sounds (a name the
            // system can't find plays its own sound).
            super::Tone::Pack(pk) => Some(UNNotificationSound::soundNamed(&NSString::from_str(&super::pack_file(pk, p.kind)))),
            super::Tone::Yours => Some(UNNotificationSound::soundNamed(&NSString::from_str(super::YOURS_FILE))),
        };
        content.setSound(sound.as_deref());
        // Reminders and summaries are grouped apart in Notification Center.
        let thread = match p.kind {
            Kind::Reminder => "mono.reminders",
            Kind::Summary => "mono.summary",
        };
        content.setThreadIdentifier(&NSString::from_str(thread));
        let trigger: Retained<UNNotificationTrigger> = match r.trigger {
            // Date and time with neither a time zone nor a calendar: the system reads them in
            // the zone the Mac is in when the time comes (with a calendar set, the trigger
            // would keep that calendar's zone of today).
            Trigger::Floating(at) => {
                let c = NSDateComponents::new();
                c.setYear(at.year() as isize);
                c.setMonth(at.month() as isize);
                c.setDay(at.day() as isize);
                c.setHour(at.hour() as isize);
                c.setMinute(at.minute() as isize);
                c.setSecond(at.second() as isize);
                Retained::into_super(UNCalendarNotificationTrigger::triggerWithDateMatchingComponents_repeats(&c, false))
            }
            Trigger::At(_) => Retained::into_super(UNTimeIntervalNotificationTrigger::triggerWithTimeInterval_repeats(r.secs, false)),
        };
        UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&p.id), &content, Some(&trigger))
    }

    /// Become the center's delegate: decides how notifications show while Mono is in front,
    /// and hears about clicks.
    pub fn install_delegate() {
        let Some(center) = center() else { return };
        DELEGATE.with(|d| {
            let mut d = d.borrow_mut();
            if d.is_none() {
                let this = Delegate::alloc().set_ivars(());
                // SAFETY: NSObject's plain `init`.
                let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
                center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                *d = Some(delegate);
            }
        });
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and `Delegate` does not implement Drop.
        #[unsafe(super(NSObject))]
        #[name = "MonoNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        // The system may call these on a queue of its own: they only touch thread-safe state.
        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                notification: &UNNotification,
                done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                let id = notification.request().identifier().to_string();
                let opts = match super::present_now(&id) {
                    Present::Full => {
                        UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List | UNNotificationPresentationOptions::Sound
                    }
                    Present::Quiet => UNNotificationPresentationOptions::List,
                };
                done.call((opts,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &block2::DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                if let Ok(mut c) = super::CLICKED.lock() {
                    c.push(id);
                }
                super::clicked_signal().notify_one();
                done.call(());
            }
        }
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 45: allowed is not enough — what System Settings → Notifications → Mono says.
    #[test]
    fn how_macos_shows_them() {
        // Banners, alerts: they pop up.
        assert_eq!(shown_of(1, 2, 2, 0), Shown::PopUp);
        assert_eq!(shown_of(2, 2, 2, 1), Shown::PopUp);
        // Style "None": only in Notification Center…
        assert_eq!(shown_of(0, 2, 2, 0), Shown::CenterOnly);
        assert_eq!(shown_of(1, 1, 2, 0), Shown::CenterOnly);
        // …or nowhere at all.
        assert_eq!(shown_of(0, 1, 1, 0), Shown::Nowhere);
        // A scheduled summary holds them back, whatever the style.
        assert_eq!(shown_of(1, 2, 2, 2), Shown::Summary);
    }
    use crate::model::{Calendar, Event, Priority, Repeat};

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn ev(id: Id, cal: Id, title: &str, s: NaiveDateTime, reminders: &[u32]) -> Event {
        let mut e = Event {
            id,
            title: title.into(),
            notes: String::new(),
            location: String::new(),
            start: s,
            end: s + Duration::hours(1),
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
        };
        e.set_reminders(reminders.to_vec());
        e
    }

    fn data() -> (Data, Id) {
        let mut d = Data::default();
        d.migrate(&Default::default());
        d.settings.onboarded = true;
        d.settings.morning_summary = false;
        let cal = d.calendars[0].id;
        (d, cal)
    }

    #[test]
    fn nearest_first_with_identifiers_and_text() {
        let (mut d, cal) = data();
        d.events.push(ev(1, cal, "Physics", at(17, 10, 15), &[10, 60 * 24]));
        d.events.push(ev(2, cal, "", at(17, 9, 0), &[0]));
        let now = at(16, 9, 0);
        let p = plan(&d, now);
        let ids: Vec<&str> = p.iter().map(|x| x.id.as_str()).collect();
        let ts = |t: NaiveDateTime| t.and_utc().timestamp();
        assert_eq!(
            ids,
            vec![
                format!("mono.rem.1.{}.1440", ts(at(17, 10, 15))),
                format!("mono.rem.2.{}.0", ts(at(17, 9, 0))),
                format!("mono.rem.1.{}.10", ts(at(17, 10, 15))),
            ]
        );
        assert_eq!(p[0].at, at(16, 10, 15));
        assert_eq!(p[0].body, "Tomorrow · 10:15");
        assert_eq!(p[1].title, "New event", "untitled events get a name");
        assert_eq!(p[1].body, "Starting now · 09:00");
        assert_eq!(p[2].title, "Physics");
        assert_eq!(p[2].body, "In 10 min · 10:15");
        assert_eq!(p[2].at, at(17, 10, 5));
        assert!(p.iter().all(|x| x.kind == Kind::Reminder));
        assert_eq!(parse_reminder_id(&p[2].id), Some((1, at(17, 0, 0).date())));
        // All-day events only name the day.
        let mut trip = ev(3, cal, "Trip", at(18, 0, 0), &[12 * 60]);
        trip.all_day = true;
        trip.end = at(19, 0, 0);
        d.events.push(trip);
        let p = plan(&d, now);
        assert_eq!(p.iter().find(|x| x.title == "Trip").map(|x| x.body.as_str()), Some("Tomorrow"));
    }

    #[test]
    fn past_and_far_reminders_are_skipped() {
        let (mut d, cal) = data();
        // Fired already (09:50), firing now (10:00 — the clock loop has it), and in the future.
        d.events.push(ev(1, cal, "A", at(16, 10, 0), &[10, 0]));
        d.events.push(ev(2, cal, "B", at(16, 10, 30), &[5]));
        // Beyond the week, unless the reminder itself is within it.
        d.events.push(ev(3, cal, "C", at(24, 11, 0), &[0]));
        d.events.push(ev(4, cal, "D", at(25, 11, 0), &[3 * 24 * 60]));
        let p = plan(&d, at(16, 10, 0));
        let titles: Vec<&str> = p.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, vec!["B", "D"]);
        // Notifications off: nothing at all.
        d.settings.notifications = false;
        assert!(plan(&d, at(16, 10, 0)).is_empty());
    }

    #[test]
    fn repeating_events_and_the_cap() {
        let (mut d, cal) = data();
        let mut e = ev(1, cal, "Standup", at(16, 9, 0), &[5, 15]);
        e.repeat = Repeat::Daily;
        d.events.push(e);
        let p = plan(&d, at(16, 8, 0));
        // Two reminders a day for a week (the 8:45 / 8:55 of the 23rd are past the 7 days).
        assert_eq!(p.len(), 14);
        assert!(p.windows(2).all(|w| w[0].at <= w[1].at));
        let unique: HashSet<&str> = p.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(unique.len(), p.len());
        // Many reminders: only the nearest 60.
        for i in 0..100u64 {
            d.events.push(ev(100 + i, cal, "X", at(16, 12, 0) + Duration::minutes(i as i64 * 7), &[0]));
        }
        let p = plan(&d, at(16, 8, 0));
        assert_eq!(p.len(), MAX_REMINDERS);
        assert_eq!(p[0].at, at(16, 8, 45));
        assert!(p.windows(2).all(|w| w[0].at <= w[1].at));
    }

    #[test]
    fn holidays_calendar_is_left_out() {
        let (mut d, cal) = data();
        d.calendars.push(Calendar { id: 900, name: "Holidays".into(), source: Some("holidays:DE".into()), other: true, read_only: true, ..Default::default() });
        d.events.push(ev(1, 900, "Holiday", at(17, 0, 0), &[60]));
        d.events.push(ev(2, cal, "Mine", at(17, 9, 0), &[60]));
        let p = plan(&d, at(16, 8, 0));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].title, "Mine");
    }

    #[test]
    fn morning_summaries() {
        let (mut d, cal) = data();
        d.settings.morning_summary = true;
        d.settings.summary_at = 8 * 60;
        d.events.push(ev(1, cal, "Lecture", at(17, 10, 0), &[]));
        // Before today's: today's and tomorrow's.
        let p = plan(&d, at(16, 7, 0));
        assert_eq!(p.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["mono.sum.20261116", "mono.sum.20261117"]);
        assert_eq!(p[0].at, at(16, 8, 0));
        assert!(p.iter().all(|x| x.kind == Kind::Summary));
        // Each with the plan of its own day.
        assert!(p[1].body.contains("Lecture"), "{}", p[1].body);
        assert!(p[1].title.contains("17"), "{}", p[1].title);
        // After it (or once it went out while Mono was open): the next two days.
        let p = plan(&d, at(16, 9, 0));
        assert_eq!(p.iter().map(|x| x.at).collect::<Vec<_>>(), vec![at(17, 8, 0), at(18, 8, 0)]);
        d.settings.summary_sent = Some(at(16, 0, 0).date());
        assert_eq!(plan(&d, at(16, 7, 0))[0].at, at(17, 8, 0));
        // Off, or notifications off, or before the welcome screens are done: none.
        d.settings.notifications = false;
        assert!(plan(&d, at(16, 7, 0)).is_empty());
        d.settings.notifications = true;
        d.settings.onboarded = false;
        assert!(plan(&d, at(16, 7, 0)).is_empty());
    }

    #[test]
    fn shown_quietly_only_behind_mono_s_own_banner() {
        let r = reminder_id(1, at(17, 10, 0), 10);
        assert_eq!(presentation(&r, true, Some(0), false), Present::Quiet);
        assert_eq!(presentation(&r, false, Some(0), false), Present::Full);
        assert_eq!(presentation(&summary_id(at(17, 0, 0).date()), true, Some(0), false), Present::Full);
        // A summary is always shown in full, even after Mono's own banner.
        assert_eq!(presentation(&summary_id(at(17, 0, 0).date()), true, Some(0), true), Present::Full);
    }

    #[test]
    fn a_late_reminder_is_shown_in_full_even_with_mono_in_front() {
        let r = reminder_id(1, at(17, 10, 0), 10);
        // On time, or late by less than the clock loop's minute: Mono's banner follows.
        assert_eq!(presentation(&r, true, Some(-1), false), Present::Quiet);
        assert_eq!(presentation(&r, true, Some(59), false), Present::Quiet);
        // Delivered on waking the Mac, 5 minutes late: Mono's banner won't come any more.
        assert_eq!(presentation(&r, true, Some(60), false), Present::Full);
        assert_eq!(presentation(&r, true, Some(5 * 60), false), Present::Full);
        // Not known any more (it fired long ago): the system's own banner.
        assert_eq!(presentation(&r, true, None, false), Present::Full);
        // Mono's banner and chime came first: the system adds it to Notification Center only.
        assert_eq!(presentation(&r, true, Some(90), true), Present::Quiet);
        assert_eq!(presentation(&r, true, None, true), Present::Quiet);
    }

    #[test]
    fn one_sound_per_reminder() {
        let r = reminder_id(1, at(17, 10, 0), 10);
        // On time with Mono in front: the system is quiet, Mono chimes — also when its window
        // was left the moment after.
        let mut m = HashMap::new();
        assert_eq!(present(&mut m, &r, true, Some(0)), Present::Quiet);
        assert!(!system_sounds(&mut m, &r, true));
        assert!(!system_sounds(&mut m, &r, false));
        // Late by 90 s: the system plays the sound, so Mono, a moment later, doesn't.
        let mut m = HashMap::new();
        assert_eq!(present(&mut m, &r, true, Some(90)), Present::Full);
        assert!(system_sounds(&mut m, &r, true));
        // Mono got there first (the Mac had just woken): then the system stays quiet.
        let mut m = HashMap::new();
        assert!(!system_sounds(&mut m, &r, true));
        assert_eq!(present(&mut m, &r, true, Some(90)), Present::Quiet);
        // Mono's window not in front: the system's sound, Mono's banner without a chime.
        let mut m = HashMap::new();
        assert!(system_sounds(&mut m, &r, false));
        assert!(m.is_empty(), "nothing claimed: the system shows it in full whenever it comes");
        // The summary isn't Mono's to chime for: nothing is kept.
        let mut m = HashMap::new();
        assert_eq!(present(&mut m, &summary_id(at(17, 0, 0).date()), true, Some(0)), Present::Full);
        assert!(m.is_empty());
    }

    fn planned(id: &str, when: NaiveDateTime, title: &str) -> Planned {
        Planned { id: id.into(), at: when, title: title.into(), body: "In 10 min · 10:00".into(), kind: Kind::Reminder, tone: Tone::Pack(SoundPack::Soft) }
    }

    /// Berlin in winter: the clock is an hour ahead of UTC.
    fn berlin(clock: NaiveDateTime) -> NaiveDateTime {
        clock - Duration::hours(1)
    }

    #[test]
    fn floating_while_following_the_system_zone_else_fixed_moments() {
        let now_utc = berlin(at(17, 9, 0));
        let p = vec![planned("mono.rem.1.0.10", at(17, 9, 50), "Lecture"), planned("mono.rem.2.0.0", at(17, 9, 0), "Now")];
        // Following the system zone: the wall-clock time itself, which the Mac reads in the
        // zone it is in when the time comes (a trip to London: still 09:50, London time).
        let r = requests(p.clone(), now_utc, berlin, true);
        assert_eq!(r.len(), 1, "due in under a second: left to the clock loop");
        assert_eq!(r[0].trigger, Trigger::Floating(at(17, 9, 50)));
        assert_eq!(r[0].secs, 50.0 * 60.0);
        // A zone chosen in Settings (or a non-Gregorian calendar): the exact moment.
        let r = requests(p, now_utc, berlin, false);
        assert_eq!(r[0].trigger, Trigger::At(berlin(at(17, 9, 50)).and_utc().timestamp()));
        assert_eq!(r[0].secs, 50.0 * 60.0);
        // The clock's offset from UTC, which `tick` watches for a change of zone.
        assert_eq!(offset_min(at(17, 9, 0), berlin(at(17, 9, 0))), 60);
        assert_eq!(offset_min(at(17, 9, 0), at(17, 9, 0) + Duration::minutes(330) - Duration::seconds(2)), -330);
    }

    #[test]
    fn only_what_changed_is_handed_over_again() {
        let now_utc = berlin(at(17, 8, 0));
        let a = planned("mono.rem.1.0.10", at(17, 9, 50), "A");
        let b = planned("mono.rem.2.0.10", at(17, 10, 50), "B");
        let before = requests(vec![a.clone(), b.clone()], now_utc, berlin, true);
        let last: Vec<Sig> = before.iter().map(sig).collect();
        // Nothing yet with the system: everything goes.
        let (gone, changed) = diff(&[], &before);
        assert!(gone.is_empty());
        assert_eq!(changed.len(), 2);
        // The same again: nothing to do.
        let (gone, changed) = diff(&last, &before);
        assert!(gone.is_empty() && changed.is_empty());
        // B deleted, A renamed, C added (then Mono quits within the 2 s).
        let c = planned("mono.rem.3.0.0", at(17, 11, 0), "C");
        let next = requests(vec![planned("mono.rem.1.0.10", at(17, 9, 50), "A2"), c], now_utc, berlin, true);
        let (gone, changed) = diff(&last, &next);
        assert_eq!(gone, vec!["mono.rem.2.0.10".to_string()]);
        assert_eq!(changed.iter().map(|r| r.p.title.as_str()).collect::<Vec<_>>(), vec!["A2", "C"]);
        // A zone chosen in Settings: same times, but every trigger changes kind.
        let fixed = requests(vec![a, b], now_utc, berlin, false);
        let (gone, changed) = diff(&last, &fixed);
        assert!(gone.is_empty());
        assert_eq!(changed.len(), 2);
    }

    #[test]
    fn the_summary_stays_known_while_mono_could_still_send_it() {
        let sum = summary_id(at(17, 0, 0).date());
        let rem = reminder_id(1, at(17, 10, 0), 10);
        // Scheduled for 08:00 and shown by the system; Mono's own check runs until 10:00.
        assert!(remember(&sum, at(17, 8, 0), at(17, 8, 1)));
        assert!(remember(&sum, at(17, 8, 0), at(17, 9, 59)));
        assert!(!remember(&sum, at(17, 8, 0), at(17, 10, 20)));
        // A reminder is only checked for 2 minutes.
        assert!(remember(&rem, at(17, 9, 50), at(17, 9, 55)));
        assert!(!remember(&rem, at(17, 9, 50), at(17, 10, 5)));
        // Not yet due: what is still wanted comes from the new plan, not from memory.
        assert!(!remember(&sum, at(17, 8, 0), at(17, 7, 0)));
        // So an 08:00 summary isn't sent a second time by a reschedule at 08:40.
        let mut d = Data::default();
        d.migrate(&Default::default());
        d.settings.onboarded = true;
        d.settings.morning_summary = true;
        d.settings.summary_at = 8 * 60;
        let now = at(17, 8, 40);
        assert!(crate::summary::notification_due(&d, now), "Mono's own check would post it");
        assert!(remember(&sum, summary_time(&d.settings, now.date()), now), "but it is known as shown");
    }

    #[test]
    fn a_run_dropped_half_way_frees_the_way() {
        use std::future::Future;
        use std::task::{Context, Poll, Waker};
        let mut run = Box::pin(async {
            let _busy = Busy::take().expect("nothing else running");
            // Waiting on the system when Settings closes and the task is dropped.
            std::future::pending::<()>().await;
        });
        assert_eq!(run.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending);
        assert!(Busy::take().is_none(), "one run at a time");
        drop(run);
        assert!(Busy::take().is_some(), "the next run may start");
        assert!(Busy::take().is_some(), "and frees the way when done");
    }
    #[test]
    fn notification_sounds_follow_the_settings() {
        use crate::model::SoundChoice;
        let mut s = Settings::default();
        assert_eq!(tone(&s, Kind::Reminder, false), Tone::Pack(SoundPack::Soft), "Mono's own chime by default");
        assert_eq!(pack_file(SoundPack::Soft, Kind::Reminder), "mono-soft-reminder.caf");
        assert_eq!(pack_file(SoundPack::Wood, Kind::Summary), "mono-wood-summary.caf");
        // Every pack's files are in assets/sounds/ (copied into the app by build-desktop.sh).
        for p in SoundPack::ALL {
            for k in [Kind::Reminder, Kind::Summary] {
                let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds").join(pack_file(p, k));
                assert!(f.is_file(), "{f:?}");
            }
        }
        s.sounds.pack = SoundPack::Crystal;
        assert_eq!(tone(&s, Kind::Summary, false), Tone::Pack(SoundPack::Crystal));
        s.sounds.edit("reminder", |x| x.choice = SoundChoice::Built(SoundPack::Wood));
        assert_eq!(tone(&s, Kind::Reminder, false), Tone::Pack(SoundPack::Wood));
        s.sounds.edit("summary", |x| x.choice = SoundChoice::Off);
        assert_eq!(tone(&s, Kind::Summary, false), Tone::Silent, "None is silent in the system's notification too");
        // Your own file: once it is ready in ~/Library/Sounds; the system's sound until then.
        s.sounds.edit("reminder", |x| {
            x.choice = SoundChoice::File;
            x.rev = 5;
        });
        assert_eq!(tone(&s, Kind::Reminder, false), Tone::System);
        assert_eq!(tone(&s, Kind::Reminder, true), Tone::Yours);
        s.sounds.edit("reminder", |x| x.volume = 0);
        assert_eq!(tone(&s, Kind::Reminder, true), Tone::Silent);
        // Mono's sounds switched off: the system's own, as always.
        s.sound = false;
        assert_eq!(tone(&s, Kind::Reminder, true), Tone::System);
        assert_eq!(tone(&s, Kind::Summary, true), Tone::System);
    }

    #[test]
    fn a_new_sound_hands_reminders_over_again() {
        let mut a = planned("mono.rem.1.0.10", at(17, 9, 50), "Lecture");
        let r1 = requests(vec![a.clone()], berlin(at(17, 9, 0)), berlin, true);
        a.tone = Tone::Pack(SoundPack::Crystal);
        let r2 = requests(vec![a], berlin(at(17, 9, 0)), berlin, true);
        let last: Vec<Sig> = r1.iter().map(sig).collect();
        let (gone, changed) = diff(&last, &r2);
        assert!(gone.is_empty());
        assert_eq!(changed.len(), 1);
    }

    #[test]
    fn your_sound_is_cut_faded_and_levelled() {
        let rate = 1000;
        // 40 s of a loud square-ish wave.
        let loud: Vec<i16> = (0..40 * rate).map(|i| if i % 10 < 5 { 30000 } else { -30000 }).collect();
        let out = shape_tone(&loud, rate as u32).unwrap();
        assert_eq!(out.len(), 30 * rate, "the first 30 s");
        assert!(out.last().unwrap().abs() < 50, "faded out at the end");
        let peak = out.iter().map(|s| s.unsigned_abs()).max().unwrap() as f32 / 32768.0;
        assert!(peak < 0.1, "a blasting file comes down to alert loudness ({peak})");
        // A quiet, short one is raised, at most 12 dB, and not cut.
        let quiet: Vec<i16> = (0..500).map(|i| if i % 10 < 5 { 300 } else { -300 }).collect();
        let out = shape_tone(&quiet, rate as u32).unwrap();
        assert_eq!(out.len(), 500);
        assert_eq!(out[0], 1200, "×4");
        assert!(shape_tone(&[0; 100], rate as u32).is_none(), "silence");
        // The WAV writer and reader agree (afconvert's files have more chunks: see below).
        let dir = std::env::temp_dir().join(format!("mono-tone-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        std::fs::write(&f, wav_i16(&[1, -2, 3, 32767, -32768], 44100)).unwrap();
        assert_eq!(read_wav_i16(&f, 100).unwrap(), vec![1, -2, 3, 32767, -32768]);
        assert_eq!(read_wav_i16(&f, 2).unwrap(), vec![1, -2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole way with macOS's own converter, into a test folder (not ~/Library/Sounds).
    #[test]
    fn your_sound_becomes_a_notification_sound() {
        if !std::path::Path::new("/usr/bin/afconvert").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("mono-tone-test2-{}", std::process::id()));
        let sounds = dir.join("Sounds");
        std::fs::create_dir_all(&dir).unwrap();
        // 40 s, 48 kHz: longer than macOS allows.
        let pcm: Vec<i16> = (0..40 * 48_000).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 20_000.0) as i16).collect();
        let src = dir.join("long.media");
        std::fs::write(&src, wav_i16(&pcm, 48_000)).unwrap();
        make_yours(&src, &sounds, &dir).unwrap();
        let caf = sounds.join(YOURS_FILE);
        let info = std::process::Command::new("/usr/bin/afinfo").arg(&caf).output().unwrap();
        let text = String::from_utf8_lossy(&info.stdout).to_string();
        assert!(text.contains("ima4") && text.contains("44100"), "{text}");
        let secs: f32 = text.split("estimated duration:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|v| v.parse().ok()).unwrap();
        assert!((29.9..=30.1).contains(&secs), "{secs}");
        assert!(!dir.join("tone-in.tmp.wav").exists() && !dir.join("tone.tmp.caf").exists(), "nothing left behind");
        // Not a sound: an error, and nothing in Sounds.
        let bad = dir.join("bad.media");
        std::fs::write(&bad, b"%PDF-1.7 not audio").unwrap();
        let _ = std::fs::remove_file(&caf);
        assert!(make_yours(&bad, &sounds, &dir).is_err());
        assert!(!caf.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
