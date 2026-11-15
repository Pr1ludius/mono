//! Month grid.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use dioxus::prelude::*;

use crate::cal::{self, iso_week, occurrences, on_day, weekdays, Occ};
use crate::i18n::{fmt_dt_time, wd_short};
use crate::model::{Event, View};
use crate::state::{use_app, DragKind, Preview};

const MAX_CHIPS: usize = 3;

#[component]
pub fn MonthView(anim: String) -> Element {
    let app = use_app();
    let days = app.visible_days();
    if days.len() < 42 {
        return rsx! {};
    }
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let anchor = app.ui.read().anchor;
    let show_wk = app.data.read().settings.show_week_numbers;
    let occs = {
        let data = app.data.read();
        occurrences(&data, days[0], days[41] + Duration::days(1))
    };
    // Current drop target, if any (memoised so pointer moves inside one cell don't re-render the grid).
    let drop_date = use_memo(move || {
        let drag = app.drag.read();
        drag.as_ref()
            .filter(|d| d.active)
            .and_then(|d| match app.preview(d) {
                Some(Preview::Day { date }) => Some(date),
                _ => None,
            })
    });
    let drop_date = drop_date();
    let wk_cls = if show_wk { "mv with-wk" } else { "mv" };

    rsx! {
        div { class: "{wk_cls}",
            div { class: "mv-head",
                if show_wk { div { class: "mv-wk-head" } }
                for wd in weekdays(monday) {
                    div {
                        class: if matches!(wd, Weekday::Sat | Weekday::Sun) { "mv-wd weekend" } else { "mv-wd" },
                        "{wd_short(lang, wd)}"
                    }
                }
            }
            div { class: "mv-body",
                if show_wk {
                    div { class: "mv-wk-col",
                        for r in 0..6 {
                            div { class: "mv-wk", {iso_week(days[r * 7 + if monday { 0 } else { 1 }]).to_string()} }
                        }
                    }
                }
                div {
                    class: "mv-grid {anim}",
                    onmounted: move |e: MountedEvent| {
                        let mut g = app.geom;
                        g.write().month = Some(e.data());
                    },
                    for d in days.iter().copied() {
                        MonthCell {
                            key: "{d}",
                            date: d,
                            occs: on_day(&occs, d),
                            other: d.month() != anchor.month(),
                            today: d == today,
                            is_drop: drop_date == Some(d),
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn MonthCell(date: NaiveDate, occs: Vec<Occ>, other: bool, today: bool, is_drop: bool) -> Element {
    let app = use_app();
    let h24 = app.h24();
    let data = app.data.read();
    let items: Vec<(Occ, Event)> = occs
        .iter()
        .filter_map(|o| data.event(o.id).cloned().map(|e| (o.clone(), e)))
        .collect();
    drop(data);
    let total = items.len();
    let shown: Vec<(Occ, Event)> = items.into_iter().take(if total > MAX_CHIPS + 1 { MAX_CHIPS } else { MAX_CHIPS + 1 }).collect();
    let hidden = total - shown.len();
    let sel = app.ui.read().sel;
    let wknd = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
    let more = app.t().more;
    let new_event = app.t().new_event;
    let num = if date.day() == 1 {
        format!("{} {}", date.day(), crate::i18n::month_short(app.lang(), date.month()))
    } else {
        date.day().to_string()
    };

    rsx! {
        div {
            class: "mv-cell",
            class: if other { "other" },
            class: if today { "today" },
            class: if wknd { "weekend" },
            class: if is_drop { "drop" },
            ondoubleclick: move |_| {
                let len = app.data.peek().settings.default_minutes.max(15) as i64;
                let s = cal::midnight(date) + Duration::hours(9);
                app.create_event(s, s + Duration::minutes(len), false);
            },
            onclick: move |_| {
                if app.ui.peek().sel.is_some() { app.deselect(); }
            },
            div { class: "mv-num-row",
                span {
                    class: "mv-num",
                    onclick: move |e: MouseEvent| { e.stop_propagation(); app.go(date, View::Day); },
                    "{num}"
                }
            }
            div { class: "mv-chips",
                for (o, ev) in shown {
                    {
                        let id = o.id;
                        let odate = o.date;
                        let (s, e) = (o.start, o.end);
                        let selected = sel.map(|x| x.id == id && x.date == odate).unwrap_or(false);
                        let title = if ev.title.trim().is_empty() { new_event.to_string() } else { ev.title.clone() };
                        let cat = ev.category.class();
                        let cont = o.all_day && o.start.date() != date;
                        rsx! {
                            div {
                                key: "{id}-{odate}",
                                class: if o.all_day { "mv-chip allday {cat}" } else { "mv-chip timed {cat}" },
                                class: if selected { "selected" },
                                class: if cont { "cont-l" },
                                title: if o.all_day { title.clone() } else { format!("{} {}", fmt_dt_time(s, h24), title) },
                                onpointerdown: move |e2: PointerEvent| {
                                    e2.stop_propagation();
                                    let p = e2.client_coordinates();
                                    app.begin_drag(DragKind::DayMove { id, date: odate, start: s, end: e, month: true }, (p.x, p.y));
                                },
                                onclick: move |e2: MouseEvent| e2.stop_propagation(),
                                ondoubleclick: move |e2: MouseEvent| e2.stop_propagation(),
                                if !o.all_day {
                                    span { class: "dot" }
                                    span { class: "t", "{fmt_dt_time(s, h24)}" }
                                }
                                span { class: "n", "{title}" }
                            }
                        }
                    }
                }
                if hidden > 0 {
                    div {
                        class: "mv-more",
                        onclick: move |e: MouseEvent| { e.stop_propagation(); app.go(date, View::Day); },
                        "+{hidden} {more}"
                    }
                }
            }
        }
    }
}
