//! Event templates: things you put in the calendar again and again — "Lecture · 10:15 ·
//! 1 h 30 min · Study", "Gym · 1 h". A template keeps a name, the new event's title, its
//! length, all-day or not, the calendar, location, notes, reminders, priority and — if you
//! like — a start time. Saved from an event's card or editor ("Save as template…"), made and
//! managed in Settings → Calendar → Templates, used from ⌘K and the "+" menu.
//!
//! Templates live in `Data::templates` (so a backup holds them and ⌘Z undoes a change) and
//! are synced with your other devices (`sync::Doc::templates`, merged by [`merge_synced`]).
//! Their ids are random, not `Data::new_id`: two devices never hand out the same one, so
//! sync never has to renumber them.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Data, Event, Id, Priority, Repeat, MAX_REMINDERS};

/// At most this many templates.
pub const MAX_TEMPLATES: usize = 30;
/// The longest timed template (a day) and the longest all-day one (two weeks), in minutes.
const MAX_TIMED: u32 = 24 * 60;
const MAX_DAYS: u32 = 14;
/// Names and titles are cut at this many characters (a pasted paragraph isn't a name).
const MAX_NAME: usize = 120;
/// Notes are cut at this many characters.
const MAX_NOTES: usize = 4000;
/// Where a template without a start time lands on a day other than today: 9:00.
const DEFAULT_START: u16 = 9 * 60;
/// Template ids stay below 2^53, so any JavaScript that reads a saved file keeps them exact.
const ID_MASK: u64 = (1 << 53) - 1;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Template {
    /// Random and stable (see the module docs).
    pub id: u64,
    /// What the template is called in lists ("Lecture"); empty = its title.
    pub name: String,
    /// Title of the events made from it (empty = the name).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Length in minutes; all-day templates: whole days × 1440.
    pub minutes: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub all_day: bool,
    /// The calendar new events go into (None, or one that is gone: the default calendar).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Id>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Minutes before the start, closest first (empty = no reminder).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<u32>,
    /// Preferred start, minutes after midnight (None = the next round half hour).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u16>,
    #[serde(skip_serializing_if = "is_no_priority")]
    pub priority: Priority,
}

fn is_no_priority(p: &Priority) -> bool {
    *p == Priority::None
}

impl Default for Template {
    fn default() -> Self {
        Template {
            id: 0,
            name: String::new(),
            title: String::new(),
            minutes: 60,
            all_day: false,
            calendar: None,
            location: String::new(),
            notes: String::new(),
            reminders: vec![],
            start: None,
            priority: Priority::None,
        }
    }
}

/// Read leniently, like everything Mono saves: see [`Template::from_value`].
impl<'de> Deserialize<'de> for Template {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(Template::from_value(&v, 0).unwrap_or_default())
    }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Reminders as Mono keeps them: no duplicates, closest to the start first, at most five.
fn tidy_reminders(mut v: Vec<u32>) -> Vec<u32> {
    v.sort_unstable();
    v.dedup();
    v.truncate(MAX_REMINDERS);
    v
}

/// "10:15" / "9:05" → minutes after midnight.
fn parse_hm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// A stable stand-in id for a saved template that has none (a hand-edited file): the same
/// file gives the same id on every start.
fn derived_id(v: &Value, index: usize) -> u64 {
    // FNV-1a over the template's text and position.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in v.to_string().bytes().chain(index.to_le_bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (h & ID_MASK).max(1)
}

impl Template {
    /// The name shown in lists: the name, else the title.
    pub fn label(&self) -> &str {
        if !self.name.trim().is_empty() {
            self.name.trim()
        } else {
            self.title.trim()
        }
    }

    /// Title of the events made from it: the title, else the name.
    pub fn event_title(&self) -> String {
        if self.title.trim().is_empty() {
            self.name.trim().to_string()
        } else {
            self.title.clone()
        }
    }

    /// Whole days of an all-day template (at least one).
    pub fn days(&self) -> u32 {
        (self.minutes / (24 * 60)).clamp(1, MAX_DAYS)
    }

