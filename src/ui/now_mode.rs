//! Now mode (round 15): one click hides the distractions. Everything else fades back under a
//! soft, dimmed blur; a glass card in the middle shows the event on now (or the next one) —
//! how long is left or until it starts, a ring, where, the notes — then the next two, and the
//! focus timer with its sounds. Esc, ✕ or F leaves. Opened from the toolbar, ⌘K and F.
//!
//! The glass: the dimming is a layer of its own *beside* the card, never an ancestor of it
//! (an ancestor with opacity, a filter or a backdrop filter would stop the card's blur in
//! WebKit).
//!
//! Energy: drawn by the minute clock (`App::now`); only the focus timer inside it counts
//! seconds, while it runs (`widgets::FocusNow`). Nothing here animates for long.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use dioxus::prelude::*;

use crate::cal::occurrences;
use crate::i18n::{fmt_day_month, fmt_dt_time, fmt_duration, wd_short};
use crate::model::{Id, View};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

static OPEN: GlobalSignal<bool> = Signal::global(|| false);

/// The single-key shortcut (also in the shortcut list).
pub const KEY: &str = "F";

pub fn is_open() -> bool {
    *OPEN.peek()
}

/// Is Now mode open? (Subscribes the caller: it is drawn again when Now mode opens or closes.)
pub fn shown() -> bool {
    OPEN()
}

pub fn open(app: App) {
    app.with_ui(|u| {
        u.palette = false;
        u.help = false;
    });
    if !is_open() {
        *OPEN.write() = true;
        // Space starts the timer, not whatever button was clicked to get here.
        document::eval("const a = document.activeElement; if (a && a.blur) a.blur();");
    }
}

pub fn close() {
    if is_open() {
        *OPEN.write() = false;
    }
}

pub fn toggle(app: App) {
    if is_open() {
        close()
    } else {
        open(app)
    }
}

/// Escape: leaves Now mode unless something is open above it (it closes first). True when
/// Now mode was left.
pub fn on_escape(app: App) -> bool {
    if !is_open() {
        return false;
    }
    let above = {
        let u = app.ui.peek();
        u.palette
            || u.choice.is_some()
            || u.help
            || u.settings
            || u.import
            || u.print
            || u.summary
            || u.incoming.is_some()
            || u.subscribe.is_some()
            || u.share_cal.is_some()
            || u.sync_join.is_some()
            || u.cal_menu.is_some()
            || u.others_menu.is_some()
    } || crate::ui::freetime_sheet::is_open();
    if above {
        return false;
    }
    close();
    true
}

/// Single keys: F opens / leaves Now mode; while it is open, Space starts or pauses the focus
/// timer, ? shows the shortcuts, and the calendar's own keys rest. True when the key was taken.
pub fn on_key(app: App, key: &str) -> bool {
    match key {
        "f" | "F" => {
            toggle(app);
            true
        }
        " " if is_open() => {
            crate::ui::widgets::focus_toggle(app);
            true
        }
        "?" => false,
        _ => is_open(),
    }
}

/// ⌘K commands of the focus suite.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FocusCmd {
    NowMode,
    /// Start / pause the focus timer.
    Timer,
    /// Play / stop the focus sound.
    Sound,
}

pub fn cmd_label(app: &App, c: FocusCmd) -> String {
    let t = app.t();
    match c {
        FocusCmd::NowMode => t.now_mode,
        FocusCmd::Timer if crate::ui::widgets::focus_running() => t.pal_focus_pause,
        FocusCmd::Timer => t.pal_focus_start,
        FocusCmd::Sound if crate::ui::widgets::amb_playing() => t.pal_sound_off,
        FocusCmd::Sound => t.pal_sound_on,
    }
    .to_string()
}

pub fn cmd_icon(c: FocusCmd) -> I {
    match c {
        FocusCmd::NowMode => I::NowMode,
        FocusCmd::Timer => I::Target,
        FocusCmd::Sound => I::Headphones,
    }
}

pub fn run_cmd(app: App, c: FocusCmd) {
    match c {
        FocusCmd::NowMode => open(app),
        FocusCmd::Timer => crate::ui::widgets::focus_toggle(app),
        FocusCmd::Sound => crate::ui::widgets::amb_toggle(app),
    }
}

