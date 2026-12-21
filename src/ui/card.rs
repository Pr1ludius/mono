//! Read-only event card shown on click (like Google Calendar). "Edit" opens the inspector.

use chrono::{Duration, NaiveDate};
use dioxus::prelude::*;

use crate::i18n::{
    alarm_label, fmt_day_long, fmt_day_short, fmt_dt_time, fmt_duration, priority_name, repeat_name,
};
use crate::model::{Event, Priority};
use crate::state::use_app;
use crate::ui::icons::{cal_icon, Icon, I};

#[component]
pub fn EventCard() -> Element {
    let app = use_app();
    // It opens out of the tile that was pressed (Round 48).
    use_effect(|| {
        document::eval(include_str!("card_open.js"));
    });
    let ui = app.ui.read();
    let sel = ui.sel;
    let editing = ui.editing;
    let at = ui.pop_at;
    drop(ui);
    let ev = sel.and_then(|s| app.data.read().event(s.id).cloned());
    let (Some(s), Some(ev), false) = (sel, ev, editing) else {
        return rsx! {};
    };
    // Anchor next to the click (flipping to the left near the right edge), kept on screen.
    let vw = crate::platform::viewport_width().unwrap_or(1440.0);
    let style = match at {
        Some((x, y)) => {
            let flip = x + 18.0 + 350.0 > vw - 12.0;
            let (left, ox) = if flip { ((x - 368.0).max(12.0), 350.0) } else { (x + 18.0, -18.0) };
            // Round 29 — clear of the safe area too (a phone on its side: its notch or Dynamic
            // Island at a side, the home indicator below; --safe-* in style.css, 0 elsewhere).
            format!(
                "left: clamp(max(12px, calc(var(--safe-l, 0px) + 8px)), {left}px, calc(100vw - 362px - var(--safe-r, 0px))); \
                 top: clamp(76px, {top}px, calc(var(--vvh, 100vh) - min(70vh, 520px) - 12px - var(--safe-b, 0px))); --ox: {ox}px;",
                top = y - 60.0,
            )
        }
        None => "right: max(22px, calc(var(--safe-r, 0px) + 12px)); top: 82px; --ox: 40px;".to_string(),
    };
    let key = format!("{}-{}", s.id, s.date);
    // A keyed dynamic child so a new selection remounts (fresh animation and scroll).
    rsx! {
        {rsx! {
            div { key: "{key}", class: "event-card glass", style: "{style}",
                onpointerdown: move |e: PointerEvent| e.stop_propagation(),
                CardBody { ev, occ_date: s.date }
            }
        }}
    }
}

