//! Right-side glass inspector for the selected event. Edits apply live.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use dioxus::prelude::*;

use crate::cal;
use crate::i18n::{fmt_day_long, fmt_duration, repeat_name};
use crate::model::{Category, Event, Repeat};
use crate::state::use_app;
use crate::ui::icons::{Icon, I};

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}
fn parse_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok().or_else(|| NaiveTime::parse_from_str(s, "%H:%M:%S").ok())
}

#[component]
pub fn Inspector() -> Element {
    let app = use_app();
    let sel = app.ui.read().sel;
    let ev = sel.and_then(|s| app.data.read().event(s.id).cloned());
    let open = ev.is_some();
    rsx! {
        aside { class: if open { "inspector glass open" } else { "inspector glass" },
            if let (Some(s), Some(ev)) = (sel, ev) {
                InspectorBody { key: "{s.id}", ev, occ_date: s.date }
            }
        }
    }
}

#[component]
fn InspectorBody(ev: Event, occ_date: NaiveDate) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let fresh = app.ui.read().fresh;
    let id = ev.id;
    let dur = ev.duration();
    // Displayed start = this occurrence.
    let start = occ_date.and_time(ev.start.time());
    let end = start + dur;
    let all_day = ev.all_day;
    let last_day = (end - Duration::seconds(1)).date();
    let recurring = ev.is_recurring();
    let task = ev.task.and_then(|tid| app.data.read().task(tid).cloned());

    // Shift the series so that this occurrence starts at `new_start`.
    let set_start = move |new_start: NaiveDateTime| {
        let delta = new_start - start;
        if delta == Duration::zero() {
            return;
        }
        app.edit(|d| {
            if let Some(e) = d.event_mut(id) {
                e.shift(delta);
            }
        });
        app.with_ui(|u| {
            if let Some(s) = u.sel {
                u.sel = Some(crate::state::Sel { id: s.id, date: new_start.date() });
            }
        });
    };
    let set_end = move |new_end: NaiveDateTime| {
        app.edit(|d| {
            if let Some(e) = d.event_mut(id) {
                let len = (new_end - start).max(Duration::minutes(if e.all_day { 24 * 60 } else { 15 }));
                e.end = e.start + len;
            }
        });
    };

    let title_cls = if ev.title.is_empty() { "insp-title empty" } else { "insp-title" };
    let date_val = start.date().format("%Y-%m-%d").to_string();
    let end_date_val = if all_day { last_day.format("%Y-%m-%d").to_string() } else { end.date().format("%Y-%m-%d").to_string() };
    let st_val = start.time().format("%H:%M").to_string();
    let en_val = end.time().format("%H:%M").to_string();
    let until_val = ev.repeat_until.map(|u| u.format("%Y-%m-%d").to_string()).unwrap_or_default();
    let summary = if all_day {
        if last_day == start.date() {
            fmt_day_long(lang, start.date())
        } else {
            format!("{} → {}", crate::i18n::fmt_day_short(lang, start.date()), crate::i18n::fmt_day_short(lang, last_day))
        }
    } else {
        format!("{} · {}", fmt_day_long(lang, start.date()), fmt_duration(lang, dur.num_minutes()))
    };

    rsx! {
        div { class: "insp",
            div { class: "insp-top",
                if let Some(task) = task.clone() {
                    button {
                        class: if task.done { "check on big" } else { "check big" },
                        onclick: move |_| app.toggle_task(task.id),
                        svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
                    }
                }
                div { class: "insp-summary", "{summary}" }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| app.deselect(), Icon { i: I::Close, size: 16.0 } }
            }
            textarea {
                class: "{title_cls}",
                rows: "1",
                placeholder: "{t.new_event}",
                value: "{ev.title}",
                onmounted: move |e: MountedEvent| {
                    if fresh {
                        spawn(async move { let _ = e.data().set_focus(true).await; });
                    }
                },
                oninput: move |e| {
                    let v = e.value().replace('\n', " ");
                    app.edit(|d| {
                        let tid = d.event(id).and_then(|e| e.task);
                        if let Some(e) = d.event_mut(id) { e.title = v.clone(); }
                        if let Some(tid) = tid { if let Some(t) = d.task_mut(tid) { t.title = v.clone(); } }
                    });
                },
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        app.deselect();
                    }
                },
            }

            div { class: "insp-card",
                div { class: "row",
                    span { class: "row-label", Icon { i: I::Clock, size: 15.0 } "{t.all_day}" }
                    button {
                        class: if all_day { "switch on" } else { "switch" },
                        onclick: move |_| {
                            app.edit(|d| {
                                if let Some(e) = d.event_mut(id) {
                                    if e.all_day {
                                        let s = e.start.date().and_hms_opt(9, 0, 0).unwrap_or(e.start);
                                        e.start = s;
                                        e.end = s + Duration::hours(1);
                                        e.all_day = false;
                                    } else {
                                        let s = cal::midnight(e.start.date());
                                        let last = (e.end - Duration::seconds(1)).date().max(e.start.date());
                                        e.start = s;
                                        e.end = cal::midnight(last) + Duration::days(1);
                                        e.all_day = true;
                                    }
                                }
                            });
                        },
                        span { class: "knob" }
                    }
                }
                div { class: "row",
                    span { class: "row-label", "{t.starts}" }
                    div { class: "row-inputs",
                        Field {
                            kind: "date",
                            value: date_val.clone(),
                            on_commit: move |v: String| {
                                if let Some(d) = parse_date(&v) { set_start(d.and_time(start.time())); }
                            },
                        }
                        if !all_day {
                            Field {
                                kind: "time",
                                value: st_val.clone(),
                                on_commit: move |v: String| {
                                    if let Some(tm) = parse_time(&v) { set_start(start.date().and_time(tm)); }
                                },
                            }
                        }
                    }
                }
                div { class: "row",
                    span { class: "row-label", "{t.ends}" }
                    div { class: "row-inputs",
                        Field {
                            kind: "date",
                            value: end_date_val.clone(),
                            min: date_val.clone(),
                            on_commit: move |v: String| {
                                let Some(d) = parse_date(&v) else { return };
                                if all_day {
                                    if d >= start.date() { set_end(cal::midnight(d) + Duration::days(1)); }
                                } else {
                                    let ne = d.and_time(end.time());
                                    if ne > start { set_end(ne); }
                                }
                            },
                        }
                        if !all_day {
                            Field {
                                kind: "time",
                                value: en_val.clone(),
                                on_commit: move |v: String| {
                                    let Some(tm) = parse_time(&v) else { return };
                                    // Keep the end on its current day when it still follows the start.
                                    let mut ne = end.date().and_time(tm);
                                    if ne <= start {
                                        ne = start.date().and_time(tm);
                                    }
                                    if ne <= start {
                                        // Only an evening event plausibly runs past midnight.
                                        if start.time() >= NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default() {
                                            ne += Duration::days(1);
                                        } else {
                                            return;
                                        }
                                    }
                                    set_end(ne);
                                },
                            }
                        }
                    }
                }
                if !all_day {
                    div { class: "quick-lens",
                        for mins in [15i64, 30, 45, 60, 90, 120] {
                            button {
                                class: if dur.num_minutes() == mins { "chip on" } else { "chip" },
                                onclick: move |_| set_end(start + Duration::minutes(mins)),
                                "{fmt_duration(lang, mins)}"
                            }
                        }
                    }
                }
            }

            div { class: "insp-card",
                div { class: "row",
                    span { class: "row-label", Icon { i: I::Repeat, size: 15.0 } "{t.repeat}" }
                    div { class: "select-wrap",
                        select {
                            onchange: move |e| {
                                let idx: usize = e.value().parse().unwrap_or(0);
                                let r = Repeat::ALL.get(idx).copied().unwrap_or(Repeat::None);
                                app.edit(|d| if let Some(e) = d.event_mut(id) {
                                    if r == Repeat::None && e.is_recurring() {
                                        // Keep the occurrence the user is looking at.
                                        let len = e.duration();
                                        e.start = occ_date.and_time(e.start.time());
                                        e.end = e.start + len;
                                        e.repeat_until = None;
                                        e.exdates.clear();
                                    }
                                    e.repeat = r;
                                });
                                app.fix_selection();
                            },
                            for (i, r) in Repeat::ALL.iter().enumerate() {
                                option { value: "{i}", selected: *r == ev.repeat, "{repeat_name(lang, *r)}" }
                            }
                        }
                        Icon { i: I::ChevronDown, size: 12.0 }
                    }
                }
                if recurring {
                    div { class: "row",
                        span { class: "row-label", "{t.until}" }
                        div { class: "row-inputs",
                            Field {
                                kind: "date",
                                value: until_val.clone(),
                                min: ev.start.date().format("%Y-%m-%d").to_string(),
                                on_commit: move |v: String| {
                                    let u = parse_date(&v);
                                    app.edit(|d| if let Some(e) = d.event_mut(id) { e.repeat_until = u.map(|u| u.max(e.start.date())); });
                                    app.fix_selection();
                                },
                            }
                            if ev.repeat_until.is_some() {
                                button {
                                    class: "chip",
                                    onclick: move |_| { app.edit(|d| if let Some(e) = d.event_mut(id) { e.repeat_until = None; }); app.fix_selection(); },
                                    "{t.forever}"
                                }
                            }
                        }
                    }
                }
            }

            div { class: "insp-card",
                div { class: "row-label block", Icon { i: I::Tag, size: 15.0 } "{t.category}" }
                div { class: "cats",
                    for c in Category::ALL {
                        button {
                            class: if c == ev.category { "cat-pick on" } else { "cat-pick" },
                            onclick: move |_| app.edit(|d| if let Some(e) = d.event_mut(id) { e.category = c; }),
                            span { class: "swatch {c.class()}" }
                            span { class: "cat-name", "{app.cat_name(c)}" }
                        }
                    }
                }
            }

            div { class: "insp-card",
                div { class: "row field",
                    Icon { i: I::Pin, size: 15.0 }
                    input {
                        r#type: "text",
                        placeholder: "{t.location}",
                        value: "{ev.location}",
                        oninput: move |e| { let v = e.value(); app.edit(|d| if let Some(e) = d.event_mut(id) { e.location = v.clone(); }); },
                    }
                }
                div { class: "row field top",
                    Icon { i: I::Note, size: 15.0 }
                    textarea {
                        placeholder: "{t.notes}",
                        rows: "4",
                        value: "{ev.notes}",
                        oninput: move |e| { let v = e.value(); app.edit(|d| if let Some(e) = d.event_mut(id) { e.notes = v.clone(); }); },
                    }
                }
            }

            div { class: "insp-actions",
                button {
                    class: "ghost-btn",
                    onclick: move |_| {
                        let mut new_sel = None;
                        app.commit(|d| {
                            if let Some(src) = d.event(id).cloned() {
                                let nid = d.new_id();
                                let shift = if src.all_day { Duration::days(1) } else { src.duration() };
                                let start = occ_date.and_time(src.start.time()) + shift;
                                d.events.push(Event { id: nid, start, end: start + src.duration(), task: None, repeat: Repeat::None, repeat_until: None, exdates: vec![], ..src });
                                new_sel = Some((nid, start.date()));
                            }
                        });
                        if let Some((nid, nd)) = new_sel { app.select(nid, nd); }
                    },
                    Icon { i: I::Copy, size: 15.0 }
                    "{t.duplicate}"
                }
                if task.is_some() {
                    button {
                        class: "ghost-btn",
                        onclick: move |_| { app.commit(|d| d.remove_event(id)); app.with_ui(|u| u.sel = None); },
                        Icon { i: I::Calendar, size: 15.0 }
                        "{t.unschedule}"
                    }
                }
                button {
                    class: "ghost-btn danger",
                    onclick: move |_| app.request_delete(id, occ_date),
                    Icon { i: I::Trash, size: 15.0 }
                    "{t.delete}"
                }
            }
        }
    }
}

/// A date/time input that only commits on Enter or blur, so re-renders never fight the user's typing.
#[component]
fn Field(kind: &'static str, value: String, #[props(default)] min: String, on_commit: EventHandler<String>) -> Element {
    let mut draft = use_signal(|| value.clone());
    let mut focused = use_signal(|| false);
    // Follow outside changes while the field isn't being edited.
    let mut last = use_signal(|| value.clone());
    if *last.peek() != value {
        last.set(value.clone());
        if !*focused.peek() {
            draft.set(value.clone());
        }
    }
    let commit = move || {
        let v = draft.peek().clone();
        if !v.is_empty() && v != *last.peek() {
            on_commit.call(v);
        }
    };
    rsx! {
        input {
            r#type: "{kind}",
            value: "{draft}",
            min: if !min.is_empty() { "{min}" },
            onfocus: move |_| focused.set(true),
            oninput: move |e| draft.set(e.value()),
            onblur: move |_| {
                focused.set(false);
                commit();
                let v = last.peek().clone();
                draft.set(v);
            },
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Enter {
                    commit();
                }
            },
        }
    }
}