    /// Keep every field within what the app offers (after an edit or a lenient read).
    pub fn fix(&mut self) {
        self.name = cut(self.name.trim_end(), MAX_NAME);
        self.title = cut(&self.title, MAX_NAME);
        self.notes = cut(&self.notes, MAX_NOTES);
        self.location = cut(&self.location, MAX_NAME * 2);
        if self.all_day {
            self.minutes = self.days() * 24 * 60;
            self.start = None;
        } else {
            self.minutes = self.minutes.clamp(5, MAX_TIMED);
            self.start = self.start.filter(|m| *m < 24 * 60);
        }
        self.reminders = tidy_reminders(std::mem::take(&mut self.reminders));
    }

    /// A template as saved, field by field: a field this version can't read (a newer
    /// version's priority, a word where a number belongs) keeps its default; numbers out of
    /// range are brought into it. Not an object at all → None. `index` (its place in the
    /// list) makes up an id for one saved without.
    pub fn from_value(v: &Value, index: usize) -> Option<Template> {
        let o = v.as_object()?;
        let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
        let mut t = Template {
            id: o.get("id").and_then(|x| x.as_u64()).filter(|x| *x != 0).unwrap_or_else(|| derived_id(v, index)),
            name: s("name"),
            title: s("title"),
            location: s("location"),
            notes: s("notes"),
            all_day: o.get("all_day").and_then(|x| x.as_bool()).unwrap_or(false),
            ..Template::default()
        };
        if let Some(m) = o.get("minutes").and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0) {
            t.minutes = m.round().min(u32::MAX as f64) as u32;
        } else if t.all_day {
            t.minutes = 24 * 60;
        }
        t.calendar = o.get("calendar").and_then(|x| x.as_u64());
        t.reminders = match o.get("reminders") {
            Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_u64()).filter(|m| *m <= 60 * 24 * 60).map(|m| m as u32).collect(),
            Some(x) => x.as_u64().filter(|m| *m <= 60 * 24 * 60).map(|m| vec![m as u32]).unwrap_or_default(),
            None => vec![],
        };
        t.start = match o.get("start") {
            Some(Value::String(hm)) => parse_hm(hm),
            Some(x) => x.as_u64().filter(|m| *m < 24 * 60).map(|m| m as u16),
            None => None,
        };
        t.priority = o.get("priority").and_then(|x| Priority::deserialize(x).ok()).unwrap_or_default();
        t.fix();
        Some(t)
    }

    /// A template that makes events like `e`, called `name`; `keep_time` remembers its start
    /// time (timed events only).
    pub fn from_event(e: &Event, name: &str, keep_time: bool, id: u64) -> Template {
        let len = e.duration();
        let minutes = if e.all_day {
            let days = ((len.num_minutes() + 24 * 60 - 1) / (24 * 60)).max(1) as u32;
            days * 24 * 60
        } else {
            len.num_minutes().max(5) as u32
        };
        let mut t = Template {
            id: id.max(1),
            name: name.trim().to_string(),
            title: e.title.trim().to_string(),
            minutes,
            all_day: e.all_day,
            calendar: Some(e.calendar),
            location: e.location.clone(),
            notes: e.notes.clone(),
            reminders: e.reminders(),
            start: (keep_time && !e.all_day).then(|| (e.start.hour() * 60 + e.start.minute()) as u16),
            priority: e.priority,
        };
        t.fix();
        t
    }

    /// When an event made from this template on `day` runs: (start, end, all day). Timed
    /// templates start at their own time, else — today — at the next round half hour after
    /// `now`, on another day at 9:00.
    pub fn times(&self, day: NaiveDate, now: NaiveDateTime) -> (NaiveDateTime, NaiveDateTime, bool) {
        let midnight = day.and_time(NaiveTime::MIN);
        if self.all_day {
            return (midnight, midnight + Duration::days(self.days() as i64), true);
        }
        let start = match self.start {
            Some(m) => midnight + Duration::minutes(m as i64),
            None if day == now.date() => next_half_hour(now),
            None => midnight + Duration::minutes(DEFAULT_START as i64),
        };
        (start, start + Duration::minutes(self.minutes.clamp(5, MAX_TIMED) as i64), false)
    }

    /// The new event (id `id`, in `calendar`) this template makes on `day`.
    pub fn event(&self, id: Id, day: NaiveDate, now: NaiveDateTime, calendar: Id) -> Event {
        let (start, end, all_day) = self.times(day, now);
        let mut e = Event {
            id,
            title: self.event_title(),
            notes: self.notes.clone(),
            location: self.location.clone(),
            start,
            end,
            all_day,
            calendar,
            repeat: Repeat::None,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: self.priority,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        };
        e.set_reminders(self.reminders.clone());
        e
    }

    /// Does typing `q` in ⌘K mean this template? Its name or title starts with it, or — from
    /// three letters on — has it anywhere ("lect", "ture", "лекц").
    pub fn matches(&self, q: &str) -> bool {
        let q = norm(q);
        if q.is_empty() {
            return false;
        }
        [self.label(), self.title.as_str()].iter().any(|s| {
            let s = norm(s);
            s.starts_with(&q) || s.split(' ').any(|w| w.starts_with(&q)) || (q.chars().count() >= 3 && s.contains(&q))
        })
    }
}

