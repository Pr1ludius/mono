//! Morning summary: the day's plan at a glance — as a notification at a chosen time and as a
//! card when Mono is first opened that day.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};

use crate::cal::occurrences;
use crate::i18n::{events_word, fmt_day_month, fmt_dt_time, tr, wd_full};
use crate::model::{Data, Id, Lang};

/// One line of the plan.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub id: Id,
    pub date: NaiveDate,
    /// "10:00" or "" for all-day events.
    pub time: String,
    pub title: String,
    /// Colour class of the event's calendar (`cc-N`).
    pub class: String,
}

/// What the summary says about one day.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub day: NaiveDate,
    /// It is evening and today is over: this is tomorrow's plan.
    pub tomorrow: bool,
    pub items: Vec<Item>,
    /// Events in total (the list may be cut).
    pub count: usize,
    /// Open tasks due by that day (0 when the to-do list is off).
    pub tasks_due: usize,
}

/// The plan for today — what is still ahead (all-day events count all day). In the evening,
/// when nothing is left today, tomorrow's plan instead.
pub fn plan(d: &Data, now: NaiveDateTime, untitled: &str) -> Plan {
    let today = now.date();
    let h24 = d.settings.use_24h;
    let day_items = |day: NaiveDate, after: Option<NaiveDateTime>| -> Vec<Item> {
        let mut occs = occurrences(d, day, day + Duration::days(1));
        occs.retain(|o| o.all_day || after.is_none_or(|t| o.end > t));
        // All-day first (holidays, trips), then by time.
        occs.sort_by_key(|o| (!o.all_day, o.start));
        occs.iter()
            .filter_map(|o| {
                let e = d.event(o.id)?;
                Some(Item {
                    id: o.id,
                    date: o.date,
                    time: if o.all_day { String::new() } else { fmt_dt_time(o.start, h24) },
                    title: if e.title.trim().is_empty() { untitled.to_string() } else { e.title.clone() },
                    class: d.cal_class(e.calendar),
                })
            })
            .collect()
    };
    let mut day = today;
    let mut items = day_items(today, Some(now));
    let mut tomorrow = false;
    // In the evening, with no timed plans left today (all-day ones like a trip or a holiday
    // don't count), look at tomorrow.
    if now.hour() >= 17 && items.iter().all(|i| i.time.is_empty()) {
        day = today + Duration::days(1);
        items = day_items(day, None);
        tomorrow = true;
    }
    let tasks_due = if d.settings.tasks_enabled {
        d.tasks.iter().filter(|t| !t.done && t.due.is_some_and(|due| due <= day)).count()
    } else {
        0
    };
    Plan { day, tomorrow, count: items.len(), items, tasks_due }
}

/// The greeting for this time of day.
pub fn greeting(lang: Lang, now: NaiveDateTime, name: &str) -> String {
    let t = tr(lang);
    let g = match now.hour() {
        5..=11 => t.greet_morning,
        12..=17 => t.greet_afternoon,
        18..=22 => t.greet_evening,
        _ => t.greet_night,
    };
    if name.trim().is_empty() {
        g.to_string()
    } else {
        format!("{g}, {}", name.trim())
    }
}

/// "Monday, 16 November"
pub fn date_line(lang: Lang, day: NaiveDate) -> String {
    format!("{}, {}", wd_full(lang, day.weekday()), fmt_day_month(lang, day))
}

/// One sentence: "3 events · first at 10:00 — Physics · tasks due: 2" / "Nothing scheduled".
pub fn sentence(lang: Lang, p: &Plan) -> String {
    let t = tr(lang);
    let mut parts: Vec<String> = vec![];
    if p.count == 0 {
        parts.push(t.free_day.to_string());
    } else {
        parts.push(format!("{} {}", p.count, events_word(lang, p.count)));
        let first_timed = p.items.iter().find(|i| !i.time.is_empty()).or(p.items.first());
        if let Some(f) = first_timed {
            if f.time.is_empty() {
                parts.push(f.title.clone());
            } else {
                parts.push(t.summary_first.replace("{t}", &f.time).replace("{title}", &f.title));
            }
        }
    }
    if p.tasks_due > 0 {
        parts.push(t.summary_tasks.replace("{n}", &p.tasks_due.to_string()));
    }
    parts.join(" · ")
}

