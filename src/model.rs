//! Core data model for Mono. Everything that gets persisted lives here.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub type Id = u64;

/// Built-in calendar kinds. Mono starts with one calendar per kind; the kind is also a
/// hint from quick-add hashtags (#work, #спорт …) and gives built-in calendars their
/// localised default names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Category {
    #[default]
    Work,
    Personal,
    Focus,
    Health,
    Social,
    Other,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Work,
        Category::Personal,
        Category::Focus,
        Category::Health,
        Category::Social,
        Category::Other,
    ];

    pub fn index(self) -> usize {
        Category::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }
}

/// Number of colour slots every palette provides (.cc-0 … .cc-11 in style.css).
pub const CAL_COLORS: u8 = 12;

/// Glyph shown for a calendar.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum CalIcon {
    #[default]
    Briefcase,
    Home,
    Target,
    Heart,
    People,
    Sparkle,
    Book,
    Cap,
    Plane,
    Music,
    Code,
    Cart,
    Leaf,
    Star,
    Coffee,
    Ball,
}

impl CalIcon {
    pub const ALL: [CalIcon; 16] = [
        CalIcon::Briefcase,
        CalIcon::Home,
        CalIcon::Target,
        CalIcon::Heart,
        CalIcon::People,
        CalIcon::Sparkle,
        CalIcon::Book,
        CalIcon::Cap,
        CalIcon::Plane,
        CalIcon::Music,
        CalIcon::Code,
        CalIcon::Cart,
        CalIcon::Leaf,
        CalIcon::Star,
        CalIcon::Coffee,
        CalIcon::Ball,
    ];
    pub fn for_kind(k: Category) -> CalIcon {
        match k {
            Category::Work => CalIcon::Briefcase,
            Category::Personal => CalIcon::Home,
            Category::Focus => CalIcon::Target,
            Category::Health => CalIcon::Heart,
            Category::Social => CalIcon::People,
            Category::Other => CalIcon::Sparkle,
        }
    }
}

/// Default reminder for new events in a calendar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum CalReminder {
    /// Use the app-wide default (Settings → General).
    #[default]
    Inherit,
    Off,
    /// Minutes before the start.
    Before(u32),
}

/// A calendar: events belong to exactly one. Built-in ones carry a `kind`.
/// Like Google Calendar, calendars are listed as "My calendars" and "Other calendars"
/// (shared with you); any of them can be the one calendar in focus ("project" mode).
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Calendar {
    pub id: Id,
    /// User-visible name; empty = the localised default name of `kind`.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: Option<Category>,
    /// Colour slot 0..CAL_COLORS (the actual colour comes from the palette).
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub icon: CalIcon,
    /// What this calendar is for (shown in its settings and in shared links).
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub reminder: CalReminder,
    /// Listed under "Other calendars" (shared with you / subscribed).
    #[serde(default)]
    pub other: bool,
    /// Events cannot be edited (calendars received through a share link).
    #[serde(default)]
    pub read_only: bool,
    /// For shared calendars: the sender's id of the calendar, so a newer link updates this copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Who / where it came from, for shared calendars ("Shared on 16 Nov 2026").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_on: Option<NaiveDate>,
    /// Subscribed by link: the .ics feed this calendar follows (see `crate::subscribe`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscription: Option<Subscription>,
}

/// Where a subscribed calendar comes from and how its last refresh went.
/// Times are UTC, so "updated 5 min ago" stays right when the time zone changes.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Subscription {
    /// The feed, always http(s) (webcal:// links are stored as https://).
    pub url: String,
    /// The last successful read of the feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refreshed: Option<NaiveDateTime>,
    /// The last attempt, successful or not (failing feeds are retried less often).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<NaiveDateTime>,
    /// Why the last attempt failed, as a `subscribe::FeedError` code (None after a success).
    /// A code rather than text: it is shown in the current language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Failed attempts in a row (0 after a success): a dropped connection is retried within
    /// minutes, and a single one isn't reported (e.g. right after waking from sleep).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fails: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Calendar {
    /// CSS class that sets --c / --ct for this calendar's colour slot.
    pub fn class(&self) -> String {
        format!("cc-{}", self.color % CAL_COLORS)
    }
    /// Subscribed by link (follows a feed; its events can't be edited).
    pub fn is_subscribed(&self) -> bool {
        self.subscription.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    None,
    Daily,
    Weekdays,
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
}

impl Repeat {
    pub const ALL: [Repeat; 7] = [
        Repeat::None,
        Repeat::Daily,
        Repeat::Weekdays,
        Repeat::Weekly,
        Repeat::Biweekly,
        Repeat::Monthly,
        Repeat::Yearly,
    ];
    pub fn is_none(self) -> bool {
        self == Repeat::None
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub location: String,
    /// Start of the (first) occurrence.
    pub start: NaiveDateTime,
    /// Exclusive end. For all-day events this is midnight of the day after the last day.
    pub end: NaiveDateTime,
    #[serde(default)]
    pub all_day: bool,
    /// The calendar this event belongs to (see `Data::calendars`).
    #[serde(default)]
    pub calendar: Id,
    #[serde(default)]
    pub repeat: Repeat,
    /// Last date (inclusive) on which an occurrence may start.
    #[serde(default)]
    pub repeat_until: Option<NaiveDate>,
    /// Occurrence start dates that were removed from a series.
    #[serde(default)]
    pub exdates: Vec<NaiveDate>,
    /// When the event is a time-block for a task.
    #[serde(default)]
    pub task: Option<Id>,
    #[serde(default)]
    pub priority: Priority,
    /// Minutes before the start to remind (None = no reminder). With several reminders this
    /// is the one closest to the start; the others are in `more_reminders`.
    #[serde(default)]
    pub reminder: Option<u32>,
    /// Further reminders (minutes before the start), e.g. "1 day before" and "10 minutes before".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_reminders: Vec<u32>,
    /// Round 44 — an all-day event's reminders on its own day, as minutes after its midnight
    /// (540 = 9:00): what `reminder` can't say, as it only counts back from the start. Ignored
    /// on a timed event. Mono up to 0.1.3 doesn't know the field: it skips it when it reads
    /// the data, and leaves it out when it saves the event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub day_reminders: Vec<u32>,
}

/// Set when [`Data::migrate`] upgraded loaded data (it must then be saved once).
pub static MIGRATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// At most this many reminders per event.
pub const MAX_REMINDERS: usize = 5;

impl Event {
    /// Every reminder of the event (minutes before the start), closest to the start first.
    pub fn reminders(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.reminder.into_iter().chain(self.more_reminders.iter().copied()).collect();
        v.sort_unstable();
        v.dedup();
        v.truncate(MAX_REMINDERS);
        v
    }

    /// Replace all reminders (duplicates dropped, at most [`MAX_REMINDERS`]).
    pub fn set_reminders(&mut self, mut v: Vec<u32>) {
        v.sort_unstable();
        v.dedup();
        v.truncate(MAX_REMINDERS);
        self.reminder = v.first().copied();
        self.more_reminders = v.into_iter().skip(1).collect();
    }

    /// The times of an all-day event's reminders on its own day, in minutes after midnight
    /// (1 to 1439, earliest first; with the others at most [`MAX_REMINDERS`] in all). None on
    /// a timed event.
    pub fn day_reminder_times(&self) -> Vec<u32> {
        if !self.all_day {
            return vec![];
        }
        let mut v: Vec<u32> = self.day_reminders.iter().copied().filter(|m| (1..24 * 60).contains(m)).collect();
        v.sort_unstable();
        v.dedup();
        v.truncate(MAX_REMINDERS.saturating_sub(self.reminders().len()));
        v
    }

    /// Every reminder as minutes before the start, earliest first: those on an all-day
    /// event's own day are negative (−540 = 9:00 that day). At most [`MAX_REMINDERS`].
    pub fn alarms(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self.day_reminder_times().into_iter().map(|m| -i64::from(m)).chain(self.reminders().into_iter().map(i64::from)).collect();
        v.sort_unstable();
        v
    }

    /// Does the event remind at all?
    pub fn has_reminders(&self) -> bool {
        self.reminder.is_some() || !self.more_reminders.is_empty() || !self.day_reminder_times().is_empty()
    }

    /// Replace every reminder, as [`Event::alarms`] gives them: minutes before the start,
    /// negative for a time on an all-day event's own day (dropped on a timed event, and
    /// below −1439). Reminders before the start come first when there are too many.
    pub fn set_alarms(&mut self, v: &[i64]) {
        self.set_reminders(v.iter().filter(|m| **m >= 0).map(|m| (*m).min(i64::from(u32::MAX)) as u32).collect());
        self.day_reminders = if self.all_day { v.iter().filter(|m| (-1439..0).contains(*m)).map(|m| (-*m) as u32).collect() } else { vec![] };
        self.day_reminders = self.day_reminder_times();
    }

    pub fn duration(&self) -> Duration {
        let d = self.end - self.start;
        if d <= Duration::zero() {
            Duration::minutes(if self.all_day { 24 * 60 } else { 15 })
        } else {
            d
        }
    }
    pub fn is_recurring(&self) -> bool {
        !self.repeat.is_none()
    }

    /// Move the whole event / series by `delta`, keeping removed occurrences and the
    /// end date of the series attached to the same occurrences.
    pub fn shift(&mut self, delta: Duration) {
        let old_day = self.start.date();
        self.start += delta;
        self.end += delta;
        let days = Duration::days((self.start.date() - old_day).num_days());
        if days != Duration::zero() {
            if let Some(u) = self.repeat_until.as_mut() {
                *u += days;
            }
            for x in self.exdates.iter_mut() {
                *x += days;
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub due: Option<NaiveDate>,
    /// Estimated length in minutes; used when the task is dropped on the calendar.
    #[serde(default = "default_task_minutes")]
    pub minutes: u32,
    pub created: NaiveDateTime,
    #[serde(default)]
    pub completed_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub priority: Priority,
}

fn default_task_minutes() -> u32 {
    60
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Theme {
    Dark,
    Light,
    /// "Auto": light or dark with the system (the default).
    #[default]
    System,
}

/// Round 45 — the app's icon (Settings → Appearance → App icon): Mono's own, or one of the
/// pictures in assets/icon/alt (drawn by assets/icon/make_icon.py, VARIANTS). Shown in the
/// Dock and the app switcher on a Mac, on Mono's windows and taskbar buttons on Windows, and as
/// the tab's icon on the web; Finder, Launchpad and the Start menu keep Mono's own (the app
/// is signed as it is).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppIcon {
    /// (Also any icon a newer Mono knows and this one doesn't: see its Deserialize.)
    #[default]
    Mono,
    Black,
    Light,
    Colour,
    NewYear,
    Night,
}

impl AppIcon {
    /// In the order Settings shows them (make_icon.py's VARIANT_ORDER after Mono's own).
    pub const ALL: [AppIcon; 6] = [AppIcon::Mono, AppIcon::Black, AppIcon::Light, AppIcon::Colour, AppIcon::NewYear, AppIcon::Night];

    /// Its name in assets/icon/alt and in the app (Resources/AppIcons/<name>.png on a Mac);
    /// None for Mono's own.
    pub fn file(self) -> Option<&'static str> {
        match self {
            AppIcon::Mono => None,
            AppIcon::Black => Some("black"),
            AppIcon::Light => Some("light"),
            AppIcon::Colour => Some("colour"),
            AppIcon::NewYear => Some("newyear"),
            AppIcon::Night => Some("night"),
        }
    }

    fn is_mono(&self) -> bool {
        *self == AppIcon::Mono
    }

    /// As saved (and as the Dock tile plug-in reads it): "mono", "black", …
    pub fn key(self) -> &'static str {
        self.file().unwrap_or("mono")
    }

    /// The icon saved as `key` (Mono's own for one this version doesn't know).
    pub fn from_key(key: &str) -> AppIcon {
        AppIcon::ALL.into_iter().find(|i| i.key() == key).unwrap_or_default()
    }

    /// Windows: its icon resource in Mono.exe (build.rs). 32512 is Mono's own (the id the
    /// window class takes).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn resource(self) -> u16 {
        match self {
            AppIcon::Mono => 32512,
            AppIcon::Black => 101,
            AppIcon::Light => 102,
            AppIcon::Colour => 103,
            AppIcon::NewYear => 104,
            AppIcon::Night => 105,
        }
    }
}

impl<'de> Deserialize<'de> for AppIcon {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Leniently: a newer Mono's icon (or anything else) is Mono's own here.
        let v = serde_json::Value::deserialize(d)?;
        Ok(v.as_str().map(AppIcon::from_key).unwrap_or_default())
    }
}

/// Text size steps (percent), Settings → Appearance → Text size.
pub const TEXT_SIZES: [u16; 6] = [85, 92, 100, 110, 120, 130];

/// What sits behind the glass panels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Backdrop {
    /// Soft drifting colour light from the palette.
    #[default]
    Glow,
    /// A calm plain colour.
    Plain,
    /// The user's own photo, GIF or short video (stored on this device, outside the data file).
    Photo,
    /// A calm two-colour gradient (a preset or the user's own colour).
    Colour,
}

/// How the glow drifts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Motion {
    Still,
    Slow,
    #[default]
    Normal,
}

/// Which part of a photo / video stays in view when it is cropped to the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Focus {
    Top,
    #[default]
    Center,
    Bottom,
}

/// The typeface of the whole app.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FontStyle {
    #[default]
    System,
    Rounded,
    Serif,
    Mono,
}

/// A subtle texture laid over everything.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Texture {
    #[default]
    Off,
    /// Fine film grain.
    Grain,
    /// Paper tooth and mottling (the Paper palette's own texture).
    Paper,
    /// Fine long wood grain with soft rings.
    Wood,
    /// Soft mineral speckle and faint veins.
    Stone,
    // "Water" (round 13) is gone: a look saved with it reads as Off (see `Look::from_value`).
}

/// How deep the glass panels sit (their shadows).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Depth {
    Flat,
    #[default]
    Soft,
    Deep,
}

/// The hour / day lines of the calendar grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum GridLines {
    Hidden,
    #[default]
    Soft,
    Strong,
}

/// How today's date is marked (week headers, month, mini month, year).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TodayMark {
    #[default]
    Circle,
    Square,
    Underline,
}

/// The "now" line across today.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum NowLine {
    /// A thin line only.
    Line,
    /// Line with a dot at its start (the classic one).
    #[default]
    Dot,
    /// A softly glowing line and dot.
    Glow,
}

/// Accent colours offered besides the palette's own (`Look::accent`).
pub const ACCENTS: [&str; 8] = ["#3B82F6", "#6366F1", "#9B6CF0", "#E5568C", "#EF6A4C", "#E9A23B", "#34A97A", "#2BA9B8"];

/// Colour backdrop presets: two colours each, mixed into the palette's background, so they
/// stay calm in light and dark appearance.
pub const GRADIENTS: [(&str, &str); 8] = [
    ("#6E6AF0", "#E07AB8"), // dusk: violet → rose
    ("#2F7DE1", "#4CC3E6"), // ocean
    ("#2FA57A", "#9BCF7A"), // meadow
    ("#F08A4B", "#F4C150"), // sunset
    ("#E2557A", "#F29B7C"), // coral
    ("#24B3A6", "#6C7CF0"), // aurora: teal → indigo
    ("#7D8CA3", "#B9C3D3"), // mist (almost neutral)
    ("#B88A5A", "#D9BE94"), // sand
];

/// `Look::gradient` value meaning "the user's own colour" (`Look::custom`).
pub const CUSTOM_GRADIENT: u8 = GRADIENTS.len() as u8;

