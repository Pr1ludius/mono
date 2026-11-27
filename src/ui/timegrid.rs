//! Day / Week time grid.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use dioxus::html::geometry::PixelsVector2D;
use dioxus::html::ScrollBehavior;
use dioxus::prelude::*;

use crate::cal::{self, all_day_on, layout_day, occurrences, Placed};
use crate::i18n::{fmt_dt_time, fmt_hour, wd_short};
use crate::model::{minutes_of, Category, Event, View};
use crate::state::{hour_h, use_app, DragKind, Preview};
use crate::ui::icons::{Icon, I};

#[component]
pub fn TimeGrid(seq: u64, anim: String) -> Element {
    let app = use_app();
    // Subscribe to the hour height (density) and bring hour_h() up to date first.
    let _ = (app.hour)();
    let days = app.visible_days();
    let n = days.len().max(1);
    let lang = app.lang();
    let h24 = app.h24();
    // Second time zone beside the hours (offset in minutes from our clock).
    let second: Option<i64> = app.data.read().settings.second_tz.as_deref().and_then(crate::platform::offset_from_clock);
    // Labels above the two hour columns: ("MSK", "Moscow · UTC+3") for theirs and ours.
    let zone_heads = second.and(app.data.read().settings.second_tz.clone()).map(|z| {
        let mine = app.data.read().settings.time_zone.clone().or_else(crate::platform::system_time_zone).unwrap_or_default();
        let head = |z: &str| (crate::platform::zone_abbr(z), format!("{} · {}", crate::ui::settings::city_of(z), crate::platform::utc_offset(z)));
        (head(&z), head(&mine))
    });
    let today = app.today();
    // (The clock itself is read only by the small "now" parts below, so the whole grid
    // isn't redrawn every minute.)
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
    // Moon phases on these days: (day → phase, "Full moon · 15:53").
    let moons = {
        let d = app.data.read();
        let h24 = d.settings.use_24h;
        let code = d.settings.lang.code();
        days.first()
            .map(|f| cal::moon_marks(&d, *f, *days.last().unwrap_or(f) + Duration::days(1)))
            .unwrap_or_default()
            .into_iter()
            .map(|(day, p, at)| (day, p, format!("{} · {}", crate::moon::name(p, code), fmt_dt_time(at, h24))))
            .collect::<Vec<_>>()
    };
    let moon_of = |d: NaiveDate| moons.iter().find(|m| m.0 == d).map(|m| (m.1, m.2.clone()));

    rsx! {
        div { class: "tg-wrap view-{view:?}",
        div { class: "tg view-{view:?}",
            // ---- header row ----
            div { class: "tg-head",
                div { class: "tg-gutter-head",
                    if show_wk { span { class: "wk-badge", "{t.wk}{wk}" } }
                    // Which zone each column of hours is in (the second one on the left).
                    if let Some((theirs, ours)) = zone_heads.clone() {
                        div { class: "tz-heads",
                            span { class: "tz-h second", title: "{theirs.1}", "{theirs.0}" }
                            span { class: "tz-h", title: "{ours.1}", "{ours.0}" }
                        }
                    }
                }
                {rsx! {
                    div { class: "tg-head-days {anim}", key: "h{seq}", style: "grid-template-columns: {cols};",
                        for d in days.iter().copied() {
                            DayHeader { key: "{d}", date: d, today: d == today, single: n == 1, lang, moon: moon_of(d) }
                        }
                    }
                }}
            }
            // ---- all-day row ----
            if has_all_day {
                div { class: "tg-allday",
                    // (Round 19: never broken at its hyphen, "ALL-" over "DAY" in a phone's narrow gutter.)
                    div { class: "tg-gutter-head ad-label", {t.all_day.replace('-', "\u{2011}")} }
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
            // Nothing in the visible days: a quiet nudge instead of a blank grid.
            if occs.is_empty() && app.drag.read().is_none() {
                div { class: "tg-hint",
                    span { class: "tg-hint-title", "{t.free_day}" }
                    span { class: "tg-hint-text", "{t.tap(t.empty_day_hint, t.empty_day_hint_tap)}" }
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
                        // Open around now during working hours, else at their start.
                        let (ws, we) = app.data.peek().settings.work_hours;
                        let target = (now_min / 60.0 - 2.5).clamp(0.0, 14.0) * hour_h();
                        let y = if ((ws as f64 * 60.0)..(we as f64 * 60.0)).contains(&now_min) { target } else { (ws as f64 - 0.5).max(0.0) * hour_h() };
                        spawn(async move {
                            let _ = el.scroll(PixelsVector2D::new(0.0, y), ScrollBehavior::Instant).await;
                        });
                    }
                },
                div { class: "tg-body", style: "height: {24.0 * hour_h()}px;",
                    div { class: if second.is_some() { "tg-gutter two" } else { "tg-gutter" },
                        HourLabels { h24, second, show_now: days.contains(&today) }
                        if days.contains(&today) {
                            NowLabel {}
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
                                show_now: days.contains(&today),
                                weekend: matches!(d.weekday(), Weekday::Sat | Weekday::Sun),
                            }
                        }
                        DragGhost { days: days.clone() }
                        // Round 42 — a phone's new event, not saved yet.
                        QcBox { days: days.clone() }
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
    let found = cal::events_by_id(&data, occs.iter().map(|o| o.id));
    let items: Vec<(cal::Occ, Event)> = occs.into_iter().filter_map(|o| found.get(&o.id).map(|e| (o, (*e).clone()))).collect();
    drop(found);
    // Tasks due that day — only with the to-do list turned on.
    let tasks: Vec<crate::model::Task> =
        data.tasks.iter().filter(|t| data.settings.tasks_enabled && t.due == Some(date)).cloned().collect();
    drop(data);
    let total: i64 = items.iter().filter(|(o, _)| !o.all_day).map(|(o, _)| (o.end.min(cal::midnight(date) + Duration::days(1)) - o.start.max(cal::midnight(date))).num_minutes()).sum();
    // The weekday is right above: a few days ahead, say how far instead of repeating it.
    let ahead = (date - today).num_days();
    let rel = if (2..=6).contains(&ahead) { crate::i18n::fmt_in_days(lang, ahead) } else { crate::i18n::fmt_relative_day(lang, date, today) };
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
                if total > 0 { span { b { "{crate::i18n::fmt_duration(lang, total)}" } " {t.booked}" } }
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
                        let (ccls, cic) = { let d = app.data.peek(); (d.cal_class(e.calendar), d.cal_icon(e.calendar)) };
                        rsx! {
                            button {
                                key: "{id}-{od}",
                                class: if past { "ag-item past" } else { "ag-item" },
                                "data-ev": "{id}",
                                "data-occ": "{od}",
                                onclick: move |_| app.select(id, od),
                                span { class: "swatch {ccls}", crate::ui::icons::Icon { i: crate::ui::icons::cal_icon(cic), size: 11.0 } }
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
fn DayHeader(date: NaiveDate, today: bool, single: bool, lang: crate::model::Lang, moon: Option<(crate::moon::Phase, String)>) -> Element {
    let app = use_app();
    let cls = if today { "tg-hd today" } else { "tg-hd" };
    let wknd = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
    // In a wider view the header opens that day; in the day view it goes back to where you were.
    let back = app.ui.read().last_wide;
    let back_name = crate::i18n::view_name(lang, back, app.data.read().settings.days_count);
    let tip = if single { app.t().back_to.replace("{v}", &back_name) } else { app.t().open_day.to_string() };
    rsx! {
        div {
            class: "{cls}",
            class: if wknd { "weekend" },
            class: if single { "back" },
            title: "{tip}",
            onclick: move |_| if single { app.back_to_wide(date) } else { app.go(date, View::Day) },
            if single {
                span { class: "hd-back", Icon { i: I::ChevronLeft, size: 12.0 } "{back_name}" }
            }
            span { class: "wd", "{wd_short(lang, date.weekday())}" }
            span { class: "num", "{date.day()}" }
            if let Some((p, tip)) = moon {
                span { class: "hd-moon", title: "{tip}", crate::ui::icons::MoonIcon { phase: p, size: 12.0 } }
            }
        }
    }
}

#[component]
fn DayColumn(date: NaiveDate, placed: Vec<Placed>, is_today: bool, show_now: bool, weekend: bool) -> Element {
    let app = use_app();
    let data = app.data.read();
    // (Round 15 perf: the day's events found in one pass.)
    let found = cal::events_by_id(&data, placed.iter().map(|p| p.occ.id));
    let blocks: Vec<(Placed, Event)> = placed
        .into_iter()
        .filter_map(|p| found.get(&p.occ.id).map(|e| (p, (*e).clone())))
        .collect();
    drop(found);
    let done_tasks: Vec<bool> = blocks
        .iter()
        .map(|(_, e)| e.task.filter(|_| data.settings.tasks_enabled).and_then(|t| data.task(t)).map(|t| t.done).unwrap_or(false))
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
                app.begin_drag_by(DragKind::Create { day: date }, (p.x, p.y), e.data().pointer_type() == "touch");
            },
            div { class: "work-hours" }
            if is_today {
                PastShade {}
            }
            for ((p, ev), done) in blocks.into_iter().zip(done_tasks) {
                EventBlock { key: "{p.occ.id}-{p.occ.date}", placed: p, ev, done }
            }
            if show_now {
                NowLine { is_today }
            }
        }
    }
}

/// The part of today that is already behind (only this follows the clock).
#[component]
fn PastShade() -> Element {
    let app = use_app();
    let _ = (app.hour)();
    let m = minutes_of(*app.now.read());
    rsx! { div { class: "past-shade", style: "height: {m as f64 / 60.0 * hour_h()}px;" } }
}

/// The red "now" line (faint in the other days of the week).
#[component]
fn NowLine(is_today: bool) -> Element {
    let app = use_app();
    let _ = (app.hour)();
    let m = minutes_of(*app.now.read());
    rsx! {
        div { class: if is_today { "now-line" } else { "now-line faint" }, style: "top: {m as f64 / 60.0 * hour_h()}px;",
            // Keyed by the minute: its three-beat ring plays again each minute.
            if is_today { div { key: "{m}", class: "now-dot" } }
        }
    }
}

/// How close (in px) the "now" pill may come to an hour label before that label gives way:
/// half the pill (about 17 px tall) plus half the label (about 13 px).
const NOW_CLEARANCE: f64 = 16.0;

/// The hour label that the "now" pill at `now_min` (minutes after midnight) would cover, with
/// hours `hour_px` tall (the density setting changes that). None when it covers none.
fn hour_under_now(now_min: i64, hour_px: f64) -> Option<u32> {
    let h = ((now_min as f64) / 60.0).round() as i64;
    let gap = (now_min - h * 60).abs() as f64 / 60.0 * hour_px;
    ((1..24).contains(&h) && gap < NOW_CLEARANCE).then_some(h as u32)
}

/// The hours in the gutter (and the same moments in the second time zone). The one that
/// today's "now" pill would sit on fades out meanwhile; only that choice follows the clock.
#[component]
fn HourLabels(h24: bool, second: Option<i64>, show_now: bool) -> Element {
    let app = use_app();
    let _ = (app.hour)();
    let under = use_memo(move || {
        let _ = (app.hour)();
        hour_under_now(minutes_of(*app.now.read()), hour_h())
    });
    let under = if show_now { under() } else { None };
    rsx! {
        for h in 1..24u32 {
            div {
                class: if under == Some(h) { "hour-label near-now" } else { "hour-label" },
                style: "top: {h as f64 * hour_h()}px;",
                "{fmt_hour(h, h24)}"
            }
            // The same moment in the second time zone (the pill doesn't reach these).
            if let Some(off) = second {
                div { class: "hour-label second", style: "top: {h as f64 * hour_h()}px;",
                    "{crate::i18n::fmt_hm(h as i64 * 60 + off, h24)}"
                }
            }
        }
    }
}

/// The current time in the hour gutter.
#[component]
fn NowLabel() -> Element {
    let app = use_app();
    let _ = (app.hour)();
    let now = *app.now.read();
    let h24 = app.h24();
    rsx! {
        div { class: "now-label", style: "top: {minutes_of(now) as f64 / 60.0 * hour_h()}px;", "{fmt_dt_time(now, h24)}" }
    }
}

#[component]
fn EventBlock(placed: Placed, ev: Event, done: bool) -> Element {
    let app = use_app();
    let _ = (app.hour)();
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
    // Re-render when this event becomes "past", not every minute.
    let end = placed.occ.end;
    let past = use_memo(use_reactive!(|end| end < *app.now.read()))();

    let top = placed.top_min as f64 / 60.0 * hour_h();
    let height = (placed.len_min as f64 / 60.0 * hour_h() - 2.0).max(14.0);
    let cols = placed.cols as f64;
    let col = placed.col as f64;
    let style = format!(
        "top: {top}px; height: {height}px; left: calc({col} * 100% / {cols} + 2px); width: calc(100% / {cols} - 4px);"
    );
    let short = placed.len_min < 45;
    let tiny = placed.len_min < 30;
    let title = if ev.title.trim().is_empty() { app.t().new_event.to_string() } else { ev.title.clone() };
    let time = format!("{} – {}", fmt_dt_time(placed.occ.start, h24), fmt_dt_time(placed.occ.end, h24));
    let touch = crate::platform::touch_only();
    let id = ev.id;
    let date = placed.occ.date;
    let start = placed.occ.start;
    let end = placed.occ.end;
    let task = ev.task.filter(|_| app.data.peek().settings.tasks_enabled);
    let (cat, cal_ic) = { let d = app.data.peek(); (d.cal_class(ev.calendar), d.cal_icon(ev.calendar)) };
    let recurring = placed.occ.recurring;
    let empty_title = ev.title.trim().is_empty();
    let born = use_memo(move || app.ui.read().born == Some(ev_id))();
    // Round 42 — a phone's new event shows as its box with handles instead (QcBox).
    let quick = use_memo(move || {
        let u = app.ui.read();
        u.quick && u.sel.is_some_and(|s| s.id == ev_id)
    })();
    let prio = ev.priority;
    let tall = placed.len_min >= 60;
    let cls = format!(
        "ev {cat}{}{}{}{}{}{}{}{}",
        if quick { " qc-src" } else { "" },
        if selected { " selected" } else { "" },
        if lifting { " lifting" } else { "" },
        if past { " past" } else { "" },
        if short { " short" } else { "" },
        if tiny { " tiny" } else { "" },
        if done { " done" } else { "" },
        if born { " born" } else { "" },
    );

    rsx! {
        div {
            class: "{cls}",
            style: "{style}",
            // Round 17 — what crumbles when it is deleted (src/ui/delete_fx.rs).
            "data-ev": "{id}",
            "data-occ": "{date}",
            title: "{title}\n{time}",
            onpointerdown: move |e: PointerEvent| {
                e.stop_propagation();
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                let p = e.client_coordinates();
                app.begin_drag_by(DragKind::Move { id, date, start, end }, (p.x, p.y), e.data().pointer_type() == "touch");
            },
            ondoubleclick: move |e: MouseEvent| {
                e.stop_propagation();
                app.select(id, date);
                app.start_editing();
            },
            if prio != crate::model::Priority::None {
                span { class: "ev-prio {prio.class()}", crate::ui::icons::Icon { i: crate::ui::icons::I::Flag, size: 11.0 } }
            }
            if tall {
                span { class: "ev-cat-ic", crate::ui::icons::Icon { i: crate::ui::icons::cal_icon(cal_ic), size: 12.0 } }
            }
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
                        // Round 34 — under a finger the end comes in a part of its own, which a
                        // narrow column (4 Days, a week on a phone) leaves out, as iPhone
                        // Calendar does: "07:00", not "07:00 – 07:…" (style.css, Round 34).
                        if touch {
                            div { class: if h24 { "ev-time" } else { "ev-time h12" },
                                "{fmt_dt_time(placed.occ.start, h24)}"
                                span { class: "ev-te", " – {fmt_dt_time(placed.occ.end, h24)}" }
                            }
                        } else {
                            div { class: "ev-time", "{time}" }
                        }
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
                        app.begin_drag_by(DragKind::Resize { id, date, start, end }, (p.x, p.y), e.data().pointer_type() == "touch");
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
    let cat = app.data.peek().cal_class(ev.calendar);
    rsx! {
        div {
            class: "ad-chip {cat}",
            "data-ev": "{id}",
            "data-occ": "{date}",
            class: if selected { "selected" },
            class: if !starts_here { "cont-l" },
            // Began before the first day on screen: this piece carries the colour bar and title.
            class: if !starts_here && first { "head" },
            class: if !ends_here { "cont-r" },
            class: if lifting { "lifting" },
            onpointerdown: move |e: PointerEvent| {
                e.stop_propagation();
                let p = e.client_coordinates();
                app.begin_drag_by(DragKind::DayMove { id, date, start, end, month: false }, (p.x, p.y), e.data().pointer_type() == "touch");
            },
            ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
            // Its own span: the sidebar glide counter-scales the title, not the chip (style.css, Round 20).
            span { class: "ad-t", if starts_here || first { "{title}" } else { "\u{00a0}" } }
        }
    }
}

/// Round 42 — a phone's new event before it is saved (ui/quick_create.rs): a box where it will
/// be, its start's handle at the top-left corner and its end's at the bottom-right, moved in the
/// page (quick_create.js) and following the drag's steps here. The event's own block waits under
/// it, hidden (.qc-src).
#[component]
fn QcBox(days: Vec<NaiveDate>) -> Element {
    let app = use_app();
    let _ = (app.hour)();
    let sel = {
        let u = app.ui.read();
        u.sel.filter(|_| u.quick)
    };
    let Some(sel) = sel else { return rsx! {} };
    let Some(ev) = app.data.read().event(sel.id).cloned() else { return rsx! {} };
    if ev.all_day {
        return rsx! {};
    }
    let (start, end) = crate::ui::quick_create::QC_DRAG.read().unwrap_or((ev.start, ev.end));
    let Some(col) = days.iter().position(|d| *d == start.date()) else { return rsx! {} };
    let n = days.len() as f64;
    let h24 = app.h24();
    let s_min = minutes_of(start);
    let len = (end - start).num_minutes().clamp(15, 24 * 60 - s_min);
    let top = s_min as f64 / 60.0 * hour_h();
    let height = (len as f64 / 60.0 * hour_h() - 2.0).max(14.0);
    let empty = ev.title.trim().is_empty();
    let title = if empty { app.t().new_event.to_string() } else { ev.title.clone() };
    let label = format!("{} – {}", fmt_dt_time(start, h24), fmt_dt_time(end, h24));
    let cat = app.data.peek().cal_class(ev.calendar);
    let t = app.t();
    let cls = format!("ev qc selected {cat}{}{}", if len < 45 { " short" } else { "" }, if len < 30 { " tiny" } else { "" });
    rsx! {
        div {
            class: "{cls}",
            style: "top: {top}px; height: {height}px; left: calc({col} * 100% / {n} + 2px); width: calc(100% / {n} - 4px);",
            "data-col": "{col}",
            // (The grid's own press — a new event, a long press — is not this one's.)
            onpointerdown: move |e: PointerEvent| e.stop_propagation(),
            div { class: "ev-inner",
                div { class: "ev-text",
                    div { class: if empty { "ev-title placeholder" } else { "ev-title" }, "{title}" }
                    if len >= 30 { div { class: "ev-time", "{label}" } }
                }
            }
            span { class: "qc-h s", role: "slider", aria_label: "{t.starts}", aria_valuetext: "{fmt_dt_time(start, h24)}" }
            span { class: "qc-h e", role: "slider", aria_label: "{t.ends}", aria_valuetext: "{fmt_dt_time(end, h24)}" }
        }
    }
}

/// Translucent preview of where a drag will land.
#[component]
fn DragGhost(days: Vec<NaiveDate>) -> Element {
    let app = use_app();
    let _ = (app.hour)();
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
                e.map(|e| e.calendar).unwrap_or_default(),
            )
        }
        // Match what the drop will create (see App::schedule_task / create_event).
        DragKind::Task { task, title, .. } => {
            let existing = app.data.read().events.iter().find(|e| e.task == Some(*task)).map(|e| e.calendar);
            (title.clone(), existing.unwrap_or_else(|| app.default_calendar(Some(Category::Focus))))
        }
        _ => (String::new(), app.default_calendar(Some(Category::Work))),
    };
    let label = format!("{} – {}", fmt_dt_time(start, h24), fmt_dt_time(end, h24));
    let cls = app.data.peek().cal_class(cat);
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
            let top = (s - ds).num_minutes() as f64 / 60.0 * hour_h();
            let height = ((e - s).num_minutes() as f64 / 60.0 * hour_h() - 2.0).max(14.0);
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

#[cfg(test)]
mod tests {
    use super::hour_under_now;

    #[test]
    fn now_pill_hides_only_the_hour_it_covers() {
        let at = |h: i64, m: i64| h * 60 + m;
        // 52 px hours (the default): 20:49 and 20:52 sat on "21:00"; 20:40 leaves it clear.
        assert_eq!(hour_under_now(at(20, 49), 52.0), Some(21));
        assert_eq!(hour_under_now(at(20, 52), 52.0), Some(21));
        assert_eq!(hour_under_now(at(21, 0), 52.0), Some(21));
        assert_eq!(hour_under_now(at(21, 10), 52.0), Some(21));
        assert_eq!(hour_under_now(at(20, 40), 52.0), None);
        assert_eq!(hour_under_now(at(20, 30), 52.0), None);
        // Denser hours bring the labels closer, roomier ones push them away.
        assert_eq!(hour_under_now(at(20, 40), 36.0), Some(21));
        assert_eq!(hour_under_now(at(20, 49), 96.0), None);
        assert_eq!(hour_under_now(at(20, 52), 96.0), Some(21));
        // There is no label for midnight at either end of the day.
        assert_eq!(hour_under_now(at(0, 5), 52.0), None);
        assert_eq!(hour_under_now(at(23, 55), 52.0), None);
        assert_eq!(hour_under_now(at(23, 10), 52.0), Some(23));
    }
}