/// Title and body of the notification.
pub fn notification(lang: Lang, d: &Data, now: NaiveDateTime, untitled: &str) -> (String, String) {
    let p = plan(d, now, untitled);
    let title = format!("{} · {}", greeting(lang, now, &d.settings.name), date_line(lang, p.day));
    (title, sentence(lang, &p))
}

/// How late (minutes after the chosen time) the summary notification may still go out.
pub const NOTIFY_LATE_MIN: i64 = 120;

/// Should the notification go out now? Once a day, at or after the chosen time, but not
/// hours late (if Mono was closed in the morning, the card covers it).
pub fn notification_due(d: &Data, now: NaiveDateTime) -> bool {
    let s = &d.settings;
    if !s.onboarded || !s.morning_summary || !s.notifications || s.summary_sent == Some(now.date()) {
        return false;
    }
    let at = s.summary_at as i64;
    let mins = now.hour() as i64 * 60 + now.minute() as i64;
    (at..at + NOTIFY_LATE_MIN).contains(&mins)
}

/// Should the card show now? The first time Mono is looked at on a day (not at night).
pub fn card_due(d: &Data, now: NaiveDateTime) -> bool {
    let s = &d.settings;
    s.morning_summary && s.onboarded && s.summary_seen != Some(now.date()) && now.hour() >= 5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Priority, Repeat};

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn ev(id: Id, cal: Id, title: &str, s: NaiveDateTime, mins: i64) -> Event {
        Event {
            id,
            title: title.into(),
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

    #[test]
    fn plan_and_sentence() {
        let mut d = Data::default();
        d.migrate(&Default::default());
        let cal = d.calendars[0].id;
        d.events.push(ev(1, cal, "Physics", at(16, 10, 0), 60));
        d.events.push(ev(2, cal, "Gym", at(16, 18, 0), 60));
        d.events.push(ev(3, cal, "Lecture", at(17, 9, 0), 90));
        let p = plan(&d, at(16, 8, 0), "New event");
        assert_eq!(p.day, at(16, 0, 0).date());
        assert_eq!(p.count, 2);
        assert_eq!(sentence(Lang::En, &p), "2 events · first at 10:00 — Physics");
        // Midday: only what is still ahead.
        let p = plan(&d, at(16, 12, 0), "New event");
        assert_eq!(p.count, 1);
        // Late evening, nothing left: tomorrow.
        let p = plan(&d, at(16, 20, 0), "New event");
        assert!(p.tomorrow);
        assert_eq!(p.items[0].title, "Lecture");
        // A free day.
        let p = plan(&d, at(20, 8, 0), "New event");
        assert_eq!(sentence(Lang::En, &p), tr(Lang::En).free_day);
    }

    #[test]
    fn when_it_is_due() {
        let mut d = Data::default();
        assert!(!notification_due(&d, at(16, 8, 0)), "not before setup is done");
        d.settings.onboarded = true;
        assert!(!notification_due(&d, at(16, 7, 59)));
        assert!(notification_due(&d, at(16, 8, 0)));
        assert!(!notification_due(&d, at(16, 10, 30)), "not hours late");
        d.settings.summary_sent = Some(at(16, 0, 0).date());
        assert!(!notification_due(&d, at(16, 8, 5)), "once a day");
        assert!(card_due(&d, at(16, 9, 0)));
        assert!(!card_due(&d, at(16, 3, 0)), "not at night");
        d.settings.summary_seen = Some(at(16, 0, 0).date());
        assert!(!card_due(&d, at(16, 9, 0)));
        d.settings.morning_summary = false;
        assert!(!card_due(&d, at(17, 9, 0)));
    }
}