/// Speeds offered for animated backgrounds, percent.
pub const SPEEDS: [u16; 6] = [25, 50, 100, 150, 200, 300];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Normal,
    Roomy,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Corners {
    Square,
    #[default]
    Round,
    Soft,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum EventStyle {
    /// Soft tint with a colour bar (the default).
    #[default]
    Tinted,
    /// Solid colour blocks.
    Solid,
    /// Just an outline in the calendar colour.
    Outline,
}

/// The sidebar blocks that can be arranged: the classic five (with Next event), then the
/// widgets. A look that doesn't list a block yet gets it in this order; "next" came later, in
/// a place that moves none of the others. Round 17 added free time, templates, focus sounds and
/// the next holiday at the end (a look that has them nowhere yet lists them last, switched off).
pub const SIDEBAR_BLOCKS: [&str; 17] = [
    "today", "month", "next", "upnext", "tasks", "calendars", "clock", "focus", "countdown", "progress", "moon", "note", "week", "free", "templates", "sounds", "holiday",
];

/// Sidebar widgets that stay hidden until switched on (Settings → Sidebar), so nothing
/// changes for anyone who had Mono before they existed.
pub const OPT_IN_BLOCKS: [&str; 12] = ["next", "clock", "focus", "countdown", "progress", "moon", "note", "week", "free", "templates", "sounds", "holiday"];

/// The sidebar a new look starts with (round 14): Today, Month, Countdown (to the next event,
/// until you set one; round 39, in Next event's place), Week at a glance, then the calendars.
/// Up next and Tasks are there to switch on. Every block at its usual size (M).
const DEFAULT_ORDER: [&str; 17] = [
    "today", "month", "countdown", "week", "calendars", "upnext", "tasks", "clock", "focus", "next", "progress", "moon", "note", "free", "templates", "sounds", "holiday",
];
const DEFAULT_OFF: [&str; 2] = ["upnext", "tasks"];
const DEFAULT_ON: [&str; 2] = ["countdown", "week"];
/// Rounds 14–38: the default sidebar had Next event where Countdown is now (and Countdown
/// where Next event is).
const PREV_DEFAULT_ORDER: [&str; 17] = [
    "today", "month", "next", "week", "calendars", "upnext", "tasks", "clock", "focus", "countdown", "progress", "moon", "note", "free", "templates", "sounds", "holiday",
];
const PREV_DEFAULT_ON: [&str; 2] = ["next", "week"];
/// Before round 14 every look started with this order, nothing off and no widget on.
const OLD_DEFAULT_ORDER: [&str; 12] = ["today", "month", "upnext", "tasks", "calendars", "clock", "focus", "countdown", "progress", "moon", "note", "week"];

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// How big a sidebar block is drawn: compact, the usual, or large (large ones also take the
/// sidebar's free height).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BlockSize {
    #[serde(rename = "s")]
    S,
    #[default]
    #[serde(rename = "m")]
    M,
    #[serde(rename = "l")]
    L,
}

impl BlockSize {
    pub fn key(self) -> &'static str {
        match self {
            BlockSize::S => "s",
            BlockSize::M => "m",
            BlockSize::L => "l",
        }
    }
    /// S → M → L → S.
    pub fn next(self) -> BlockSize {
        match self {
            BlockSize::S => BlockSize::M,
            BlockSize::M => BlockSize::L,
            BlockSize::L => BlockSize::S,
        }
    }
}

/// A countdown the user set (sidebar Countdown widget); none = to the next event.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Countdown {
    #[serde(default)]
    pub title: String,
    pub at: NaiveDateTime,
}

/// The sidebar widgets' own data: the quick note, the focus timer's lengths, the countdown.
/// Read field by field (see `WidgetPrefs::from_value`).
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct WidgetPrefs {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Focus length, minutes (5–120).
    pub focus_min: u16,
    /// Break length, minutes (1–60).
    pub break_min: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown: Option<Countdown>,
    // Round 15 — focus sounds (see `sound::Ambient`).
    /// The focus sound: `Ambient::key`, "" = none chosen yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub focus_sound: String,
    /// Its volume, 0–100.
    pub focus_vol: u8,
    /// "Play during focus sessions": it starts with a focus session and fades out on breaks.
    pub focus_auto: bool,
}

impl Default for WidgetPrefs {
    fn default() -> Self {
        WidgetPrefs { note: String::new(), focus_min: 25, break_min: 5, countdown: None, focus_sound: String::new(), focus_vol: 55, focus_auto: true }
    }
}

impl WidgetPrefs {
    pub fn from_value(v: &serde_json::Value) -> WidgetPrefs {
        let mut w = WidgetPrefs::default();
        if let Some(x) = field(v, "note") {
            w.note = x;
        }
        if let Some(x) = number(v, "focus_min", 5.0, 120.0) {
            w.focus_min = x as u16;
        }
        if let Some(x) = number(v, "break_min", 1.0, 60.0) {
            w.break_min = x as u16;
        }
        w.countdown = field(v, "countdown");
        if let Some(x) = field::<String>(v, "focus_sound") {
            w.focus_sound = x;
        }
        if let Some(x) = number(v, "focus_vol", 0.0, 100.0) {
            w.focus_vol = x as u8;
        }
        if let Some(x) = field(v, "focus_auto") {
            w.focus_auto = x;
        }
        w
    }
}

impl<'de> Deserialize<'de> for WidgetPrefs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(WidgetPrefs::from_value(&v))
    }
}

/// One saved customisation ("look"). Mono keeps three; one is active. Read field by field
/// (see `Look::from_value`): a value this version doesn't know never stops the calendar loading.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Look {
    /// Empty = "Look 1/2/3".
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub backdrop: Backdrop,
    /// Photo blur in px (0–40).
    #[serde(default = "default_blur")]
    pub blur: u8,
    /// Photo / video brightness, −50 (darker) … +50 (brighter). See `Look::brightness`.
    #[serde(default = "default_bright")]
    pub bright: i8,
    /// Older files: "darken the photo" in percent (0–80); turned into `bright` when read.
    #[serde(default, rename = "dim", skip_serializing)]
    legacy_dim: Option<u8>,
    /// Photo / video saturation, percent (0–200).
    #[serde(default = "default_sat")]
    pub sat: u8,
    /// Which part of the photo / video stays in view.
    #[serde(default)]
    pub focus: Focus,
    /// The background file is animated (GIF, WebP) or a video: its type, e.g. "video/mp4"
    /// (see `MediaKind`). Empty = a still photo (or none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub media: String,
    /// Playback speed of an animated background, percent (one of `SPEEDS`).
    #[serde(default = "default_speed")]
    pub speed: u16,
    /// The animated background stands still.
    #[serde(default)]
    pub paused: bool,
    /// A video background plays its sound (off: muted, the default).
    #[serde(default)]
    pub video_sound: bool,
    /// Its volume, percent (0–100, on the square curve of `volume_gain`).
    #[serde(default = "default_video_vol")]
    pub video_vol: u8,
    /// Colour backdrop: a preset of `GRADIENTS`, or `CUSTOM_GRADIENT` for `custom`.
    #[serde(default)]
    pub gradient: u8,
    /// The user's own colour for the Colour backdrop ("#rrggbb").
    #[serde(default = "default_custom")]
    pub custom: String,
    /// Glow strength, percent (20–150).
    #[serde(default = "default_glow")]
    pub glow: u8,
    /// How the glow moves.
    #[serde(default)]
    pub motion: Motion,
    #[serde(default)]
    pub font: FontStyle,
    #[serde(default)]
    pub texture: Texture,
    /// How solid the glass panels are, percent (20–95).
    #[serde(default = "default_glass")]
    pub glass: u8,
    #[serde(default)]
    pub density: Density,
    #[serde(default)]
    pub corners: Corners,
    #[serde(default)]
    pub events: EventStyle,
    /// Texture strength, percent (0–200).
    #[serde(default = "default_tex_k")]
    pub tex_k: u8,
    /// Accent for buttons, today, selection and switches ("#rrggbb"); empty = the palette's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accent: String,
    #[serde(default)]
    pub depth: Depth,
    #[serde(default)]
    pub grid: GridLines,
    #[serde(default)]
    pub today: TodayMark,
    #[serde(default)]
    pub now_line: NowLine,
    /// The "now" line wears the accent instead of the palette's red.
    #[serde(default)]
    pub now_accent: bool,
    /// The Colour backdrop drifts slowly.
    #[serde(default)]
    pub drift: bool,
    /// Sidebar blocks in display order (unknown / missing ones are appended).
    #[serde(default)]
    pub order: Vec<String>,
    /// Sidebar blocks turned off.
    #[serde(default)]
    pub off: Vec<String>,
    /// Opt-in widgets turned on (see `OPT_IN_BLOCKS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    /// Sidebar block sizes; a block not listed is M.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sizes: BTreeMap<String, BlockSize>,
    /// Living effects (Settings → Effects): which one runs and how each is tuned.
    #[serde(default, skip_serializing_if = "Effects::is_default")]
    pub fx: Effects,
}

/// Round 43 — 10 px (was 12: a photo or a video read as too blurred).
pub const DEFAULT_BLUR: u8 = 10;
/// The default blur before round 43.
pub const OLD_DEFAULT_BLUR: u8 = 12;
fn default_blur() -> u8 {
    DEFAULT_BLUR
}
/// The old default "darken 30 %".
fn default_bright() -> i8 {
    -20
}
fn default_sat() -> u8 {
    100
}
fn default_speed() -> u16 {
    100
}
fn default_video_vol() -> u8 {
    60
}
fn default_custom() -> String {
    "#6E8BD8".into()
}
fn default_glow() -> u8 {
    100
}
fn default_glass() -> u8 {
    55
}
fn default_tex_k() -> u8 {
    100
}

impl Default for Look {
    fn default() -> Self {
        Look {
            name: String::new(),
            backdrop: Backdrop::Glow,
            blur: default_blur(),
            bright: default_bright(),
            legacy_dim: None,
            sat: default_sat(),
            focus: Focus::Center,
            media: String::new(),
            speed: default_speed(),
            paused: false,
            video_sound: false,
            video_vol: default_video_vol(),
            gradient: 0,
            custom: default_custom(),
            glow: default_glow(),
            motion: Motion::Normal,
            font: FontStyle::System,
            texture: Texture::Off,
            glass: default_glass(),
            density: Density::Normal,
            corners: Corners::Round,
            events: EventStyle::Tinted,
            tex_k: default_tex_k(),
            accent: String::new(),
            depth: Depth::Soft,
            grid: GridLines::Soft,
            today: TodayMark::Circle,
            now_line: NowLine::Dot,
            now_accent: false,
            drift: false,
            order: strings(&DEFAULT_ORDER),
            off: strings(&DEFAULT_OFF),
            on: strings(&DEFAULT_ON),
            sizes: BTreeMap::new(),
            fx: Effects::default(),
        }
    }
}

impl<'de> Deserialize<'de> for Look {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(Look::from_value(&v))
    }
}

/// Field `k` of a JSON object, if it is there and reads as a `T`.
fn field<T: serde::de::DeserializeOwned>(v: &serde_json::Value, k: &str) -> Option<T> {
    v.get(k).and_then(|x| T::deserialize(x).ok())
}

/// Number field `k`, rounded and kept within `lo..=hi`.
fn number(v: &serde_json::Value, k: &str, lo: f64, hi: f64) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).map(|x| x.round().clamp(lo, hi))
}

impl Look {
    /// A look as saved, field by field: what this version can't read (a newer version's
    /// font, say, or a word where a number belongs) keeps its default, and numbers out of
    /// range are brought into it. Never fails.
    pub fn from_value(v: &serde_json::Value) -> Look {
        let mut l = Look::default();
        // In a saved look, a sidebar list that isn't there is empty ("on" isn't even written
        // when it is), not the new default: older files are moved over once, in `Data::migrate`.
        l.order.clear();
        l.off.clear();
        l.on.clear();
        if let Some(x) = field(v, "name") {
            l.name = x;
        }
        if let Some(x) = field(v, "backdrop") {
            l.backdrop = x;
        }
        if let Some(x) = number(v, "blur", 0.0, 40.0) {
            l.blur = x as u8;
        }
        if let Some(x) = number(v, "bright", -50.0, 50.0) {
            l.bright = x as i8;
        }
        if let Some(x) = number(v, "dim", 0.0, 100.0) {
            l.legacy_dim = Some(x as u8);
        }
        if let Some(x) = number(v, "sat", 0.0, 200.0) {
            l.sat = x as u8;
        }
        if let Some(x) = field(v, "focus") {
            l.focus = x;
        }
        if let Some(x) = field(v, "media") {
            l.media = x;
        }
        if let Some(x) = number(v, "speed", 0.0, 1000.0) {
            // The nearest speed offered.
            l.speed = SPEEDS.iter().copied().min_by_key(|s| (*s as f64 - x).abs() as u32).unwrap_or(100);
        }
        if let Some(x) = field(v, "paused") {
            l.paused = x;
        }
        if let Some(x) = field(v, "video_sound") {
            l.video_sound = x;
        }
        if let Some(x) = number(v, "video_vol", 0.0, 100.0) {
            l.video_vol = x as u8;
        }
        if let Some(x) = number(v, "gradient", 0.0, 255.0) {
            l.gradient = if x as u8 > CUSTOM_GRADIENT { 0 } else { x as u8 };
        }
        if let Some(x) = field::<String>(v, "custom").filter(|c| parse_hex(c).is_some()) {
            l.custom = x;
        }
        if let Some(x) = number(v, "glow", 20.0, 150.0) {
            l.glow = x as u8;
        }
        if let Some(x) = field(v, "motion") {
            l.motion = x;
        }
        if let Some(x) = field(v, "font") {
            l.font = x;
        }
        if let Some(x) = field(v, "texture") {
            l.texture = x;
        }
        if let Some(x) = number(v, "glass", 20.0, 95.0) {
            l.glass = x as u8;
        }
        if let Some(x) = field(v, "density") {
            l.density = x;
        }
        if let Some(x) = field(v, "corners") {
            l.corners = x;
        }
        if let Some(x) = field(v, "events") {
            l.events = x;
        }
        if let Some(x) = number(v, "tex_k", 0.0, 200.0) {
            l.tex_k = x as u8;
        }
        if let Some(x) = field::<String>(v, "accent").filter(|c| parse_hex(c).is_some()) {
            l.accent = x;
        }
        if let Some(x) = field(v, "depth") {
            l.depth = x;
        }
        if let Some(x) = field(v, "grid") {
            l.grid = x;
        }
        if let Some(x) = field(v, "today") {
            l.today = x;
        }
        if let Some(x) = field(v, "now_line") {
            l.now_line = x;
        }
        if let Some(x) = field(v, "now_accent") {
            l.now_accent = x;
        }
        if let Some(x) = field(v, "drift") {
            l.drift = x;
        }
        if let Some(x) = field(v, "order") {
            l.order = x;
        }
        if let Some(x) = field(v, "off") {
            l.off = x;
        }
        if let Some(x) = field(v, "on") {
            l.on = x;
        }
        // Sizes one by one: a size this version doesn't know leaves that block at M.
        if let Some(m) = v.get("sizes").and_then(|x| x.as_object()) {
            for (k, x) in m {
                if let Ok(sz) = BlockSize::deserialize(x) {
                    l.sizes.insert(k.clone(), sz);
                }
            }
        }
        if let Some(x) = v.get("fx") {
            l.fx = Effects::from_value(x);
        }
        l
    }

