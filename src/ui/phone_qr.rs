//! "Send to phone": an event, or a whole day, as a big QR code for the phone's camera — no
//! server involved. One event is a plain iCalendar VEVENT (the camera offers "Add to
//! calendar"); a day is a share link once Mono's website is published, else one code per
//! event with arrows.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{Duration, NaiveDate, NaiveDateTime};
use dioxus::prelude::*;

use crate::i18n::{events_word, fmt_day_long, fmt_day_month, fmt_day_short, fmt_dt_time};
use crate::model::{Event, Id, View};
use crate::share::{self, NotesFit};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};
use crate::ui::share_sheet::copy_text;

/// What the sheet sends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    /// One event: the occurrence that starts on `date`.
    Event { id: Id, date: NaiveDate },
    /// Every (visible) event of a day.
    Day(NaiveDate),
}

/// The open sheet (None = closed).
static OPEN: GlobalSignal<Option<Job>> = Signal::global(|| None);
/// The code on show when a day goes one event at a time.
static PAGE: GlobalSignal<usize> = Signal::global(|| 0);
/// How many codes the open sheet pages through (read by the arrow keys; not a signal, so
/// rendering never writes one).
static PAGES: AtomicUsize = AtomicUsize::new(0);

pub fn open_event(app: App, id: Id, date: NaiveDate) {
    open(app, Job::Event { id, date });
}

pub fn open_day(app: App, date: NaiveDate) {
    open(app, Job::Day(date));
}

fn open(app: App, job: Job) {
    *PAGE.write() = 0;
    *OPEN.write() = Some(job);
    app.with_ui(|u| u.palette = false);
}

pub fn close() {
    if OPEN.peek().is_some() {
        *OPEN.write() = None;
    }
}

pub fn is_open() -> bool {
    OPEN.peek().is_some()
}

/// While the sheet is open it takes the keys: ← / → page through the codes, the rest (single-
/// key shortcuts) waits. Returns whether the key was taken.
pub fn handle_key(key: &str) -> bool {
    if !is_open() {
        return false;
    }
    let n = PAGES.load(Ordering::Relaxed);
    let page = *PAGE.peek();
    match key {
        "ArrowLeft" if page > 0 => *PAGE.write() = page - 1,
        "ArrowRight" if page + 1 < n => *PAGE.write() = page + 1,
        _ => {}
    }
    true
}

// ---- ⌘K ----

/// The "send to phone" commands of the palette.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PhoneCmd {
    Today,
    /// The day open in the Day view (when it isn't today).
    Day(NaiveDate),
    /// The selected event.
    Event { id: Id, date: NaiveDate },
}

/// What the palette offers right now: the selected event, today, the day on show.
pub fn palette_cmds(app: &App) -> Vec<PhoneCmd> {
    let ui = app.ui.peek();
    let mut out = vec![];
    if let Some(s) = ui.sel {
        out.push(PhoneCmd::Event { id: s.id, date: s.date });
    }
    out.push(PhoneCmd::Today);
    if ui.view == View::Day && ui.anchor != app.today() {
        out.push(PhoneCmd::Day(ui.anchor));
    }
    out
}

pub fn cmd_label(app: &App, c: PhoneCmd) -> String {
    let t = app.t();
    match c {
        PhoneCmd::Today => t.phone_send_today.into(),
        PhoneCmd::Day(d) => format!("{} — {}", t.phone_send_day, fmt_day_month(app.lang(), d)),
        PhoneCmd::Event { id, .. } => {
            let title = app.data.peek().event(id).map(|e| e.title.trim().to_string()).unwrap_or_default();
            if title.is_empty() { t.phone_send.into() } else { format!("{} — {title}", t.phone_send) }
        }
    }
}

pub fn run_cmd(app: App, c: PhoneCmd) {
    match c {
        PhoneCmd::Today => open_day(app, app.today()),
        PhoneCmd::Day(d) => open_day(app, d),
        PhoneCmd::Event { id, date } => open_event(app, id, date),
    }
}

// ---- The sheet ----

/// One event to send: its occurrence and what to call it.
#[derive(Clone, PartialEq)]
struct Item {
    ev: Event,
    date: NaiveDate,
    start: NaiveDateTime,
    end: NaiveDateTime,
    title: String,
}

fn items_for(app: App, job: Job) -> Vec<Item> {
    let t = app.t();
    let d = app.data.read();
    let item = |ev: &Event, date: NaiveDate| {
        let start = date.and_time(ev.start.time());
        let end = start.checked_add_signed(ev.duration()).unwrap_or(start);
        let title = if ev.title.trim().is_empty() { t.new_event.to_string() } else { ev.title.trim().to_string() };
        Item { ev: ev.clone(), date, start, end, title }
    };
    match job {
        Job::Event { id, date } => d.event(id).map(|e| vec![item(e, date)]).unwrap_or_default(),
        Job::Day(day) => {
            let mut out: Vec<Item> = crate::cal::occurrences(&d, day, day + Duration::days(1))
                .into_iter()
                .filter_map(|o| {
                    let e = d.event(o.id)?;
                    // Public holidays are on every phone already.
                    if d.calendar(e.calendar).is_some_and(crate::holiday_cal::is_holidays) {
                        return None;
                    }
                    Some(item(e, o.date))
                })
                .collect();
            out.sort_by(|a, b| (!a.ev.all_day, a.start, &a.title).cmp(&(!b.ev.all_day, b.start, &b.title)));
            out
        }
    }
}

