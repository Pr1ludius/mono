//! Round 42 — a phone's quick create, as Google Calendar does it on a phone.
//!
//! A tap on an empty slot of the time grid (or "+ → New event") no longer opens the whole editor
//! over the calendar. The new event shows on the grid as a box with two round handles (the start
//! at its top-left corner, the end at its bottom-right one; the box itself moves it, to another
//! day too, all in 15-minute steps), and its editor is a compact sheet along the foot of the
//! screen: ×, Save, the title, when it is, and its calendar. No keyboard until the title is
//! tapped (then the sheet rides above it). The
//! sheet's grabber pulls it up into the whole editor (repeat, reminders, notes…), following the
//! finger; down again it folds back, and from the compact sheet it goes (as ×). Save keeps the
//! event ("Created · Undo"); ×, a swipe down or a tap elsewhere on the grid leave nothing behind
//! (state.rs: `App::quick_create`, `quick_save`, `quick_cancel`).
//!
//! Only on a phone: a touch screen 640 px wide or less ([`phone`]); a computer, a tablet and a
//! phone on its side keep the editor as it was. The gestures, the sheet's height and the grid's
//! scroll (the box stays above the sheet) are in the page (`quick_create.js`); the box's new
//! times, the sheet's state and the words in the title are decided here.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use dioxus::prelude::*;

use crate::cal;
use crate::model::{snap, Lang, Priority, Repeat};
use crate::state::App;

/// The box's times while one of its handles (or the box) is held: the sheet's line and the box
/// follow them; the event itself takes them when the finger lets go (one change, not one a step).
pub static QC_DRAG: GlobalSignal<Option<(NaiveDateTime, NaiveDateTime)>> = Signal::global(|| None);

/// A phone: a touch screen (no mouse or trackpad) 640 px wide or less. Never in the desktop apps.
pub fn phone() -> bool {
    crate::platform::touch_only() && crate::platform::viewport_width().is_some_and(|w| w <= 640.0)
}

/// What one of the box's drags makes of the event's `start`..`end`: `k` is the start handle
/// ("s"), the end handle ("e") or the box itself (anything else); `dm` how far the finger went
/// (minutes, taken in 15-minute steps); `col` the column under the finger for the box (an index
/// into `days`, the visible days). The event stays within one day and at least 15 minutes long.
pub fn drag_range(k: &str, start: NaiveDateTime, end: NaiveDateTime, dm: i64, col: i64, days: &[NaiveDate]) -> (NaiveDateTime, NaiveDateTime) {
    let q = Duration::minutes(15);
    let dm = Duration::minutes(snap(dm, 15));
    let day0 = cal::midnight(start.date());
    let day_end = day0 + Duration::days(1);
    match k {
        "s" => ((start + dm).max(day0).min(end - q), end),
        "e" => (start, (end + dm).max(start + q).min(day_end.max(end))),
        _ => {
            let day = usize::try_from(col).ok().and_then(|c| days.get(c)).copied().unwrap_or(start.date());
            let len = (end - start).clamp(q, Duration::days(1));
            let base = cal::midnight(day);
            let s = (base + (start - day0) + dm).max(base).min(base + Duration::days(1) - len);
            (s, s + len)
        }
    }
}

/// "+ → New event" on a phone: the next whole hour today when today is on screen (09:00 —
/// the working day's start — tomorrow, late at night), else the day looked at at the start of
/// the working day.
pub fn default_slot(now: NaiveDateTime, days: &[NaiveDate], anchor: NaiveDate, work_start: u32, len_min: i64) -> (NaiveDateTime, NaiveDateTime) {
    let today = now.date();
    let at = |d: NaiveDate, h: u32| d.and_time(NaiveTime::from_hms_opt(h.min(23), 0, 0).unwrap_or(NaiveTime::MIN));
    let start = if days.is_empty() || days.contains(&today) {
        let next = now.hour() + 1;
        if next < 24 { at(today, next) } else { at(today + Duration::days(1), work_start) }
    } else {
        let day = if days.contains(&anchor) { anchor } else { days[0] };
        at(day, work_start)
    };
    (start, start + Duration::minutes(len_min.max(15)))
}