    /// Sidebar blocks in order, including any not listed yet.
    pub fn blocks(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self.order.iter().filter_map(|k| SIDEBAR_BLOCKS.iter().copied().find(|b| b == k)).collect();
        for b in SIDEBAR_BLOCKS {
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v
    }
    pub fn shows(&self, block: &str) -> bool {
        if OPT_IN_BLOCKS.contains(&block) {
            self.on.iter().any(|o| o == block)
        } else {
            !self.off.iter().any(|o| o == block)
        }
    }
    /// Show / hide a sidebar block.
    pub fn set_shown(&mut self, block: &str, show: bool) {
        self.off.retain(|o| o != block);
        self.on.retain(|o| o != block);
        if OPT_IN_BLOCKS.contains(&block) {
            if show {
                self.on.push(block.to_string());
            }
        } else if !show {
            self.off.push(block.to_string());
        }
    }
    /// The sidebar still exactly as every look came before round 14: the old order (or none),
    /// nothing switched off, no widget switched on. Sizes don't count.
    pub fn has_old_default_sidebar(&self) -> bool {
        let mut v: Vec<&str> = self.order.iter().filter_map(|k| OLD_DEFAULT_ORDER.iter().copied().find(|b| b == k)).collect();
        for b in OLD_DEFAULT_ORDER {
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v == OLD_DEFAULT_ORDER && self.off.is_empty() && self.on.is_empty()
    }
    /// Round 39 — the sidebar still exactly as a new look had it before Countdown took Next
    /// event's place: that order (blocks added since then at its end, as `blocks` lists them),
    /// Next event and Week at a glance on, Up next and Tasks off, every block at its usual
    /// size. (Tasks may be on: switching the to-do list on shows it in every look by itself,
    /// ui/sidebar.rs; that is not an arrangement.)
    pub fn has_prev_default_sidebar(&self) -> bool {
        let same = |v: &[String], d: &[&str]| v.len() == d.len() && d.iter().all(|b| v.iter().any(|x| x == b));
        let off_but_tasks: Vec<String> = self.off.iter().filter(|o| *o != "tasks").cloned().collect();
        self.blocks() == PREV_DEFAULT_ORDER
            && same(&self.on, &PREV_DEFAULT_ON)
            && (same(&self.off, &DEFAULT_OFF) || same(&off_but_tasks, &["upnext"]))
            && self.sizes.values().all(|s| *s == BlockSize::M)
    }
    /// Round 39 — Countdown in Next event's place (and the other way round), switched on as it
    /// was; everything else as it is.
    pub fn countdown_for_next(&mut self) {
        self.order = self
            .blocks()
            .into_iter()
            .map(|b| match b {
                "next" => "countdown",
                "countdown" => "next",
                b => b,
            })
            .map(String::from)
            .collect();
        for o in self.on.iter_mut() {
            if o.as_str() == "next" {
                *o = "countdown".into();
            }
        }
    }
    /// Today's default sidebar (blocks, order and switches; sizes stay).
    pub fn use_default_sidebar(&mut self) {
        self.order = strings(&DEFAULT_ORDER);
        self.off = strings(&DEFAULT_OFF);
        self.on = strings(&DEFAULT_ON);
    }
    pub fn size(&self, block: &str) -> BlockSize {
        self.sizes.get(block).copied().unwrap_or_default()
    }
    pub fn set_size(&mut self, block: &str, size: BlockSize) {
        if size == BlockSize::M {
            self.sizes.remove(block);
        } else {
            self.sizes.insert(block.to_string(), size);
        }
    }
    pub fn hour_px(&self) -> u32 {
        match self.density {
            Density::Compact => 42,
            Density::Normal => 52,
            Density::Roomy => 64,
        }
    }

    /// Bring a look read from an older file up to date, and keep every value in range.
    /// True when something changed.
    pub fn fix(&mut self) -> bool {
        let before = self.clone();
        // "Darken 30 %" became brightness −20: the dark half of the slider reaches 25 %.
        if let Some(d) = self.legacy_dim.take() {
            self.bright = -((d.min(100) as f32 / 1.5).round() as i8).min(50);
        }
        self.bright = self.bright.clamp(-50, 50);
        self.blur = self.blur.min(40);
        self.sat = self.sat.min(200);
        self.glow = self.glow.clamp(20, 150);
        self.glass = self.glass.clamp(20, 95);
        if !SPEEDS.contains(&self.speed) {
            self.speed = 100;
        }
        if self.gradient > CUSTOM_GRADIENT {
            self.gradient = 0;
        }
        if parse_hex(&self.custom).is_none() {
            self.custom = default_custom();
        }
        self.tex_k = self.tex_k.min(200);
        self.video_vol = self.video_vol.min(100);
        if !self.accent.is_empty() && parse_hex(&self.accent).is_none() {
            self.accent.clear();
        }
        *self != before
    }

    /// CSS `brightness()` for the photo / video: 0.25 … 1.5.
    pub fn brightness(&self) -> f32 {
        let b = self.bright.clamp(-50, 50) as f32;
        if b < 0.0 {
            1.0 + b * 0.015
        } else {
            1.0 + b * 0.01
        }
    }

    /// How much of the palette's glow shows: its lights' alpha × this. Intensity runs on a
    /// curve, so the low end really fades out and the top end really lights up:
    /// 20 % ≈ 0.07×, 50 % ≈ 0.3×, 100 % = 1× (the palette's own, calm glow), then a steeper
    /// rise to 3× at 150 % — the calm palettes' lights are faint, so doubling them was too
    /// little to notice.
    pub fn glow_strength(&self) -> f32 {
        let g = self.glow.clamp(20, 150) as f32 / 100.0;
        if g <= 1.0 {
            g.powf(1.7)
        } else {
            1.0 + (g - 1.0) * 4.0
        }
    }

    /// The two colours of the Colour backdrop ("#rrggbb").
    pub fn gradient_colours(&self) -> (String, String) {
        if self.gradient == CUSTOM_GRADIENT {
            if let Some(rgb) = parse_hex(&self.custom) {
                return (hex(rgb), hex(shift_hue(rgb, 38.0, 0.08)));
            }
        }
        let (a, b) = GRADIENTS[(self.gradient as usize).min(GRADIENTS.len() - 1)];
        (a.to_string(), b.to_string())
    }
}

/// "#rrggbb" (or "rrggbb") → (r, g, b).
pub fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The same colour with its hue turned by `deg` and its lightness raised by `light` (0–1):
/// the second stop of a gradient made from one chosen colour.
fn shift_hue((r, g, b): (u8, u8, u8), deg: f32, light: f32) -> (u8, u8, u8) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let (mut h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h * 60.0, s)
    };
    h = (h + deg).rem_euclid(360.0);
    let l = (l + light).min(0.92);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    (to(r1), to(g1), to(b1))
}

/// Colour palette — independent of the light/dark theme.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Palette {
    /// Soft monochrome with one red accent.
    Graphite,
    /// Tinted glass fills with a crisp colour bar and a red "today".
    #[serde(alias = "Apple")]
    Glass,
    /// Solid, vivid blocks with contrast-checked text.
    #[serde(alias = "Signal")]
    Vivid,
    /// Warm paper and earthy tones.
    Paper,
    /// Deep colours behind tinted liquid glass.
    Aurora,
    /// Walnut and honey-lit glass.
    Wood,
    /// Round 47 — black, lit from two corners by the logo's blue and violet; dark glass over it.
    #[default]
    Night,
    /// One of the user's own palettes (`Settings::custom_palettes`, by `CustomPalette::id`).
    Custom(u8),
}

impl Palette {
    /// The built-in palettes (the user's own come after them).
    pub const ALL: [Palette; 7] = [Palette::Graphite, Palette::Glass, Palette::Vivid, Palette::Paper, Palette::Aurora, Palette::Wood, Palette::Night];
    /// Value of `data-palette` on <html>.
    pub fn attr(self) -> &'static str {
        match self {
            Palette::Graphite => "graphite",
            Palette::Glass => "glass",
            Palette::Vivid => "vivid",
            Palette::Paper => "paper",
            Palette::Aurora => "aurora",
            Palette::Wood => "wood",
            Palette::Night => "night",
            Palette::Custom(id) => CUSTOM_ATTRS[usize::from(id).min(CUSTOM_ATTRS.len() - 1)],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Palette::Graphite => "Graphite",
            Palette::Glass => "Glass",
            Palette::Vivid => "Vivid",
            Palette::Paper => "Paper",
            Palette::Aurora => "Aurora",
            Palette::Wood => "Wood",
            Palette::Night => "Night",
            Palette::Custom(_) => "",
        }
    }
    pub fn index(self) -> usize {
        Palette::ALL.iter().position(|p| *p == self).unwrap_or(1)
    }
    /// Window background before the page paints (keep in sync with --p-bg-* in style.css).
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    pub fn bg(self, dark: bool) -> (u8, u8, u8) {
        match (self, dark) {
            (Palette::Graphite, true) => (0x19, 0x19, 0x1A),
            (Palette::Graphite, false) => (0xE3, 0xE3, 0xE3),
            (Palette::Glass, true) => (0x1A, 0x1A, 0x1C),
            (Palette::Glass, false) => (0xE4, 0xE4, 0xE6),
            (Palette::Vivid, true) => (0x1A, 0x1A, 0x1B),
            (Palette::Vivid, false) => (0xE3, 0xE5, 0xE8),
            (Palette::Paper, true) => (0x21, 0x1E, 0x1A),
            (Palette::Paper, false) => (0xE7, 0xDF, 0xD1),
            (Palette::Aurora, true) => (0x0E, 0x0F, 0x17),
            (Palette::Aurora, false) => (0xE3, 0xE5, 0xF0),
            (Palette::Wood, true) => (0x1F, 0x15, 0x0E),
            (Palette::Wood, false) => (0xEB, 0xDE, 0xCA),
            (Palette::Night, true) => (0x0B, 0x0B, 0x0D),
            (Palette::Night, false) => (0xF4, 0xF5, 0xF8),
            // The user's own: see `palette_gen::frame_bg`.
            (Palette::Custom(_), d) => Palette::Glass.bg(d),
        }
    }
}

/// `data-palette` of the user's own palettes, by id.
pub const CUSTOM_ATTRS: [&str; 8] = ["custom-0", "custom-1", "custom-2", "custom-3", "custom-4", "custom-5", "custom-6", "custom-7"];
/// How many palettes of their own a user can keep.
pub const MAX_CUSTOM_PALETTES: usize = 3;

/// How far the generated text and surfaces stand apart (a custom palette).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Contrast {
    Soft,
    #[default]
    Standard,
    High,
}

/// A palette the user made (Settings → Appearance): a few colours, from which
/// `palette_gen` builds both the light and the dark set.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CustomPalette {
    /// Stable id (0–7): `Palette::Custom(id)`, `data-palette="custom-<id>"`.
    pub id: u8,
    pub name: String,
    /// "#RRGGBB" — tints every surface.
    pub base: String,
    /// "#RRGGBB" — buttons, today, selection.
    pub accent: String,
    /// "#RRGGBB" — the two lights behind the glass.
    pub glow1: String,
    pub glow2: String,
    /// Opaque panels instead of glass.
    #[serde(default)]
    pub matte: bool,
    #[serde(default)]
    pub contrast: Contrast,
}

impl Default for CustomPalette {
    fn default() -> Self {
        CustomPalette {
            id: 0,
            name: String::new(),
            base: "#46546E".into(),
            accent: "#6E9BF5".into(),
            glow1: "#6366F1".into(),
            glow2: "#14B8A6".into(),
            matte: false,
            contrast: Contrast::Standard,
        }
    }
}

/// "#RRGGBB" (or "#RGB") → (r, g, b).
pub fn parse_colour(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().trim_start_matches('#');
    let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(&h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

impl CustomPalette {
    /// Read field by field; a colour that doesn't parse keeps its default. None without an id.
    pub fn from_value(v: &serde_json::Value) -> Option<CustomPalette> {
        let mut p = CustomPalette::default();
        let id = v.get("id").and_then(|x| x.as_u64()).filter(|x| (*x as usize) < CUSTOM_ATTRS.len())?;
        p.id = id as u8;
        if let Some(x) = field::<String>(v, "name") {
            p.name = x.chars().take(40).collect();
        }
        for (k, slot) in [("base", &mut p.base), ("accent", &mut p.accent), ("glow1", &mut p.glow1), ("glow2", &mut p.glow2)] {
            if let Some((r, g, b)) = field::<String>(v, k).as_deref().and_then(parse_colour) {
                *slot = format!("#{r:02X}{g:02X}{b:02X}");
            }
        }
        if let Some(x) = field(v, "matte") {
            p.matte = x;
        }
        if let Some(x) = field(v, "contrast") {
            p.contrast = x;
        }
        Some(p)
    }
}

/// The user's palettes never stop settings from loading: odd entries are dropped, ids kept
/// unique, at most [`MAX_CUSTOM_PALETTES`].
fn lenient_palettes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<CustomPalette>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let mut out: Vec<CustomPalette> = Vec::new();
    for p in v.as_array().into_iter().flatten().filter_map(CustomPalette::from_value) {
        if out.len() < MAX_CUSTOM_PALETTES && !out.iter().any(|q| q.id == p.id) {
            out.push(p);
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    En,
    Ru,
    Uk,
    De,
    Fr,
    Es,
    Nl,
}

impl Lang {
    pub const ALL: [Lang; 7] = [Lang::En, Lang::Ru, Lang::Uk, Lang::De, Lang::Fr, Lang::Es, Lang::Nl];
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::Uk => "uk",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Es => "es",
            Lang::Nl => "nl",
        }
    }
    /// Best match for a BCP-47 tag such as "de-AT" or "uk".
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let t = tag.trim().to_ascii_lowercase();
        let base = t.split(['-', '_', '.']).next().unwrap_or("");
        Lang::ALL.iter().copied().find(|l| l.code() == base)
    }
}

