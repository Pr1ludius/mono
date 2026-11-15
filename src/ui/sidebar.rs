//! Left sidebar: mini month, up next, tasks.

use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;

use crate::cal::{self, add_months, month_grid, occurrences, weekdays};
use crate::i18n::{fmt_dt_time, fmt_duration, fmt_relative_day, month_name, wd_narrow};
use crate::model::{Task, View};
use crate::parse;
use crate::state::{use_app, DragKind};
use crate::ui::icons::{Icon, I};

#[component]
pub fn Sidebar() -> Element {
    let app = use_app();
    let open = app.ui.read().sidebar;
    rsx! {
        aside { class: if open { "sidebar glass" } else { "sidebar glass closed" },
            div { class: "sb-scroll",
                div { class: "brand",
                    onmousedown: move |_| crate::platform::drag_window(),
                    span { class: "brand-mark" }
                    span { class: "brand-name", "Mono" }
                }
                MiniMonth {}
                UpNext {}
                Tasks {}
            }
        }
    }
}

#[component]
fn MiniMonth() -> Element {
    let app = use_app();
    let anchor = app.ui.read().anchor;
    let view = app.ui.read().view;
    let mut shown = use_signal(|| cal::first_of_month(anchor));
    // Follow the main calendar when it navigates.
    let mut last_anchor = use_signal(|| anchor);
    if *last_anchor.peek() != anchor {
        last_anchor.set(anchor);
        shown.set(cal::first_of_month(anchor));
    }
    let base = *shown.read();
    let lang = app.lang();
    let monday = app.monday();
    let today = app.today();
    let grid = month_grid(base, monday);
    let busy: std::collections::HashSet<NaiveDate> = {
        let data = app.data.read();
        occurrences(&data, grid[0], grid[41] + Duration::days(1)).iter().map(|o| o.start.date()).collect()
    };
    let visible = app.visible_days();
    let in_range = |d: &NaiveDate| matches!(view, View::Week | View::Day) && visible.contains(d);

    rsx! {
        div { class: "mini",
            div { class: "mini-head",
                span { class: "mini-title", "{month_name(lang, base.month())} " span { class: "mini-year", "{base.year()}" } }
                div { class: "mini-nav",
                    button { class: "icon-btn sm", onclick: move |_| { let b = *shown.peek(); shown.set(add_months(b, -1)); }, Icon { i: I::ChevronLeft, size: 14.0 } }
                    button { class: "icon-btn sm", onclick: move |_| { let b = *shown.peek(); shown.set(add_months(b, 1)); }, Icon { i: I::ChevronRight, size: 14.0 } }
                }
            }
            div { class: "mini-grid",
                for wd in weekdays(monday) { span { class: "mini-wd", "{wd_narrow(lang, wd)}" } }
                for d in grid {
                    button {
                        key: "{d}",
                        class: "mini-day",
                        class: if d.month() != base.month() { "out" },
                        class: if d == today { "today" },
                        class: if d == anchor { "anchor" },
                        class: if in_range(&d) { "range" },
                        class: if busy.contains(&d) { "busy" },
                        onclick: move |_| {
                            let v = app.ui.peek().view;
                            let v = if v == View::Year { View::Day } else { v };
                            app.go(d, v);
                        },
                        "{d.day()}"
                    }
                }
            }
        }
    }
}