/// An event as Now mode shows it.
#[derive(Clone, PartialEq, Debug)]
struct NowEv {
    id: Id,
    date: NaiveDate,
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
    title: String,
    location: String,
    notes: String,
    cls: String,
    cal: String,
}

/// What is on: the event under way (the latest to begin), else the next one today; then the
/// next two timed events after it (today or tomorrow); and today's all-day events.
fn pick(evs: &[NowEv], now: NaiveDateTime) -> (Option<(NowEv, bool)>, Vec<NowEv>, Vec<NowEv>) {
    let timed = || evs.iter().filter(|e| !e.all_day && e.end > now);
    let live = timed().filter(|e| e.start <= now).max_by_key(|e| e.start).cloned();
    let hero = match live {
        Some(e) => Some((e, true)),
        None => timed().filter(|e| e.start > now && e.start.date() == now.date()).min_by_key(|e| e.start).cloned().map(|e| (e, false)),
    };
    let key = |e: &NowEv| (e.id, e.date);
    let hk = hero.as_ref().map(|(h, _)| key(h));
    let mut after: Vec<NowEv> = timed().filter(|e| e.start > now && Some(key(e)) != hk).cloned().collect();
    after.sort_by_key(|e| e.start);
    after.truncate(2);
    let all_day = evs.iter().filter(|e| e.all_day && e.start.date() <= now.date() && e.end > now).cloned().collect();
    (hero, after, all_day)
}

/// The ring and its number: an event under way fills as it goes (minutes left in the middle);
/// the next one fills over the hour before it starts (minutes until it).
fn ring_of(h: &NowEv, live: bool, now_m: NaiveDateTime) -> (f64, i64) {
    if live {
        let total = (h.end - h.start).num_seconds().max(1) as f64;
        let done = ((now_m - h.start).num_seconds() as f64 / total).clamp(0.0, 1.0);
        (done, (h.end - now_m).num_minutes().max(0))
    } else {
        let until = (h.start - now_m).num_minutes().max(0);
        ((1.0 - until as f64 / 60.0).clamp(0.0, 1.0), until)
    }
}

/// "42" + "min", or "1:12" + "h".
fn ring_text(mins: i64, t: &crate::i18n::Tr) -> (String, &'static str) {
    if mins < 60 {
        (mins.to_string(), t.min)
    } else {
        (format!("{}:{:02}", mins / 60, mins % 60), t.hr)
    }
}

/// Open an event from Now mode: Now mode closes, the calendar shows it.
fn open_event(app: App, e: &NowEv, at: (f64, f64)) {
    close();
    let today = app.today();
    let v = app.ui.peek().view;
    let v = if v == View::Year { View::Day } else { v };
    app.go(e.start.date().max(today), v);
    app.select_at(e.id, e.date, at);
    if !e.all_day {
        app.reveal_time(if e.start.date() < today { *app.now.peek() } else { e.start });
    }
}

#[component]
pub fn NowMode() -> Element {
    if !OPEN() {
        return rsx! {};
    }
    rsx! { NowBody {} }
}