/// Importance — the only place Mono uses colour (strict red / amber / green).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl Priority {
    pub const ALL: [Priority; 4] = [Priority::None, Priority::Low, Priority::Medium, Priority::High];
    pub fn class(self) -> &'static str {
        match self {
            Priority::None => "prio-none",
            Priority::Low => "prio-low",
            Priority::Medium => "prio-med",
            Priority::High => "prio-high",
        }
    }
    pub fn index(self) -> usize {
        Priority::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum View {
    Day,
    /// Several days side by side (3 or 4, see `Settings::days_count`).
    Days,
    #[default]
    Week,
    Month,
    Year,
}

impl View {
    pub const ALL: [View; 5] = [View::Day, View::Days, View::Week, View::Month, View::Year];
    pub fn is_grid(self) -> bool {
        matches!(self, View::Day | View::Days | View::Week)
    }
    pub fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(1)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: Theme,
    /// Round 45 — Settings → Appearance → App icon.
    #[serde(default, skip_serializing_if = "AppIcon::is_mono")]
    pub app_icon: AppIcon,
    #[serde(default)]
    pub palette: Palette,
    /// The user's own palettes (Settings → Appearance), up to three.
    #[serde(default, deserialize_with = "lenient_palettes", skip_serializing_if = "Vec::is_empty")]
    pub custom_palettes: Vec<CustomPalette>,
    #[serde(default)]
    pub lang: Lang,
    #[serde(default = "yes")]
    pub week_starts_monday: bool,
    #[serde(default = "yes")]
    pub use_24h: bool,
    /// Default length of a new event in minutes.
    #[serde(default = "default_event_minutes")]
    pub default_minutes: u32,
    #[serde(default)]
    pub show_week_numbers: bool,
    #[serde(default)]
    pub view: View,
    /// Legacy (before calendars): custom category names. Migrated into `Data::calendars`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub category_names: Vec<String>,
    /// Number of columns in the multi-day view (3 or 4).
    #[serde(default = "default_days")]
    pub days_count: u8,
    /// Interface sounds on / off (the master switch, Settings → General).
    #[serde(default = "yes")]
    pub sound: bool,
    /// Which sound plays for what, and how loud (Settings → Customization → Sounds).
    #[serde(default, deserialize_with = "lenient_sounds")]
    pub sounds: SoundPrefs,
    /// Reminder notifications.
    #[serde(default = "yes")]
    pub notifications: bool,
    /// Reminder for new events, minutes before start.
    #[serde(default)]
    pub default_reminder: Option<u32>,
    /// Legacy (before calendars): hidden categories. Migrated into `hidden_calendars`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_categories: Vec<Category>,
    /// Calendars hidden from the views (kept out of undo history, like all settings).
    #[serde(default)]
    pub hidden_calendars: Vec<Id>,
    /// The language was picked by the user (otherwise follow the system on first run).
    #[serde(default)]
    pub lang_chosen: bool,
    /// The user's name, for the greeting (optional).
    #[serde(default)]
    pub name: String,
    /// The "Getting started" tips were dismissed.
    #[serde(default)]
    pub tips_done: bool,
    /// Round 44 — the season (its December's year) the Christmas look was last offered in; 0:
    /// never (see ui::xmas).
    #[serde(default)]
    pub xmas_offered: u16,
    /// The to-do list (sidebar tasks, "task …" in quick add). Off by default — a calendar first.
    #[serde(default)]
    pub tasks_enabled: bool,
    /// Three saved customisations (Settings → Customization) and the active one.
    #[serde(default = "default_looks")]
    pub looks: Vec<Look>,
    #[serde(default)]
    pub look: usize,
    /// Show Saturday and Sunday in the week view.
    #[serde(default = "yes")]
    pub show_weekends: bool,
    /// Past events are drawn fainter.
    #[serde(default = "yes")]
    pub dim_past: bool,
    /// Working hours (start, end) — outside is shaded; the day view opens at the start.
    #[serde(default = "default_work")]
    pub work_hours: (u8, u8),
    /// Single-key shortcuts (N, T, W, ⌫ …). ⌘-shortcuts always work.
    #[serde(default = "yes")]
    pub shortcuts: bool,
    /// Cities shown with their local time in the sidebar's Today block (IANA zones).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub world_clock: Vec<String>,
    /// A second time zone shown beside the hours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_tz: Option<String>,
    /// IANA time zone for the clock ("Europe/Berlin"); None = follow the system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// A random id of this installation (makes share links recognisable when re-sent).
    #[serde(default)]
    pub install: u64,
    /// First-run setup (welcome, name, time zone) is done.
    #[serde(default)]
    pub onboarded: bool,
    /// "Project" mode: only this calendar is shown and new events go into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_calendar: Option<Id>,
    /// Sidebar sections the user folded away ("upnext", "tasks", "calendars", "month").
    #[serde(default)]
    pub collapsed: Vec<String>,
    /// Morning summary: a notification at `summary_at` and a "today" card on the first
    /// open of the day.
    #[serde(default = "yes")]
    pub morning_summary: bool,
    /// Minutes after midnight for the summary notification (default 08:00).
    #[serde(default = "default_summary_at")]
    pub summary_at: u16,
    /// The day the summary notification was last sent / the card last shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_sent: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_seen: Option<NaiveDate>,
    /// Public holidays shown as a calendar (computed offline).
    #[serde(default)]
    pub holidays: HolidayPref,
    /// Small Moon phase marks (new, first quarter, full, last quarter) on the days.
    #[serde(default = "yes")]
    pub moon_phases: bool,
    /// The sidebar widgets' note, focus timer and countdown.
    #[serde(default)]
    pub widgets: WidgetPrefs,
    /// macOS: today's date in the menu bar, with the day's events in its menu.
    #[serde(default = "yes")]
    pub menu_bar: bool,
    /// Round 17 — macOS: Mono's windows stay out of Mission Control and App Exposé
    /// (`desktop::set_hidden_in_mission_control`). Off unless turned on.
    #[serde(default)]
    pub hide_in_mission_control: bool,
    /// Round 18 — the next event beside the menu bar's date ("Физика · через 25 мин"; on
    /// Windows in the tray icon's tip): within this many hours, 0 = off (src/tray.rs).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub menu_bar_next: u8,
    /// Round 18 — desktop: a system-wide shortcut opens a small quick-add panel over any app
    /// (src/quick_add.rs). On unless turned off.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub quick_add: bool,
    /// Round 18 — its shortcut as global-hotkey writes it ("alt+shift+Space"); empty = the
    /// default (`quick_add::DEFAULT_CHORD`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quick_add_key: String,
    /// Round 18 — macOS: the trackpad ticks lightly as a dragged slider snaps onto a round
    /// value (`ui::magnet`). On unless turned off.
    #[serde(default = "yes")]
    pub haptics: bool,
    /// The wider view the day view goes back to (kept across restarts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_wide: Option<View>,
    /// Battery saver: no animations, no glass blur, a still background.
    #[serde(default)]
    pub battery_saver: bool,
    /// Round 48 — "Day and night": light by day, dark after sunset (daylight.rs). While on, it
    /// stands over `theme`; choosing a theme turns it off.
    #[serde(default)]
    pub day_night: bool,
    /// Mono comes out of a blur as it opens (index.html / the desktop head play it; off in
    /// Battery saver and with reduced motion). Off unless chosen (round 18).
    #[serde(default)]
    pub launch_anim: bool,
    /// Round 18 — the launch animation became opt-in: every older file turns it off once
    /// (`Data::migrate`); switching it back on after that stays.
    #[serde(default)]
    pub launch_off_done: bool,
    /// Sync with your other devices (see `crate::sync`). Per device, and never part of a backup:
    /// whoever has the secret can read the calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<SyncConfig>,
    /// The sync server typed in Settings (empty = Mono's own, `links::SYNC_RELAY`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sync_relay: String,
    /// The example events and tasks of a first run, as (id, fingerprint) while untouched:
    /// joining sync leaves these behind instead of copying them to your other devices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starter: Vec<(Id, u64)>,
    /// Auto (follow the system) became the default theme: every older file switches to it once;
    /// a choice made after that stays.
    #[serde(default)]
    pub theme_auto_done: bool,
    /// Next event and Week at a glance took the place of Up next and Tasks in the default
    /// sidebar (round 14): every older look still exactly as it came moves over once; a
    /// sidebar arranged by hand stays as it is.
    #[serde(default)]
    pub sidebar_next_done: bool,
    /// Round 39 — Countdown took Next event's place in the default sidebar: every older look
    /// still exactly as that sidebar came moves over once (`Look::has_prev_default_sidebar`);
    /// a sidebar arranged by hand stays as it is.
    #[serde(default)]
    pub sidebar_countdown_done: bool,
    /// Round 39 — a burst where you press became opt-in for every effect (`FxTune::clicks`):
    /// every older file turns it off once in each effect's tuning still exactly as it came
    /// (older versions wrote the switch out even when nobody had touched it); a tuning changed
    /// by hand keeps its choice, and so does one made after that.
    #[serde(default)]
    pub fx_clicks_done: bool,
    /// The size of all text in percent (see [`TEXT_SIZES`]); 100 = as designed.
    #[serde(default = "default_text_size")]
    pub text_size: u16,
    /// Round 15 — Find free time (src/freetime.rs): the last length, working hours, weekends
    /// and buffer of the sheet. Per device, like every setting; read leniently.
    #[serde(default, deserialize_with = "crate::freetime::lenient_prefs")]
    pub free_time: crate::freetime::FreePrefs,
    /// Round 15 — Settings → Effects → Quality (one for every effect and look).
    #[serde(default, skip_serializing_if = "FxQuality::is_auto")]
    pub fx_quality: FxQuality,
    /// Round 16 — look for updates by itself, download them in the background (Settings →
    /// About, desktop apps). Per device, like every setting; on unless turned off.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub auto_update: bool,
    /// Round 17 — AI assistants (Claude, Cursor…) may read and change the calendar through
    /// `Mono --mcp` (src/mcp/; Settings → Data → AI assistants, desktop apps). Per device, like
    /// every setting; off until the user turns it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mcp_enabled: bool,
    /// Round 43 — ⌘K's "how to write a line" table was folded away (per device; shown until then).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pal_guide_hidden: bool,
}

fn is_yes(b: &bool) -> bool {
    *b
}

/// Round 18 — `menu_bar_next` off (not written).
fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

fn default_text_size() -> u16 {
    100
}

/// This device syncs with others: the secret they share (see `crate::sync`).
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct SyncConfig {
    /// 32 random bytes, base64url.
    pub secret: String,
}

/// Which country's public holidays to show.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum HolidayPref {
    /// The country of the system region (or none if unknown).
    #[default]
    Auto,
    Off,
    /// An ISO country code, e.g. "BE".
    Country(String),
}

/// A set of built-in interface sounds (synthesised, see `sound`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SoundPack {
    /// The original: round, muted notes.
    #[default]
    Soft,
    /// Small glass bells.
    Crystal,
    /// Wooden marimba taps.
    Wood,
}

impl SoundPack {
    pub const ALL: [SoundPack; 3] = [SoundPack::Soft, SoundPack::Crystal, SoundPack::Wood];
    /// The engine's name (`sound.js`) and the notification files' ("mono-soft-reminder.caf").
    pub fn key(self) -> &'static str {
        match self {
            SoundPack::Soft => "soft",
            SoundPack::Crystal => "crystal",
            SoundPack::Wood => "wood",
        }
    }
}

/// What one sound plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SoundChoice {
    /// The chosen pack's version.
    #[default]
    Pack,
    /// This pack's version, whatever the chosen pack.
    Built(SoundPack),
    /// Nothing.
    Off,
    /// The user's own file (`SoundSlot::file`); the pack's version until there is one.
    File,
}

/// One sound's settings.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SoundSlot {
    #[serde(default)]
    pub choice: SoundChoice,
    /// Percent (0–150; 100 = as loud as the packs).
    #[serde(default = "full_volume")]
    pub volume: u8,
    /// The user's file: its name (shown), its length in seconds, and a random tag that is new
    /// with every file (0 = none). The file itself is media "snd-<sound>" (`platform`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub secs: f32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rev: u32,
}

fn is_zero_f32(x: &f32) -> bool {
    *x == 0.0
}
fn is_zero_u32(x: &u32) -> bool {
    *x == 0
}

impl Default for SoundSlot {
    fn default() -> Self {
        SoundSlot { choice: SoundChoice::Pack, volume: 100, file: String::new(), secs: 0.0, rev: 0 }
    }
}

impl SoundSlot {
    pub fn has_file(&self) -> bool {
        self.rev != 0
    }
}

/// Where a sound comes from once the settings are applied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundSource {
    Pack(SoundPack),
    /// The user's file (with its tag).
    File(u32),
    Off,
}

/// Interface sounds: the pack, the overall volume, and the sounds set differently. Global —
/// the same in every look.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SoundPrefs {
    #[serde(default)]
    pub pack: SoundPack,
    /// Percent (0–100).
    #[serde(default = "full_volume")]
    pub volume: u8,
    /// By sound name ("complete", "reminder" …); missing = as the pack, at 100 %.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub each: BTreeMap<String, SoundSlot>,
}

impl Default for SoundPrefs {
    fn default() -> Self {
        SoundPrefs { pack: SoundPack::Soft, volume: 100, each: BTreeMap::new() }
    }
}

fn full_volume() -> u8 {
    100
}

/// A volume slider's percent as a gain: on a square curve, so the middle of the slider sounds
/// about half as loud (−12 dB), not hardly quieter.
pub fn volume_gain(percent: u8, max: u8) -> f32 {
    let x = percent.min(max) as f32 / 100.0;
    x * x
}

impl SoundPrefs {
    /// The settings of sound `name` (the defaults when it was never changed).
    pub fn slot(&self, name: &str) -> SoundSlot {
        self.each.get(name).cloned().unwrap_or_default()
    }
    /// Change sound `name`; a sound back at its defaults is dropped from the list.
    pub fn edit(&mut self, name: &str, f: impl FnOnce(&mut SoundSlot)) {
        let mut slot = self.slot(name);
        f(&mut slot);
        if slot == SoundSlot::default() {
            self.each.remove(name);
        } else {
            self.each.insert(name.to_string(), slot);
        }
    }
    pub fn source(&self, name: &str) -> SoundSource {
        let slot = self.slot(name);
        match slot.choice {
            SoundChoice::Pack => SoundSource::Pack(self.pack),
            SoundChoice::Built(p) => SoundSource::Pack(p),
            SoundChoice::Off => SoundSource::Off,
            SoundChoice::File if slot.has_file() => SoundSource::File(slot.rev),
            SoundChoice::File => SoundSource::Pack(self.pack),
        }
    }
    /// The linear gain of sound `name`: overall volume × its own (0 when either is at 0).
    pub fn gain(&self, name: &str) -> f32 {
        volume_gain(self.volume, 100) * volume_gain(self.slot(name).volume, 150)
    }
    /// How many sounds are set differently from the pack (for the "Each sound" header).
    pub fn changed(&self) -> usize {
        self.each.values().filter(|s| s.choice != SoundChoice::Pack || s.volume != 100).count()
    }
}

/// Sound settings never stop the calendar from loading: a value this version can't read (a
/// newer pack, say) is replaced by its default, field by field and sound by sound.
fn lenient_sounds<'de, D: serde::Deserializer<'de>>(d: D) -> Result<SoundPrefs, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(SoundPrefs::from_value(&v))
}

impl SoundPrefs {
    pub fn from_value(v: &serde_json::Value) -> SoundPrefs {
        fn get<T: serde::de::DeserializeOwned>(v: &serde_json::Value, k: &str) -> Option<T> {
            v.get(k).and_then(|x| serde_json::from_value(x.clone()).ok())
        }
        let mut p = SoundPrefs::default();
        if let Some(x) = get(v, "pack") {
            p.pack = x;
        }
        if let Some(x) = get::<u64>(v, "volume") {
            p.volume = x.min(100) as u8;
        }
        if let Some(each) = v.get("each").and_then(|e| e.as_object()) {
            for (name, sv) in each {
                let mut slot = SoundSlot::default();
                if let Some(x) = get(sv, "choice") {
                    slot.choice = x;
                }
                if let Some(x) = get::<u64>(sv, "volume") {
                    slot.volume = x.min(150) as u8;
                }
                if let Some(x) = get(sv, "file") {
                    slot.file = x;
                }
                if let Some(x) = get::<f32>(sv, "secs") {
                    slot.secs = if x.is_finite() { x.max(0.0) } else { 0.0 };
                }
                if let Some(x) = get(sv, "rev") {
                    slot.rev = x;
                }
                if slot != SoundSlot::default() {
                    p.each.insert(name.clone(), slot);
                }
            }
        }
        p
    }
}

fn default_summary_at() -> u16 {
    8 * 60
}

fn default_work() -> (u8, u8) {
    (7, 21)
}

fn default_looks() -> Vec<Look> {
    vec![Look::default(), Look::default(), Look::default()]
}

impl Settings {
    /// The active look (always one of three).
    pub fn active_look(&self) -> Look {
        self.looks.get(self.look).cloned().unwrap_or_default()
    }
}

fn default_days() -> u8 {
    4
}

fn yes() -> bool {
    true
}
fn default_event_minutes() -> u32 {
    60
}

impl Settings {
    /// The theme shown at `now`: the chosen one, or the time of day's (`day_night`).
    pub fn theme_at(&self, now: NaiveDateTime) -> Theme {
        match self.day_night {
            true if crate::daylight::is_day(now) => Theme::Light,
            true => Theme::Dark,
            false => self.theme,
        }
    }
    pub fn theme_now(&self) -> Theme {
        self.theme_at(crate::platform::now())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::System,
            app_icon: AppIcon::Mono,
            palette: Palette::Night,
            custom_palettes: Vec::new(),
            lang: Lang::En,
            week_starts_monday: true,
            use_24h: true,
            default_minutes: 60,
            show_week_numbers: false,
            view: View::Week,
            category_names: vec![],
            days_count: 4,
            sound: true,
            sounds: SoundPrefs::default(),
            notifications: true,
            default_reminder: None,
            hidden_categories: vec![],
            hidden_calendars: vec![],
            lang_chosen: false,
            name: String::new(),
            tips_done: false,
            xmas_offered: 0,
            tasks_enabled: false,
            collapsed: vec![],
            focus_calendar: None,
            time_zone: None,
            show_weekends: true,
            dim_past: true,
            work_hours: default_work(),
            shortcuts: true,
            second_tz: None,
            world_clock: vec![],
            looks: default_looks(),
            look: 0,
            onboarded: false,
            install: 0,
            morning_summary: true,
            summary_at: default_summary_at(),
            summary_sent: None,
            summary_seen: None,
            holidays: HolidayPref::Auto,
            moon_phases: true,
            widgets: WidgetPrefs::default(),
            menu_bar: true,
            hide_in_mission_control: false,
            // Round 18 — menu bar countdown and quick add from anywhere.
            menu_bar_next: 0,
            quick_add: true,
            quick_add_key: String::new(),
            haptics: true,
            last_wide: None,
            battery_saver: false,
            day_night: false,
            launch_anim: false,
            launch_off_done: true,
            sync: None,
            sync_relay: String::new(),
            starter: vec![],
            theme_auto_done: true,
            sidebar_next_done: true,
            sidebar_countdown_done: true,
            fx_clicks_done: true,
            text_size: 100,
            free_time: Default::default(),
            fx_quality: FxQuality::Auto,
            auto_update: true,
            mcp_enabled: false,
            pal_guide_hidden: false,
        }
    }
}