/// What the title says in words, as quick add reads them ("lunch 1pm", "call tomorrow",
/// "standup every weekday", "!!").
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub repeat: Repeat,
    pub priority: Priority,
}

/// The title's words applied to the box's `start`..`end`: a time moves it (keeping its length
/// unless a range or a duration was given), a date moves it to that day at its time, a repeat
/// and an importance are taken, and the words that said so leave the title. None when the title
/// says nothing of the kind (it is kept just as typed).
pub fn words(raw: &str, start: NaiveDateTime, end: NaiveDateTime, today: NaiveDate) -> Option<Words> {
    if raw.trim().is_empty() {
        return None;
    }
    let p = crate::parse::parse_event(raw, today);
    let any = p.start.is_some() || p.end.is_some() || p.duration_min.is_some() || p.date.is_some() || p.repeat != Repeat::None || p.priority != Priority::None;
    if !any {
        return None;
    }
    let date = p.date.unwrap_or(start.date());
    let s = date.and_time(p.start.unwrap_or(start.time()));
    let len = (end - start).max(Duration::minutes(15));
    let mut e = match (p.end, p.duration_min) {
        (Some(t), _) if p.start.is_some() || date.and_time(t) > s => date.and_time(t),
        (_, Some(m)) if m > 0 => s + Duration::minutes(m as i64),
        _ => s + len,
    };
    while e <= s {
        e += Duration::days(1);
    }
    let t = p.title.trim();
    let title = if t.is_empty() { raw.trim().to_string() } else { crate::ui::palette::capitalize(t) };
    Some(Words { title, start: s, end: e, repeat: p.repeat, priority: p.priority })
}

/// The sheet's line: "Wednesday, 2 December · 10:00 – 11:00" (the year only when it isn't this
/// one's; the end's day when it ends on another).
pub fn when_line(lang: Lang, start: NaiveDateTime, end: NaiveDateTime, h24: bool, today: NaiveDate) -> String {
    use crate::i18n::{fmt_day_long, fmt_day_long_no_year, fmt_day_short, fmt_dt_time};
    let day = if start.year() == today.year() { fmt_day_long_no_year(lang, start.date()) } else { fmt_day_long(lang, start.date()) };
    let last = (end - Duration::seconds(1)).date();
    let to = if last > start.date() && end != cal::midnight(start.date()) + Duration::days(1) {
        format!("{} {}", fmt_day_short(lang, end.date()), fmt_dt_time(end, h24))
    } else {
        fmt_dt_time(end, h24)
    };
    format!("{day} · {} – {to}", fmt_dt_time(start, h24))
}

/// "+ → New event" on a phone: the compact sheet with a slot of its own ([`default_slot`]).
pub fn new_event(app: App) {
    let now = *app.now.peek();
    let days = app.visible_days();
    let (anchor, view) = {
        let u = app.ui.peek();
        (u.anchor, u.view)
    };
    let (work_start, len) = {
        let d = app.data.peek();
        (d.settings.work_hours.0 as u32, d.settings.default_minutes.max(15) as i64)
    };
    let (s, e) = default_slot(now, &days, anchor, work_start, len);
    if view.is_grid() && !days.contains(&s.date()) {
        app.go(s.date(), view);
    }
    app.quick_create(s, e);
}

#[derive(serde::Deserialize)]
struct QcMsg {
    t: String,
    #[serde(default)]
    k: String,
    #[serde(default)]
    dm: i64,
    #[serde(default)]
    col: i64,
    #[serde(default)]
    fin: bool,
    #[serde(default)]
    v: String,
}