#[component]
fn UpNext() -> Element {
    let app = use_app();
    let now = *app.now.read();
    let today = now.date();
    let h24 = app.h24();
    let t = app.t();
    let items: Vec<(String, String, bool)> = {
        let data = app.data.read();
        occurrences(&data, today, today + Duration::days(2))
            .into_iter()
            .filter(|o| !o.all_day && o.end > now)
            .take(3)
            .filter_map(|o| {
                let e = data.event(o.id)?;
                let when = if o.start.date() == today {
                    fmt_dt_time(o.start, h24)
                } else {
                    format!("{} {}", fmt_relative_day(data.settings.lang, o.start.date(), today), fmt_dt_time(o.start, h24))
                };
                let title = if e.title.is_empty() { t.new_event.to_string() } else { e.title.clone() };
                Some((when, title, o.start <= now))
            })
            .collect()
    };
    rsx! {
        div { class: "sb-section upnext",
            div { class: "sb-h", "{t.up_next}" }
            if items.is_empty() {
                div { class: "sb-empty", "{t.free_day}" }
            }
            for (i, (when, title, live)) in items.into_iter().enumerate() {
                div { key: "{i}", class: if live { "un-item live" } else { "un-item" },
                    span { class: "un-time", "{when}" }
                    span { class: "un-title", "{title}" }
                }
            }
        }
    }
}

#[component]
fn Tasks() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let today = app.today();
    let mut draft = use_signal(String::new);
    let show_done = app.ui.read().show_done;

    let (open, done): (Vec<Task>, Vec<Task>) = {
        let data = app.data.read();
        data.tasks.iter().cloned().partition(|t| !t.done)
    };
    let mut overdue = vec![];
    let mut today_l = vec![];
    let mut upcoming = vec![];
    let mut someday = vec![];
    for task in open {
        match task.due {
            Some(d) if d < today => overdue.push(task),
            Some(d) if d == today => today_l.push(task),
            Some(_) => upcoming.push(task),
            None => someday.push(task),
        }
    }
    upcoming.sort_by_key(|t| t.due);
    let mut done = done;
    done.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
    let open_count = overdue.len() + today_l.len() + upcoming.len() + someday.len();
    let done_count = done.len();

    let mut add = move || {
        let text = draft.peek().trim().to_string();
        if text.is_empty() {
            return;
        }
        let today = app.today();
        let p = parse::parse(&text, today);
        let title = crate::ui::palette::capitalize(if p.title.trim().is_empty() { &text } else { &p.title });
        let mins = p.duration_min.unwrap_or(60).max(5);
        let now = *app.now.peek();
        app.commit(|d| {
            let id = d.new_id();
            d.tasks.push(Task {
                id,
                title,
                notes: String::new(),
                done: false,
                due: p.date,
                minutes: mins,
                created: now,
                completed_at: None,
            });
        });
        draft.set(String::new());
    };

    let groups: Vec<(&'static str, Vec<Task>)> = vec![
        (t.overdue, overdue),
        (t.today, today_l),
        (t.upcoming, upcoming),
        (t.no_date, someday),
    ];

    rsx! {
        div { class: "sb-section tasks",
            div { class: "sb-h",
                "{t.tasks}"
                if open_count > 0 { span { class: "count", "{open_count}" } }
            }
            div { class: "task-add",
                Icon { i: I::Plus, size: 15.0 }
                input {
                    r#type: "text",
                    placeholder: "{t.add_task}",
                    value: "{draft}",
                    oninput: move |e| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter { add(); }
                    },
                }
            }
            if open_count == 0 {
                div { class: "sb-empty calm", "{t.no_tasks}" }
            }
            for (label, list) in groups {
                if !list.is_empty() {
                    div { key: "{label}", class: "task-group",
                        div { class: "tg-label", "{label}" }
                        for task in list {
                            TaskRow { key: "{task.id}", task: task.clone(), lang_ru: lang == crate::model::Lang::Ru }
                        }
                    }
                }
            }
            if done_count > 0 {
                div { class: "task-group done-group",
                    div { class: "done-head",
                        button {
                            class: "link-btn",
                            onclick: move |_| app.with_ui(|u| u.show_done = !u.show_done),
                            span { class: if show_done { "chev open" } else { "chev" }, Icon { i: I::ChevronRight, size: 12.0 } }
                            "{t.completed} · {done_count}"
                        }
                        if show_done {
                            button {
                                class: "link-btn subtle",
                                onclick: move |_| app.commit(|d| {
                                    let ids: Vec<_> = d.tasks.iter().filter(|t| t.done).map(|t| t.id).collect();
                                    for id in ids { d.remove_task(id); }
                                }),
                                "{t.clear}"
                            }
                        }
                    }
                    if show_done {
                        for task in done {
                            TaskRow { key: "{task.id}", task: task.clone(), lang_ru: lang == crate::model::Lang::Ru }
                        }
                    }
                }
            }
            div { class: "sb-hint", "{t.drag_hint}" }
        }
    }
}