#[component]
fn CardBody(ev: Event, occ_date: NaiveDate) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let id = ev.id;
    let start = occ_date.and_time(ev.start.time());
    let dur = ev.duration();
    let end = start + dur;
    let last_day = (end - Duration::seconds(1)).date();
    let when_main = if ev.all_day {
        if last_day == start.date() {
            fmt_day_long(lang, start.date())
        } else {
            format!("{} – {}", fmt_day_short(lang, start.date()), fmt_day_short(lang, last_day))
        }
    } else {
        fmt_day_long(lang, start.date())
    };
    let when_sub = if ev.all_day {
        t.all_day.to_string()
    } else {
        format!("{} – {}  ·  {}", fmt_dt_time(start, h24), fmt_dt_time(end, h24), fmt_duration(lang, dur.num_minutes()))
    };
    let title = if ev.title.trim().is_empty() { t.new_event.to_string() } else { ev.title.clone() };
    // With the to-do list off, a time-blocked task shows as a plain event.
    let task = ev.task.filter(|_| app.data.read().settings.tasks_enabled).and_then(|tid| app.data.read().task(tid).cloned());
    let cal = ev.calendar;
    let ro = app.data.read().is_read_only(cal);
    let (cal_class, cal_icon_v) = {
        let d = app.data.read();
        (d.cal_class(cal), d.cal_icon(cal))
    };
    let reminders = ev.alarms().into_iter().map(|r| alarm_label(lang, r, h24)).collect::<Vec<_>>().join(" · ");
    let repeat = if ev.is_recurring() {
        let mut r = repeat_name(lang, ev.repeat).to_string();
        if let Some(u) = ev.repeat_until {
            r = format!("{r} · {} {}", t.until.to_lowercase(), crate::i18n::fmt_day_month(lang, u));
        }
        Some(r)
    } else {
        None
    };
    let prio = ev.priority;
    // Round 34 — under a finger, no key after a button's name (VoiceOver read "Delete ⌫").
    let touch = crate::platform::touch_only();
    let tip_edit = if touch { t.edit.to_string() } else { format!("{}  E", t.edit) };
    let tip_delete = if touch { t.delete.to_string() } else { format!("{}  ⌫", t.delete) };

    rsx! {
        div { class: "card-actions",
            if ro {
                // Shared with you: look, copy into your own calendar, but don't change.
                span { class: "card-ro", Icon { i: I::Eye, size: 13.0 } "{t.read_only}" }
                button {
                    class: "icon-btn",
                    title: "{t.copy_to_mine}",
                    onclick: move |_| app.duplicate_event(id, occ_date),
                    Icon { i: I::Copy, size: 16.0 }
                }
            } else {
                button { class: "icon-btn", title: "{tip_edit}", onclick: move |_| app.start_editing(), Icon { i: I::Pencil, size: 16.0 } }
                button {
                    class: "icon-btn",
                    title: "{t.duplicate}",
                    onclick: move |_| app.duplicate_event(id, occ_date),
                    Icon { i: I::Copy, size: 16.0 }
                }
                // Round 15 — event templates.
                button {
                    class: "icon-btn",
                    title: "{t.tpl_save_as}",
                    onclick: move |_| crate::ui::templates_ui::open_save(app, id, occ_date),
                    Icon { i: I::Stack, size: 16.0 }
                }
                button {
                    class: "icon-btn",
                    title: "{tip_delete}",
                    onclick: move |_| app.request_delete(id, occ_date),
                    Icon { i: I::Trash, size: 16.0 }
                }
            }
            // Round 15 — send to phone (shared calendars too: it only copies).
            // (Round 19: not on a phone itself — style.css, "screens: phones".)
            button {
                class: "icon-btn phone-send",
                title: "{t.phone_send}",
                onclick: move |_| crate::ui::phone_qr::open_event(app, id, occ_date),
                Icon { i: I::Phone, size: 16.0 }
            }
            span { class: "spacer" }
            button { class: "icon-btn", title: "{t.close}", onclick: move |_| app.deselect(), Icon { i: I::Close, size: 16.0 } }
        }
        div { class: "card-head",
            span { class: "card-cat {cal_class}", Icon { i: cal_icon(cal_icon_v), size: 15.0 } }
            div { class: "card-titles",
                h3 { class: if task.as_ref().map(|t| t.done).unwrap_or(false) { "done" } else { "" }, "{title}" }
                div { class: "card-when", "{when_main}" }
                div { class: "card-when sub", "{when_sub}" }
            }
        }
        div { class: "card-rows",
            if let Some(task) = task.clone() {
                button {
                    class: "card-row task-row",
                    onclick: move |_| app.toggle_task(task.id),
                    span { class: if task.done { "check on" } else { "check" },
                        svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
                    }
                    span { if task.done { "{t.completed}" } else { "{t.tasks}" } }
                }
            }
            div { class: "card-row",
                Icon { i: I::Calendar, size: 15.0 }
                span { "{app.cal_name(cal)}" }
            }
            if prio != Priority::None {
                div { class: "card-row",
                    span { class: "prio-flag {prio.class()}", Icon { i: I::Flag, size: 15.0 } }
                    span { "{t.priority}: {priority_name(lang, prio)}" }
                }
            }
            if let Some(r) = repeat {
                div { class: "card-row", Icon { i: I::Repeat, size: 15.0 } span { "{r}" } }
            }
            if !reminders.is_empty() {
                div { class: "card-row", Icon { i: I::Bell, size: 15.0 } span { "{reminders}" } }
            }
            if !ev.location.trim().is_empty() {
                div { class: "card-row", Icon { i: I::Pin, size: 15.0 } span { "{ev.location}" } }
            }
            if !ev.notes.trim().is_empty() {
                div { class: "card-row notes", Icon { i: I::Note, size: 15.0 } p { "{ev.notes}" } }
            }
        }
        button {
            class: "card-edit",
            id: "card-edit",
            onmounted: move |e: MountedEvent| {
                // Coming back from the editor: return keyboard focus here (once).
                if app.ui.peek().focus_req {
                    app.with_ui(|u| u.focus_req = false);
                    spawn(async move { let _ = e.data().set_focus(true).await; });
                }
            },
            onclick: move |_| app.start_editing(),
            Icon { i: I::Pencil, size: 14.0 }
            "{t.edit}"
        }
    }
}
