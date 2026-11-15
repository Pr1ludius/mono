//! Day / Week time grid.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use dioxus::html::geometry::PixelsVector2D;
use dioxus::html::ScrollBehavior;
use dioxus::prelude::*;

use crate::cal::{self, all_day_on, layout_day, occurrences, Placed};
use crate::i18n::{fmt_dt_time, fmt_hour, wd_short};
use crate::model::{minutes_of, Category, Event, View};
use crate::state::{use_app, DragKind, Preview, HOUR_H};

#[component]
pub fn TimeGrid(seq: u64, anim: String) -> Element {
    let app = use_app();
    let days = app.visible_days();
    let n = days.len().max(1);
    let lang = app.lang();
    let h24 = app.h24();
    let today = app.today();
    let now = *app.now.read();
    let view = app.ui.read().view;
    let t = app.t();
    let show_wk = app.data.read().settings.show_week_numbers;

    let (from, to) = (days[0], days[n - 1] + Duration::days(1));
    let occs = {
        let data = app.data.read();
        occurrences(&data, from, to)
    };
    let has_all_day = occs.iter().any(|o| o.all_day);
    // ISO weeks run Monday–Sunday; with Sunday-first weeks use the row's Monday.
    let wk = cal::iso_week(if n == 7 && !app.monday() { days[1] } else { days[0] });
    // Highlight the days an all-day event would cover while it's dragged in the all-day row.
    let ad_drop = use_memo(move || {
        let drag = app.drag.read();
        let d = drag.as_ref().filter(|d| d.active)?;
        let DragKind::DayMove { start, end, month: false, .. } = &d.kind else { return None };
        let span = ((*end - Duration::seconds(1)).date() - start.date()).num_days().max(0);
        match app.preview(d) {
            Some(Preview::Day { date }) => Some((date, date + Duration::days(span))),
            _ => None,
        }
    });
    let ad_drop = ad_drop();

    // Scroll to a sensible hour on first mount.
    let mut scrolled = use_signal(|| false);

    let cols = format!("repeat({n}, minmax(0, 1fr))");

    rsx! {
        div { class: "tg-wrap view-{view:?}",
        div { class: "tg view-{view:?}",
            // ---- header row ----
            div { class: "tg-head",
                div { class: "tg-gutter-head",
                    if show_wk { span { class: "wk-badge", "{t.wk}{wk}" } }
                }
                {rsx! {
                    div { class: "tg-head-days {anim}", key: "h{seq}", style: "grid-template-columns: {cols};",
                        for d in days.iter().copied() {
                            DayHeader { key: "{d}", date: d, today: d == today, single: n == 1, lang_ru: lang == crate::model::Lang::Ru }
                        }
                    }
                }}
            }
            // ---- all-day row ----
            if has_all_day {
                div { class: "tg-allday",
                    div { class: "tg-gutter-head ad-label", "{t.all_day}" }
                    {rsx! {
                    div { class: "tg-allday-days {anim}", key: "a{seq}", style: "grid-template-columns: {cols};",
                        for (i, d) in days.iter().copied().enumerate() {
                            div {
                                key: "{d}",
                                class: "ad-cell",
                                class: if ad_drop.map(|(a, b)| d >= a && d <= b).unwrap_or(false) { "drop" },
                                ondoubleclick: move |_| {
                                    let s = cal::midnight(d);
                                    app.create_event(s, s + Duration::days(1), true);
                                },
                                for o in all_day_on(&occs, d) {
                                    AllDayChip { key: "{o.id}-{o.date}", id: o.id, date: o.date, day: d, start: o.start, end: o.end, first: i == 0 }
                                }
                            }
                        }
                    }
                    }}
                }
            }
            // ---- scrolling body ----
            div {
                class: "tg-scroll",
                onmounted: move |e: MountedEvent| {
                    let el = e.data();
                    let mut g = app.geom;
                    g.write().scroller = Some(el.clone());
                    if !*scrolled.peek() {
                        scrolled.set(true);
                        let now_min = minutes_of(*app.now.peek()) as f64;
                        let target = ((now_min / 60.0 - 2.5).clamp(0.0, 14.0) * HOUR_H).max(7.0 * HOUR_H * 0.0);
                        let y = if (7.0 * 60.0..21.0 * 60.0).contains(&now_min) { target } else { 7.5 * HOUR_H };
                        spawn(async move {
                            let _ = el.scroll(PixelsVector2D::new(0.0, y), ScrollBehavior::Instant).await;
                        });
                    }
                },
                div { class: "tg-body", style: "height: {24.0 * HOUR_H}px;",
                    div { class: "tg-gutter",
                        for h in 1..24u32 {
                            div { class: "hour-label", style: "top: {h as f64 * HOUR_H}px;", "{fmt_hour(h, h24)}" }
                        }
                        if days.contains(&today) {
                            div { class: "now-label", style: "top: {minutes_of(now) as f64 / 60.0 * HOUR_H}px;",
                                "{fmt_dt_time(now, h24)}"
                            }
                        }
                    }
                    {rsx! {
                    div {
                        class: "tg-days {anim}",
                        key: "d{seq}",
                        style: "grid-template-columns: {cols};",
                        onmounted: move |e: MountedEvent| {
                            let mut g = app.geom;
                            g.write().grid = Some(e.data());
                        },
                        for d in days.iter().copied() {
                            DayColumn {
                                key: "{d}",
                                date: d,
                                placed: layout_day(&occs, d),
                                is_today: d == today,
                                now_min: if d == today { minutes_of(now) } else { -1 },
                                weekend: matches!(d.weekday(), Weekday::Sat | Weekday::Sun),
                            }
                        }
                        DragGhost { days: days.clone() }
                    }
                    }}
                }
            }
        }
        if view == View::Day {
            DayAgenda { key: "{days[0]}", date: days[0], anim: anim.clone() }
        }
        }
    }
}