/// "Wed, 18 Nov · 10:00 – 11:00" (with `date`) or "10:00 – 11:00"; all-day ones say so.
fn when_of(app: App, it: &Item, with_date: bool) -> String {
    let lang = app.lang();
    let h24 = app.h24();
    let t = app.t();
    let last = (it.end - Duration::seconds(1)).date();
    let time = if it.ev.all_day {
        if last > it.start.date() {
            format!("{} – {}", fmt_day_short(lang, it.start.date()), fmt_day_short(lang, last))
        } else {
            t.all_day.to_string()
        }
    } else {
        format!("{} – {}", fmt_dt_time(it.start, h24), fmt_dt_time(it.end, h24))
    };
    if with_date && !(it.ev.all_day && last > it.start.date()) { format!("{} · {time}", fmt_day_long(lang, it.start.date())) } else { time }
}

#[component]
pub fn PhoneSheet() -> Element {
    let job = *OPEN.read();
    rsx! {
        div {
            class: if job.is_some() { "modal-wrap phone-wrap open" } else { "modal-wrap phone-wrap" },
            onclick: move |_| close(),
            if let Some(j) = job { PhoneBody { key: "{j:?}", job: j } }
        }
    }
}

#[component]
fn PhoneBody(job: Job) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let items = items_for(app, job);
    // The whole day in one code (a share link) or one code per event.
    let mut each = use_signal(|| false);
    // The last code drawn: the sheet re-renders (clock, page turns) without redrawing it.
    let cache = use_hook(|| Rc::new(RefCell::new((String::new(), String::new()))));

    let (heading, sub) = match job {
        Job::Event { .. } => (t.phone_send, items.first().map(|i| when_of(app, i, true)).unwrap_or_default()),
        Job::Day(d) => (t.phone_send_day, format!("{} · {} {}", fmt_day_long(lang, d), items.len(), events_word(lang, items.len()))),
    };

    // A day as one share link — only when the website is published (a phone can open it) and
    // the link stays short enough for a readable code.
    let (link, too_long) = match job {
        Job::Day(d) if items.len() > 1 && !crate::links::site_unset() => {
            let color = { app.data.read().calendar(items[0].ev.calendar).map(|c| c.color).unwrap_or(0) };
            let list: Vec<(Event, NaiveDateTime, NaiveDateTime)> = items.iter().map(|i| (i.ev.clone(), i.start, i.end)).collect();
            let pkg = share::day_package(fmt_day_long(lang, d), color, &list, app.today());
            match share::phone_link(&share::encode(&pkg)) {
                Some(l) if l.len() <= share::PHONE_LINK_MAX => (Some(l), false),
                Some(_) => (None, true),
                None => (None, false),
            }
        }
        _ => (None, false),
    };
    let link_mode = link.is_some() && !each();
    let n = items.len();
    let paging = !link_mode && n > 1;
    PAGES.store(if paging { n } else { 0 }, Ordering::Relaxed);
    let page = (*PAGE.read()).min(n.saturating_sub(1));
    let current = items.get(page).cloned();

    // What the code carries.
    let (payload, notes) = match (&link, &current) {
        (Some(l), _) if link_mode => (l.clone(), NotesFit::Empty),
        (_, Some(it)) => {
            let p = share::phone_vevent(&it.ev, it.date, &it.title, &crate::platform::clock_to_utc);
            (p.text, p.notes)
        }
        _ => (String::new(), NotesFit::Empty),
    };
    let svg = {
        let mut c = cache.borrow_mut();
        if c.0 != payload {
            let svg = if payload.is_empty() { String::new() } else { crate::sync::qr_svg(&payload).unwrap_or_default() };
            *c = (payload.clone(), svg);
        }
        c.1.clone()
    };
    // Finer codes are drawn bigger, so each module stays a few pixels wide.
    let qr_cls = match payload.len() {
        0..=250 => "phone-qr",
        251..=500 => "phone-qr dense",
        _ => "phone-qr xdense",
    };
    let hint = if link_mode {
        t.phone_link_hint
    } else if paging {
        t.phone_day_hint
    } else {
        t.phone_hint
    };
    let count = t.phone_of.replace("{i}", &(page + 1).to_string()).replace("{n}", &n.to_string());
    let (cap_title, cap_when) = match &current {
        Some(it) if !link_mode && matches!(job, Job::Day(_)) => (it.title.clone(), when_of(app, it, false)),
        Some(it) if !link_mode => (it.title.clone(), String::new()),
        _ => (String::new(), String::new()),
    };
    let link_on = link.is_some();
    let mode_i = if each() { 1 } else { 0 };
    let copy_text_v = payload.clone();
    let items_ics = items.clone();
    let empty = items.is_empty();
    // One event of a busier day: offer the whole day too (there is no day menu to find it in).
    let whole_day = match job {
        Job::Event { date, .. } => {
            let d = app.data.read();
            let others = crate::cal::occurrences(&d, date, date + Duration::days(1))
                .iter()
                .filter(|o| d.event(o.id).is_some_and(|e| !d.calendar(e.calendar).is_some_and(crate::holiday_cal::is_holidays)))
                .count();
            (others > 1).then_some(date)
        }
        Job::Day(_) => None,
    };

    rsx! {
        div { class: "share-sheet glass phone-sheet", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "imp-head-ic", Icon { i: I::Phone, size: 18.0 } }
                div { class: "imp-head-text",
                    h2 { "{heading}" }
                    span { "{sub}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body phone-body",
                if link_on && n > 1 {
                    div { class: "segmented small phone-mode", style: "--n: 2; --i: {mode_i};",
                        div { class: "seg-pill" }
                        button { class: if !each() { "seg active" } else { "seg" }, onclick: move |_| each.set(false), "{t.phone_all}" }
                        button { class: if each() { "seg active" } else { "seg" }, onclick: move |_| { *PAGE.write() = 0; each.set(true); }, "{t.phone_each}" }
                    }
                }
                if empty {
                    div { class: "phone-empty", Icon { i: I::Calendar, size: 22.0 } span { "{t.phone_empty}" } }
                } else {
                    div { class: "phone-stage",
                        if paging {
                            button {
                                class: "icon-btn phone-nav",
                                title: "{t.phone_prev}",
                                disabled: page == 0,
                                onclick: move |_| { let p = *PAGE.peek(); if p > 0 { *PAGE.write() = p - 1; } },
                                Icon { i: I::ChevronLeft, size: 18.0 }
                            }
                        }
                        {rsx! {
                            div { key: "{page}-{link_mode}", class: "{qr_cls}", role: "img", "aria-label": "{heading}", dangerous_inner_html: "{svg}" }
                        }}
                        if paging {
                            button {
                                class: "icon-btn phone-nav",
                                title: "{t.phone_next}",
                                disabled: page + 1 >= n,
                                onclick: move |_| { let p = *PAGE.peek(); if p + 1 < n { *PAGE.write() = p + 1; } },
                                Icon { i: I::ChevronRight, size: 18.0 }
                            }
                        }
                    }
                    if !cap_title.is_empty() {
                        div { class: "phone-caption",
                            if paging { span { class: "phone-count", "{count}" } }
                            span { class: "phone-ev-title", "{cap_title}" }
                            if !cap_when.is_empty() { span { class: "phone-ev-when", "{cap_when}" } }
                        }
                    }
                    p { class: "phone-hint", "{hint}" }
                    if let Some(day) = whole_day {
                        button { class: "link-btn phone-day-link", onclick: move |_| open_day(app, day),
                            Icon { i: I::Calendar, size: 13.0 }
                            "{t.phone_send_day}"
                        }
                    }
                    if notes == NotesFit::Shortened {
                        div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{t.phone_notes_cut}" } }
                    }
                    if notes == NotesFit::Dropped {
                        div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{t.phone_notes_out}" } }
                    }
                    if too_long {
                        div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{t.phone_too_long}" } }
                    }
                }
            }
            div { class: "import-foot phone-foot",
                if !empty {
                    button {
                        class: "ghost-btn",
                        onclick: move |_| {
                            copy_text(&copy_text_v);
                            let msg = if link_mode { app.t().link_copied } else { app.t().phone_copied };
                            app.notify(msg, false);
                        },
                        Icon { i: if link_mode { I::Link } else { I::Copy }, size: 15.0 }
                        if link_mode { "{t.copy_link}" } else { "{t.phone_copy}" }
                    }
                    button {
                        class: "ghost-btn",
                        onclick: move |_| save_ics(app, job, &items_ics),
                        Icon { i: I::Download, size: 15.0 }
                        "{t.phone_save}"
                    }
                }
                span { class: "import-sum" }
                button { class: "primary-btn", onclick: move |_| close(), "{t.done}" }
            }
        }
    }
}

/// The event (or the whole day) as an .ics file — with the full notes and the reminders the
/// code had no room for.
fn save_ics(app: App, job: Job, items: &[Item]) {
    let ics = {
        let d = app.data.peek();
        let mut only = (*d).clone();
        only.events = items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                let mut e = it.ev.clone();
                e.id = i as Id + 1;
                e.start = it.start;
                e.end = it.end;
                e.repeat = crate::model::Repeat::None;
                e.repeat_until = None;
                e.exdates.clear();
                e
            })
            .collect();
        crate::ics::export_ics(&only)
    };
    let file = match job {
        Job::Day(d) => format!("mono-{}.ics", d.format("%Y-%m-%d")),
        Job::Event { .. } => {
            let name = items.first().map(|i| i.title.as_str()).unwrap_or("event");
            let safe: String = name.chars().take(60).map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
            format!("{}.ics", if safe.trim().is_empty() { "event" } else { safe.trim() })
        }
    };
    app.save_file(&file, "text/calendar", &ics);
}