/// Lower case, single spaces (for matching typed text).
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The next :00 or :30 at or after `now` (10:07 → 10:30, 10:30 → 10:30, 23:50 → 0:00).
pub fn next_half_hour(now: NaiveDateTime) -> NaiveDateTime {
    let mins = (now.hour() * 60 + now.minute()) as i64 + i64::from(now.second() > 0 || now.nanosecond() > 0);
    let up = (mins + 29) / 30 * 30;
    now.date().and_time(NaiveTime::MIN) + Duration::minutes(up)
}

/// Can events go into calendar `id`? (It exists, and is yours to change: not shared with
/// you read-only, not following a feed, not the holidays.)
pub fn usable_calendar(d: &Data, id: Id) -> bool {
    d.calendar(id).is_some_and(|c| !c.read_only && !c.is_subscribed() && !crate::holiday_cal::is_holidays(c))
}

/// The calendar an event from `t` goes into: the template's own while it can take events,
/// else `fallback` (the default calendar).
pub fn calendar_for(t: &Template, d: &Data, fallback: Id) -> Id {
    t.calendar.filter(|c| usable_calendar(d, *c)).unwrap_or(fallback)
}

/// A list of templates as saved: each entry on its own ([`Template::from_value`]), entries
/// that aren't templates at all skipped, ids kept unique, at most [`MAX_TEMPLATES`].
pub fn read_list(v: &Value) -> Vec<Template> {
    let Some(a) = v.as_array() else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for (i, x) in a.iter().enumerate() {
        let Some(mut t) = Template::from_value(x, i) else { continue };
        while !seen.insert(t.id) {
            t.id = (derived_id(x, i + 1000 * (out.len() + 1)).wrapping_add(t.id) & ID_MASK).max(1);
        }
        out.push(t);
        if out.len() >= MAX_TEMPLATES {
            break;
        }
    }
    out
}

/// serde `deserialize_with` for `Data::templates`: never fails.
pub fn lenient_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Template>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(read_list(&v))
}

/// serde `deserialize_with` for the synced list (`sync::Doc::templates`): missing = None
/// (a document written by an app that doesn't know templates), else the lenient list.
pub fn lenient_opt<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<Template>>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.filter(|v| !v.is_null()).map(|v| read_list(&v)))
}

/// Move template `id` one place up (−1) or down (+1). False when it can't move.
pub fn move_by(list: &mut [Template], id: u64, delta: i32) -> bool {
    let Some(i) = list.iter().position(|t| t.id == id) else { return false };
    let j = i as i64 + delta as i64;
    if j < 0 || j >= list.len() as i64 {
        return false;
    }
    list.swap(i, j as usize);
    true
}

/// A fresh random id that no template in `list` uses.
pub fn fresh_id(list: &[Template]) -> u64 {
    loop {
        let id = (crate::platform::random_u64() & ID_MASK).max(1);
        if !list.iter().any(|t| t.id == id) {
            return id;
        }
    }
}

