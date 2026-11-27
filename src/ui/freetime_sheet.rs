//! The "Find free time" sheet (⌘K → Find free time, the "+" menu, or a phrase such as
//! "free 1h this week"): a length, a range of days and — folded away — working hours,
//! weekends, a buffer and the calendars that count. The open windows are listed day by day,
//! each day with a small timeline of its working hours; a click books the window. The search
//! itself is `crate::freetime`.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Timelike};
use dioxus::prelude::*;

use crate::freetime::{self, Ask, FreePrefs, Query, Slot, Span, Zone, BUFFERS, MAX_LEN, MIN_LEN};
use crate::i18n::{calendar_name, fmt_day_month, fmt_dt_time, fmt_duration, fmt_time, wd_full};
use crate::model::{Id, Lang, View};
use crate::state::{use_app, App};
use crate::ui::datetime::{DateField, DatePicker, TimeField};
use crate::ui::icons::{Icon, I};

/// The sheet: open with what a phrase asked for (and a fresh key each time it opens).
static SHEET: GlobalSignal<Option<(Ask, u64)>> = Signal::global(|| None);

/// Open the sheet, filled in with `ask` (the rest as last time).
pub fn open(ask: Ask) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *SHEET.write() = Some((ask, seq));
}

pub fn close() {
    if SHEET.peek().is_some() {
        *SHEET.write() = None;
    }
}

pub fn is_open() -> bool {
    SHEET.peek().is_some()
}

/// The lengths with a chip of their own.
const LENGTHS: [u32; 4] = [30, 60, 90, 120];

/// "30 min", "1 h", "1.5 h" / "1,5 ч", "1 h 15 min".
pub fn len_label(lang: Lang, mins: u32) -> String {
    let t = crate::i18n::tr(lang);
    if mins > 60 && mins % 60 == 30 {
        let sep = if lang == Lang::En { "." } else { "," };
        return format!("{}{sep}5 {}", mins / 60, t.hr);
    }
    fmt_duration(lang, mins as i64)
}

/// "Tomorrow" · "20 November"; "Friday" · "27 November".
fn day_label(lang: Lang, d: NaiveDate, today: NaiveDate) -> (String, String) {
    let t = crate::i18n::tr(lang);
    let first = match (d - today).num_days() {
        0 => t.today.to_string(),
        1 => t.tomorrow.to_string(),
        _ => wd_full(lang, d.weekday()).to_string(),
    };
    let mut second = fmt_day_month(lang, d);
    if d.year() != today.year() {
        second = format!("{second} {}", d.year());
    }
    (first, second)
}

/// Minutes after midnight as a time of day (24:00 shows as 00:00).
fn time_of(mins: u16) -> NaiveTime {
    let m = (mins % (24 * 60)) as u32;
    NaiveTime::from_hms_opt(m / 60, m % 60, 0).unwrap_or(NaiveTime::MIN)
}

fn save_prefs(app: App, f: impl FnOnce(&mut FreePrefs)) {
    let mut p = app.data.peek().settings.free_time.clone();
    f(&mut p);
    let p = p.sane();
    if app.data.peek().settings.free_time != p {
        let mut data = app.data;
        data.write().settings.free_time = p;
    }
}

/// Make the event: in the view on screen when it shows the day's hours (else the week, or the
/// day itself when the week hides weekends), in the editor so the title can be typed. (Also the
/// sidebar's Free time widget, round 17.)
pub(crate) fn book(app: App, s: Slot) {
    close();
    let view = app.ui.peek().view;
    let weekend = matches!(s.at.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun);
    let v = if view == View::Day || view == View::Days {
        view
    } else if weekend && !app.data.peek().settings.show_weekends {
        View::Day
    } else {
        View::Week
    };
    app.go(s.at.date(), v);
    app.create_event(s.at, s.at_end, false);
    app.reveal_time(s.at);
}

#[component]
pub fn FreeTimeSheet() -> Element {
    let state = *SHEET.read();
    rsx! {
        div {
            class: if state.is_some() { "modal-wrap open" } else { "modal-wrap" },
            onclick: move |_| close(),
            if let Some((ask, seq)) = state {
                FreeBody { key: "{seq}", ask }
            }
        }
    }
}