/// An event in "Recently deleted" (kept for 30 days, like Google Calendar's trash).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Trashed {
    pub event: Event,
    pub deleted: NaiveDateTime,
}

/// How long deleted events can be put back.
pub const TRASH_DAYS: i64 = 30;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Data {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default = "one_u64")]
    pub next_id: Id,
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub calendars: Vec<Calendar>,
    /// Recently deleted events.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<Trashed>,
    #[serde(default, deserialize_with = "lenient_settings")]
    pub settings: Settings,
    /// Round 15 — event templates (see `crate::templates`), in the user's order. Read entry
    /// by entry: a damaged one never stops the calendar from loading. Synced.
    #[serde(default, deserialize_with = "crate::templates::lenient_list", skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<crate::templates::Template>,
}

/// Settings never stop the calendar from loading either (see [`Settings::from_value`]).
fn lenient_settings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Settings, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(Settings::from_value(v))
}

impl Settings {
    /// The text size as a factor (1.0 = 100 %), kept within the offered steps.
    pub fn text_scale(&self) -> f64 {
        self.text_size.clamp(TEXT_SIZES[0], TEXT_SIZES[TEXT_SIZES.len() - 1]) as f64 / 100.0
    }

    /// The text size one step bigger (+1) or smaller (−1); 0 = back to 100 %.
    pub fn text_size_step(&self, dir: i32) -> u16 {
        if dir == 0 {
            return 100;
        }
        let cur = self.text_size;
        if dir > 0 {
            TEXT_SIZES.iter().copied().find(|s| *s > cur).unwrap_or(TEXT_SIZES[TEXT_SIZES.len() - 1])
        } else {
            TEXT_SIZES.iter().rev().copied().find(|s| *s < cur).unwrap_or(TEXT_SIZES[0])
        }
    }

    /// Height of an hour in the time grid: the look's density, taller with larger text
    /// (so a half-hour event still holds its title).
    pub fn hour_px(&self) -> u32 {
        let base = self.active_look().hour_px();
        (base as f64 * self.text_scale().max(1.0)).round() as u32
    }

    /// Settings as saved. A setting this version can't read (a newer version's palette or
    /// view, a number out of range) falls back to its default on its own; the others stay.
    pub fn from_value(v: serde_json::Value) -> Settings {
        if let Ok(s) = Settings::deserialize(&v) {
            return s;
        }
        let serde_json::Value::Object(map) = v else { return Settings::default() };
        // Taken one by one: each setting that still reads together with those before it.
        let mut ok = serde_json::Value::Object(serde_json::Map::new());
        for (k, x) in map {
            if let Some(m) = ok.as_object_mut() {
                m.insert(k.clone(), x);
            }
            if Settings::deserialize(&ok).is_err() {
                if let Some(m) = ok.as_object_mut() {
                    m.remove(&k);
                }
            }
        }
        Settings::deserialize(&ok).unwrap_or_default()
    }
}

fn one() -> u32 {
    1
}
fn one_u64() -> u64 {
    1
}

impl Default for Data {
    fn default() -> Self {
        Data {
            version: 1,
            next_id: 1,
            events: vec![],
            tasks: vec![],
            calendars: vec![],
            trash: vec![],
            settings: Settings::default(),
            templates: vec![],
        }
    }
}