#[component]
fn NowBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let now = *app.now.read();
    let today = now.date();
    // Whole minutes: "25 min" until it is 24.
    let now_m = today.and_hms_opt(now.hour(), now.minute(), 0).unwrap_or(now);
    let evs: Vec<NowEv> = {
        let data = app.data.read();
        let mut occs = occurrences(&data, today, today + Duration::days(2));
        occs.retain(|o| o.end > now);
        occs.into_iter()
            .filter_map(|o| {
                let e = data.event(o.id)?;
                Some(NowEv {
                    id: o.id,
                    date: o.date,
                    start: o.start,
                    end: o.end,
                    all_day: o.all_day,
                    title: if e.title.trim().is_empty() { t.new_event.to_string() } else { e.title.trim().to_string() },
                    location: e.location.trim().to_string(),
                    notes: e.notes.trim().to_string(),
                    cls: data.cal_class(e.calendar),
                    cal: crate::i18n::calendar_name(lang, data.calendar(e.calendar)?),
                })
            })
            .collect()
    };
    let (hero, after, all_day) = pick(&evs, now);
    let at = move |d: NaiveDateTime| -> String {
        match (d.date() - today).num_days() {
            0 => fmt_dt_time(d, h24),
            1 => format!("{} {}", t.tomorrow, fmt_dt_time(d, h24)),
            2..=6 => format!("{} {}", wd_short(lang, d.weekday()), fmt_dt_time(d, h24)),
            _ => format!("{} {}", fmt_day_month(lang, d.date()), fmt_dt_time(d, h24)),
        }
    };
    let clock = fmt_dt_time(now, h24);
    let evening = now.hour() >= 17 || now.hour() < 5;
    const C: f64 = 301.59; // 2π · 48

    let hero_view = match hero {
        Some((h, live)) => {
            let (done, mins) = ring_of(&h, live, now_m);
            let (num, unit) = ring_text(mins, t);
            // On a line of its own: "Осталось 1 ч 38 мин" (the phrase is lower case after "Сейчас · ").
            let status = crate::ui::palette::capitalize(&if live {
                t.ne_left.replace("{t}", &fmt_duration(lang, mins.max(1)))
            } else if mins <= 0 {
                t.starting_now.to_string()
            } else {
                t.ne_in.replace("{t}", &fmt_duration(lang, mins))
            });
            let range = format!("{} – {}", at(h.start), at(h.end));
            let dur = fmt_duration(lang, (h.end - h.start).num_minutes());
            let offset = C * (1.0 - done);
            let kicker = if live { t.now } else { t.up_next };
            let (cls, cal, title, loc, notes) = (h.cls.clone(), h.cal.clone(), h.title.clone(), h.location.clone(), h.notes.clone());
            rsx! {
                div { class: "now-hero {cls}", class: if live { "live" },
                    div { class: "nh-ring",
                        svg { view_box: "0 0 110 110",
                            circle { class: "nh-track", cx: "55", cy: "55", r: "48" }
                            circle {
                                class: "nh-fill",
                                cx: "55", cy: "55", r: "48",
                                stroke_dasharray: "{C}",
                                stroke_dashoffset: "{offset:.2}",
                                transform: "rotate(-90 55 55)",
                            }
                        }
                        div { class: "nh-num",
                            span { class: "nh-big", "{num}" }
                            span { class: "nh-unit", "{unit}" }
                        }
                    }
                    div { class: "nh-text",
                        div { class: "nh-kicker",
                            if live { span { class: "live-dot" } } else { span { class: "un-dot" } }
                            span { "{kicker}" }
                            span { class: "nh-cal", "· {cal}" }
                        }
                        button {
                            class: "nh-title",
                            onclick: move |e: MouseEvent| { let p = e.client_coordinates(); open_event(app, &h, (p.x, p.y)); },
                            "{title}"
                        }
                        div { class: "nh-status", "{status}" }
                        div { class: "nh-time", "{range}" span { class: "nh-dur", " · {dur}" } }
                        if !loc.is_empty() {
                            div { class: "nh-loc", Icon { i: I::Pin, size: 13.0 } span { "{loc}" } }
                        }
                        if !notes.is_empty() {
                            div { class: "nh-notes", "{notes}" }
                        }
                    }
                }
            }
        }
        None => rsx! {
            div { class: "now-free",
                span { class: "now-free-ic", Icon { i: if evening { I::Moon } else { I::Sun }, size: 22.0 } }
                div { class: "now-free-t",
                    span { class: "now-free-title", "{t.nothing_else_today}" }
                    span { class: "now-free-sub", "{t.now_clear}" }
                }
            }
        },
    };

    rsx! {
        div { class: "now-wrap",
            // The dimmed, blurred calendar: a layer beside the card (see the module notes).
            div { class: "now-scrim", onclick: move |_| close() }
            div {
                class: "now-card glass",
                role: "dialog",
                aria_label: "{t.now_mode}",
                div { class: "now-head",
                    span { class: "now-ic", Icon { i: I::NowMode, size: 15.0 } }
                    span { class: "now-name", "{t.now_mode}" }
                    span { class: "now-clock", "{clock}" }
                    span { class: "spacer" }
                    button { class: "icon-btn now-close", title: "{t.close}  Esc", aria_label: "{t.close}", onclick: move |_| close(),
                        Icon { i: I::Close, size: 15.0 }
                    }
                }
                if !all_day.is_empty() {
                    div { class: "now-allday",
                        span { class: "now-allday-l", "{t.all_day}" }
                        for e in all_day.iter().take(3) {
                            span { key: "{e.id}-{e.date}", class: "now-chip {e.cls}", span { class: "un-dot" } "{e.title}" }
                        }
                    }
                }
                {hero_view}
                if !after.is_empty() {
                    div { class: "now-next",
                        div { class: "now-sec", "{t.ne_later}" }
                        for e in after {
                            NextLine { key: "{e.id}-{e.date}", when: at(e.start), ev: e }
                        }
                    }
                }
                div { class: "now-sep" }
                crate::ui::widgets::FocusNow {}
            }
        }
    }
}