/// Right-hand agenda for the Day view.
#[component]
fn DayAgenda(date: NaiveDate, anim: String) -> Element {
    let app = use_app();
    let lang = app.lang();
    let h24 = app.h24();
    let t = app.t();
    let today = app.today();
    let now = *app.now.read();
    let data = app.data.read();
    let occs = occurrences(&data, date, date + Duration::days(1));
    let items: Vec<(cal::Occ, Event)> = occs.into_iter().filter_map(|o| data.event(o.id).cloned().map(|e| (o, e))).collect();
    let tasks: Vec<crate::model::Task> = data.tasks.iter().filter(|t| t.due == Some(date)).cloned().collect();
    drop(data);
    let total: i64 = items.iter().filter(|(o, _)| !o.all_day).map(|(o, _)| (o.end.min(cal::midnight(date) + Duration::days(1)) - o.start.max(cal::midnight(date))).num_minutes()).sum();
    let rel = crate::i18n::fmt_relative_day(lang, date, today);
    rsx! {
        aside { class: "agenda {anim}",
            div { class: "ag-date",
                div { class: "ag-num", "{date.day()}" }
                div { class: "ag-meta",
                    div { class: "ag-wd", "{crate::i18n::wd_full(lang, date.weekday())}" }
                    div { class: "ag-rel", "{rel}" }
                }
            }
            div { class: "ag-stats",
                span { b { "{items.len()}" } " {crate::i18n::events_word(lang, items.len())}" }
                if total > 0 { span { b { "{crate::i18n::fmt_duration(lang, total)}" } " " if lang == crate::model::Lang::Ru { "занято" } else { "booked" } } }
            }
            if items.is_empty() {
                div { class: "ag-empty", "{t.free_day}" }
            }
            div { class: "ag-list",
                for (o, e) in items {
                    {
                        let id = o.id;
                        let od = o.date;
                        let past = o.end < now;
                        let when = if o.all_day { t.all_day.to_string() } else { format!("{} – {}", fmt_dt_time(o.start, h24), fmt_dt_time(o.end, h24)) };
                        let title = if e.title.trim().is_empty() { t.new_event.to_string() } else { e.title.clone() };
                        rsx! {
                            button {
                                key: "{id}-{od}",
                                class: if past { "ag-item past" } else { "ag-item" },
                                onclick: move |_| app.select(id, od),
                                span { class: "swatch {e.category.class()}" }
                                span { class: "ag-text",
                                    span { class: "ag-title", "{title}" }
                                    span { class: "ag-when", "{when}" }
                                    if !e.location.is_empty() { span { class: "ag-when", "{e.location}" } }
                                }
                            }
                        }
                    }
                }
            }
            if !tasks.is_empty() {
                div { class: "ag-sec", "{t.tasks}" }
                for task in tasks {
                    {
                        let tid = task.id;
                        rsx! {
                            div { key: "{tid}", class: if task.done { "ag-task done" } else { "ag-task" },
                                button {
                                    class: if task.done { "check on" } else { "check" },
                                    onclick: move |_| app.toggle_task(tid),
                                    svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
                                }
                                span { "{task.title}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn DayHeader(date: NaiveDate, today: bool, single: bool, lang_ru: bool) -> Element {
    let app = use_app();
    let lang = if lang_ru { crate::model::Lang::Ru } else { crate::model::Lang::En };
    let cls = if today { "tg-hd today" } else { "tg-hd" };
    let wknd = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
    rsx! {
        div {
            class: "{cls}",
            class: if wknd { "weekend" },
            onclick: move |_| if !single { app.go(date, View::Day) },
            span { class: "wd", "{wd_short(lang, date.weekday())}" }
            span { class: "num", "{date.day()}" }
        }
    }
}

#[component]
fn DayColumn(date: NaiveDate, placed: Vec<Placed>, is_today: bool, now_min: i64, weekend: bool) -> Element {
    let app = use_app();
    let data = app.data.read();
    let blocks: Vec<(Placed, Event)> = placed
        .into_iter()
        .filter_map(|p| data.event(p.occ.id).cloned().map(|e| (p, e)))
        .collect();
    let done_tasks: Vec<bool> = blocks
        .iter()
        .map(|(_, e)| e.task.and_then(|t| data.task(t)).map(|t| t.done).unwrap_or(false))
        .collect();
    drop(data);
    let cls = format!(
        "tg-col{}{}",
        if is_today { " today" } else { "" },
        if weekend { " weekend" } else { "" }
    );
    rsx! {
        div {
            class: "{cls}",
            onpointerdown: move |e: PointerEvent| {
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                let p = e.client_coordinates();
                app.begin_drag(DragKind::Create { day: date }, (p.x, p.y));
            },
            div { class: "work-hours" }
            for ((p, ev), done) in blocks.into_iter().zip(done_tasks) {
                EventBlock { key: "{p.occ.id}-{p.occ.date}", placed: p, ev, done }
            }
            if now_min >= 0 {
                div { class: "now-line", style: "top: {now_min as f64 / 60.0 * HOUR_H}px;",
                    div { class: "now-dot" }
                }
            }
        }
    }
}

#[component]
fn EventBlock(placed: Placed, ev: Event, done: bool) -> Element {
    let app = use_app();
    let h24 = app.h24();
    let sel = app.ui.read().sel;
    let selected = sel.map(|s| s.id == ev.id && s.date == placed.occ.date).unwrap_or(false);
    let (ev_id, occ_date) = (ev.id, placed.occ.date);
    // Memo: re-render this block only when its own "lifting" state flips, not on every pointer move.
    let lifting = use_memo(move || {
        app.drag
            .read()
            .as_ref()
            .map(|d| {
                d.active
                    && match &d.kind {
                        DragKind::Move { id, date, .. } | DragKind::Resize { id, date, .. } => *id == ev_id && *date == occ_date,
                        _ => false,
                    }
            })
            .unwrap_or(false)
    });
    let lifting = lifting();
    let now = *app.now.read();
    let past = placed.occ.end < now;

    let top = placed.top_min as f64 / 60.0 * HOUR_H;
    let height = (placed.len_min as f64 / 60.0 * HOUR_H - 2.0).max(14.0);
    let cols = placed.cols as f64;
    let col = placed.col as f64;
    let style = format!(
        "top: {top}px; height: {height}px; left: calc({col} * 100% / {cols} + 2px); width: calc(100% / {cols} - 4px);"
    );
    let short = placed.len_min < 45;
    let tiny = placed.len_min < 30;
    let title = if ev.title.trim().is_empty() { app.t().new_event.to_string() } else { ev.title.clone() };
    let time = format!("{} – {}", fmt_dt_time(placed.occ.start, h24), fmt_dt_time(placed.occ.end, h24));
    let id = ev.id;
    let date = placed.occ.date;
    let start = placed.occ.start;
    let end = placed.occ.end;
    let task = ev.task;
    let cat = ev.category.class();
    let recurring = placed.occ.recurring;
    let empty_title = ev.title.trim().is_empty();
    let cls = format!(
        "ev {cat}{}{}{}{}{}{}",
        if selected { " selected" } else { "" },
        if lifting { " lifting" } else { "" },
        if past { " past" } else { "" },
        if short { " short" } else { "" },
        if tiny { " tiny" } else { "" },
        if done { " done" } else { "" },
    );

    rsx! {
        div {
            class: "{cls}",
            style: "{style}",
            title: "{title}\n{time}",
            onpointerdown: move |e: PointerEvent| {
                e.stop_propagation();
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                let p = e.client_coordinates();
                app.begin_drag(DragKind::Move { id, date, start, end }, (p.x, p.y));
            },
            div { class: "ev-inner",
                if let Some(tid) = task {
                    button {
                        class: if done { "ev-check on" } else { "ev-check" },
                        onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                        onclick: move |e: MouseEvent| { e.stop_propagation(); app.toggle_task(tid); },
                        svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
                    }
                }
                div { class: "ev-text",
                    div { class: if empty_title { "ev-title placeholder" } else { "ev-title" },
                        "{title}"
                        if recurring { span { class: "ev-rep", "↻" } }
                    }
                    if !tiny {
                        div { class: "ev-time", "{time}" }
                    }
                    if !short && !ev.location.is_empty() {
                        div { class: "ev-loc", "{ev.location}" }
                    }
                }
            }
            if !placed.cont_after {
                div {
                    class: "ev-resize",
                    onpointerdown: move |e: PointerEvent| {
                        e.stop_propagation();
                        let p = e.client_coordinates();
                        app.begin_drag(DragKind::Resize { id, date, start, end }, (p.x, p.y));
                    },
                }
            }
        }
    }
}

#[component]
fn AllDayChip(id: crate::model::Id, date: NaiveDate, day: NaiveDate, start: chrono::NaiveDateTime, end: chrono::NaiveDateTime, first: bool) -> Element {
    let app = use_app();
    let lifting = use_memo(move || {
        app.drag
            .read()
            .as_ref()
            .map(|d| d.active && matches!(&d.kind, DragKind::DayMove { id: i, date: dd, month: false, .. } if *i == id && *dd == date))
            .unwrap_or(false)
    })();
    let data = app.data.read();
    let Some(ev) = data.event(id).cloned() else { return rsx! {} };
    drop(data);
    let sel = app.ui.read().sel;
    let selected = sel.map(|s| s.id == id && s.date == date).unwrap_or(false);
    let starts_here = start.date() == day;
    let ends_here = (end - Duration::seconds(1)).date() == day;
    let title = if ev.title.trim().is_empty() { app.t().new_event.to_string() } else { ev.title.clone() };
    let cat = ev.category.class();
    rsx! {
        div {
            class: "ad-chip {cat}",
            class: if selected { "selected" },
            class: if !starts_here { "cont-l" },
            class: if !ends_here { "cont-r" },
            class: if lifting { "lifting" },
            onpointerdown: move |e: PointerEvent| {
                e.stop_propagation();
                let p = e.client_coordinates();
                app.begin_drag(DragKind::DayMove { id, date, start, end, month: false }, (p.x, p.y));
            },
            ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
            if starts_here || first { "{title}" } else { "\u{00a0}" }
        }
    }
}

/// Translucent preview of where a drag will land.
#[component]
fn DragGhost(days: Vec<NaiveDate>) -> Element {
    let app = use_app();
    let drag = app.drag.read();
    let Some(d) = drag.as_ref() else { return rsx! {} };
    if !d.active {
        return rsx! {};
    }
    let Some(Preview::Block { start, end, .. }) = app.preview(d) else { return rsx! {} };
    let n = days.len() as f64;
    let h24 = app.h24();
    let (title, cat) = match &d.kind {
        DragKind::Move { id, .. } | DragKind::Resize { id, .. } => {
            let data = app.data.read();
            let e = data.event(*id);
            (
                e.map(|e| e.title.clone()).unwrap_or_default(),
                e.map(|e| e.category).unwrap_or_default(),
            )
        }
        DragKind::Task { title, .. } => (title.clone(), Category::Focus),
        _ => (String::new(), Category::Work),
    };
    let label = format!("{} – {}", fmt_dt_time(start, h24), fmt_dt_time(end, h24));
    let cls = cat.class();
    // Clip the block to every visible day it touches (events can cross midnight).
    let segments: Vec<(usize, f64, f64, bool)> = days
        .iter()
        .enumerate()
        .filter_map(|(col, day)| {
            let ds = cal::midnight(*day);
            let de = ds + Duration::days(1);
            let s = start.max(ds);
            let e = end.min(de);
            if e <= s {
                return None;
            }
            let top = (s - ds).num_minutes() as f64 / 60.0 * HOUR_H;
            let height = ((e - s).num_minutes() as f64 / 60.0 * HOUR_H - 2.0).max(14.0);
            Some((col, top, height, s == start))
        })
        .collect();
    drop(drag);
    rsx! {
        for (col, top, height, head) in segments {
            div {
                key: "{col}",
                class: "ev ghost {cls}",
                style: "top: {top}px; height: {height}px; left: calc({col} * 100% / {n} + 2px); width: calc(100% / {n} - 4px);",
                div { class: "ev-inner",
                    div { class: "ev-text",
                        if head && !title.is_empty() { div { class: "ev-title", "{title}" } }
                        if head { div { class: "ev-time", "{label}" } }
                    }
                }
            }
        }
    }
}