impl Data {
    pub fn new_id(&mut self) -> Id {
        // Guard against imported data that already uses higher ids.
        let max_used = self
            .events
            .iter()
            .map(|e| e.id)
            .chain(self.tasks.iter().map(|t| t.id))
            .chain(self.calendars.iter().map(|c| c.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max_used {
            self.next_id = max_used + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Parse saved / backed-up JSON, upgrading older formats (categories → calendars).
    pub fn from_json(raw: &str) -> Option<Data> {
        // Today's files have no per-event "category": parse them straight into Data (half the
        // work of going through a JSON tree first — this runs on every start).
        if !raw.contains("\"category\":") {
            if let Ok(mut d) = serde_json::from_str::<Data>(raw) {
                d.migrate(&HashMap::new());
                return Some(d);
            }
        }
        let v: serde_json::Value = serde_json::from_str(raw).ok()?;
        Data::from_value(v)
    }

    pub fn from_value(v: serde_json::Value) -> Option<Data> {
        // Before calendars, every event had a "category"; remember it to pick a calendar.
        let mut legacy: HashMap<Id, Category> = HashMap::new();
        if let Some(evs) = v.get("events").and_then(|e| e.as_array()) {
            for e in evs {
                let id = e.get("id").and_then(|x| x.as_u64());
                let cat = e.get("category").and_then(|c| serde_json::from_value::<Category>(c.clone()).ok());
                if let (Some(id), Some(cat)) = (id, cat) {
                    legacy.insert(id, cat);
                }
            }
        }
        let mut d: Data = serde_json::from_value(v).ok()?;
        d.migrate(&legacy);
        Some(d)
    }

    /// Make sure calendars exist and every event points at one. Idempotent.
    /// Sets [`MIGRATED`] when it had to change something (so the upgrade gets saved).
    pub fn migrate(&mut self, legacy: &HashMap<Id, Category>) {
        let before = (self.settings.install, self.calendars.len(), self.settings.hidden_calendars.len(), self.settings.focus_calendar);
        let mut moved = false;
        if self.settings.install == 0 {
            self.settings.install = crate::platform::random_u64().max(1);
        }
        if self.calendars.is_empty() {
            for (i, k) in Category::ALL.iter().enumerate() {
                let id = self.new_id();
                let name = self.settings.category_names.get(i).cloned().unwrap_or_default();
                self.calendars.push(Calendar { id, name, kind: Some(*k), color: i as u8, icon: CalIcon::for_kind(*k), ..Default::default() });
                if self.settings.hidden_categories.contains(k) {
                    self.settings.hidden_calendars.push(id);
                }
            }
            self.settings.category_names.clear();
            self.settings.hidden_categories.clear();
        }
        let fallback = self.calendars[0].id;
        let ids: Vec<Id> = self.calendars.iter().map(|c| c.id).collect();
        let kinds: Vec<(Category, Id)> = self.calendars.iter().filter_map(|c| c.kind.map(|k| (k, c.id))).collect();
        for e in self.events.iter_mut() {
            if !ids.contains(&e.calendar) {
                moved = true;
                e.calendar = legacy
                    .get(&e.id)
                    .and_then(|k| kinds.iter().find(|(kk, _)| kk == k).map(|(_, id)| *id))
                    .unwrap_or(fallback);
            }
        }
        let cals = &self.calendars;
        self.settings.hidden_calendars.retain(|h| cals.iter().any(|c| c.id == *h));
        if self.settings.focus_calendar.is_some_and(|f| !cals.iter().any(|c| c.id == f)) {
            self.settings.focus_calendar = None;
        }
        self.settings.hidden_calendars.dedup();
        // Looks from older versions (e.g. "darken" → brightness); always three, one active.
        for l in self.settings.looks.iter_mut() {
            moved |= l.fix();
        }
        while self.settings.looks.len() < 3 {
            self.settings.looks.push(Look::default());
            moved = true;
        }
        // Auto became the default theme (round 13): once, for files from before.
        if !self.settings.theme_auto_done {
            self.settings.theme = Theme::System;
            self.settings.theme_auto_done = true;
            moved = true;
        }
        // The new default sidebar (round 14): once, for looks nobody arranged.
        if !self.settings.sidebar_next_done {
            for l in self.settings.looks.iter_mut().filter(|l| l.has_old_default_sidebar()) {
                l.use_default_sidebar();
            }
            self.settings.sidebar_next_done = true;
            moved = true;
        }
        // Round 39 — Countdown in Next event's place: once, for looks nobody arranged since.
        if !self.settings.sidebar_countdown_done {
            for l in self.settings.looks.iter_mut().filter(|l| l.has_prev_default_sidebar()) {
                l.countdown_for_next();
            }
            self.settings.sidebar_countdown_done = true;
            moved = true;
        }
        // Round 39 — no click bursts unless chosen: once, in every tuning nobody changed.
        if !self.settings.fx_clicks_done {
            for l in self.settings.looks.iter_mut() {
                for t in [&mut l.fx.water, &mut l.fx.magic, &mut l.fx.storm] {
                    if t.as_it_came_before_round_39() {
                        t.clicks = false;
                    }
                }
            }
            self.settings.fx_clicks_done = true;
            moved = true;
        }
        // Round 18 — the launch animation is off by default now: once, for files from before.
        if !self.settings.launch_off_done {
            self.settings.launch_anim = false;
            self.settings.launch_off_done = true;
            moved = true;
        }
        if self.settings.look > 2 {
            // As the Customization tab already showed it.
            self.settings.look = 2;
            moved = true;
        }
        let after = (self.settings.install, self.calendars.len(), self.settings.hidden_calendars.len(), self.settings.focus_calendar);
        if moved || before != after {
            MIGRATED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn calendar(&self, id: Id) -> Option<&Calendar> {
        self.calendars.iter().find(|c| c.id == id)
    }
    pub fn calendar_mut(&mut self, id: Id) -> Option<&mut Calendar> {
        self.calendars.iter_mut().find(|c| c.id == id)
    }
    /// The (first) calendar created for a built-in kind.
    pub fn calendar_of_kind(&self, k: Category) -> Option<Id> {
        self.calendars.iter().find(|c| c.kind == Some(k)).map(|c| c.id)
    }
    /// CSS colour class for a calendar id (falls back to the neutral slot).
    pub fn cal_class(&self, id: Id) -> String {
        self.calendar(id).map(|c| c.class()).unwrap_or_else(|| "cc-5".into())
    }
    pub fn cal_icon(&self, id: Id) -> CalIcon {
        self.calendar(id).map(|c| c.icon).unwrap_or(CalIcon::Sparkle)
    }
    /// Not shown right now: hidden with its eye, or another calendar is in focus.
    pub fn is_hidden(&self, cal: Id) -> bool {
        match self.focus() {
            Some(f) => cal != f,
            None => self.settings.hidden_calendars.contains(&cal),
        }
    }
    /// The calendar in focus ("project" mode), if it still exists.
    pub fn focus(&self) -> Option<Id> {
        self.settings.focus_calendar.filter(|f| self.calendar(*f).is_some())
    }
    /// Reminder for a new event in `cal` (its own default, else the general one).
    pub fn reminder_for(&self, cal: Id) -> Option<u32> {
        match self.calendar(cal).map(|c| c.reminder).unwrap_or_default() {
            CalReminder::Inherit => self.settings.default_reminder,
            CalReminder::Off => None,
            CalReminder::Before(m) => Some(m),
        }
    }
    pub fn is_read_only(&self, cal: Id) -> bool {
        self.calendar(cal).map(|c| c.read_only).unwrap_or(false)
    }
    /// A colour slot not used yet (or the least used one) for a new calendar.
    pub fn free_color(&self) -> u8 {
        (0..CAL_COLORS)
            .min_by_key(|c| (self.calendars.iter().filter(|k| k.color == *c).count(), *c))
            .unwrap_or(0)
    }

    pub fn event(&self, id: Id) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }
    pub fn event_mut(&mut self, id: Id) -> Option<&mut Event> {
        self.events.iter_mut().find(|e| e.id == id)
    }
    pub fn task(&self, id: Id) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }
    pub fn task_mut(&mut self, id: Id) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }
    /// The calendar block linked to a task, if it has been scheduled.
    pub fn event_for_task(&self, task: Id) -> Option<&Event> {
        self.events.iter().find(|e| e.task == Some(task))
    }
    /// Delete an event the user chose to delete: it goes to "Recently deleted".
    pub fn trash_event(&mut self, id: Id, now: NaiveDateTime) {
        if let Some(e) = self.event(id).cloned() {
            // An untouched, empty draft isn't worth keeping.
            if !e.title.trim().is_empty() {
                self.trash.push(Trashed { event: e, deleted: now });
            }
        }
        self.remove_event(id);
        self.purge_trash(now);
    }
    /// Forget deleted events older than [`TRASH_DAYS`].
    pub fn purge_trash(&mut self, now: NaiveDateTime) {
        self.trash.retain(|t| now - t.deleted < Duration::days(TRASH_DAYS));
    }
    /// Put a deleted event back (into its calendar, or the first one if that is gone).
    pub fn restore_trashed(&mut self, index: usize) -> Option<Id> {
        if index >= self.trash.len() {
            return None;
        }
        let mut e = self.trash.remove(index).event;
        if self.calendar(e.calendar).is_none() {
            e.calendar = self.calendars.iter().find(|c| !c.read_only).or(self.calendars.first()).map(|c| c.id).unwrap_or(0);
        }
        if self.event(e.id).is_some() {
            e.id = self.new_id();
        }
        if e.task.is_some_and(|t| self.task(t).is_none()) {
            e.task = None;
        }
        let id = e.id;
        self.events.push(e);
        Some(id)
    }

    pub fn remove_event(&mut self, id: Id) {
        self.events.retain(|e| e.id != id);
    }
    pub fn remove_task(&mut self, id: Id) {
        self.tasks.retain(|t| t.id != id);
        // Unlink (but keep) calendar blocks created from it.
        for e in self.events.iter_mut() {
            if e.task == Some(id) {
                e.task = None;
            }
        }
    }

    /// A scheduled task's due date follows its calendar block.
    pub fn sync_task_dates(&mut self) {
        let links: Vec<(Id, NaiveDate)> = self.events.iter().filter_map(|e| e.task.map(|t| (t, e.start.date()))).collect();
        for (tid, date) in links {
            if let Some(t) = self.tasks.iter_mut().find(|t| t.id == tid) {
                if t.due != Some(date) {
                    t.due = Some(date);
                }
            }
        }
    }

    pub fn set_task_done(&mut self, id: Id, done: bool, now: NaiveDateTime) {
        if let Some(t) = self.task_mut(id) {
            t.done = done;
            t.completed_at = if done { Some(now) } else { None };
        }
    }

    /// A small, tasteful starter set so the first launch isn't empty.
    /// What Mono starts with when the saved calendar couldn't be read: the calendars with
    /// nothing in them, and no first-run setup (this is not a first run).
    pub fn blank() -> Data {
        let mut d = Data::default();
        d.migrate(&HashMap::new());
        d.settings.onboarded = true;
        d
    }

    /// A brand-new Mono: the default calendars, no events, no tasks — the first-run setup
    /// (not yet done) then asks for a name, uses and time. Nothing pretend to delete first.
    pub fn fresh() -> Data {
        let mut d = Data::default();
        d.migrate(&HashMap::new());
        d
    }

    #[cfg(test)]
    pub fn demo(now: NaiveDateTime) -> Data {
        Data::demo_in(now, Lang::En)
    }

    /// Round 18 — the starter set with its titles in `lang`, the language Mono starts in.
    #[cfg_attr(not(test), allow(dead_code))] // new users start empty (`fresh`); kept for tests
    pub fn demo_in(now: NaiveDateTime, lang: Lang) -> Data {
        let tr = crate::i18n::tr(lang);
        let (ev, tk) = (&tr.demo_events, &tr.demo_tasks);
        let mut d = Data::default();
        let today = now.date();
        let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let at = |day: NaiveDate, h: u32, m: u32| day.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap());
        d.migrate(&HashMap::new());
        let push = |d: &mut Data, title: &str, day: NaiveDate, sh: u32, sm: u32, mins: i64, cat: Category, rep: Repeat| {
            let calendar = d.calendar_of_kind(cat).unwrap_or_default();
            let id = d.new_id();
            let start = at(day, sh, sm);
            d.events.push(Event {
                id,
                title: title.into(),
                notes: String::new(),
                location: String::new(),
                start,
                end: start + Duration::minutes(mins),
                all_day: false,
                calendar,
                repeat: rep,
                repeat_until: None,
                exdates: vec![],
                task: None,
                priority: Default::default(),
                reminder: None,
                more_reminders: vec![],
                day_reminders: vec![],
            });
        };
        // Titles in the order of `Tr::demo_events` (Morning run, Standup … Day off).
        push(&mut d, ev[0], monday, 7, 0, 45, Category::Health, Repeat::Weekdays);
        push(&mut d, ev[1], monday, 10, 0, 15, Category::Work, Repeat::Weekdays);
        push(&mut d, ev[2], monday + Duration::days(1), 11, 0, 120, Category::Focus, Repeat::None);
        push(&mut d, ev[3], monday + Duration::days(2), 14, 30, 60, Category::Work, Repeat::None);
        push(&mut d, ev[4], monday + Duration::days(3), 13, 0, 60, Category::Social, Repeat::None);
        push(&mut d, ev[5], monday + Duration::days(3), 18, 30, 90, Category::Health, Repeat::None);
        push(&mut d, ev[6], monday + Duration::days(4), 16, 0, 45, Category::Work, Repeat::Weekly);
        push(&mut d, ev[7], monday + Duration::days(6), 19, 0, 30, Category::Personal, Repeat::None);
        // No all-day "Day off" example any more (ev[8] stays in `Tr::demo_events` so an older
        // copy that still has it is translated along with the rest).
        let created = now.with_second(0).unwrap_or(now);
        for (title, due, mins) in [
            (tk[0], Some(today), 30u32),
            (tk[1], Some(today + Duration::days(1)), 90),
            (tk[2], None, 15),
            (tk[3], None, 30),
        ] {
            let id = d.new_id();
            d.tasks.push(Task {
                id,
                title: title.into(),
                notes: String::new(),
                done: false,
                due,
                minutes: mins,
                created,
                completed_at: None,
                priority: Default::default(),
            });
        }
        d.settings.starter = crate::sync::starter_marks(&d);
        d
    }

    /// Round 18 — while the first-run setup is open, the example events and tasks nobody has
    /// touched follow its language pick (their marks too, so sync still leaves them out).
    /// After the setup nothing is renamed: by then they are the user's.
    pub fn relabel_starter(&mut self, lang: Lang) {
        if self.settings.onboarded || self.settings.starter.is_empty() {
            return;
        }
        let to = crate::i18n::tr(lang);
        // Which example a title is, in whatever language it was made in.
        let which = |title: &str, pick: fn(&'static crate::i18n::Tr) -> &'static [&'static str]| {
            Lang::ALL.iter().find_map(|l| pick(crate::i18n::tr(*l)).iter().position(|x| *x == title))
        };
        let mut marks = std::mem::take(&mut self.settings.starter);
        for (id, mark) in marks.iter_mut() {
            if let Some(e) = self.events.iter_mut().find(|e| e.id == *id) {
                if crate::sync::fingerprint(e) == *mark {
                    if let Some(i) = which(&e.title, |tr| &tr.demo_events[..]) {
                        e.title = to.demo_events[i].to_string();
                        *mark = crate::sync::fingerprint(e);
                    }
                }
            } else if let Some(t) = self.tasks.iter_mut().find(|t| t.id == *id) {
                if crate::sync::fingerprint(t) == *mark {
                    if let Some(i) = which(&t.title, |tr| &tr.demo_tasks[..]) {
                        t.title = to.demo_tasks[i].to_string();
                        *mark = crate::sync::fingerprint(t);
                    }
                }
            }
        }
        self.settings.starter = marks;
    }
}

/// Round minutes to a step (e.g. 15) — used for snapping.
pub fn snap(min: i64, step: i64) -> i64 {
    ((min as f64 / step as f64).round() as i64) * step
}

pub fn minutes_of(t: NaiveDateTime) -> i64 {
    t.hour() as i64 * 60 + t.minute() as i64
}

/// Which living effect runs (Settings → Effects).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FxKind {
    #[default]
    Off,
    /// Water runs along the glass; clicks splash.
    Water,
    /// Calm black smoke behind and around the glass.
    Magic,
    /// Heavy clouds the lightning lights from inside, rain in front, splashes on the panels'
    /// tops (Round 45; swirling clouds and sparks along the edges before).
    Storm,
    /// Round 44 — snow: far flakes behind the glass, near ones in front, drifts on the panels'
    /// tops, frost in their corners, and (by choice) a garland along the top panel. A version
    /// before it reads a look with snow as Off (`Effects::from_value`).
    Snow,
    /// Round 45 — a night sky on black: stars (some in front), the Milky Way, shooting stars,
    /// by choice an aurora; stardust glinting along the panels' rims.
    Stars,
    /// Round 45 — film noir: light falling through blinds onto the dark behind the glass, smoke in
    /// it, the glass lit from one side, dust in the air, film grain and a vignette over it all.
    Noir,
}

impl FxKind {
    pub const ALL: [FxKind; 7] = [FxKind::Off, FxKind::Water, FxKind::Magic, FxKind::Storm, FxKind::Snow, FxKind::Stars, FxKind::Noir];
    /// The name the page uses ("water" …).
    pub fn attr(self) -> &'static str {
        match self {
            FxKind::Off => "off",
            FxKind::Water => "water",
            FxKind::Magic => "magic",
            FxKind::Storm => "storm",
            FxKind::Snow => "snow",
            FxKind::Stars => "stars",
            FxKind::Noir => "noir",
        }
    }
}

/// How one effect is tuned. Percentages; read field by field (see `FxTune::from_value`).
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct FxTune {
    /// How strong it shows, percent (10–200).
    pub strength: u8,
    /// How fast it moves, percent (25–200).
    pub speed: u8,
    /// How big its shapes are, percent (50–200).
    pub size: u8,
    /// How many particles, percent (0–200).
    pub density: u8,
    /// Its colour ("#rrggbb"); empty = the effect's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
    /// Along the edges of the glass panels.
    pub edges: bool,
    /// Behind the glass (the background).
    pub back: bool,
    /// A small burst where you press a button. Round 39: off unless chosen (it was on).
    pub clicks: bool,
    /// The storm's lightning inside the clouds.
    pub flash: bool,
    // ---- Round 15: more options per effect (all optional in saved files) ----
    /// How far a click's burst reaches, percent (25–200). 70: the first size felt too big.
    pub click_size: u8,
    /// Any press makes a burst, not only one on a button.
    pub click_any: bool,
    /// How strongly the layer behind the glass shows, percent of the intensity (10–200).
    pub back_strength: u8,
    /// How far what lives along the panels' edges reaches, percent (50–200).
    pub edge_width: u8,
    /// Water: how many drops form on the glass, percent (0–200). Round 45 — Dark storm: how
    /// heavily it rains in front of the panels (0: none).
    pub rain: u8,
    /// Black magic: how thick the smoke behind the glass is, percent (25–200). Round 45 — Dark
    /// storm: how thick its clouds are.
    pub smoke: u8,
    /// Black magic: how far the tendrils of ink reach, percent (25–200).
    pub tendrils: u8,
    /// Dark storm: how often lightning flashes in the clouds, percent (25–250).
    pub flash_rate: u8,
    // ---- Round 44: snow (optional in saved files; older versions leave them alone) ----
    /// Snow: how hard the wind blows the flakes sideways, percent (0–200). Round 45 — Dark storm:
    /// how slanted its rain falls and how fast its clouds drift.
    pub wind: u8,
    /// Snow: a garland of warm lights along the top panel.
    pub garland: bool,
    /// Snow: how deep the drifts on the panels pile up, percent (25–200).
    pub drift: u8,
    /// Snow: how quickly fresh snow builds them up, percent (25–250).
    pub drift_rate: u8,
    /// Snow: how lumpy they are, percent (0–200; 0: smooth and even).
    pub lumps: u8,
    /// Snow: the frost in the glass's corners, percent (0–200; 0: none).
    pub frost: u8,
    /// Snow: icicles hanging from the drifts.
    pub icicles: bool,
    /// Snow: a panel that moves or changes size shakes its snow off. Round 45 — Dark storm: the
    /// rain splashes on the panels' tops.
    pub spill: bool,
    /// Snow: the garland's lights blink in turns like a real one's (else they glow steadily).
    pub blink: bool,
    /// Snow: the garland in warm white (else in many colours).
    pub warm: bool,
    /// Snow: the quiet sound of falling snow and winter wind. Off unless chosen. Round 45 — Dark
    /// storm: rain and thunder.
    pub sound: bool,
    /// Snow: how loud that is, percent (10–200).
    pub volume: u8,
    // ---- Round 45: the storm (optional in saved files; older versions leave them alone) ----
    /// Dark storm: how bright its lightning is, percent (25–200).
    pub flash_power: u8,
    /// Dark storm: dim far-off flashes between the strikes.
    pub far_flash: bool,
    // ---- Round 45: the starry sky and noir (optional in saved files, as above) ----
    /// Starry sky: how much the stars twinkle, percent (0–200; 0: steady).
    pub twinkle: u8,
    /// Starry sky: tiny stars in front of the glass too.
    pub front: bool,
    /// Starry sky: the Milky Way across the sky.
    pub milky: bool,
    /// Starry sky: an aurora's slow curtains of light low in the sky.
    pub aurora: bool,
    /// Starry sky: a shooting star now and then (how often: `flash_rate`).
    pub meteors: bool,
    /// Starry sky: a meteor shower: many, all from one point of the sky.
    pub shower: bool,
    /// Noir: film grain over everything, percent (0–200; 0: none).
    pub grain: u8,
    /// Noir: how dark the window's edges go, percent (0–200; 0: none).
    pub vignette: u8,
    /// Noir: an old film's scratches, dust and flicker.
    pub film: bool,
    /// Noir: now and then a car's headlights sweep the light across.
    pub headlights: bool,
    /// Noir: rain running down the window (how much: `rain`).
    pub wet: bool,
}

/// Round 43 — an effect's intensity when nothing was chosen (was 100).
pub const DEFAULT_FX_STRENGTH: u8 = 80;
/// The intensity every effect came with before round 43.
pub const OLD_FX_STRENGTH: u8 = 100;

impl Default for FxTune {
    fn default() -> Self {
        FxTune {
            // Round 43 — 80 (was 100: over a photo or a video it covered too much at first).
            strength: DEFAULT_FX_STRENGTH,
            speed: 100,
            size: 100,
            density: 100,
            colour: String::new(),
            edges: true,
            back: true,
            clicks: false,
            flash: true,
            click_size: 70,
            click_any: false,
            back_strength: 100,
            edge_width: 100,
            rain: 100,
            smoke: 100,
            tendrils: 100,
            flash_rate: 100,
            wind: 100,
            garland: false,
            drift: 100,
            drift_rate: 100,
            lumps: 100,
            frost: 100,
            icicles: false,
            spill: true,
            blink: true,
            warm: false,
            sound: false,
            volume: 100,
            flash_power: 100,
            far_flash: true,
            twinkle: 100,
            front: true,
            milky: true,
            aurora: false,
            meteors: true,
            shower: false,
            grain: 100,
            vignette: 100,
            film: false,
            headlights: true,
            wet: false,
        }
    }
}

impl FxTune {
    /// Round 39 — exactly as every effect's tuning came before round 39 (bursts on, the rest
    /// at its defaults): nothing in it was chosen.
    pub fn as_it_came_before_round_39(&self) -> bool {
        *self == FxTune { clicks: true, strength: OLD_FX_STRENGTH, ..FxTune::default() }
    }
    pub fn from_value(v: &serde_json::Value) -> FxTune {
        let mut t = FxTune::default();
        if let Some(x) = number(v, "strength", 10.0, 200.0) {
            t.strength = x as u8;
        }
        if let Some(x) = number(v, "speed", 25.0, 200.0) {
            t.speed = x as u8;
        }
        if let Some(x) = number(v, "size", 50.0, 200.0) {
            t.size = x as u8;
        }
        if let Some(x) = number(v, "density", 0.0, 200.0) {
            t.density = x as u8;
        }
        if let Some(x) = field::<String>(v, "colour").filter(|c| parse_hex(c).is_some()) {
            t.colour = x;
        }
        if let Some(x) = field(v, "edges") {
            t.edges = x;
        }
        if let Some(x) = field(v, "back") {
            t.back = x;
        }
        if let Some(x) = field(v, "clicks") {
            t.clicks = x;
        }
        if let Some(x) = field(v, "flash") {
            t.flash = x;
        }
        // Round 15.
        for (k, lo, hi, slot) in [
            ("click_size", 25.0, 200.0, &mut t.click_size),
            ("back_strength", 10.0, 200.0, &mut t.back_strength),
            ("edge_width", 50.0, 200.0, &mut t.edge_width),
            ("rain", 0.0, 200.0, &mut t.rain),
            ("smoke", 25.0, 200.0, &mut t.smoke),
            ("tendrils", 25.0, 200.0, &mut t.tendrils),
            ("flash_rate", 25.0, 250.0, &mut t.flash_rate),
            // Round 44.
            ("wind", 0.0, 200.0, &mut t.wind),
            ("drift", 25.0, 200.0, &mut t.drift),
            ("drift_rate", 25.0, 250.0, &mut t.drift_rate),
            ("lumps", 0.0, 200.0, &mut t.lumps),
            ("frost", 0.0, 200.0, &mut t.frost),
            ("volume", 10.0, 200.0, &mut t.volume),
            // Round 45.
            ("flash_power", 25.0, 200.0, &mut t.flash_power),
            ("twinkle", 0.0, 200.0, &mut t.twinkle),
            ("grain", 0.0, 200.0, &mut t.grain),
            ("vignette", 0.0, 200.0, &mut t.vignette),
        ] {
            if let Some(x) = number(v, k, lo, hi) {
                *slot = x as u8;
            }
        }
        if let Some(x) = field(v, "click_any") {
            t.click_any = x;
        }
        for (k, slot) in [
            ("garland", &mut t.garland),
            ("icicles", &mut t.icicles),
            ("spill", &mut t.spill),
            ("blink", &mut t.blink),
            ("warm", &mut t.warm),
            ("sound", &mut t.sound),
            ("far_flash", &mut t.far_flash),
            ("front", &mut t.front),
            ("milky", &mut t.milky),
            ("aurora", &mut t.aurora),
            ("meteors", &mut t.meteors),
            ("shower", &mut t.shower),
            ("film", &mut t.film),
            ("headlights", &mut t.headlights),
            ("wet", &mut t.wet),
        ] {
            if let Some(x) = field(v, k) {
                *slot = x;
            }
        }
        t
    }
}

/// How finely the effects are drawn (Settings → Effects → Quality); one for all effects, per
/// device (settings don't sync).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FxQuality {
    /// Best while plugged in, Balanced on battery.
    #[default]
    Auto,
    /// Full detail at the screen's sharpness.
    Best,
    /// Pixel ratio 1, the background at about 15 frames a second, fewer particles.
    Balanced,
    /// About 20 frames a second, a few particles.
    Saver,
}

impl FxQuality {
    pub const ALL: [FxQuality; 4] = [FxQuality::Auto, FxQuality::Best, FxQuality::Balanced, FxQuality::Saver];
    pub fn is_auto(&self) -> bool {
        *self == FxQuality::Auto
    }
    /// The name the page uses ("auto" …).
    pub fn attr(self) -> &'static str {
        match self {
            FxQuality::Auto => "auto",
            FxQuality::Best => "best",
            FxQuality::Balanced => "balanced",
            FxQuality::Saver => "saver",
        }
    }
}

/// The living effects of a look: which one runs, and each one's own tuning (kept when you
/// switch between them).
#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Effects {
    pub kind: FxKind,
    pub water: FxTune,
    pub magic: FxTune,
    pub storm: FxTune,
    /// Round 44.
    pub snow: FxTune,
    /// Round 45.
    pub stars: FxTune,
    pub noir: FxTune,
}

