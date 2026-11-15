//! Core data model for Mono. Everything that gets persisted lives here.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

pub type Id = u64;

/// Monochrome categories. Each one is rendered with a different
/// fill / outline / texture instead of a hue.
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

    /// CSS class used for the monochrome style of this category.
    pub fn class(self) -> &'static str {
        match self {
            Category::Work => "cat-work",
            Category::Personal => "cat-personal",
            Category::Focus => "cat-focus",
            Category::Health => "cat-health",
            Category::Social => "cat-social",
            Category::Other => "cat-other",
        }
    }

    pub fn index(self) -> usize {
        Category::ALL.iter().position(|c| *c == self).unwrap_or(0)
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
    #[serde(default)]
    pub category: Category,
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
}

impl Event {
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
}

fn default_task_minutes() -> u32 {
    60
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    En,
    Ru,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum View {
    Day,
    #[default]
    Week,
    Month,
    Year,
}

impl View {
    pub const ALL: [View; 4] = [View::Day, View::Week, View::Month, View::Year];
    pub fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(1)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: Theme,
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
    /// Custom display names for categories (empty string = use the default name).
    #[serde(default)]
    pub category_names: Vec<String>,
}

fn yes() -> bool {
    true
}
fn default_event_minutes() -> u32 {
    60
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::Dark,
            lang: Lang::En,
            week_starts_monday: true,
            use_24h: true,
            default_minutes: 60,
            show_week_numbers: false,
            view: View::Week,
            category_names: vec![],
        }
    }
}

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
    pub settings: Settings,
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
            settings: Settings::default(),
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
            .max()
            .unwrap_or(0);
        if self.next_id <= max_used {
            self.next_id = max_used + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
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
    pub fn demo(now: NaiveDateTime) -> Data {
        let mut d = Data::default();
        let today = now.date();
        let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let at = |day: NaiveDate, h: u32, m: u32| day.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap());
        let push = |d: &mut Data, title: &str, day: NaiveDate, sh: u32, sm: u32, mins: i64, cat: Category, rep: Repeat| {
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
                category: cat,
                repeat: rep,
                repeat_until: None,
                exdates: vec![],
                task: None,
            });
        };
        push(&mut d, "Morning run", monday, 7, 0, 45, Category::Health, Repeat::Weekdays);
        push(&mut d, "Standup", monday, 10, 0, 15, Category::Work, Repeat::Weekdays);
        push(&mut d, "Deep work", monday + Duration::days(1), 11, 0, 120, Category::Focus, Repeat::None);
        push(&mut d, "Design review", monday + Duration::days(2), 14, 30, 60, Category::Work, Repeat::None);
        push(&mut d, "Lunch with Alex", monday + Duration::days(3), 13, 0, 60, Category::Social, Repeat::None);
        push(&mut d, "Gym", monday + Duration::days(3), 18, 30, 90, Category::Health, Repeat::None);
        push(&mut d, "Planning", monday + Duration::days(4), 16, 0, 45, Category::Work, Repeat::Weekly);
        push(&mut d, "Call mom", monday + Duration::days(6), 19, 0, 30, Category::Personal, Repeat::None);
        let id = d.new_id();
        d.events.push(Event {
            id,
            title: "Day off".into(),
            notes: String::new(),
            location: String::new(),
            start: at(monday + Duration::days(5), 0, 0),
            end: at(monday + Duration::days(6), 0, 0),
            all_day: true,
            category: Category::Other,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
        });
        let created = now.with_second(0).unwrap_or(now);
        for (title, due, mins) in [
            ("Reply to emails", Some(today), 30u32),
            ("Prepare slides", Some(today + Duration::days(1)), 90),
            ("Book dentist", None, 15),
            ("Read 20 pages", None, 30),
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
            });
        }
        d
    }
}

/// Round minutes to a step (e.g. 15) — used for snapping.
pub fn snap(min: i64, step: i64) -> i64 {
    ((min as f64 / step as f64).round() as i64) * step
}

pub fn minutes_of(t: NaiveDateTime) -> i64 {
    t.hour() as i64 * 60 + t.minute() as i64
}