#[component]
fn TaskRow(task: Task, lang_ru: bool) -> Element {
    let app = use_app();
    let lang = if lang_ru { crate::model::Lang::Ru } else { crate::model::Lang::En };
    let today = app.today();
    let h24 = app.h24();
    let mut editing = use_signal(|| false);
    let mut text = use_signal(|| task.title.clone());
    let id = task.id;
    let scheduled = app.data.read().event_for_task(id).map(|e| (e.start, e.all_day));
    let dragging = use_memo(move || {
        app.drag
            .read()
            .as_ref()
            .map(|d| d.active && matches!(&d.kind, DragKind::Task { task, .. } if *task == id))
            .unwrap_or(false)
    });
    let dragging = dragging();
    let meta = match (scheduled, task.due) {
        (Some((s, false)), _) => Some(format!("{} · {}", fmt_relative_day(lang, s.date(), today), fmt_dt_time(s, h24))),
        (Some((s, true)), _) => Some(fmt_relative_day(lang, s.date(), today)),
        (None, Some(d)) => Some(fmt_relative_day(lang, d, today)),
        _ => None,
    };
    let overdue = !task.done && scheduled.is_none() && task.due.map(|d| d < today).unwrap_or(false);
    let est = fmt_duration(lang, task.minutes as i64);
    let title = task.title.clone();
    let minutes = task.minutes;

    let mut commit_edit = move || {
        let v = text.peek().trim().to_string();
        editing.set(false);
        if !v.is_empty() {
            app.commit(|d| {
                if let Some(t) = d.task_mut(id) {
                    t.title = v.clone();
                }
                for e in d.events.iter_mut().filter(|e| e.task == Some(id)) {
                    e.title = v.clone();
                }
            });
        }
    };

    rsx! {
        div {
            class: "task",
            class: if task.done { "done" },
            class: if dragging { "lifting" },
            onpointerdown: move |e: PointerEvent| {
                if *editing.peek() { return; }
                if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) { return; }
                let p = e.client_coordinates();
                let title = app.data.peek().task(id).map(|t| t.title.clone()).unwrap_or_default();
                app.begin_drag(DragKind::Task { task: id, title, minutes }, (p.x, p.y));
            },
            button {
                class: if task.done { "check on" } else { "check" },
                onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                onclick: move |_| app.toggle_task(id),
                svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
            }
            div { class: "task-body",
                if editing() {
                    input {
                        class: "task-edit",
                        value: "{text}",
                        onmounted: move |e: MountedEvent| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                        oninput: move |e| text.set(e.value()),
                        onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter { commit_edit(); }
                        },
                        onblur: move |_| commit_edit(),
                    }
                } else {
                    div {
                        class: "task-title",
                        ondoubleclick: move |_| { text.set(app.data.peek().task(id).map(|t| t.title.clone()).unwrap_or_default()); editing.set(true); },
                        "{title}"
                    }
                }
                div { class: "task-meta",
                    if let Some(m) = meta {
                        span { class: if overdue { "due overdue" } else if scheduled.is_some() { "due scheduled" } else { "due" },
                            if scheduled.is_some() { Icon { i: I::Calendar, size: 11.0 } }
                            "{m}"
                        }
                    }
                    span { class: "est", "{est}" }
                }
            }
            button {
                class: "task-x",
                onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                onclick: move |_| {
                    app.commit(|d| d.remove_task(id));
                    let msg = app.t().deleted;
                    app.notify(msg, true);
                },
                Icon { i: I::Close, size: 12.0 }
            }
        }
    }
}
