//! Right-side glass inspector for the selected event. Edits apply live.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use dioxus::prelude::*;

use crate::cal;
use crate::i18n::{alarm_label, fmt_day_long, fmt_duration, priority_name, reminder_label, repeat_name};
use crate::model::{Event, Priority, Repeat};
use crate::state::{use_app, Choice};
use crate::ui::datetime::{DateField, DatePicker, TimeField};
use crate::ui::icons::{cal_icon, Icon, I};

/// Reminder choices offered in the editor and settings (minutes before; None = off).
pub const REMINDERS: [Option<u32>; 8] = [None, Some(0), Some(5), Some(10), Some(15), Some(30), Some(60), Some(1440)];
/// Round 44 — the editor also offers an all-day event a reminder on its own day at 9:00
/// (minutes after its midnight).
const ON_THE_DAY: i64 = 9 * 60;

/// Which date field has its month open below it.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Start,
    End,
    Until,
}

#[component]
pub fn Inspector() -> Element {
    let app = use_app();
    let sel = app.ui.read().sel;
    let editing = app.ui.read().editing;
    let ev = sel.and_then(|s| app.data.read().event(s.id).cloned()).filter(|_| editing);
    let open = ev.is_some();
    // Round 42 — a phone's new event: the compact sheet (ui/quick_create.rs), pulled up: the
    // whole editor.
    let (quick, full) = {
        let u = app.ui.read();
        (u.quick && open, u.quick && u.quick_full && open)
    };
    // (It keeps its shape while it slides away: the compact sheet doesn't grow to the editor's
    // height on its way out. A new opening says what it is.)
    let last = use_hook(|| std::rc::Rc::new(std::cell::Cell::new((false, false))));
    let (quick, full) = if open {
        last.set((quick, full));
        (quick, full)
    } else {
        last.get()
    };
    rsx! {
        aside {
            class: if open { "inspector glass open" } else { "inspector glass" },
            class: if quick { "qc" },
            class: if full { "qc-full" },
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
    let quick = app.ui.read().quick;
    let id = ev.id;
    let dur = ev.duration();
    // Displayed start = this occurrence.
    let start = occ_date.and_time(ev.start.time());
    let end = start + dur;
    let all_day = ev.all_day;
    let last_day = (end - Duration::seconds(1)).date();
    let recurring = ev.is_recurring();
    // Every reminder; negative: on an all-day event's own day (Round 44).
    let rems = ev.alarms();
    let h24 = app.h24();
    // With the to-do list off, a time-blocked task shows as a plain event.
    let task = ev.task.filter(|_| app.data.read().settings.tasks_enabled).and_then(|tid| app.data.read().task(tid).cloned());

    // A new time for one occurrence of a series: ask first, as dragging does (this one only,
    // or every repeat). The date / time field gives up the focus, or Esc would blur it,
    // commit it again and bring the question straight back. (Later, not from inside this
    // handler: a blur event handled while this one runs would re-enter the runtime.)
    let ask = move |c: Choice| {
        document::eval("setTimeout(() => { const a = document.activeElement; if (a && a.blur && a.closest && a.closest('.insp')) a.blur(); }, 0);");
        app.with_ui(|u| u.choice = Some(c));
    };
    // Shift the series so that this occurrence starts at `new_start`.
    let set_start = move |new_start: NaiveDateTime| {
        let delta = new_start - start;
        if delta == Duration::zero() {
            return;
        }
        if recurring {
            ask(Choice::Move { id, date: occ_date, delta });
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
        if recurring {
            let len = (new_end - start).max(Duration::minutes(if all_day { 24 * 60 } else { 15 }));
            let delta = len - dur;
            if delta != Duration::zero() {
                ask(Choice::Resize { id, date: occ_date, delta });
            }
            return;
        }
        app.edit(|d| {
            if let Some(e) = d.event_mut(id) {
                let len = (new_end - start).max(Duration::minutes(if e.all_day { 24 * 60 } else { 15 }));
                e.end = e.start + len;
            }
        });
    };

    let title_cls = if ev.title.is_empty() { "insp-title empty" } else { "insp-title" };
    let end_day = if all_day { last_day } else { end.date() };
    // One date field at a time has Mono's month open under its row.
    let mut picking = use_signal(|| None::<Pick>);
    let mut toggle = move |p: Pick| picking.set(if *picking.peek() == Some(p) { None } else { Some(p) });
    let pick_end = move |d: NaiveDate| {
        if all_day {
            if d >= start.date() {
                set_end(cal::midnight(d) + Duration::days(1));
            }
        } else {
            let ne = d.and_time(end.time());
            if ne > start {
                set_end(ne);
            }
        }
    };
    let summary = if all_day {
        if last_day == start.date() {
            fmt_day_long(lang, start.date())
        } else {
            format!("{} → {}", crate::i18n::fmt_day_short(lang, start.date()), crate::i18n::fmt_day_short(lang, last_day))
        }
    } else {
        format!("{} · {}", fmt_day_long(lang, start.date()), fmt_duration(lang, dur.num_minutes()))
    };

    let cal_opts: Vec<(crate::model::Id, String, String, crate::model::CalIcon)> = {
        let d = app.data.read();
        // Events can't be moved into calendars shared with you (read-only).
        d.calendars.iter().filter(|c| !c.read_only).map(|c| (c.id, c.class(), crate::i18n::calendar_name(lang, c), c.icon)).collect()
    };
    // Two columns when a name is too long for a third of the card ("Concentration",
    // "Спілкування"): whole names rather than "Concentrat…".
    let cats_cls = if cal_opts.iter().any(|o| o.2.chars().count() > 9) { "cats wide" } else { "cats" };
    rsx! {
        div { class: "insp",
            if quick {
                QuickTop {}
            } else {
            div { class: "insp-top",
                if let Some(task) = task.clone() {
                    button {
                        class: if task.done { "check on big" } else { "check big" },
                        onclick: move |_| app.toggle_task(task.id),
                        svg { view_box: "0 0 24 24", path { d: "M6 12.5l4 4L18 8" } }
                    }
                }
                div { class: "insp-summary", "{summary}" }
                button { class: "done-btn", onclick: move |_| app.stop_editing(), "{t.done}" }
            }
            }
            // Grows with the title in every browser: a hidden copy of it (data-value, see
            // style.css) sizes the cell the box fills. `field-sizing` alone needs WebKit 26.
            div { class: "insp-title-wrap", "data-value": "{ev.title}",
                textarea {
                    class: "{title_cls}",
                    rows: "1",
                    placeholder: if quick { "{t.qc_add_title}" } else { "{t.new_event}" },
                    // (Round 42: the keyboard's Return reads "Done" on a phone's new event.)
                    enterkeyhint: if quick { "done" },
                    value: "{ev.title}",
                    onmounted: move |e: MountedEvent| {
                        // New events, and "Edit" from the card, start with the title focused.
                        let asked = app.ui.peek().focus_req;
                        if asked {
                            app.with_ui(|u| u.focus_req = false);
                        }
                        // (Round 34: under a finger only a new event's: Edit on an event that has
                        // its title brought the keyboard up over the sheet it opened.)
                        // (Round 42: never a phone's new event in its compact sheet: the keyboard
                        // comes up when its title is tapped, not over the grid as it opens.)
                        if (fresh && !quick) || (asked && !crate::platform::touch_only()) {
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
                            app.stop_editing();
                        }
                    },
                }
            }
            if quick {
                QuickWhen { title: ev.title.clone(), start, end, all_day }
                QuickCals { cal: ev.calendar }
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
                        DateField { value: Some(start.date()), open: picking() == Some(Pick::Start), on_toggle: move |_| toggle(Pick::Start) }
                        if !all_day {
                            TimeField {
                                value: start.time(),
                                on_focus: move |_| picking.set(None),
                                on_commit: move |tm: NaiveTime| set_start(start.date().and_time(tm)),
                            }
                        }
                    }
                }
                if picking() == Some(Pick::Start) {
                    DatePicker {
                        value: Some(start.date()),
                        on_pick: move |d: NaiveDate| {
                            picking.set(None);
                            set_start(d.and_time(start.time()));
                        },
                    }
                }
                div { class: "row",
                    span { class: "row-label", "{t.ends}" }
                    div { class: "row-inputs",
                        DateField { value: Some(end_day), open: picking() == Some(Pick::End), on_toggle: move |_| toggle(Pick::End) }
                        if !all_day {
                            TimeField {
                                value: end.time(),
                                on_focus: move |_| picking.set(None),
                                on_commit: move |tm: NaiveTime| {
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
                if picking() == Some(Pick::End) {
                    DatePicker {
                        value: Some(end_day),
                        min: Some(start.date()),
                        on_pick: move |d: NaiveDate| {
                            picking.set(None);
                            if d != end_day {
                                pick_end(d);
                            }
                        },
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
                            DateField {
                                value: ev.repeat_until,
                                open: picking() == Some(Pick::Until),
                                empty: t.forever.to_string(),
                                on_toggle: move |_| toggle(Pick::Until),
                            }
                            if ev.repeat_until.is_some() {
                                button {
                                    class: "chip",
                                    onclick: move |_| { picking.set(None); app.edit(|d| if let Some(e) = d.event_mut(id) { e.repeat_until = None; }); app.fix_selection(); },
                                    "{t.forever}"
                                }
                            }
                        }
                    }
                    if picking() == Some(Pick::Until) {
                        DatePicker {
                            value: ev.repeat_until,
                            min: Some(ev.start.date()),
                            on_pick: move |u: NaiveDate| {
                                picking.set(None);
                                app.edit(|d| if let Some(e) = d.event_mut(id) { e.repeat_until = Some(u.max(e.start.date())); });
                                app.fix_selection();
                            },
                        }
                    }
                    // Times ask "this event or all?"; everything else is the series' own.
                    div { class: "insp-note", Icon { i: I::Info, size: 13.0 } span { "{t.series_note}" } }
                }
            }

            // (A phone's new event has its calendars in a row of their own above: QuickCals.)
            if !quick {
            div { class: "insp-card",
                div { class: "row-label block", Icon { i: I::Calendar, size: 15.0 } "{t.calendar}" }
                div { class: "{cats_cls}",
                    for (cid, ccls, cname, cic) in cal_opts {
                        button {
                            key: "{cid}",
                            class: if cid == ev.calendar { "cat-pick on" } else { "cat-pick" },
                            // A long name ends in "…" in its column: the whole name on hover.
                            title: "{cname}",
                            onclick: move |_| {
                                app.edit(|d| if let Some(e) = d.event_mut(id) { e.calendar = cid; });
                                app.reveal_calendar(cid);
                            },
                            span { class: "swatch {ccls}", Icon { i: cal_icon(cic), size: 12.0 } }
                            span { class: "cat-name", "{cname}" }
                        }
                    }
                }
            }
            }

            div { class: "insp-card",
                div { class: "row-label block", Icon { i: I::Flag, size: 15.0 } "{t.priority}" }
                div { class: "prio-pick",
                    for p in Priority::ALL {
                        button {
                            class: if p == ev.priority { "prio-opt on {p.class()}" } else { "prio-opt {p.class()}" },
                            onclick: move |_| app.edit(|d| if let Some(e) = d.event_mut(id) { e.priority = p; }),
                            span { class: "prio-dot" }
                            "{priority_name(lang, p)}"
                        }
                    }
                }
                // Several reminders: one chip each (× removes it), and "+ Add" for another.
                div { class: "row rem-row",
                    span { class: "row-label", Icon { i: I::Bell, size: 15.0 } "{t.reminder}" }
                    div { class: "rem-chips",
                        for r in rems.clone() {
                            span { key: "{r}", class: "rem-chip",
                                "{alarm_label(lang, r, h24)}"
                                button {
                                    class: "rem-x",
                                    title: "{t.remove}",
                                    onclick: move |_| app.edit(|d| if let Some(e) = d.event_mut(id) {
                                        let v: Vec<i64> = e.alarms().into_iter().filter(|x| *x != r).collect();
                                        e.set_alarms(&v);
                                    }),
                                    Icon { i: I::Close, size: 10.0 }
                                }
                            }
                        }
                        if rems.len() < crate::model::MAX_REMINDERS {
                            div { class: "select-wrap rem-add",
                                select {
                                    // Re-created after each pick so it shows "+ Add" again.
                                    key: "{rems.len()}-{rems.first().copied().unwrap_or(9999)}",
                                    onchange: move |e| {
                                        let Ok(m) = e.value().parse::<i64>() else { return };
                                        app.edit(|d| if let Some(e) = d.event_mut(id) {
                                            let mut v = e.alarms();
                                            v.push(m);
                                            e.set_alarms(&v);
                                        });
                                    },
                                    option { value: "", selected: true, disabled: true, if rems.is_empty() { "{t.no_reminder}" } else { "+ {t.add_reminder}" } }
                                    // An all-day event: on its own day at 9:00 first (its start
                                    // is midnight, so "before" means the night before).
                                    if all_day && !rems.contains(&-ON_THE_DAY) {
                                        option { value: "{-ON_THE_DAY}", "{alarm_label(lang, -ON_THE_DAY, h24)}" }
                                    }
                                    for m in REMINDERS.iter().flatten().copied().filter(|m| !rems.contains(&i64::from(*m))) {
                                        option { value: "{m}", "{reminder_label(lang, Some(m))}" }
                                    }
                                }
                                Icon { i: I::ChevronDown, size: 12.0 }
                            }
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

            // (Nothing to copy, save as a template or delete before a new event is saved.)
            if !quick {
            div { class: "insp-actions",
                button {
                    class: "ghost-btn",
                    onclick: move |_| app.duplicate_event(id, occ_date),
                    Icon { i: I::Copy, size: 15.0 }
                    "{t.duplicate}"
                }
                // Round 15 — event templates.
                button {
                    class: "ghost-btn",
                    onclick: move |_| crate::ui::templates_ui::open_save(app, id, occ_date),
                    Icon { i: I::Stack, size: 15.0 }
                    "{t.tpl_save_as}"
                }
                // Round 15 — send to phone.
                button {
                    class: "ghost-btn phone-send",
                    onclick: move |_| crate::ui::phone_qr::open_event(app, id, occ_date),
                    Icon { i: I::Phone, size: 15.0 }
                    "{t.phone_send}"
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
}

/// Round 42 — the compact sheet's top (a phone's new event, ui/quick_create.rs): the grabber
/// that pulls it up into the whole editor (and down again, or away), × and Save.
#[component]
fn QuickTop() -> Element {
    let app = use_app();
    let t = app.t();
    rsx! {
        div { class: "qc-top",
            div { class: "qc-grab", title: "{t.qc_more}", aria_label: "{t.qc_more}", role: "button",
                onclick: move |_| { let f = app.ui.peek().quick_full; app.with_ui(|u| u.quick_full = !f); },
                span {}
            }
            div { class: "qc-bar",
                button { class: "qc-x", title: "{t.cancel}", aria_label: "{t.cancel}", onclick: move |_| app.quick_cancel(),
                    Icon { i: I::Close, size: 17.0 }
                }
                button { class: "qc-save", onclick: move |_| app.quick_save(), "{t.qc_save}" }
            }
        }
    }
}

/// Round 42 — when the new event is: "Wednesday, 2 December · 10:00 – 11:00", following its box
/// as it is dragged. Words in the title that will move it on Save ("lunch 1pm") show here
/// already, in the accent colour.
#[component]
fn QuickWhen(title: String, start: NaiveDateTime, end: NaiveDateTime, all_day: bool) -> Element {
    let app = use_app();
    let lang = app.lang();
    let h24 = app.h24();
    let today = app.today();
    let (s, e) = crate::ui::quick_create::QC_DRAG.read().unwrap_or((start, end));
    let w = crate::ui::quick_create::words(&title, s, e, today);
    let (s, e, said) = match &w {
        Some(w) if (w.start, w.end) != (s, e) => (w.start, w.end, true),
        _ => (s, e, false),
    };
    let line = if all_day { fmt_day_long(lang, s.date()) } else { crate::ui::quick_create::when_line(lang, s, e, h24, today) };
    rsx! {
        div { class: if said { "qc-when said" } else { "qc-when" }, "{line}" }
    }
}

/// Round 42 — the new event's calendar: a row of its calendars to pick from, scrolling sideways.
#[component]
fn QuickCals(cal: crate::model::Id) -> Element {
    let app = use_app();
    let lang = app.lang();
    let opts: Vec<(crate::model::Id, String, String, crate::model::CalIcon)> = {
        let d = app.data.read();
        d.calendars.iter().filter(|c| !c.read_only).map(|c| (c.id, c.class(), crate::i18n::calendar_name(lang, c), c.icon)).collect()
    };
    let Some(id) = app.ui.read().sel.map(|s| s.id) else { return rsx! {} };
    rsx! {
        div { class: "qc-cals", role: "radiogroup", aria_label: "{app.t().calendar}",
            for (cid, ccls, cname, cic) in opts {
                button {
                    key: "{cid}",
                    class: if cid == cal { "qc-cal {ccls} on" } else { "qc-cal {ccls}" },
                    role: "radio",
                    aria_checked: if cid == cal { "true" } else { "false" },
                    onclick: move |_| {
                        app.edit(|d| if let Some(e) = d.event_mut(id) { e.calendar = cid; });
                        app.reveal_calendar(cid);
                    },
                    span { class: "swatch {ccls}", Icon { i: cal_icon(cic), size: 11.0 } }
                    span { class: "qc-cal-n", "{cname}" }
                }
            }
        }
    }
}
