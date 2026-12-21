//! "Today" widget: a compact, read-only glance at the day.
//!
//! Standalone root (it does not use the main app's `App` context), so it can run
//! as its own page (`?widget` / `#widget` on the web, also the PWA "Today" shortcut)
//! or in its own native window (desktop: Window → Show Today Widget, or `mono --widget`).
//! Designed for ~300×400 px; also fine at phone width.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use dioxus::prelude::*;

use crate::cal;
use crate::i18n::{self, tr};
use crate::model::{Data, Event, Lang, Priority, Task, Theme};
use crate::platform;
use crate::ui::icons::{cal_icon, Icon, I};

/// Most rows shown per list before collapsing into "+N more".
const MAX_EVENTS: usize = 6;
const MAX_TASKS: usize = 5;

/// One timed or all-day occurrence today, resolved against its event.
#[derive(Clone, PartialEq)]
struct Row {
    key: String,
    title: String,
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
    cal_class: String,
    cal_icon: crate::model::CalIcon,
    cal_name: String,
    priority: Priority,
    location: String,
}

/// Everything the widget renders, derived from `Data` + the clock.
struct Today {
    lang: Lang,
    h24: bool,
    day: NaiveDate,
    all_day: Vec<Row>,
    /// Timed occurrences that have not finished yet (excluding `current`).
    later: Vec<Row>,
    current: Option<Row>,
    /// Number of timed occurrences today (also the finished ones).
    timed_total: usize,
    tasks: Vec<Task>,
}

fn build(data: &Data, now: NaiveDateTime) -> Today {
    let s = &data.settings;
    let day = now.date();
    let tomorrow = day.succ_opt().unwrap_or(day);
    let mut rows: Vec<Row> = cal::occurrences(data, day, tomorrow)
        .into_iter()
        .filter_map(|o| {
            let e: &Event = data.event(o.id)?;
            if data.is_hidden(e.calendar) {
                return None;
            }
            Some(Row {
                key: format!("{}-{}", o.id, o.date),
                title: e.title.clone(),
                start: o.start,
                end: o.end,
                all_day: o.all_day,
                cal_class: data.cal_class(e.calendar),
                cal_icon: data.cal_icon(e.calendar),
                cal_name: i18n::cal_name(s.lang, data, e.calendar),
                priority: e.priority,
                location: e.location.clone(),
            })
        })
        .collect();
    rows.sort_by(|a, b| a.start.cmp(&b.start).then(b.priority.cmp(&a.priority)));

    let (all_day, timed): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.all_day);
    let timed_total = timed.len();
    // The current event: the latest-started one still running (ties → most important).
    let current = timed
        .iter()
        .filter(|r| r.start <= now && r.end > now)
        .max_by(|a, b| a.start.cmp(&b.start).then(a.priority.cmp(&b.priority)))
        .cloned();
    let later = timed
        .into_iter()
        .filter(|r| r.end > now && Some(&r.key) != current.as_ref().map(|c| &c.key))
        .collect();

    // The to-do list is optional (Settings → General).
    let mut tasks: Vec<Task> = data
        .tasks
        .iter()
        .filter(|t| s.tasks_enabled && !t.done && t.due.map(|d| d <= day).unwrap_or(false))
        .cloned()
        .collect();
    // Overdue first, then by importance, then oldest first.
    tasks.sort_by(|a, b| a.due.cmp(&b.due).then(b.priority.cmp(&a.priority)).then(a.created.cmp(&b.created)));

    Today { lang: s.lang, h24: s.use_24h, day, all_day, later, current, timed_total, tasks }
}

fn theme_name(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
        Theme::System => "system",
    }
}

fn span(start: NaiveDateTime, end: NaiveDateTime, h24: bool) -> String {
    format!("{} – {}", i18n::fmt_dt_time(start, h24), i18n::fmt_dt_time(end, h24))
}

/// Re-read the persisted data, keeping the current value if nothing changed.
fn reload(mut data: Signal<Data>) {
    if let Some(d) = platform::load() {
        if *data.peek() != d {
            data.set(d);
        }
    }
}