/// Merge this device's templates with the relay's, given what both last agreed on — like
/// `sync::merge` does for events: changed on one side → that side; on both → the relay's
/// copy; deleted on one side and untouched on the other → deleted (an edit beats a delete).
/// The order is the side's that changed it (the relay's if both did).
///
/// `remote` None: the relay's copy was written by an app that doesn't know templates yet —
/// this device's stay as they are (it puts them back on the relay). `base` None (the first
/// sync, or a base from before templates): a union, the relay's first. `local_cal` maps a
/// calendar id of this device to its id in the merged calendar (sync may renumber those).
pub fn merge_synced(base: Option<&[Template]>, local: &[Template], remote: Option<&[Template]>, local_cal: impl Fn(Id) -> Id) -> Vec<Template> {
    let ours = |t: &Template| Template { calendar: t.calendar.map(&local_cal), ..t.clone() };
    let Some(remote) = remote else { return local.iter().map(ours).collect() };
    let find = |v: &[Template], id: u64| v.iter().find(|t| t.id == id).cloned();
    let mut out: Vec<Template> = vec![];
    match base {
        None => {
            out.extend(remote.iter().cloned());
            // The same template made on both devices (same text, other id) is kept once.
            let same = |a: &Template, b: &Template| Template { id: 0, ..a.clone() } == Template { id: 0, ..b.clone() };
            for t in local.iter().map(ours) {
                if !out.iter().any(|r| r.id == t.id || same(r, &t)) {
                    out.push(t);
                }
            }
        }
        Some(base) => {
            let ids = |v: &[Template]| v.iter().map(|t| t.id).collect::<Vec<_>>();
            // Whose order: the side that reordered (or added / removed) since the base.
            let local_first = ids(remote) == ids(base) && ids(local) != ids(base);
            let (first, second) = if local_first { (local, remote) } else { (remote, local) };
            let mut order: Vec<u64> = ids(first);
            order.extend(ids(second).into_iter().filter(|id| !ids(first).contains(id)));
            for id in order {
                let (b, l, r) = (find(base, id), find(local, id), find(remote, id));
                let pick = match (b, l, r) {
                    (Some(b), Some(l), Some(r)) => Some(if l == b { r } else if r == b { ours(&l) } else { r }),
                    // Deleted there: gone, unless changed here since.
                    (Some(b), Some(l), None) => (l != b).then(|| ours(&l)),
                    // Deleted here: gone, unless changed there since.
                    (Some(b), None, Some(r)) => (r != b).then_some(r),
                    (Some(_), None, None) => None,
                    (None, _, Some(r)) => Some(r),
                    (None, Some(l), None) => Some(ours(&l)),
                    (None, None, None) => None,
                };
                if let Some(t) = pick {
                    out.push(t);
                }
            }
        }
    }
    out.truncate(MAX_TEMPLATES);
    out
}