#[component]
fn NextLine(ev: NowEv, when: String) -> Element {
    let app = use_app();
    let (cls, title) = (ev.cls.clone(), ev.title.clone());
    rsx! {
        button {
            class: "now-row {cls}",
            onclick: move |e: MouseEvent| { let p = e.client_coordinates(); open_event(app, &ev, (p.x, p.y)); },
            span { class: "un-dot" }
            span { class: "now-row-time", "{when}" }
            span { class: "now-row-title", "{title}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap())
    }

    fn ev(id: Id, s: NaiveDateTime, e: NaiveDateTime, all_day: bool) -> NowEv {
        NowEv { id, date: s.date(), start: s, end: e, all_day, title: format!("e{id}"), location: String::new(), notes: String::new(), cls: String::new(), cal: String::new() }
    }

    #[test]
    fn shows_what_is_on_else_what_comes_next() {
        let evs = vec![
            ev(1, at(9, 0), at(10, 0), false),
            ev(2, at(9, 30), at(11, 0), false),
            ev(3, at(12, 0), at(13, 0), false),
            ev(4, at(15, 0), at(16, 0), false),
            ev(5, at(18, 0), at(19, 0), false),
            ev(6, at(0, 0), at(0, 0) + Duration::days(1), true),
        ];
        // Two under way: the one that began last.
        let (hero, after, all_day) = pick(&evs, at(9, 45));
        assert_eq!(hero.map(|(h, live)| (h.id, live)), Some((2, true)));
        assert_eq!(after.iter().map(|e| e.id).collect::<Vec<_>>(), vec![3, 4], "the next two");
        assert_eq!(all_day.iter().map(|e| e.id).collect::<Vec<_>>(), vec![6]);
        // Between events: the next one.
        let (hero, after, _) = pick(&evs, at(11, 30));
        assert_eq!(hero.map(|(h, live)| (h.id, live)), Some((3, false)));
        assert_eq!(after.iter().map(|e| e.id).collect::<Vec<_>>(), vec![4, 5]);
        // The evening after the last one: nothing today; tomorrow's come in the list.
        let tomorrow = ev(7, at(9, 0) + Duration::days(1), at(10, 0) + Duration::days(1), false);
        let mut later = evs.clone();
        later.push(tomorrow);
        let (hero, after, _) = pick(&later, at(20, 0));
        assert!(hero.is_none(), "tomorrow's event is no 'up next' tonight");
        assert_eq!(after.iter().map(|e| e.id).collect::<Vec<_>>(), vec![7]);
    }

    #[test]
    fn the_ring_fills_as_it_goes() {
        let live = ev(1, at(14, 0), at(15, 30), false);
        let (done, left) = ring_of(&live, true, at(14, 45));
        assert!((done - 0.5).abs() < 1e-9);
        assert_eq!(left, 45);
        let next = ev(2, at(16, 0), at(17, 0), false);
        assert_eq!(ring_of(&next, false, at(15, 15)), (0.25, 45), "the hour before it fills");
        assert_eq!(ring_of(&next, false, at(13, 0)).0, 0.0, "further off: empty");
        let t = &crate::i18n::locale(crate::model::Lang::En).tr;
        assert_eq!(ring_text(42, t), ("42".to_string(), t.min));
        assert_eq!(ring_text(72, t), ("1:12".to_string(), t.hr));
    }

    #[test]
    fn its_shortcut_is_free() {
        // Not one of the calendar's own single keys (ui::handle_key).
        for k in ["k", "p", "j", "t", "d", "x", "w", "m", "y", "e", "n", "c", "s"] {
            assert_ne!(KEY.to_lowercase(), k);
        }
    }
}