/// JS that pings Rust whenever the data might have changed in another tab / window.
const WATCH_JS: &str = r#"
const ping = () => dioxus.send(1);
window.addEventListener('storage', (e) => { if (!e.key || e.key === 'mono.data.v1') ping(); });
document.addEventListener('visibilitychange', () => { if (!document.hidden) ping(); });
window.addEventListener('focus', ping);
window.addEventListener('pageshow', ping);
await new Promise(() => {});
"#;

#[component]
pub fn WidgetRoot() -> Element {
    // The time zone chosen in Settings comes with the data; set it before reading the clock.
    let data = use_signal(|| {
        let d = platform::load().unwrap_or_default();
        platform::set_time_zone(d.settings.time_zone.as_deref());
        d
    });
    let mut now = use_signal(platform::now);

    // …and follow it when it changes in the app.
    use_effect(move || {
        let tz = data.read().settings.time_zone.clone();
        platform::set_time_zone(tz.as_deref());
        let n = platform::now();
        if *now.peek() != n {
            now.set(n);
        }
    });

    // Clock (one wake-up a minute, on the minute) and data. On desktop the main window of
    // the same process wakes this loop when the data changes; a widget-only process re-reads
    // the file when it was modified. In a browser the `storage` event (below) brings changes.
    use_future(move || async move {
        #[allow(unused_mut, unused_variables)]
        let mut seen: u64 = 0;
        #[allow(unused_mut, unused_variables)]
        let mut stamp = platform::data_stamp();
        loop {
            let n = platform::now();
            let into = n.second() as u64 * 1000 + (n.nanosecond() / 1_000_000).min(999) as u64;
            let wait = (60_000u64.saturating_sub(into) + 40).clamp(200, 60_040);
            // A widget-only process has no main window to wake it: look at the file's
            // modification time every few seconds (a cheap check; it is re-read only if changed).
            #[cfg(feature = "desktop")]
            let wait = if seen == 0 { wait.min(5_000) } else { wait };
            #[cfg(feature = "desktop")]
            {
                crate::desktop::data_changed_or(wait).await;
                if let Some((gen, d)) = crate::desktop::shared_data(seen) {
                    seen = gen;
                    let mut data = data;
                    if *data.peek() != d {
                        data.set(d);
                    }
                } else if seen == 0 {
                    let s = platform::data_stamp();
                    if s != stamp {
                        stamp = s;
                        reload(data);
                    }
                }
            }
            #[cfg(not(feature = "desktop"))]
            platform::sleep_ms(wait as u32).await;
            // Redraw only when the minute changed.
            let n = platform::now();
            let p = *now.peek();
            if (n.date(), n.hour(), n.minute()) != (p.date(), p.hour(), p.minute()) {
                now.set(n);
            }
        }
    });

    // Another tab saved / the page became visible again → refresh right away.
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(WATCH_JS);
            while ev.recv::<i32>().await.is_ok() {
                reload(data);
                now.set(platform::now());
            }
        });
    });

    // Theme + language on <html>, like the main app.
    use_effect(move || {
        let d = data.read();
        let theme = theme_name(d.settings.theme_now());
        let lang = d.settings.lang.code();
        let palette = d.settings.palette.attr();
        document::eval(&crate::palette_gen::style_js(&d.settings.custom_palettes));
        document::eval(&format!(
            "document.documentElement.dataset.theme='{theme}';document.documentElement.dataset.palette='{palette}';document.documentElement.lang='{lang}';document.documentElement.classList.add('widget-mode');"
        ));
    });

    #[cfg(feature = "desktop")]
    crate::desktop::use_widget_integration();

    let d = data.read();
    let n = *now.read();
    let today = build(&d, n);
    let lang = today.lang;
    let t = tr(lang);
    let h24 = today.h24;
    let day = today.day;
    let wd = i18n::wd_full(lang, day.weekday());
    let day_month = i18n::fmt_day_month(lang, day);
    let day_num = day.day();

    let n_events = today.timed_total + today.all_day.len();
    // (Open tasks are counted in their own section header.)
    let summary = if n_events == 0 {
        t.free_day.to_string()
    } else {
        format!("{n_events} {}", i18n::events_word(lang, n_events))
    };

    // "Now" card, or the next thing coming up.
    let now_card = if let Some(c) = today.current.clone() {
        let total = (c.end - c.start).num_seconds().max(1) as f64;
        let done = (n - c.start).num_seconds().max(0) as f64;
        let pct = (done / total * 100.0).clamp(0.0, 100.0);
        let left = (c.end - n).num_minutes().max(1);
        let left_s = i18n::fmt_duration(lang, left);
        let time = span(c.start, c.end, h24);
        let cname = c.cal_name.clone();
        Some(rsx! {
            div { class: "w-now", key: "now-{c.key}",
                div { class: "w-now-top",
                    span { class: "w-live", span { class: "w-live-dot" } "{t.now}" }
                    span { class: "w-now-left", "{left_s}" }
                }
                div { class: "w-now-title",
                    span { class: "w-sw {c.cal_class}", title: "{cname}", Icon { i: cal_icon(c.cal_icon), size: 11.0 } }
                    span { class: "w-ellip", "{c.title}" }
                    if c.priority != Priority::None {
                        span { class: "w-prio {c.priority.class()}", title: "{i18n::priority_name(lang, c.priority)}", Icon { i: I::Flag, size: 11.0 } }
                    }
                }
                div { class: "w-now-meta",
                    span { "{time}" }
                    if !c.location.trim().is_empty() {
                        span { class: "w-loc", Icon { i: I::Pin, size: 11.0 } span { class: "w-ellip", "{c.location}" } }
                    }
                }
                div { class: "w-bar", div { class: "w-bar-fill", style: "width: {pct:.2}%" } }
            }
        })
    } else if let Some(next) = today.later.first().cloned() {
        let mins = (next.start - n).num_minutes();
        let when = if mins <= 0 {
            t.starting_now.to_string()
        } else if mins <= 60 {
            t.starts_in.replace("{n}", &mins.to_string())
        } else {
            i18n::fmt_dt_time(next.start, h24)
        };
        let cname = next.cal_name.clone();
        Some(rsx! {
            div { class: "w-now w-next", key: "next-{next.key}",
                div { class: "w-now-top",
                    span { class: "w-label", "{t.up_next}" }
                    span { class: "w-now-left", "{when}" }
                }
                div { class: "w-now-title",
                    span { class: "w-sw {next.cal_class}", title: "{cname}", Icon { i: cal_icon(next.cal_icon), size: 11.0 } }
                    span { class: "w-ellip", "{next.title}" }
                    if next.priority != Priority::None {
                        span { class: "w-prio {next.priority.class()}", title: "{i18n::priority_name(lang, next.priority)}", Icon { i: I::Flag, size: 11.0 } }
                    }
                }
                div { class: "w-now-meta", span { "{span(next.start, next.end, h24)}" } }
            }
        })
    } else {
        None
    };

    // When the "next" card already shows the first upcoming event, don't list it twice.
    let skip = if today.current.is_none() && !today.later.is_empty() { 1 } else { 0 };
    let rest: Vec<Row> = today.later.iter().skip(skip).cloned().collect();
    let mut list: Vec<Row> = today.all_day.clone();
    list.extend(rest);
    let more_events = list.len().saturating_sub(MAX_EVENTS);
    list.truncate(MAX_EVENTS);
    let empty_events = list.is_empty();
    let had_any = now_card.is_some() || today.timed_total > 0 || !today.all_day.is_empty();

    let more_tasks = today.tasks.len().saturating_sub(MAX_TASKS);
    let tasks: Vec<Task> = today.tasks.iter().take(MAX_TASKS).cloned().collect();
    let n_tasks = today.tasks.len();
    let open_label = t.open_app;
    let more_word = t.more;

    let rows = list.into_iter().enumerate().map(|(i, r)| {
        let cname = r.cal_name.clone();
        // All-day rows: no clock time (a quiet bar instead) and a small label on the right.
        let time = if r.all_day { String::new() } else { i18n::fmt_dt_time(r.start, h24) };
        let tip = if r.all_day {
            format!("{} · {}", t.all_day, cname)
        } else {
            format!("{} · {}", span(r.start, r.end, h24), cname)
        };
        rsx! {
            li { class: if r.all_day { "w-ev all-day" } else { "w-ev" }, key: "{r.key}", style: "--i: {i}", title: "{tip}",
                span { class: "w-time", "{time}" }
                span { class: "w-sw {r.cal_class}", Icon { i: cal_icon(r.cal_icon), size: 10.0 } }
                span { class: "w-ev-title w-ellip", "{r.title}" }
                if r.priority != Priority::None {
                    span { class: "w-prio {r.priority.class()}", Icon { i: I::Flag, size: 10.0 } }
                }
                if r.all_day {
                    span { class: "w-tag", "{t.all_day}" }
                }
            }
        }
    }).collect::<Vec<_>>();

    let task_rows = tasks.into_iter().enumerate().map(|(i, task)| {
        let overdue = task.due.map(|x| x < day).unwrap_or(false);
        let due_label = task.due.filter(|_| overdue).map(|x| i18n::fmt_relative_day(lang, x, day));
        rsx! {
            li { class: if overdue { "w-task overdue" } else { "w-task" }, key: "t{task.id}", style: "--i: {i}",
                span { class: "w-check {task.priority.class()}" }
                span { class: "w-task-title w-ellip", "{task.title}" }
                if let Some(l) = due_label {
                    span { class: "w-due", title: "{t.overdue}", "{l}" }
                }
            }
        }
    }).collect::<Vec<_>>();

    drop(d);

    rsx! {
        document::Title { "Mono · {t.today}" }
        div {
            class: "widget",
            onmousedown: move |_| platform::drag_window(),
            div { class: "backdrop",
                div { class: "blob b1" }
                div { class: "blob b2" }
                div { class: "grain" }
            }
            div { class: "w-card glass",
                // Round 44 — Windows: no system title bar, so the widget brings its own ✕.
                if crate::platform::OWN_CAPTION {
                    button { class: "cap-btn cap-close w-close", title: "{t.win_close}", aria_label: "{t.win_close}",
                        onmousedown: move |e| e.stop_propagation(),
                        onclick: move |_| crate::platform::caption(crate::platform::Caption::Close),
                        span { class: "cap-ic", "\u{E8BB}" }
                    }
                }
                header { class: "w-head",
                    div { class: "w-daynum", "{day_num}" }
                    div { class: "w-date",
                        div { class: "w-wd", "{wd}" }
                        div { class: "w-dm", "{day_month}" }
                        div { class: "w-sum", "{summary}" }
                    }
                }
                div { class: "w-body",
                    {now_card}
                    section { class: "w-sec",
                        if empty_events {
                            div { class: "w-empty",
                                Icon { i: I::Sparkle, size: 14.0 }
                                span { if had_any { "{t.nothing_else_today}" } else { "{t.free_day}" } }
                            }
                        } else {
                            ul { class: "w-list", {rows.into_iter()} }
                            if more_events > 0 {
                                div { class: "w-more", "+{more_events} {more_word}" }
                            }
                        }
                    }
                    if n_tasks > 0 {
                        section { class: "w-sec",
                            div { class: "w-sec-head",
                                span { "{t.tasks}" }
                                span { class: "w-count", "{n_tasks}" }
                            }
                            ul { class: "w-list", {task_rows.into_iter()} }
                            if more_tasks > 0 {
                                div { class: "w-more", "+{more_tasks} {more_word}" }
                            }
                        }
                    }
                }
                footer { class: "w-foot",
                    OpenApp { label: open_label }
                }
            }
        }
    }
}

#[component]
fn OpenApp(label: &'static str) -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        rsx! {
            a { class: "w-open", href: "./", onmousedown: move |e| e.stop_propagation(),
                Icon { i: I::Calendar, size: 13.0 }
                span { "{label}" }
                Icon { i: I::ChevronRight, size: 12.0 }
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rsx! {
            button {
                class: "w-open",
                onmousedown: move |e| e.stop_propagation(),
                onclick: move |_| crate::desktop::open_main_app(),
                Icon { i: I::Calendar, size: 13.0 }
                span { "{label}" }
                Icon { i: I::ChevronRight, size: 12.0 }
            }
        }
    }
}