/// [`merge_synced`] for the synced document, where either side may not know templates
/// (None). Without this device's list there is nothing of ours to merge: the relay's stays.
pub fn merge_opt(base: Option<&[Template]>, local: Option<&[Template]>, remote: Option<&[Template]>, local_cal: impl Fn(Id) -> Id) -> Option<Vec<Template>> {
    match local {
        None => remote.map(|r| r.to_vec()),
        Some(l) => Some(merge_synced(base, l, remote, local_cal)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Calendar, Data};

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn lecture() -> Event {
        let mut e = Event {
            id: 7,
            title: "Lecture: Algebra".into(),
            notes: "Bring the book".into(),
            location: "Room 4.12".into(),
            start: at(17, 10, 15),
            end: at(17, 11, 45),
            all_day: false,
            calendar: 3,
            repeat: Repeat::Weekly,
            repeat_until: None,
            exdates: vec![],
            task: None,
            priority: Priority::High,
            reminder: None,
            more_reminders: vec![],
            day_reminders: vec![],
        };
        e.set_reminders(vec![60, 10]);
        e
    }

    fn data_with_calendars(ids: &[Id]) -> Data {
        let mut d = Data::default();
        d.calendars = ids.iter().map(|id| Calendar { id: *id, name: format!("C{id}"), ..Calendar::default() }).collect();
        d
    }

    #[test]
    fn made_from_an_event() {
        let t = Template::from_event(&lecture(), "  Lecture ", true, 42);
        assert_eq!(t.id, 42);
        assert_eq!(t.name, "Lecture");
        assert_eq!(t.title, "Lecture: Algebra");
        assert_eq!(t.minutes, 90);
        assert!(!t.all_day);
        assert_eq!(t.calendar, Some(3));
        assert_eq!(t.location, "Room 4.12");
        assert_eq!(t.notes, "Bring the book");
        assert_eq!(t.reminders, vec![10, 60]);
        assert_eq!(t.start, Some(10 * 60 + 15));
        assert_eq!(t.priority, Priority::High);
        // Without its time: the next half hour when used.
        assert_eq!(Template::from_event(&lecture(), "Lecture", false, 1).start, None);
        // An all-day event of three days.
        let mut trip = lecture();
        trip.all_day = true;
        trip.start = at(20, 0, 0);
        trip.end = at(23, 0, 0);
        let t = Template::from_event(&trip, "Trip", true, 2);
        assert!(t.all_day);
        assert_eq!((t.days(), t.start), (3, None));
        // A name left empty shows the title.
        assert_eq!(Template::from_event(&lecture(), " ", true, 3).label(), "Lecture: Algebra");
    }

    #[test]
    fn applied_at_a_time_and_day() {
        let t = Template::from_event(&lecture(), "Lecture", true, 1);
        let now = at(18, 8, 7);
        // Its own time, on any day.
        let e = t.event(50, now.date(), now, 3);
        assert_eq!((e.start, e.end, e.all_day), (at(18, 10, 15), at(18, 11, 45), false));
        assert_eq!((e.id, e.calendar, e.title.as_str()), (50, 3, "Lecture: Algebra"));
        assert_eq!(e.reminders(), vec![10, 60]);
        assert_eq!((e.location.as_str(), e.notes.as_str(), e.priority), ("Room 4.12", "Bring the book", Priority::High));
        // A template never makes a series.
        assert!(!e.is_recurring());
        assert_eq!(t.times(at(25, 0, 0).date(), now).0, at(25, 10, 15));

        // No start time: today at the next round half hour, another day at 9:00.
        let free = Template { start: None, minutes: 60, ..t.clone() };
        assert_eq!(free.times(now.date(), now), (at(18, 8, 30), at(18, 9, 30), false));
        assert_eq!(free.times(now.date(), at(18, 8, 30)).0, at(18, 8, 30));
        assert_eq!(free.times(now.date(), at(18, 8, 31)).0, at(18, 9, 0));
        assert_eq!(free.times(at(19, 0, 0).date(), now).0, at(19, 9, 0));
        assert_eq!(next_half_hour(at(18, 23, 50)), at(19, 0, 0));
        assert_eq!(next_half_hour(at(18, 10, 0) + Duration::seconds(20)), at(18, 10, 30));

        // All day: midnight to midnight, as many days as the template has.
        let trip = Template { all_day: true, minutes: 2 * 24 * 60, start: None, ..t };
        assert_eq!(trip.times(now.date(), now), (at(18, 0, 0), at(20, 0, 0), true));
        // A template with only a name gives the event that name.
        let named = Template { name: "Gym".into(), title: String::new(), ..Template::default() };
        assert_eq!(named.event(1, now.date(), now, 1).title, "Gym");
    }

    #[test]
    fn missing_calendar_falls_back_to_the_default() {
        let mut d = data_with_calendars(&[1, 3]);
        let t = Template { calendar: Some(3), ..Template::default() };
        assert_eq!(calendar_for(&t, &d, 1), 3);
        // Deleted calendar → the default one.
        d.calendars.retain(|c| c.id != 3);
        assert_eq!(calendar_for(&t, &d, 1), 1);
        // No calendar chosen → the default one.
        assert_eq!(calendar_for(&Template::default(), &d, 1), 1);
        // A calendar shared with you (read-only) can't take events either.
        d.calendars.push(Calendar { id: 5, read_only: true, ..Calendar::default() });
        assert_eq!(calendar_for(&Template { calendar: Some(5), ..Template::default() }, &d, 1), 1);
    }

    #[test]
    fn read_leniently() {
        let v: Value = serde_json::json!([
            { "id": 9, "name": "Lecture", "title": "Algebra", "minutes": 90, "calendar": 3, "reminders": [60, 10, 10], "start": 615, "priority": "High" },
            // Old / hand-made / newer files: words where numbers belong, unknown fields, a time
            // as text, no id, a priority this version doesn't know.
            { "name": "Gym", "minutes": "long", "start": "7:30", "colour": "red", "priority": "Urgent", "reminders": 15 },
            "not a template",
            { "id": 9, "name": "Same id again", "minutes": 100000, "all_day": false },
            { "id": 11, "name": "Trip", "all_day": true, "start": 600 },
            null
        ]);
        let list = read_list(&v);
        assert_eq!(list.len(), 4);
        let a = &list[0];
        assert_eq!((a.id, a.name.as_str(), a.title.as_str(), a.minutes, a.calendar), (9, "Lecture", "Algebra", 90, Some(3)));
        assert_eq!((a.reminders.clone(), a.start, a.priority), (vec![10, 60], Some(615), Priority::High));
        let b = &list[1];
        assert_eq!((b.name.as_str(), b.minutes, b.start, b.priority, b.reminders.clone()), ("Gym", 60, Some(7 * 60 + 30), Priority::None, vec![15]));
        assert_ne!(b.id, 0);
        // Its made-up id is the same on every read.
        assert_eq!(read_list(&v)[1].id, b.id);
        // Ids stay unique; numbers are brought into range.
        let c = &list[2];
        assert_ne!(c.id, 9);
        assert_eq!(c.minutes, 24 * 60);
        // All day: whole days, no start time.
        let d = &list[3];
        assert_eq!((d.all_day, d.minutes, d.start), (true, 24 * 60, None));
        // Not a list at all → none; more than 30 → the first 30.
        assert!(read_list(&serde_json::json!({ "x": 1 })).is_empty());
        let many: Vec<Value> = (1..=40).map(|i| serde_json::json!({ "id": i, "name": format!("T{i}") })).collect();
        assert_eq!(read_list(&Value::Array(many)).len(), MAX_TEMPLATES);
        // Saved and read back: the same.
        let json = serde_json::to_string(&list).unwrap();
        assert_eq!(read_list(&serde_json::from_str(&json).unwrap()), list);
    }

    #[test]
    fn data_files_with_and_without_templates_load() {
        // A file from before templates loads with none.
        let d = Data::from_json(r#"{"version":1,"next_id":5,"events":[],"calendars":[]}"#).unwrap();
        assert!(d.templates.is_empty());
        // One whose templates are damaged still loads its calendar.
        let d = Data::from_json(r#"{"version":1,"next_id":5,"events":[],"templates":[{"name":"Gym","minutes":-3},7],"calendars":[]}"#).unwrap();
        assert_eq!(d.templates.len(), 1);
        assert_eq!(d.templates[0].minutes, 60);
        let d = Data::from_json(r#"{"version":1,"next_id":5,"events":[],"templates":"oops"}"#).unwrap();
        assert!(d.templates.is_empty());
        // Saved data round-trips.
        let mut d = Data::default();
        d.templates.push(Template::from_event(&lecture(), "Lecture", true, 77));
        let back = Data::from_json(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.templates, d.templates);
    }

    #[test]
    fn typed_names_find_templates() {
        let t = Template { name: "Lecture".into(), title: "Algebra 101".into(), ..Template::default() };
        assert!(t.matches("lec"));
        assert!(t.matches("L"));
        assert!(t.matches("alg"));
        assert!(t.matches("ture"));
        assert!(t.matches("101"));
        assert!(!t.matches("tu"));
        assert!(!t.matches(""));
        assert!(!t.matches("gym"));
        let ru = Template { name: "Лекция по физике".into(), ..Template::default() };
        assert!(ru.matches("лекц"));
        assert!(ru.matches("ФИЗ"));
    }

    #[test]
    fn reorder() {
        let mut v: Vec<Template> = (1..=3).map(|id| Template { id, ..Template::default() }).collect();
        assert!(move_by(&mut v, 3, -1));
        assert_eq!(v.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 3, 2]);
        assert!(!move_by(&mut v, 1, -1));
        assert!(!move_by(&mut v, 2, 1));
        assert!(!move_by(&mut v, 9, 1));
    }

    fn tpl(id: u64, name: &str) -> Template {
        Template { id, name: name.into(), calendar: Some(1), ..Template::default() }
    }

    #[test]
    fn sync_merge() {
        let same = |id: Id| id;
        let base = vec![tpl(1, "Lecture"), tpl(2, "Gym"), tpl(3, "Call")];
        // Renamed here, deleted there, added on both sides.
        let local = vec![tpl(1, "Lecture 2"), tpl(2, "Gym"), tpl(3, "Call"), tpl(10, "Mine")];
        let remote = vec![tpl(1, "Lecture"), tpl(3, "Call"), tpl(20, "Theirs")];
        let m = merge_synced(Some(&base), &local, Some(&remote), same);
        let names: Vec<&str> = m.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["Lecture 2", "Call", "Theirs", "Mine"]);
        // Changed on both sides: the relay's copy.
        let m = merge_synced(Some(&base), &[tpl(1, "Here"), tpl(2, "Gym"), tpl(3, "Call")], Some(&[tpl(1, "There"), tpl(2, "Gym"), tpl(3, "Call")]), same);
        assert_eq!(m[0].name, "There");
        // Deleted here but edited there: the edit stays.
        let m = merge_synced(Some(&base), &[tpl(1, "Lecture"), tpl(3, "Call")], Some(&[tpl(1, "Lecture"), tpl(2, "Gym+"), tpl(3, "Call")]), same);
        assert!(m.iter().any(|t| t.name == "Gym+"));
        // Reordered here only: this device's order.
        let m = merge_synced(Some(&base), &[tpl(3, "Call"), tpl(1, "Lecture"), tpl(2, "Gym")], Some(&base), same);
        assert_eq!(m.iter().map(|t| t.id).collect::<Vec<_>>(), vec![3, 1, 2]);
        // Written by an app without templates: ours stay.
        let m = merge_synced(Some(&base), &local, None, same);
        assert_eq!(m, local);
        // First sync: a union, the same template made on both devices kept once.
        let m = merge_synced(None, &[tpl(10, "Gym"), tpl(11, "Mine")], Some(&[tpl(20, "Gym"), tpl(21, "Theirs")]), same);
        assert_eq!(m.iter().map(|t| t.id).collect::<Vec<_>>(), vec![20, 21, 11]);
        // Our calendars may get new ids in the merge: our templates follow them.
        let m = merge_synced(None, &[tpl(11, "Mine")], Some(&[]), |c| if c == 1 { 8 } else { c });
        assert_eq!(m[0].calendar, Some(8));
    }

    #[test]
    fn synced_through_the_relay_document() {
        use crate::sync::{apply, merge, Doc};
        let now = at(18, 12, 0);
        let mut here = data_with_calendars(&[1, 2]);
        here.templates = vec![tpl(5, "Gym")];
        let doc = Doc::from_data(&here);
        assert_eq!(doc.templates.as_deref(), Some(&here.templates[..]));
        // Written by an app that doesn't know templates: the field isn't there.
        let mut v = serde_json::to_value(&doc).unwrap();
        v.as_object_mut().unwrap().remove("templates");
        let old: Doc = serde_json::from_value(v).unwrap();
        assert!(old.templates.is_none());
        // Merging with it keeps ours (and puts them back on the relay).
        let m = merge(Some(&doc), &doc, &old, now);
        assert_eq!(m.doc.templates.as_deref(), Some(&here.templates[..]));
        // A template made on the other device arrives here.
        let mut there = doc.clone();
        there.templates = Some(vec![tpl(5, "Gym"), tpl(6, "Swim")]);
        let m = merge(Some(&doc), &doc, &there, now);
        let mut after = here.clone();
        apply(&mut after, &m);
        assert_eq!(after.templates.iter().map(|t| t.id).collect::<Vec<_>>(), vec![5, 6]);
        // And one deleted there goes here too.
        let mut gone = doc.clone();
        gone.templates = Some(vec![]);
        let m = merge(Some(&doc), &doc, &gone, now);
        apply(&mut after, &m);
        assert!(after.templates.is_empty());
    }
}