impl Effects {
    pub fn is_default(&self) -> bool {
        *self == Effects::default()
    }
    /// Field by field: an effect this version doesn't know is Off; a broken tuning keeps its
    /// defaults. Never fails.
    pub fn from_value(v: &serde_json::Value) -> Effects {
        let mut e = Effects::default();
        if let Some(x) = field(v, "kind") {
            e.kind = x;
        }
        for (k, t) in [("water", &mut e.water), ("magic", &mut e.magic), ("storm", &mut e.storm), ("snow", &mut e.snow), ("stars", &mut e.stars), ("noir", &mut e.noir)] {
            if let Some(x) = v.get(k) {
                *t = FxTune::from_value(x);
            }
        }
        e
    }
    /// The tuning of effect `k` (Off has none: Water's is returned).
    pub fn tune(&self, k: FxKind) -> &FxTune {
        match k {
            FxKind::Magic => &self.magic,
            FxKind::Storm => &self.storm,
            FxKind::Snow => &self.snow,
            FxKind::Stars => &self.stars,
            FxKind::Noir => &self.noir,
            _ => &self.water,
        }
    }
    pub fn tune_mut(&mut self, k: FxKind) -> &mut FxTune {
        match k {
            FxKind::Magic => &mut self.magic,
            FxKind::Storm => &mut self.storm,
            FxKind::Snow => &mut self.snow,
            FxKind::Stars => &mut self.stars,
            FxKind::Noir => &mut self.noir,
            _ => &mut self.water,
        }
    }
}