fn on_msg(app: App, m: QcMsg) {
    let (quick, sel) = {
        let u = app.ui.peek();
        (u.quick, u.sel)
    };
    let Some(sel) = sel.filter(|_| quick) else {
        if QC_DRAG.peek().is_some() {
            *QC_DRAG.write() = None;
        }
        return;
    };
    match m.t.as_str() {
        // The box: a handle or the box itself, held (fin: let go).
        "b" => {
            let Some(ev) = app.data.peek().event(sel.id).cloned() else { return };
            let days = app.visible_days();
            let (s, e) = drag_range(&m.k, ev.start, ev.end, m.dm, m.col, &days);
            if m.fin {
                if QC_DRAG.peek().is_some() {
                    *QC_DRAG.write() = None;
                }
                if (s, e) != (ev.start, ev.end) {
                    app.edit(|d| {
                        if let Some(x) = d.event_mut(sel.id) {
                            x.start = s;
                            x.end = e;
                        }
                    });
                    if s.date() != sel.date {
                        app.with_ui(|u| u.sel = Some(crate::state::Sel { id: sel.id, date: s.date() }));
                    }
                }
            } else if *QC_DRAG.peek() != Some((s, e)) {
                *QC_DRAG.write() = Some((s, e));
            }
        }
        // The sheet, let go after a pull on its grabber.
        "sheet" => match m.v.as_str() {
            "full" => {
                if !app.ui.peek().quick_full {
                    app.with_ui(|u| u.quick_full = true);
                }
            }
            "compact" => {
                if app.ui.peek().quick_full {
                    app.with_ui(|u| u.quick_full = false);
                }
            }
            "dismiss" => app.quick_cancel(),
            _ => {}
        },
        _ => {}
    }
}

const QC_JS: &str = include_str!("quick_create.js");