#[component]
fn FreeBody(ask: Ask) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let today = app.today();
    let mut minutes = use_signal(|| ask.minutes.unwrap_or(app.data.peek().settings.free_time.clone().sane().minutes));
    let mut own_len = use_signal(|| !LENGTHS.contains(&*minutes.peek()));
    let mut span = use_signal(|| ask.span.unwrap_or_default());
    let mut custom = use_signal(|| (today, today + Duration::days(6)));
    let mut picking = use_signal(|| None::<bool>); // Some(false) = from, Some(true) = to
    let mut opts = use_signal(|| false);
    let mut cals = use_signal(|| freetime::default_cals(&app.data.peek()));
    let mut hover = use_signal(|| None::<Slot>);

    // The clock's zone (Settings, else the system's): lengths over a time change are real.
    let tz_name = use_memo(move || app.data.read().settings.time_zone.clone());
    let zone = use_memo(move || Zone::named(tz_name().or_else(crate::platform::system_time_zone).as_deref()));
    let prefs = use_memo(move || app.data.read().settings.free_time.clone().sane());
    let slots = use_memo(move || {
        let d = app.data.read();
        let now = *app.now.read();
        let days = freetime::span_days(span(), now.date(), d.settings.week_starts_monday, custom());
        let q = Query::new(&prefs(), minutes(), days, cals());
        freetime::find(&d, &q, now, zone())
    });

    let p = prefs();
    let len = minutes();
    let sp = span();
    let all = slots();
    let mut days: Vec<(NaiveDate, Vec<Slot>)> = vec![];
    for s in all.iter() {
        match days.last_mut() {
            Some((d, v)) if *d == s.day => v.push(*s),
            _ => days.push((s.day, vec![*s])),
        }
    }
    let hours_text = format!("{}–{}", fmt_time(time_of(p.day_from), h24), fmt_time(time_of(p.day_to), h24));
    let summary = {
        let mut parts = vec![hours_text.clone(), if p.weekends { t.ft_every_day.to_string() } else { t.ft_weekdays.to_string() }];
        parts.push(if p.buffer == 0 { t.ft_no_buffer.to_string() } else { t.ft_buffer_n.replace("{n}", &p.buffer.to_string()) });
        parts.join(" · ")
    };
    let spans = [
        (Span::Today, t.today),
        (Span::Tomorrow, t.tomorrow),
        (Span::ThisWeek, t.ft_this_week),
        (Span::NextWeek, t.ft_next_week),
        (Span::Custom, t.ft_dates),
    ];
    let all_cals: Vec<(Id, String, String)> = {
        let d = app.data.read();
        let ok = freetime::countable_cals(&d);
        d.calendars.iter().filter(|c| ok.contains(&c.id)).map(|c| (c.id, calendar_name(lang, c), c.class())).collect()
    };
    let (cf, ct) = custom();
    let found = t.ft_found.replace("{n}", &all.len().to_string());
    // Round 19 — a touch screen taps.
    let click_hint = if crate::platform::touch_only() { t.ft_tap_hint } else { t.ft_click_hint };
    let now = *app.now.read();
    // Where a time sits on a day's timeline of its working hours (percent).
    let (day_from, span_w) = (p.day_from as f64, (p.day_to as f64 - p.day_from as f64).max(1.0));
    let pct = move |at: chrono::NaiveDateTime, day: NaiveDate| -> f64 {
        let m = (at - crate::cal::midnight(day)).num_minutes() as f64;
        ((m - day_from) / span_w * 100.0).clamp(0.0, 100.0)
    };

    rsx! {
        div { class: "ft-sheet glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "imp-head-ic", Icon { i: I::FreeTime, size: 18.0 } }
                div { class: "imp-head-text",
                    h2 { "{t.ft_title}" }
                    span { "{t.ft_desc}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "ft-body",
                div { class: "ft-ctl",
                    div { class: "ft-row",
                        span { class: "ft-label", "{t.ft_length}" }
                        div { class: "ft-chips",
                            for m in LENGTHS {
                                button {
                                    key: "{m}",
                                    class: if !own_len() && len == m { "chip on" } else { "chip" },
                                    onclick: move |_| {
                                        own_len.set(false);
                                        minutes.set(m);
                                        save_prefs(app, |p| p.minutes = m);
                                    },
                                    "{len_label(lang, m)}"
                                }
                            }
                            button {
                                class: if own_len() { "chip on" } else { "chip" },
                                onclick: move |_| own_len.set(true),
                                "{t.ft_custom}"
                            }
                            if own_len() {
                                div { class: "ft-stepper",
                                    button {
                                        class: "icon-btn sm",
                                        disabled: len <= MIN_LEN,
                                        onclick: move |_| {
                                            let m = minutes().saturating_sub(15).max(MIN_LEN);
                                            minutes.set(m);
                                            save_prefs(app, |p| p.minutes = m);
                                        },
                                        Icon { i: I::Minus, size: 13.0 }
                                    }
                                    span { class: "ft-step-val", "{len_label(lang, len)}" }
                                    button {
                                        class: "icon-btn sm",
                                        disabled: len >= MAX_LEN,
                                        onclick: move |_| {
                                            let m = (minutes() + 15).min(MAX_LEN);
                                            minutes.set(m);
                                            save_prefs(app, |p| p.minutes = m);
                                        },
                                        Icon { i: I::Plus, size: 13.0 }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "ft-row",
                        span { class: "ft-label", "{t.ft_when}" }
                        div { class: "ft-chips",
                            for (s, label) in spans {
                                button {
                                    key: "{label}",
                                    class: if sp == s { "chip on" } else { "chip" },
                                    onclick: move |_| {
                                        span.set(s);
                                        picking.set(None);
                                    },
                                    "{label}"
                                }
                            }
                        }
                    }
                    if sp == Span::Custom {
                        div { class: "ft-row ft-dates",
                            span { class: "ft-label" }
                            div { class: "ft-chips",
                                DateField { value: Some(cf), open: picking() == Some(false), on_toggle: move |_| picking.set(if picking() == Some(false) { None } else { Some(false) }) }
                                span { class: "ft-dash", "–" }
                                DateField { value: Some(ct), open: picking() == Some(true), on_toggle: move |_| picking.set(if picking() == Some(true) { None } else { Some(true) }) }
                            }
                        }
                        if let Some(which) = picking() {
                            div { class: "ft-pick",
                                DatePicker {
                                    value: Some(if which { ct } else { cf }),
                                    min: Some(today),
                                    on_pick: move |d: NaiveDate| {
                                        let (a, b) = custom();
                                        custom.set(if which { (a.min(d), d) } else { (d, b.max(d)) });
                                        picking.set(None);
                                    },
                                }
                            }
                        }
                    }
                    button {
                        class: if opts() { "ft-opts-toggle open" } else { "ft-opts-toggle" },
                        "aria-expanded": "{opts()}",
                        onclick: move |_| opts.set(!opts()),
                        span { class: "ft-chev", Icon { i: I::ChevronRight, size: 13.0 } }
                        span { class: "ft-opts-title", "{t.ft_options}" }
                        if !opts() { span { class: "ft-opts-sum", "{summary}" } }
                    }
                    if opts() {
                        div { class: "ft-opts",
                            div { class: "ft-row",
                                span { class: "ft-label", "{t.working_hours}" }
                                div { class: "ft-chips",
                                    TimeField {
                                        value: time_of(p.day_from),
                                        on_commit: move |v: NaiveTime| {
                                            let m = (v.hour() * 60 + v.minute()) as u16;
                                            save_prefs(app, |p| {
                                                p.day_from = m;
                                                // Moved past the end: the end follows (an hour later).
                                                if p.day_to <= m {
                                                    p.day_to = (m + 60).min(24 * 60);
                                                }
                                            });
                                        },
                                    }
                                    span { class: "ft-dash", "–" }
                                    TimeField {
                                        value: time_of(p.day_to),
                                        on_commit: move |v: NaiveTime| {
                                            // 00:00 at the end = midnight, the end of the day.
                                            let m = match (v.hour() * 60 + v.minute()) as u16 { 0 => 24 * 60, m => m };
                                            save_prefs(app, |p| {
                                                p.day_to = m;
                                                if p.day_from >= m {
                                                    p.day_from = m.saturating_sub(60);
                                                }
                                            });
                                        },
                                    }
                                }
                            }
                            div { class: "ft-row",
                                span { class: "ft-label", "{t.ft_weekends}" }
                                div { class: "ft-chips",
                                    button {
                                        class: if p.weekends { "switch on" } else { "switch" },
                                        role: "switch",
                                        "aria-checked": "{p.weekends}",
                                        onclick: move |_| save_prefs(app, |p| p.weekends = !p.weekends),
                                        span { class: "knob" }
                                    }
                                }
                            }
                            div { class: "ft-row",
                                span { class: "ft-label", "{t.ft_buffer}" }
                                div { class: "ft-chips",
                                    for b in BUFFERS {
                                        button {
                                            key: "{b}",
                                            class: if p.buffer as u32 == b { "chip on" } else { "chip" },
                                            onclick: move |_| save_prefs(app, |p| p.buffer = b as u8),
                                            if b == 0 { "{t.ft_buffer_none}" } else { "{b} {t.min}" }
                                        }
                                    }
                                }
                            }
                            div { class: "ft-row ft-cals-row",
                                span { class: "ft-label", "{t.ft_cals}" }
                                div { class: "ft-cals",
                                    for (id, name, cls) in all_cals {
                                        label { key: "{id}", class: "print-cal {cls}",
                                            input {
                                                r#type: "checkbox",
                                                checked: cals().contains(&id),
                                                onchange: move |e| {
                                                    let on = e.checked();
                                                    cals.with_mut(|v| {
                                                        v.retain(|x| *x != id);
                                                        if on {
                                                            v.push(id);
                                                        }
                                                    });
                                                },
                                            }
                                            span { class: "un-dot" }
                                            span { class: "print-cal-name", "{name}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "ft-results",
                    if days.is_empty() {
                        div { class: "ft-empty",
                            span { class: "ft-empty-ic", Icon { i: I::Clock, size: 22.0 } }
                            div { class: "ft-empty-title", "{t.ft_empty}" }
                            div { class: "ft-empty-hint", "{t.ft_empty_hint}" }
                            div { class: "ft-empty-acts",
                                if sp != Span::NextWeek {
                                    button { class: "ghost-btn", onclick: move |_| span.set(Span::NextWeek), "{t.ft_try_next}" }
                                }
                                if !p.weekends {
                                    button { class: "ghost-btn", onclick: move |_| save_prefs(app, |p| p.weekends = true), "{t.ft_weekends}" }
                                }
                                if !opts() {
                                    button { class: "ghost-btn", onclick: move |_| opts.set(true), "{t.working_hours}…" }
                                }
                            }
                        }
                    }
                    for (di, (day, list)) in days.into_iter().enumerate() {
                        {
                            let (first, second) = day_label(lang, day, today);
                            let hot = hover().is_some_and(|h| h.day == day);
                            let past = (day == now.date()).then(|| pct(now, day)).filter(|x| *x > 0.0);
                            let pick = hover().filter(|h| h.day == day).map(|h| (pct(h.at, day), pct(h.at_end, day)));
                            rsx! {
                                div {
                                    key: "{day}",
                                    class: if hot { "ft-day hot" } else { "ft-day" },
                                    style: "--d: {di.min(8)};",
                                    div { class: "ft-day-head",
                                        span { class: "ft-day-name", "{first}" }
                                        span { class: "ft-day-date", "{second}" }
                                        div { class: "ft-line", "aria-hidden": "true",
                                            if let Some(x) = past {
                                                span { class: "ft-past", style: "width: {x:.2}%;" }
                                            }
                                            for s in list.iter() {
                                                span {
                                                    key: "{s.start}",
                                                    class: "ft-seg",
                                                    style: "left: {pct(s.start, day):.2}%; width: {(pct(s.end, day) - pct(s.start, day)).max(0.6):.2}%;",
                                                }
                                            }
                                            if let Some((a, b)) = pick {
                                                span { class: "ft-seg pick", style: "left: {a:.2}%; width: {(b - a).max(0.8):.2}%;" }
                                            }
                                        }
                                    }
                                    div { class: "ft-slots",
                                        for s in list {
                                            {
                                                let range = format!("{}–{}", fmt_dt_time(s.start, h24), fmt_time(s.end.time(), h24));
                                                let free = t.ft_free.replace("{t}", &len_label(lang, s.free.max(0) as u32));
                                                let tip = t.ft_book.replace("{t}", &format!("{}–{}", fmt_dt_time(s.at, h24), fmt_dt_time(s.at_end, h24)));
                                                rsx! {
                                                    button {
                                                        key: "{s.start}",
                                                        class: "ft-slot",
                                                        title: "{tip}",
                                                        onmouseenter: move |_| hover.set(Some(s)),
                                                        onmouseleave: move |_| if (*hover.peek()).is_some_and(|h| h == s) { hover.set(None) },
                                                        onfocus: move |_| hover.set(Some(s)),
                                                        onclick: move |_| book(app, s),
                                                        span { class: "ft-slot-time", "{range}" }
                                                        span { class: "ft-slot-free", "{free}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "import-foot",
                span { class: "import-sum",
                    if !all.is_empty() { "{found} · {click_hint}" }
                }
                button { class: "ghost-btn", onclick: move |_| close(), "{t.close}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_labels() {
        assert_eq!(len_label(Lang::En, 30), "30 min");
        assert_eq!(len_label(Lang::En, 60), "1 h");
        assert_eq!(len_label(Lang::En, 90), "1.5 h");
        assert_eq!(len_label(Lang::Ru, 90), "1,5 ч");
        assert_eq!(len_label(Lang::En, 75), "1 h 15 min");
        assert_eq!(len_label(Lang::En, 30 + 60 * 2), "2.5 h");
    }

    #[test]
    fn day_labels() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        assert_eq!(day_label(Lang::En, today + Duration::days(1), today), ("Tomorrow".into(), "19 November".into()));
        assert_eq!(day_label(Lang::En, today + Duration::days(2), today).0, "Friday");
        assert_eq!(day_label(Lang::Ru, today + Duration::days(1), today), ("Завтра".into(), "19 ноября".into()));
        assert_eq!(day_label(Lang::En, NaiveDate::from_ymd_opt(2027, 1, 4).unwrap(), today).1, "4 January 2027");
        assert_eq!(time_of(24 * 60), NaiveTime::MIN);
        assert_eq!(time_of(9 * 60 + 30), NaiveTime::from_hms_opt(9, 30, 0).unwrap());
    }
}