impl<'de> Deserialize<'de> for Effects {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(Effects::from_value(&v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_settings_default_and_old_files() {
        // Files from before the sound settings load as before: Soft, full volume, nothing changed.
        let d = Data::from_json(r#"{"version":1,"settings":{"sound":false}}"#).expect("parses");
        assert!(!d.settings.sound);
        assert_eq!(d.settings.sounds, SoundPrefs::default());
        assert_eq!(d.settings.sounds.pack, SoundPack::Soft);
        assert_eq!(d.settings.sounds.volume, 100);
        assert_eq!(d.settings.sounds.source("complete"), SoundSource::Pack(SoundPack::Soft));
        assert_eq!(d.settings.sounds.gain("complete"), 1.0);
        // Nothing changed: nothing extra is written either.
        let json = serde_json::to_string(&d.settings.sounds).unwrap();
        assert_eq!(json, r#"{"pack":"Soft","volume":100}"#);
        let mut p = SoundPrefs::default();
        p.edit("drop", |s| s.choice = SoundChoice::Off);
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"pack":"Soft","volume":100,"each":{"drop":{"choice":"Off","volume":100}}}"#);
    }

    #[test]
    fn sound_settings_round_trip_and_stay_small() {
        let mut p = SoundPrefs::default();
        p.pack = SoundPack::Wood;
        p.volume = 80;
        p.edit("reminder", |s| {
            s.choice = SoundChoice::File;
            s.file = "Gong.m4a".into();
            s.secs = 3.5;
            s.rev = 42;
            s.volume = 120;
        });
        p.edit("drop", |s| s.choice = SoundChoice::Off);
        p.edit("theme", |s| s.choice = SoundChoice::Built(SoundPack::Crystal));
        assert_eq!(p.changed(), 3);
        let mut d = Data::default();
        d.settings.sounds = p.clone();
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.settings.sounds, p);
        assert_eq!(back.settings.sounds.source("reminder"), SoundSource::File(42));
        assert_eq!(back.settings.sounds.source("theme"), SoundSource::Pack(SoundPack::Crystal));
        assert_eq!(back.settings.sounds.source("complete"), SoundSource::Pack(SoundPack::Wood));
        // Back to the defaults: the sound leaves the list.
        p.edit("drop", |s| s.choice = SoundChoice::Pack);
        assert!(!p.each.contains_key("drop"));
        // "Your file" without a file yet plays the pack's version.
        p.edit("create", |s| s.choice = SoundChoice::File);
        assert_eq!(p.source("create"), SoundSource::Pack(SoundPack::Wood));
        // A removed file's slot keeps its volume but no file.
        assert!(!p.slot("create").has_file());
    }

    #[test]
    fn sound_settings_never_stop_the_calendar_loading() {
        // A newer version's pack, a broken volume, an unknown choice: each falls back alone.
        let raw = r#"{"version":1,"events":[],"settings":{"sounds":{"pack":"Synth","volume":"loud","each":{
            "complete":{"choice":{"Built":"Wood"},"volume":300},
            "reminder":{"choice":"Hologram","file":"a.wav","rev":9,"secs":"x"},
            "update":{"choice":"Off"},
            "drop":42}}}}"#;
        let d = Data::from_json(raw).expect("the calendar still loads");
        let p = &d.settings.sounds;
        assert_eq!(p.pack, SoundPack::Soft);
        assert_eq!(p.volume, 100);
        assert_eq!(p.slot("complete").choice, SoundChoice::Built(SoundPack::Wood));
        assert_eq!(p.slot("complete").volume, 150, "clamped");
        assert_eq!(p.slot("reminder").choice, SoundChoice::Pack);
        assert_eq!((p.slot("reminder").file.as_str(), p.slot("reminder").rev), ("a.wav", 9));
        assert_eq!(p.source("update"), SoundSource::Off);
        assert!(!p.each.contains_key("drop"));
        // Not even an object.
        let d = Data::from_json(r#"{"settings":{"sounds":"soft"}}"#).expect("loads");
        assert_eq!(d.settings.sounds, SoundPrefs::default());
    }

    #[test]
    fn volume_sliders_follow_a_square_curve() {
        assert_eq!(volume_gain(100, 100), 1.0);
        assert_eq!(volume_gain(0, 100), 0.0);
        assert_eq!(volume_gain(50, 100), 0.25);
        assert_eq!(volume_gain(200, 150), 2.25, "capped at the slider's end");
        let mut p = SoundPrefs::default();
        p.volume = 0;
        assert_eq!(p.gain("complete"), 0.0, "the overall volume at 0 silences everything");
    }

    #[test]
    fn legacy_categories_become_calendars() {
        let raw = r#"{"next_id":5,"events":[
            {"id":1,"title":"Run","start":"2026-11-16T07:00:00","end":"2026-11-16T08:00:00","category":"Health"},
            {"id":2,"title":"Standup","start":"2026-11-16T10:00:00","end":"2026-11-16T10:15:00","category":"Work"},
            {"id":3,"title":"No category","start":"2026-11-16T12:00:00","end":"2026-11-16T13:00:00"}],
            "settings":{"palette":"Apple","category_names":["","","","Sport"],"hidden_categories":["Social"]}}"#;
        let d = Data::from_json(raw).expect("parses");
        assert_eq!(d.calendars.len(), 6);
        assert_eq!(d.settings.palette, Palette::Glass);
        let kind_of = |eid: Id| d.calendar(d.event(eid).unwrap().calendar).and_then(|c| c.kind);
        assert_eq!(kind_of(1), Some(Category::Health));
        assert_eq!(kind_of(2), Some(Category::Work));
        assert_eq!(kind_of(3), Some(Category::Work), "missing category falls back to the first calendar");
        let health = d.calendar_of_kind(Category::Health).unwrap();
        assert_eq!(d.calendar(health).unwrap().name, "Sport");
        assert_eq!(d.settings.hidden_calendars, vec![d.calendar_of_kind(Category::Social).unwrap()]);
        assert!(d.settings.category_names.is_empty() && d.settings.hidden_categories.is_empty());
        // Calendar ids never collide with event ids.
        assert!(d.calendars.iter().all(|c| c.id >= 5));
        // Round trip keeps everything and migration is idempotent.
        let again = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(again, d);
    }

    #[test]
    fn old_looks_load_with_brightness_from_darken() {
        let raw = r#"{"settings":{"looks":[
            {"backdrop":"Photo","blur":8,"dim":30},
            {"backdrop":"Glow","dim":0,"text":105},
            {"backdrop":"Photo","dim":80,"glass":200}]}}"#;
        let d = Data::from_json(raw).expect("parses");
        let l = &d.settings.looks;
        assert_eq!((l[0].backdrop, l[0].blur, l[0].bright), (Backdrop::Photo, 8, -20), "the old default darkening is the new default");
        assert_eq!(l[1].bright, 0);
        assert_eq!(l[2].bright, -50, "very dark stays as dark as the slider goes");
        assert_eq!(l[2].glass, 95, "out-of-range values are clamped");
        // The new fields start at their defaults.
        let def = Look::default();
        assert_eq!((l[0].sat, l[0].speed, l[0].paused, l[0].glow), (def.sat, def.speed, false, def.glow));
        assert_eq!((l[0].focus, l[0].motion, l[0].font, l[0].texture), (Focus::Center, Motion::Normal, FontStyle::System, Texture::Off));
        assert!(l[0].media.is_empty());
        // "dim" is gone once saved; reading the saved file again changes nothing.
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("\"dim\""));
        assert!(!json.contains("\"text\""), "the old, never used text size is dropped");
        let again = Data::from_json(&json).unwrap();
        assert_eq!(again.settings.looks, d.settings.looks);
        // Brightness −20 darkens like "darken 30 %" did.
        assert!((l[0].brightness() - 0.7).abs() < 1e-6);
        assert!((l[2].brightness() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn look_defaults_and_ranges() {
        let mut l = Look::default();
        assert!(!l.fix(), "the default look needs no fixing");
        assert!((l.brightness() - 0.7).abs() < 1e-6);
        l.bright = 50;
        assert!((l.brightness() - 1.5).abs() < 1e-6);
        l.speed = 7;
        l.gradient = 99;
        l.custom = "nope".into();
        l.glow = 0;
        assert!(l.fix());
        assert_eq!((l.speed, l.gradient, l.glow), (100, 0, 20));
        assert!(parse_hex(&l.custom).is_some());
        // Every speed offered is kept.
        for s in SPEEDS {
            l.speed = s;
            assert!(!l.fix());
        }
    }

    #[test]
    fn glow_intensity_curve() {
        let at = |g: u8| {
            let mut l = Look::default();
            l.glow = g;
            l.glow_strength()
        };
        assert!((at(100) - 1.0).abs() < 1e-6, "100 % is the palette's own glow");
        assert!(at(20) < 0.08, "the low end all but fades out: {}", at(20));
        assert!((at(150) - 3.0).abs() < 1e-6, "the top end triples it: {}", at(150));
        assert!((at(125) - 2.0).abs() < 1e-6, "{}", at(125));
        assert_eq!(at(0), at(20), "clamped to the slider's range");
        assert_eq!(at(255), at(150));
        // Every step of the slider changes something.
        for g in 20..150u8 {
            assert!(at(g + 1) > at(g), "{g}");
        }
    }

    #[test]
    fn gradient_colours() {
        let mut l = Look::default();
        assert_eq!(l.gradient_colours(), (GRADIENTS[0].0.to_string(), GRADIENTS[0].1.to_string()));
        l.gradient = CUSTOM_GRADIENT;
        l.custom = "#3366cc".into();
        let (a, b) = l.gradient_colours();
        assert_eq!(a, "#3366CC");
        assert_ne!(a, b);
        assert!(parse_hex(&b).is_some());
        // Grey has no hue to turn: only lighter.
        l.custom = "#808080".into();
        let (_, b) = l.gradient_colours();
        let (r, g, bb) = parse_hex(&b).unwrap();
        assert!(r == g && g == bb && r > 0x80);
        assert_eq!(parse_hex("#ABCDEF"), Some((0xAB, 0xCD, 0xEF)));
        assert_eq!(parse_hex("#ABCDE"), None);
        assert_eq!(parse_hex("#GGGGGG"), None);
    }

    /// A calendar saved by a newer Mono (or an odd value) still loads: only what can't be read
    /// falls back, the events stay.
    fn with_settings(settings: &str) -> Option<Data> {
        let raw = format!(
            r#"{{"version":1,"next_id":9,"events":[{{"id":3,"title":"Dentist","start":"2026-11-20T09:00:00","end":"2026-11-20T10:00:00"}}],"settings":{settings}}}"#
        );
        Data::from_json(&raw)
    }

    #[test]
    fn unknown_look_values_from_a_newer_version() {
        let cases: [(&str, fn(&Look) -> bool); 16] = [
            (r##"{"texture":"Wood","tex_k":250,"accent":"#2BA9B8"}"##, |l| l.texture == Texture::Wood && l.tex_k == 200 && l.accent == "#2BA9B8"),
            (r#"{"depth":"Abyss","grid":"Dotted","today":"Star","now_line":"Laser"}"#, |l| (l.depth, l.grid, l.today, l.now_line) == (Depth::Soft, GridLines::Soft, TodayMark::Circle, NowLine::Dot)),
            (r#"{"accent":"neon","drift":"yes","now_accent":true,"today":"Underline"}"#, |l| l.accent.is_empty() && !l.drift && l.now_accent && l.today == TodayMark::Underline),
            (r#"{"font":"Handwriting","blur":7}"#, |l| l.font == FontStyle::System && l.blur == 7),
            (r#"{"backdrop":"Pattern","sat":150}"#, |l| l.backdrop == Backdrop::Glow && l.sat == 150),
            (r#"{"texture":"Linen","glow":60}"#, |l| l.texture == Texture::Off && l.glow == 60),
            // Water was taken out (round 14): such a look has no texture now.
            (r#"{"texture":"Water","tex_k":80,"font":"Serif"}"#, |l| l.texture == Texture::Off && l.tex_k == 80 && l.font == FontStyle::Serif),
            (r#"{"video_sound":"loud","video_vol":250}"#, |l| !l.video_sound && l.video_vol == 100),
            (r#"{"motion":"Fast"}"#, |l| l.motion == Motion::Normal),
            (r#"{"focus":"Left","density":"Roomy"}"#, |l| l.focus == Focus::Center && l.density == Density::Roomy),
            (r#"{"corners":"Pill","events":"Glass"}"#, |l| l.corners == Corners::Round && l.events == EventStyle::Tinted),
            (r#"{"blur":300,"glass":5,"glow":900}"#, |l| (l.blur, l.glass, l.glow) == (40, 20, 150)),
            (r#"{"bright":-128.5,"sat":-3}"#, |l| (l.bright, l.sat) == (-50, 0)),
            (r#"{"speed":"fast","paused":"yes"}"#, |l| l.speed == 100 && !l.paused),
            (r#"{"speed":160}"#, |l| l.speed == 150),
            // An unreadable order is no order: the look then has the sidebar it came with.
            (r#"{"dim":300,"order":"today","custom":"teal"}"#, |l| l.bright == -50 && l.blocks() == Look::default().blocks() && parse_hex(&l.custom).is_some()),
        ];
        for (look, ok) in cases {
            let d = with_settings(&format!(r#"{{"name":"Ann","looks":[{look},{{"font":"Serif"}}],"look":1}}"#)).unwrap_or_else(|| panic!("{look} loads"));
            assert_eq!(d.events.len(), 1, "{look}");
            assert_eq!(d.events[0].title, "Dentist");
            assert!(ok(&d.settings.looks[0]), "{look}: {:?}", d.settings.looks[0]);
            assert_eq!(d.settings.looks[1].font, FontStyle::Serif, "{look}: the other look is untouched");
            assert_eq!((d.settings.name.as_str(), d.settings.look), ("Ann", 1), "{look}: the other settings stay");
        }
        // Not even an object: a default look in its place.
        let d = with_settings(r#"{"looks":[7,{"font":"Mono"}]}"#).expect("loads");
        assert_eq!((d.settings.looks[0].clone(), d.settings.looks[1].font), (Look::default(), FontStyle::Mono));
        // What loaded before still loads the same.
        assert_eq!(with_settings("{}").unwrap().settings.looks, default_looks());
        assert_eq!(with_settings(r#"{"looks":[{"font":"Serif","dim":30}]}"#).unwrap().settings.looks[0].bright, -20);
    }

    #[test]
    fn unknown_settings_from_a_newer_version() {
        let d = with_settings(
            r#"{"palette":"Ocean","view":"Agenda","theme":"Auto","lang":"Pl","days_count":300,"holidays":{"Region":"X"},
                "work_hours":"late","last_wide":"Agenda","use_24h":false,"name":"Ann","palette_extra":1,"looks":{"a":1}}"#,
        )
        .expect("the calendar still loads");
        assert_eq!(d.events.len(), 1);
        let s = &d.settings;
        let def = Settings::default();
        assert_eq!((s.palette, s.view, s.theme, s.lang), (def.palette, def.view, def.theme, def.lang));
        assert_eq!((s.days_count, s.work_hours, s.last_wide), (def.days_count, def.work_hours, None));
        assert_eq!(s.holidays, HolidayPref::Auto);
        assert_eq!(s.looks, default_looks());
        assert!(!s.use_24h && s.name == "Ann", "readable settings are kept");
        // Settings that aren't an object at all.
        assert_eq!(with_settings("[1,2]").expect("loads").settings.palette, Palette::default());
        // (An empty object reads as a file from before Auto, the new sidebar and the opt-in
        // launch animation: Data::migrate switches each once.)
        assert_eq!(
            Settings::from_value(serde_json::json!({})),
            Settings { theme_auto_done: false, sidebar_next_done: false, launch_off_done: false, sidebar_countdown_done: false, fx_clicks_done: false, ..Settings::default() }
        );
    }

    #[test]
    fn always_three_looks_and_one_of_them_active() {
        let d = with_settings(r#"{"looks":[{"font":"Serif"}],"look":7}"#).expect("loads");
        assert_eq!(d.settings.looks.len(), 3);
        assert_eq!(d.settings.look, 2);
        assert_eq!(d.settings.active_look(), Look::default());
        assert_eq!(d.settings.looks[0].font, FontStyle::Serif);
    }

    #[test]
    fn signal_palette_alias() {
        let d = Data::from_json(r#"{"settings":{"palette":"Signal"}}"#).unwrap();
        assert_eq!(d.settings.palette, Palette::Vivid);
    }

    #[test]
    fn theme_turns_auto_once_and_text_size_steps() {
        // A file from before Auto was the default: Auto, once.
        let mut d = Data::from_json(r#"{"settings":{"theme":"Dark"}}"#).unwrap();
        assert_eq!(d.settings.theme, Theme::System);
        assert!(d.settings.theme_auto_done);
        // A choice made after that stays.
        d.settings.theme = Theme::Dark;
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.settings.theme, Theme::Dark);
        assert_eq!(Settings::default().theme, Theme::System);
        let mut s = Settings::default();
        assert_eq!((s.text_size, s.text_size_step(1), s.text_size_step(-1), s.text_size_step(0)), (100, 110, 92, 100));
        s.text_size = 130;
        assert_eq!(s.text_size_step(1), 130);
        s.text_size = 85;
        assert_eq!(s.text_size_step(-1), 85);
        // Out of range (a hand-edited file): kept within the steps.
        s.text_size = 500;
        assert!((s.text_scale() - 1.3).abs() < 1e-9);
        assert_eq!(s.hour_px(), (s.active_look().hour_px() as f64 * 1.3).round() as u32);
    }

    /// Sidebar widgets start hidden; sizes and switches survive a save, and a size this
    /// version doesn't know (or a broken widgets block) never makes the settings unreadable.
    #[test]
    fn sidebar_widgets_and_sizes() {
        let mut l = Look::default();
        assert!(l.shows("today") && !l.shows("clock") && !l.shows("moon"));
        assert_eq!(l.blocks().len(), SIDEBAR_BLOCKS.len());
        l.set_shown("clock", true);
        l.set_shown("today", false);
        l.set_size("clock", BlockSize::L);
        l.set_size("month", BlockSize::S);
        let back = Look::from_value(&serde_json::to_value(&l).unwrap());
        assert!(back.shows("clock") && !back.shows("today"));
        assert_eq!((back.size("clock"), back.size("month"), back.size("tasks")), (BlockSize::L, BlockSize::S, BlockSize::M));
        let odd = Look::from_value(&serde_json::json!({ "sizes": { "clock": "xl", "moon": "l" }, "on": ["moon"] }));
        assert_eq!((odd.size("clock"), odd.size("moon")), (BlockSize::M, BlockSize::L));
        assert!(odd.shows("moon"));
        let s = Settings::from_value(serde_json::json!({ "widgets": { "note": "hi", "focus_min": 9000, "countdown": "soon" } }));
        assert_eq!((s.widgets.note.as_str(), s.widgets.focus_min, s.widgets.break_min), ("hi", 120, 5));
        assert!(s.widgets.countdown.is_none());
    }

    /// Round 18 — the launch animation is off for a new calendar and turned off once in an
    /// older file (on or not); switched on after that, it stays on through a save and a load.
    #[test]
    fn launch_animation_turns_off_once() {
        assert!(!Settings::default().launch_anim && Settings::default().launch_off_done);
        for raw in [r#"{"settings":{"launch_anim":true}}"#, r#"{"settings":{}}"#, r#"{"settings":{"launch_anim":false}}"#] {
            let d = Data::from_json(raw).expect("loads");
            assert!(!d.settings.launch_anim && d.settings.launch_off_done, "{raw}");
        }
        let mut d = Data::from_json(r#"{"settings":{"launch_anim":true}}"#).expect("loads");
        d.settings.launch_anim = true;
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(back.settings.launch_anim, "a choice made after the switch stays");
    }

    /// New looks start with Today, Month, Next event and Week at a glance; Up next and Tasks
    /// are off. A look from an older file that nobody arranged moves over once (its sizes stay);
    /// a sidebar arranged by hand is left alone, and so is what is chosen after the move.
    #[test]
    fn default_sidebar_moves_to_next_event_once() {
        let shown = |l: &Look| l.blocks().into_iter().filter(|b| l.shows(b)).collect::<Vec<_>>();
        // (Round 39: Countdown in Next event's place; such an old look moves straight there.)
        let new = vec!["today", "month", "countdown", "week", "calendars"];
        assert_eq!(shown(&Look::default()), new);
        assert!(!Look::default().has_old_default_sidebar());
        // Look 1: as it came (no order at all) but a size changed; look 2: the old order written
        // out in full; look 3: arranged by hand (the clock on, Up next moved down).
        let raw = r#"{"settings":{"theme_auto_done":true,"looks":[
            {"sizes":{"month":"l"}},
            {"order":["today","month","upnext","tasks","calendars","clock","focus","countdown","progress","moon","note","week"],"off":[]},
            {"order":["today","month","tasks","upnext"],"on":["clock"]}]}}"#;
        let d = Data::from_json(raw).expect("loads");
        assert!(d.settings.sidebar_next_done);
        let l = &d.settings.looks;
        assert_eq!((shown(&l[0]), shown(&l[1])), (new.clone(), new.clone()));
        assert_eq!(l[0].size("month"), BlockSize::L, "sizes stay");
        assert!(!l[0].shows("upnext") && !l[0].shows("tasks"), "Up next and Tasks are there, switched off");
        assert_eq!(shown(&l[2]), vec!["today", "month", "tasks", "upnext", "calendars", "clock"], "a sidebar arranged by hand stays");
        // Once: going back to the old sidebar by hand is kept through a save and a load.
        let mut d = d;
        d.settings.looks[0] = Look::from_value(&serde_json::json!({}));
        assert!(d.settings.looks[0].has_old_default_sidebar());
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(back.settings.looks[0].has_old_default_sidebar());
        assert_eq!(back.settings.looks[1], d.settings.looks[1]);
        // A brand-new calendar needs no move.
        assert!(Settings::default().sidebar_next_done);
    }

    /// Round 39 — a new look's sidebar: Countdown where Next event was (Next event is still
    /// there to switch on, where Countdown was), every block at its usual size; "Restore
    /// default sidebar" gives the same.
    #[test]
    fn default_sidebar_has_countdown_and_every_block_medium() {
        let l = Look::default();
        let shown = l.blocks().into_iter().filter(|b| l.shows(b)).collect::<Vec<_>>();
        assert_eq!(shown, vec!["today", "month", "countdown", "week", "calendars"]);
        assert!(!l.shows("next") && !l.shows("upnext") && !l.shows("tasks"));
        assert_eq!(l.blocks().len(), SIDEBAR_BLOCKS.len());
        assert_eq!(l.blocks()[9], "next", "Next event in Countdown's old place");
        assert!(l.sizes.is_empty());
        for b in SIDEBAR_BLOCKS {
            assert_eq!(l.size(b), BlockSize::M, "{b}");
        }
        assert!(!l.has_prev_default_sidebar());
        let mut r = Look::from_value(&serde_json::json!({ "order": ["clock", "today"], "on": ["clock", "moon"], "sizes": { "month": "l", "clock": "s" } }));
        r.use_default_sidebar();
        r.sizes.clear();
        assert_eq!((r.order.clone(), r.off.clone(), r.on.clone(), r.sizes.clone()), (l.order.clone(), l.off.clone(), l.on.clone(), l.sizes.clone()));
        assert!(Settings::default().sidebar_countdown_done && Settings::default().looks.iter().all(|x| *x == l));
    }

    /// Round 39 — a look from an older file whose sidebar is still exactly the previous default
    /// (Next event third, Next event and Week on; Tasks may be on with the to-do list) gets
    /// Countdown in its place, once. Any other arrangement, a size of its own, or a choice
    /// made after the move stays.
    #[test]
    fn previous_default_sidebar_moves_to_countdown_once() {
        let shown = |l: &Look| l.blocks().into_iter().filter(|b| l.shows(b)).collect::<Vec<_>>();
        let prev17 = r#"["today","month","next","week","calendars","upnext","tasks","clock","focus","countdown","progress","moon","note","free","templates","sounds","holiday"]"#;
        // (Saved before round 17 added the last four: they are appended, so it is the same.)
        let prev13 = r#"["today","month","next","week","calendars","upnext","tasks","clock","focus","countdown","progress","moon","note"]"#;
        let raw = format!(
            r#"{{"settings":{{"theme_auto_done":true,"sidebar_next_done":true,"launch_off_done":true,"looks":[
            {{"order":{prev17},"off":["upnext","tasks"],"on":["next","week"]}},
            {{"order":{prev13},"off":["tasks","upnext"],"on":["week","next"],"sizes":{{"week":"m"}}}},
            {{"order":{prev17},"off":["upnext"],"on":["next","week"]}},
            {{"order":{prev17},"off":["upnext","tasks"],"on":["next","week"],"sizes":{{"month":"l"}}}},
            {{"order":{prev17},"off":["upnext","tasks"],"on":["next","week","clock"]}},
            {{"order":["today","next","month","week","calendars"],"off":["upnext","tasks"],"on":["next","week"]}},
            {{"order":{prev17},"off":["upnext","tasks","month"],"on":["next","week"]}}]}}}}"#
        );
        let d = Data::from_json(&raw).expect("loads");
        assert!(d.settings.sidebar_countdown_done);
        let l = &d.settings.looks;
        assert_eq!(l.len(), 7);
        let new = vec!["today", "month", "countdown", "week", "calendars"];
        assert_eq!(shown(&l[0]), new);
        assert_eq!((l[0].order.clone(), l[0].off.clone()), (Look::default().order, Look::default().off), "exactly today's default");
        assert_eq!(shown(&l[1]), new, "an order saved before round 17");
        assert_eq!(shown(&l[2]), vec!["today", "month", "countdown", "week", "calendars", "tasks"], "Tasks on with the to-do list stays on");
        let next_kept = vec!["today", "month", "next", "week", "calendars"];
        assert_eq!(shown(&l[3]), next_kept, "a size of its own: arranged by hand");
        assert_eq!(l[3].size("month"), BlockSize::L);
        assert_eq!(shown(&l[4]), vec!["today", "month", "next", "week", "calendars", "clock"], "another widget on");
        assert_eq!(shown(&l[5]), vec!["today", "next", "month", "week", "calendars"], "another order");
        assert_eq!(shown(&l[6]), vec!["today", "next", "week", "calendars"], "something else off");
        // Once: Next event chosen back by hand is kept through a save and a load.
        let mut d = d;
        d.settings.looks[0].set_shown("countdown", false);
        d.settings.looks[0].set_shown("next", true);
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(back.settings.looks[0].shows("next") && !back.settings.looks[0].shows("countdown"));
        assert_eq!(back.settings.looks, d.settings.looks);
    }

    /// Round 39 — click bursts are off for every effect unless chosen: a new tuning, a reset one
    /// and one saved without the switch have none. A file from before turns them off once in a
    /// tuning nobody changed; a tuning changed by hand keeps its switch, and so does a choice
    /// made after that.
    #[test]
    fn click_bursts_are_off_unless_chosen() {
        assert!(!FxTune::default().clicks);
        assert!(!Effects::default().water.clicks && !Effects::default().magic.clicks && !Effects::default().storm.clicks);
        assert!(!FxTune::from_value(&serde_json::json!({ "strength": 140 })).clicks, "no key: off");
        assert!(FxTune::from_value(&serde_json::json!({ "clicks": true })).clicks, "read as saved");
        assert!(Settings::default().fx_clicks_done);
        // (Files from before round 43 have the intensity of then, 100.)
        let old = serde_json::to_value(FxTune { clicks: true, strength: OLD_FX_STRENGTH, ..FxTune::default() }).unwrap();
        let tuned = serde_json::to_value(FxTune { clicks: true, strength: 150, ..FxTune::default() }).unwrap();
        let sized = serde_json::to_value(FxTune { clicks: true, click_size: 120, ..FxTune::default() }).unwrap();
        let raw = serde_json::json!({ "settings": { "theme_auto_done": true, "sidebar_next_done": true, "launch_off_done": true, "looks": [
            { "fx": { "kind": "Magic", "water": old, "magic": tuned, "storm": sized } },
            { "fx": { "kind": "Water", "water": { "clicks": true, "strength": 100 } } },
            { "fx": { "kind": "Storm" } },
        ] } })
        .to_string();
        let d = Data::from_json(&raw).expect("loads");
        assert!(d.settings.fx_clicks_done);
        let l = &d.settings.looks;
        assert!(!l[0].fx.water.clicks, "a tuning nobody changed: off");
        assert!(l[0].fx.magic.clicks && l[0].fx.storm.clicks, "tuned by hand: kept");
        assert!(!l[1].fx.water.clicks && !l[2].fx.storm.clicks && !l[2].fx.water.clicks);
        assert_eq!(l[2].fx.tune(FxKind::Storm), &FxTune::default());
        // After the move a choice stays, on or off, through a save and a load.
        let mut d = d;
        d.settings.looks[0].fx.water.clicks = true;
        d.settings.looks[0].fx.magic.clicks = false;
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(back.settings.looks[0].fx.water.clicks && !back.settings.looks[0].fx.magic.clicks);
        assert_eq!(back.settings.looks, d.settings.looks);
    }
}

#[cfg(test)]
mod round18_demo_tests {
    use super::*;

    fn at() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(9, 0, 0).unwrap()
    }

    /// The first run's examples are in the language Mono starts in, and follow the language
    /// picked during the first-run setup — but only while untouched, and never after it.
    #[test]
    fn the_examples_speak_the_language() {
        for l in Lang::ALL {
            let t = crate::i18n::tr(l);
            assert!(t.demo_events.iter().chain(&t.demo_tasks).all(|s| !s.trim().is_empty()), "{l:?}");
            let d = Data::demo_in(at(), l);
            assert!(d.events.iter().any(|e| e.title == t.demo_events[0]) && !d.events.iter().any(|e| e.all_day), "{l:?}");
            assert!(d.tasks.iter().any(|x| x.title == t.demo_tasks[3]), "{l:?}");
        }
        let mut d = Data::demo_in(at(), Lang::En);
        // The user renames one example during the setup: that one stays as typed.
        let mine = d.events[1].id;
        d.events[1].title = "Team sync".into();
        crate::i18n::switch_lang(&mut d, Lang::Ru);
        assert_eq!(d.events[0].title, "Утренняя пробежка");
        assert!(d.tasks.iter().any(|x| x.title == "Прочитать 20 страниц"));
        assert_eq!(d.events.iter().find(|e| e.id == mine).unwrap().title, "Team sync");
        // Still examples for sync (their marks moved along); the renamed one is the user's.
        assert!(crate::sync::only_starter(&Data { events: d.events.iter().filter(|e| e.id != mine).cloned().collect(), ..d.clone() }));
        assert!(!crate::sync::only_starter(&d));
        crate::i18n::switch_lang(&mut d, Lang::De);
        assert_eq!(d.events[0].title, "Morgenlauf");
        // After the setup nothing is renamed.
        d.settings.onboarded = true;
        crate::i18n::switch_lang(&mut d, Lang::Uk);
        assert_eq!(d.events[0].title, "Morgenlauf");
    }
}