/// Installs `quick_create.js` (once, from the app's root). In a browser only: the desktop apps
/// have no phone.
pub fn use_quick_create(app: App) {
    #[cfg(target_arch = "wasm32")]
    use_hook(move || {
        // (Only where a finger is all there is: a computer's browser never runs it.)
        if !crate::platform::touch_only() {
            return;
        }
        spawn(async move {
            let mut ev = document::eval(QC_JS);
            while let Ok(m) = ev.recv::<QcMsg>().await {
                on_msg(app, m);
            }
        });
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    fn days() -> Vec<NaiveDate> {
        (0..4).map(|i| NaiveDate::from_ymd_opt(2026, 12, 2).unwrap() + Duration::days(i)).collect()
    }

    #[test]
    fn handles_move_the_start_or_the_end_in_quarter_hours() {
        let (s, e) = (dt(2, 10, 0), dt(2, 11, 0));
        // The start handle: up half an hour, down; never past the end less 15 minutes.
        assert_eq!(drag_range("s", s, e, -30, 0, &days()), (dt(2, 9, 30), e));
        assert_eq!(drag_range("s", s, e, 22, 0, &days()), (dt(2, 10, 15), e));
        assert_eq!(drag_range("s", s, e, 300, 0, &days()), (dt(2, 10, 45), e));
        // Not before midnight.
        assert_eq!(drag_range("s", s, e, -900, 0, &days()), (dt(2, 0, 0), e));
        // The end handle: longer, shorter, at least 15 minutes, not past the day's end.
        assert_eq!(drag_range("e", s, e, 45, 0, &days()), (s, dt(2, 11, 45)));
        assert_eq!(drag_range("e", s, e, -120, 0, &days()), (s, dt(2, 10, 15)));
        assert_eq!(drag_range("e", s, e, 24 * 60, 0, &days()), (s, dt(3, 0, 0)));
        // A small wobble is no step.
        assert_eq!(drag_range("e", s, e, 7, 0, &days()), (s, e));
    }

    #[test]
    fn the_box_moves_within_a_day_and_to_another_column() {
        let (s, e) = (dt(2, 10, 0), dt(2, 11, 0));
        assert_eq!(drag_range("m", s, e, 90, 0, &days()), (dt(2, 11, 30), dt(2, 12, 30)));
        // Another column: the same time on that day, the drag's minutes too.
        assert_eq!(drag_range("m", s, e, 0, 2, &days()), (dt(4, 10, 0), dt(4, 11, 0)));
        assert_eq!(drag_range("m", s, e, -60, 3, &days()), (dt(5, 9, 0), dt(5, 10, 0)));
        // It stops at the day's edges, keeping its length.
        assert_eq!(drag_range("m", s, e, -24 * 60, 0, &days()), (dt(2, 0, 0), dt(2, 1, 0)));
        assert_eq!(drag_range("m", s, e, 24 * 60, 1, &days()), (dt(3, 23, 0), dt(4, 0, 0)));
        // A column that isn't there: the day it was on.
        assert_eq!(drag_range("m", s, e, 0, 9, &days()), (s, e));
        assert_eq!(drag_range("m", s, e, 0, -1, &days()), (s, e));
    }

    #[test]
    fn plus_new_event_takes_the_next_whole_hour_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let ds = days();
        assert_eq!(default_slot(dt(2, 14, 20), &ds, today, 9, 60), (dt(2, 15, 0), dt(2, 16, 0)));
        assert_eq!(default_slot(dt(2, 14, 0), &ds, today, 9, 30), (dt(2, 15, 0), dt(2, 15, 30)));
        // Late at night: tomorrow when the working day starts.
        assert_eq!(default_slot(dt(2, 23, 40), &ds, today, 9, 60), (dt(3, 9, 0), dt(3, 10, 0)));
        // Today isn't on screen: the day looked at (or the first one shown), at 9.
        let later: Vec<NaiveDate> = (10..14).map(|d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap()).collect();
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(default_slot(dt(2, 14, 20), &later, anchor, 9, 60), (dt(11, 9, 0), dt(11, 10, 0)));
        assert_eq!(default_slot(dt(2, 14, 20), &later, today, 8, 45), (dt(10, 8, 0), dt(10, 8, 45)));
    }

    #[test]
    fn words_in_the_title_move_the_new_event() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let (s, e) = (dt(2, 10, 0), dt(2, 11, 0));
        // Nothing said: the title stays as typed.
        assert_eq!(words("Call mom", s, e, today), None);
        assert_eq!(words("   ", s, e, today), None);
        // A time: the box goes there, an hour long as it was.
        let w = words("lunch 1pm", s, e, today).unwrap();
        assert_eq!((w.title.as_str(), w.start, w.end), ("Lunch", dt(2, 13, 0), dt(2, 14, 0)));
        // A range keeps its own end.
        let w = words("Review 14:00-15:30", s, e, today).unwrap();
        assert_eq!((w.start, w.end), (dt(2, 14, 0), dt(2, 15, 30)));
        // A day only: that day, at the box's time.
        let w = words("Dentist tomorrow", s, e, today).unwrap();
        assert_eq!((w.title.as_str(), w.start, w.end), ("Dentist", dt(3, 10, 0), dt(3, 11, 0)));
        // A repeat.
        let w = words("Standup every day", s, e, today).unwrap();
        assert_eq!((w.title.as_str(), w.repeat, w.start), ("Standup", Repeat::Daily, s));
    }

    #[test]
    fn the_sheets_line_says_the_day_and_the_times() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        assert_eq!(when_line(Lang::En, dt(2, 10, 0), dt(2, 11, 0), true, today), "Wednesday, 2 December · 10:00 – 11:00");
        assert_eq!(when_line(Lang::En, dt(2, 10, 0), dt(2, 11, 30), false, today), "Wednesday, 2 December · 10am – 11:30am");
        assert_eq!(when_line(Lang::De, dt(2, 10, 0), dt(2, 11, 0), true, today), "Mittwoch, 2. Dezember · 10:00 – 11:00");
        // Up to midnight is still that day.
        assert_eq!(when_line(Lang::En, dt(2, 23, 0), dt(3, 0, 0), true, today), "Wednesday, 2 December · 23:00 – 00:00");
        // Another year says which.
        let next_year = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap().and_hms_opt(9, 0, 0).unwrap();
        assert!(when_line(Lang::En, next_year, next_year + Duration::hours(1), true, today).starts_with("Monday, 4 January 2027 · "));
    }
}
