//! Sidebar widgets (switched on in Settings → Sidebar): the next event, a clock, a focus timer,
//! a countdown, progress rings, the Moon, a quick note and the week at a glance; since round 17
//! also today's free time, the event templates, the focus sounds and the next public holiday.
//! Each comes in three sizes (S / M / L, see `BlockSize`); the size button in a widget's
//! corner cycles them.
//!
//! Energy: everything follows the minute clock (`App::now`), except the focus timer, which
//! counts seconds only while it runs and the window is visible.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use dioxus::prelude::*;

use crate::cal::occurrences;
use crate::freetime;
use crate::i18n::{events_word, fmt_day_month, fmt_dt_time, fmt_duration, fmt_relative_day, wd_full, wd_narrow, wd_short};
use crate::model::{BlockSize, Countdown, Id, View};
use crate::state::{use_app, App};
use crate::sound::{Ambient, AmbientStart};
use crate::ui::icons::{Icon, MoonIcon, I};

/// Change a block's size in the active look.
pub fn set_size(app: App, block: &str, s: BlockSize) {
    let b = block.to_string();
    crate::ui::customize::edit_look(app, move |l| l.set_size(&b, s));
}

fn size_name(t: &crate::i18n::Tr, s: BlockSize) -> &'static str {
    match s {
        BlockSize::S => t.size_s,
        BlockSize::M => t.size_m,
        BlockSize::L => t.size_l,
    }
}

/// The small S / M / L button in a widget's corner (shows on hover).
#[component]
pub fn SizeBtn(block: &'static str, size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let name = size_name(t, size);
    let key = size.key().to_uppercase();
    rsx! {
        button {
            class: "wg-size",
            title: "{t.size}: {name}",
            onclick: move |e: MouseEvent| { e.stop_propagation(); set_size(app, block, size.next()); },
            "{key}"
        }
    }
}

/// A widget's title row.
#[component]
fn Head(icon: I, label: String, children: Element) -> Element {
    rsx! {
        div { class: "wg-h",
            span { class: "wg-ic", Icon { i: icon, size: 12.0 } }
            span { class: "wg-name", "{label}" }
            span { class: "spacer" }
            {children}
        }
    }
}

/// "3:05pm" → ("3:05", "pm"); "15:05" → ("15:05", "").
fn split_time(s: &str) -> (String, String) {
    match s.find(|c: char| c.is_alphabetic()) {
        Some(i) => (s[..i].trim().to_string(), s[i..].to_string()),
        None => (s.to_string(), String::new()),
    }
}

// ---------------------------------------------------------------------------
// Clock
// ---------------------------------------------------------------------------

#[component]
pub fn ClockW(size: BlockSize) -> Element {
    let app = use_app();
    let now = *app.now.read();
    let lang = app.lang();
    let h24 = app.h24();
    let (time, suffix) = split_time(&fmt_dt_time(now, h24));
    let date = format!("{}, {}", wd_full(lang, now.weekday()), fmt_day_month(lang, now.date()));
    let world: Vec<(String, String, i64)> = {
        let zones = app.data.read().settings.world_clock.clone();
        zones
            .iter()
            .filter_map(|z| {
                let off = crate::platform::offset_from_clock(z)?;
                let there = now + Duration::minutes(off);
                Some((crate::ui::settings::city_of(z), fmt_dt_time(there, h24), (there.date() - now.date()).num_days()))
            })
            .collect()
    };
    let (hand_h, hand_m) = ((now.hour() % 12) as f64 * 30.0 + now.minute() as f64 * 0.5, now.minute() as f64 * 6.0);
    rsx! {
        div { class: "wg wg-clock",
            SizeBtn { block: "clock", size }
            if size == BlockSize::L {
                svg { class: "wg-dial", view_box: "0 0 100 100",
                    circle { class: "dial-face", cx: "50", cy: "50", r: "47" }
                    for i in 0..12 {
                        line {
                            key: "{i}",
                            class: if i % 3 == 0 { "dial-tick major" } else { "dial-tick" },
                            x1: "50", y1: "7", x2: "50", y2: if i % 3 == 0 { "14" } else { "11" },
                            transform: "rotate({i * 30} 50 50)",
                        }
                    }
                    line { class: "dial-h", x1: "50", y1: "50", x2: "50", y2: "27", transform: "rotate({hand_h} 50 50)" }
                    line { class: "dial-m", x1: "50", y1: "50", x2: "50", y2: "15", transform: "rotate({hand_m} 50 50)" }
                    circle { class: "dial-pin", cx: "50", cy: "50", r: "2.6" }
                }
            }
            div { class: "wg-time",
                "{time}"
                if !suffix.is_empty() { span { class: "wg-ampm", "{suffix}" } }
            }
            div { class: "wg-date", "{date}" }
            if !world.is_empty() && size != BlockSize::S {
                div { class: "wg-world",
                    for (city, time, dd) in world {
                        div { key: "{city}", class: "wg-city",
                            span { class: "wc-name", "{city}" }
                            span { class: "wc-time",
                                "{time}"
                                if dd != 0 { span { class: "wc-day", if dd > 0 { "+{dd}" } else { "{dd}" } } }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Focus timer
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Phase {
    #[default]
    Focus,
    Break,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct FocusState {
    phase: Phase,
    /// Running: when it ends (wall-clock ms).
    ends: Option<f64>,
    /// Paused: what is left (ms).
    left: Option<f64>,
    /// Bumped on every start / pause / reset: an older runner stops.
    gen: u64,
    /// Focus sessions finished on `day`.
    rounds: u32,
    day: Option<NaiveDate>,
}

static FOCUS: GlobalSignal<FocusState> = Signal::global(FocusState::default);
/// Ticks once a second while the timer runs and the window is visible (redraws the timer).
static SECOND: GlobalSignal<u64> = Signal::global(|| 0);

fn wall_ms() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64
}

fn phase_ms(app: App, p: Phase) -> f64 {
    let w = &app.data.peek().settings.widgets;
    let min = match p {
        Phase::Focus => w.focus_min.clamp(5, 120),
        Phase::Break => w.break_min.clamp(1, 60),
    };
    min as f64 * 60_000.0
}

// ---- Round 15: the session survives a reload or a restart ----

/// Where the session is kept: beside the calendar, on this device only (a timer belongs to
/// the device it runs on; not synced).
const FOCUS_SIDE: &str = "focus.session";

fn saved_json(st: &FocusState) -> String {
    serde_json::json!({
        "p": if st.phase == Phase::Break { "break" } else { "focus" },
        "e": st.ends,
        "l": st.left,
        "r": st.rounds,
        "d": st.day,
    })
    .to_string()
}

/// A saved session, read field by field (anything unreadable counts as not there).
fn read_saved(s: &str) -> Option<FocusState> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let ms = |k: &str| v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0);
    let st = FocusState {
        phase: if v.get("p").and_then(|x| x.as_str()) == Some("break") { Phase::Break } else { Phase::Focus },
        ends: ms("e"),
        left: ms("l").filter(|_| ms("e").is_none()),
        gen: 0,
        rounds: v.get("r").and_then(|x| x.as_u64()).map_or(0, |r| r.min(999) as u32),
        day: v.get("d").and_then(|x| serde_json::from_value(x.clone()).ok()),
    };
    Some(st)
}

/// Every change of the session goes through here: drawn, and kept for a restart.
fn set_focus(st: FocusState) {
    *FOCUS.write() = st;
    if st.ends.is_none() && st.left.is_none() && st.rounds == 0 {
        crate::platform::remove_side(FOCUS_SIDE);
    } else {
        let _ = crate::platform::save_side(FOCUS_SIDE, &saved_json(&st));
    }
}

/// What ended while Mono was closed.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Missed {
    /// The focus phase (its break is still on).
    Focus,
    /// Everything: the timer waits for the next round.
    All,
}

/// A saved session brought up to `now` (wall ms), as the timer would have gone on: a focus
/// phase that ended meanwhile counts (on the day it ended) and its break starts at its end; a
/// break that ended leaves the timer waiting. Also says what ended and when (wall ms).
fn catch_up(st: FocusState, now: f64, brk: f64, day_of: impl Fn(f64) -> NaiveDate) -> (FocusState, Option<(Missed, f64)>) {
    let Some(e) = st.ends.filter(|e| *e <= now) else { return (st, None) };
    match st.phase {
        Phase::Focus => {
            let d = day_of(e);
            let rounds = if st.day == Some(d) { st.rounds + 1 } else { 1 };
            let st = FocusState { rounds, day: Some(d), left: None, ..st };
            if e + brk > now {
                (FocusState { phase: Phase::Break, ends: Some(e + brk), ..st }, Some((Missed::Focus, e)))
            } else {
                (FocusState { phase: Phase::Focus, ends: None, ..st }, Some((Missed::All, e + brk)))
            }
        }
        Phase::Break => (FocusState { phase: Phase::Focus, ends: None, left: None, ..st }, Some((Missed::All, e))),
    }
}

/// The local date at wall-clock time `ms`.
fn local_day(ms: f64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|d| crate::platform::utc_to_clock(d.naive_utc()).date())
        .unwrap_or_else(|| crate::platform::now().date())
}

/// At start: carry on with the session saved before a reload or a restart, or finish it as
/// the timer would have if it ended meanwhile (a quiet note says so when that was within the
/// hour; no chime, no notification — those came and went with the old window, if at all).
pub fn restore_focus(app: App) {
    let Some(saved) = crate::platform::load_side(FOCUS_SIDE).and_then(|s| read_saved(&s)) else { return };
    let now = wall_ms();
    let (mut st, missed) = catch_up(saved, now, phase_ms(app, Phase::Break), local_day);
    st.gen = FOCUS.peek().gen + 1;
    set_focus(st);
    if st.ends.is_some() {
        dioxus::core::spawn_forever(focus_run(app, st.gen));
    }
    if let Some((m, _)) = missed.filter(|(_, at)| now - at < 60.0 * 60_000.0) {
        let t = app.t();
        let msg = match m {
            Missed::Focus => format!("{} · {}", t.focus_done, t.focus_done_body.replace("{n}", &app.data.peek().settings.widgets.break_min.to_string())),
            Missed::All => format!("{} · {}", t.break_done, t.break_done_body),
        };
        app.notify(msg, false);
    }
    amb_follow(app);
}

fn focus_start(app: App) {
    let st = *FOCUS.peek();
    let left = st.left.unwrap_or_else(|| phase_ms(app, st.phase));
    let gen = st.gen + 1;
    set_focus(FocusState { ends: Some(wall_ms() + left), left: None, gen, ..st });
    dioxus::core::spawn_forever(focus_run(app, gen));
    amb_follow(app);
}

fn focus_pause(app: App) {
    let st = *FOCUS.peek();
    if let Some(e) = st.ends {
        set_focus(FocusState { ends: None, left: Some((e - wall_ms()).max(0.0)), gen: st.gen + 1, ..st });
        amb_follow(app);
    }
}

fn focus_reset(app: App) {
    let st = *FOCUS.peek();
    set_focus(FocusState { phase: Phase::Focus, ends: None, left: None, gen: st.gen + 1, ..st });
    amb_follow(app);
}

/// Start or pause the focus timer (its main button, Space in Now mode, ⌘K).
pub fn focus_toggle(app: App) {
    if FOCUS.peek().ends.is_some() {
        focus_pause(app)
    } else {
        focus_start(app)
    }
}

/// Is the focus timer counting down (a focus phase or a break)?
pub fn focus_running() -> bool {
    FOCUS.peek().ends.is_some()
}

/// Counts down: a redraw a second while the window is visible, a quiet wait while it isn't.
async fn focus_run(app: App, gen: u64) {
    loop {
        let st = *FOCUS.peek();
        let Some(ends) = st.ends else { return };
        if st.gen != gen {
            return;
        }
        let left = ends - wall_ms();
        if left <= 0.0 {
            focus_finish(app);
            return;
        }
        let visible = crate::ui::page_visible();
        let step = if visible {
            // Right after the next whole second (the display rounds up).
            let r = left % 1000.0;
            if r < 30.0 { r + 1000.0 } else { r }
        } else {
            left.min(2000.0)
        };
        crate::platform::sleep_ms(step as u32 + 8).await;
        if visible && FOCUS.peek().gen == gen {
            *SECOND.write() += 1;
        }
    }
}

/// A phase is over: a chime, a notification, and the next phase (a break starts by itself;
/// after the break the timer waits for you).
fn focus_finish(app: App) {
    let st = *FOCUS.peek();
    let t = app.t();
    let today = crate::platform::now().date();
    let (title, body) = match st.phase {
        Phase::Focus => {
            let rounds = if st.day == Some(today) { st.rounds + 1 } else { 1 };
            let brk = phase_ms(app, Phase::Break);
            set_focus(FocusState { phase: Phase::Break, ends: Some(wall_ms() + brk), left: None, gen: st.gen + 1, rounds, day: Some(today) });
            dioxus::core::spawn_forever(focus_run(app, st.gen + 1));
            let mins = app.data.peek().settings.widgets.break_min;
            (t.focus_done, t.focus_done_body.replace("{n}", &mins.to_string()))
        }
        Phase::Break => {
            set_focus(FocusState { phase: Phase::Focus, ends: None, left: None, gen: st.gen + 1, ..st });
            (t.break_done, t.break_done_body.to_string())
        }
    };
    amb_follow(app);
    app.sound(crate::sound::Sound::Reminder);
    if app.data.peek().settings.notifications {
        crate::platform::notify(title, &body);
    }
    app.notify(format!("{title} · {body}"), false);
}

fn edit_widgets(app: App, f: impl FnOnce(&mut crate::model::WidgetPrefs)) {
    crate::state::user_changed();
    let mut data = app.data;
    f(&mut data.write().settings.widgets);
}

// ---- Round 15: focus sounds (see `sound::Ambient`) ----

/// The focus sound playing now, as last asked for (drawn by the pickers).
static AMB: GlobalSignal<Option<Ambient>> = Signal::global(|| None);

pub fn amb_icon(a: Ambient) -> I {
    match a {
        Ambient::Rain => I::Rain,
        Ambient::Thunder => I::Storm,
        Ambient::Waves => I::Waves,
        Ambient::Stream => I::Stream,
        Ambient::Forest => I::Tree,
        Ambient::Night => I::Moon,
        Ambient::Fire => I::Flame,
        Ambient::Cafe => I::Coffee,
        Ambient::Brown => I::Noise,
    }
}

fn amb_chosen(app: App) -> Option<Ambient> {
    Ambient::from_key(&app.data.peek().settings.widgets.focus_sound)
}

/// With "Play during focus sessions": seconds until the focus phase that runs now ends (the
/// sound fades out right there, on the audio clock).
fn session_left(app: App) -> Option<f64> {
    let st = *FOCUS.peek();
    match (app.data.peek().settings.widgets.focus_auto, st.phase, st.ends) {
        (true, Phase::Focus, Some(e)) => Some((e - wall_ms()) / 1000.0),
        _ => None,
    }
}

fn amb_play(app: App, a: Ambient) {
    let vol = app.data.peek().settings.widgets.focus_vol;
    let secs = session_left(app);
    if *AMB.peek() != Some(a) {
        *AMB.write() = Some(a);
    }
    dioxus::core::spawn_forever(async move {
        match crate::sound::ambient_play(a, vol, crate::sound::AMBIENT_FADE, secs).await {
            AmbientStart::Ok => {}
            AmbientStart::Click => app.notify(app.t().tap(app.t().fs_click, app.t().fs_click_tap), false),
            // Not drawn as playing; what played before stops too (the pickers show what plays).
            AmbientStart::Failed => {
                if *AMB.peek() == Some(a) {
                    amb_stop();
                }
                let t = app.t();
                app.notify(format!("{} · {}", a.label(t), t.fs_failed), false);
            }
        }
    });
}

fn amb_stop() {
    if AMB.peek().is_some() {
        *AMB.write() = None;
    }
    crate::sound::ambient_stop(crate::sound::AMBIENT_FADE);
}

/// The session changed. With "Play during focus sessions" the chosen sound plays while a
/// focus phase runs, and fades out when it is paused, reset or over (the break).
fn amb_follow(app: App) {
    if !app.data.peek().settings.widgets.focus_auto {
        return;
    }
    let st = *FOCUS.peek();
    match (st.phase, st.ends, amb_chosen(app)) {
        (Phase::Focus, Some(_), Some(a)) => amb_play(app, a),
        _ => {
            if AMB.peek().is_some() {
                amb_stop()
            }
        }
    }
}

/// A sound's chip: play it (it becomes the chosen one); the one playing stops.
fn amb_pick(app: App, a: Ambient) {
    if *AMB.peek() == Some(a) {
        amb_stop();
        return;
    }
    if amb_chosen(app) != Some(a) {
        edit_widgets(app, |w| w.focus_sound = a.key().to_string());
    }
    amb_play(app, a);
}

/// Play the chosen focus sound (Rain until one is chosen), or stop it (▶ / ■, ⌘K).
pub fn amb_toggle(app: App) {
    if AMB.peek().is_some() {
        amb_stop();
        return;
    }
    let a = amb_chosen(app).unwrap_or(Ambient::Rain);
    if amb_chosen(app).is_none() {
        edit_widgets(app, |w| w.focus_sound = a.key().to_string());
    }
    amb_play(app, a);
}

/// After a mouse click on one of these controls the button lets go of the focus, so Space
/// goes on starting / pausing the timer in Now mode (a keyboard click has no position and keeps it).
pub fn let_go_of_focus(e: &MouseEvent) {
    let p = e.client_coordinates();
    if p.x != 0.0 || p.y != 0.0 {
        document::eval("const a = document.activeElement; if (a && a.blur && a.tagName === 'BUTTON') a.blur();");
    }
}

/// Is a focus sound playing?
pub fn amb_playing() -> bool {
    AMB.peek().is_some()
}

/// Round 43 — the focus sound playing now; subscribes the caller (the toolbar's stop button).
pub fn amb_now() -> Option<Ambient> {
    AMB()
}

/// Round 43 — stop the focus sound (the toolbar's button).
pub fn amb_off() {
    amb_stop();
}

/// "Play during focus sessions" on / off. Off: what plays now plays on past the session's end.
fn amb_set_auto(app: App, on: bool) {
    edit_widgets(app, |w| w.focus_auto = on);
    let playing = *AMB.peek();
    match (on, playing) {
        (true, _) => amb_follow(app),
        (false, Some(a)) => amb_play(app, a),
        (false, None) => {}
    }
}

#[component]
fn PlayGlyph(playing: bool) -> Element {
    rsx! {
        svg { class: "icon", width: "16", height: "16", view_box: "0 0 24 24", fill: "currentColor",
            if playing {
                rect { x: "6.5", y: "5", width: "4", height: "14", rx: "1.3" }
                rect { x: "13.5", y: "5", width: "4", height: "14", rx: "1.3" }
            } else {
                path { d: "M8.5 5.6v12.8c0 .8.9 1.3 1.6.9l10-6.4c.6-.4.6-1.3 0-1.7l-10-6.4c-.7-.5-1.6 0-1.6.8z" }
            }
        }
    }
}

/// ▶ / ■ for the focus sound.
#[component]
fn SoundGlyph(playing: bool) -> Element {
    rsx! {
        svg { class: "icon", width: "12", height: "12", view_box: "0 0 24 24", fill: "currentColor",
            if playing {
                rect { x: "6", y: "6", width: "12", height: "12", rx: "2.5" }
            } else {
                path { d: "M8.5 5.6v12.8c0 .8.9 1.3 1.6.9l10-6.4c.6-.4.6-1.3 0-1.7l-10-6.4c-.7-.5-1.6 0-1.6.8z" }
            }
        }
    }
}

/// − value +, for the focus / break lengths.
#[component]
fn Stepper(label: String, value: u16, step: u16, min: u16, max: u16, onchange: EventHandler<u16>) -> Element {
    let t = use_app().t();
    rsx! {
        div { class: "wg-step",
            span { class: "ws-label", "{label}" }
            button { class: "ws-btn", disabled: value <= min, onclick: move |_| onchange.call(value.saturating_sub(step).max(min)), "−" }
            span { class: "ws-val", "{value} {t.min}" }
            button { class: "ws-btn", disabled: value >= max, onclick: move |_| onchange.call((value + step).min(max)), "+" }
        }
    }
}

/// The focus sounds: a pill with the chosen sound and ▶ / ■ that opens the choices, volume and
/// "Play during focus sessions" below it (`inline`: the choices always open, as in Now mode).
#[component]
pub fn FocusSounds(inline: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let playing = AMB();
    let (chosen, vol, auto) = {
        let w = &app.data.read().settings.widgets;
        (Ambient::from_key(&w.focus_sound), w.focus_vol, w.focus_auto)
    };
    let mut open = use_signal(|| false);
    // While the slider moves: the engine follows at once, the setting is written on release.
    let mut live_vol = use_signal(|| None::<u8>);
    let shown_vol = live_vol().unwrap_or(vol);
    let name = chosen.map(|a| a.label(t)).unwrap_or(t.fs_title);
    let on = playing.is_some();
    rsx! {
        div { class: if inline { "fs inline" } else { "fs" },
            if !inline {
                div { class: "fs-row",
                    button {
                        class: if open() { "fs-pill open" } else { "fs-pill" },
                        title: "{t.fs_title}",
                        aria_expanded: "{open()}",
                        onclick: move |e: MouseEvent| { let_go_of_focus(&e); open.toggle(); },
                        span { class: "fs-pill-ic", Icon { i: chosen.map(amb_icon).unwrap_or(I::Headphones), size: 13.0 } }
                        span { class: "fs-pill-name", "{name}" }
                        if on { span { class: "fs-eq", span {} span {} span {} } }
                        span { class: "fs-chev", Icon { i: I::ChevronDown, size: 12.0 } }
                    }
                    button {
                        class: if on { "fs-play on" } else { "fs-play" },
                        title: if on { "{t.fs_stop}" } else { "{t.fs_play}" },
                        aria_label: if on { "{t.fs_stop}" } else { "{t.fs_play}" },
                        onclick: move |e: MouseEvent| { let_go_of_focus(&e); amb_toggle(app); },
                        SoundGlyph { playing: on }
                    }
                }
            }
            if inline || open() {
                div { class: "fs-panel",
                    div { class: "fs-chips",
                        for a in Ambient::ALL {
                            button {
                                key: "{a.key()}",
                                class: "fs-chip",
                                class: if chosen == Some(a) { "chosen" },
                                class: if playing == Some(a) { "playing" },
                                aria_pressed: "{playing == Some(a)}",
                                // The whole name too: a narrow sidebar may cut it short.
                                title: if playing == Some(a) { "{a.label(t)} · {t.fs_stop}" } else { "{a.label(t)} · {t.fs_play}" },
                                onclick: move |e: MouseEvent| { let_go_of_focus(&e); amb_pick(app, a); },
                                span { class: "fs-chip-ic", Icon { i: amb_icon(a), size: 15.0 } }
                                span { class: "fs-chip-name", "{a.label(t)}" }
                                if playing == Some(a) { span { class: "fs-eq", span {} span {} span {} } }
                            }
                        }
                    }
                    div { class: "fs-vol",
                        span { class: "fs-vol-ic", Icon { i: I::Speaker, size: 13.0 } }
                        input {
                            r#type: "range",
                            min: "0",
                            max: "100",
                            value: "{shown_vol}",
                            // Round 17 — pulled onto multiples of 5 while dragged (magnet.js).
                            "data-snap": super::magnet::EVERY_5,
                            aria_label: "{t.snd_volume}",
                            style: "--v: {shown_vol}%;",
                            oninput: move |e| {
                                if let Ok(v) = e.value().parse::<u8>() {
                                    live_vol.set(Some(v));
                                    crate::sound::ambient_volume(v);
                                }
                            },
                            onchange: move |e| {
                                if let Ok(v) = e.value().parse::<u8>() {
                                    crate::sound::ambient_volume(v);
                                    edit_widgets(app, |w| w.focus_vol = v.min(100));
                                }
                                live_vol.set(None);
                            },
                        }
                    }
                    div { class: "fs-auto",
                        span { class: "fs-auto-t", "{t.fs_auto}" }
                        button {
                            class: if auto { "switch on" } else { "switch" },
                            role: "switch",
                            aria_checked: "{auto}",
                            aria_label: "{t.fs_auto}",
                            onclick: move |e: MouseEvent| { let_go_of_focus(&e); amb_set_auto(app, !auto); },
                            span { class: "knob" }
                        }
                    }
                }
            }
        }
    }
}

/// What the focus timer shows (shared by the widget and Now mode).
struct FocusView {
    running: bool,
    idle: bool,
    is_break: bool,
    clock: String,
    /// 0…1 of the phase behind.
    done: f64,
    phase: &'static str,
    rounds: u32,
    main_title: &'static str,
}

/// `ticking`: redrawn every second while the timer runs (off for the widget while Now mode
/// covers it: a redraw under its blur would make the whole window's blur redraw too).
fn focus_view(app: App, ticking: bool) -> FocusView {
    let t = app.t();
    if ticking {
        let _tick = SECOND.read();
    }
    let st = *FOCUS.read();
    let total = phase_ms(app, st.phase);
    let running = st.ends.is_some();
    let left = match (st.ends, st.left) {
        (Some(e), _) => (e - wall_ms()).max(0.0),
        (None, Some(l)) => l,
        _ => total,
    };
    let idle = !running && st.left.is_none();
    let secs = (left / 1000.0).ceil() as i64;
    FocusView {
        running,
        idle,
        is_break: st.phase == Phase::Break,
        clock: format!("{:02}:{:02}", secs / 60, secs % 60),
        done: (1.0 - left / total).clamp(0.0, 1.0),
        phase: match st.phase {
            Phase::Focus => t.focus_phase,
            Phase::Break => t.break_phase,
        },
        rounds: if st.day == Some(app.today()) { st.rounds } else { 0 },
        main_title: if running { t.pause } else if idle { t.focus_start } else { t.focus_resume },
    }
}

/// The ring's circumference (2π · 44).
const RING_C: f64 = 276.46;

#[component]
pub fn FocusW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let v = focus_view(app, !crate::ui::now_mode::shown());
    let mut tune = use_signal(|| false);
    let (focus_min, break_min) = {
        let w = &app.data.read().settings.widgets;
        (w.focus_min, w.break_min)
    };
    let (running, idle, clock, phase_label, rounds) = (v.running, v.idle, v.clock.clone(), v.phase, v.rounds);
    let offset = RING_C * (1.0 - v.done);
    let rounds_txt = t.focus_rounds.replace("{n}", &rounds.to_string());
    let main_title = v.main_title;
    let cls = format!(
        "wg wg-focus{}{}",
        if running { " running" } else { "" },
        if v.is_break { " break" } else { "" }
    );
    let show_tune = size == BlockSize::L || tune();
    rsx! {
        div { class: "{cls}",
            SizeBtn { block: "focus", size }
            Head { icon: I::Target, label: t.w_focus.to_string(),
                if size != BlockSize::L {
                    button {
                        class: if tune() { "wg-tool on" } else { "wg-tool" },
                        title: "{t.settings}",
                        onclick: move |_| tune.toggle(),
                        Icon { i: I::Gear, size: 12.0 }
                    }
                }
            }
            div { class: "wf-body",
                div { class: "wf-ring",
                    svg { view_box: "0 0 100 100",
                        circle { class: "ring-track", cx: "50", cy: "50", r: "44" }
                        circle {
                            class: "ring-fill",
                            cx: "50", cy: "50", r: "44",
                            stroke_dasharray: "{RING_C}",
                            stroke_dashoffset: "{offset}",
                            transform: "rotate(-90 50 50)",
                        }
                    }
                    if size != BlockSize::S {
                        div { class: "wf-center",
                            span { class: "wf-phase", "{phase_label}" }
                            span { class: "wf-time", "{clock}" }
                            if rounds > 0 { span { class: "wf-rounds", "{rounds_txt}" } }
                        }
                    }
                }
                if size == BlockSize::S {
                    div { class: "wf-inline",
                        span { class: "wf-time", "{clock}" }
                        span { class: "wf-phase", "{phase_label}" }
                    }
                }
                div { class: "wf-ctl",
                    if !idle {
                        button { class: "wf-btn ghost", title: "{t.focus_reset}", onclick: move |_| focus_reset(app), Icon { i: I::Refresh, size: 14.0 } }
                    }
                    button {
                        class: "wf-btn main",
                        title: "{main_title}",
                        onclick: move |_| focus_toggle(app),
                        PlayGlyph { playing: running }
                    }
                }
            }
            if size != BlockSize::S {
                FocusSounds { inline: false }
            }
            if show_tune && size != BlockSize::S {
                div { class: "wf-tune",
                    Stepper { label: t.focus_phase.to_string(), value: focus_min, step: 5, min: 5, max: 120,
                        onchange: move |v: u16| edit_widgets(app, |w| w.focus_min = v) }
                    Stepper { label: t.break_phase.to_string(), value: break_min, step: 1, min: 1, max: 60,
                        onchange: move |v: u16| edit_widgets(app, |w| w.break_min = v) }
                }
            }
        }
    }
}

/// The focus timer as Now mode shows it: the ring and its controls beside the focus sounds.
/// (Its seconds are the only thing in Now mode that redraws more than once a minute, and only
/// while the timer runs.)
#[component]
pub fn FocusNow() -> Element {
    let app = use_app();
    let t = app.t();
    let v = focus_view(app, true);
    let offset = RING_C * (1.0 - v.done);
    let rounds_txt = t.focus_rounds.replace("{n}", &v.rounds.to_string());
    let (running, idle, main_title, is_break) = (v.running, v.idle, v.main_title, v.is_break);
    let (clock, phase, rounds) = (v.clock, v.phase, v.rounds);
    rsx! {
        div {
            class: "now-focus",
            class: if running { "running" },
            class: if is_break { "break" },
            div { class: "nf-timer",
                div { class: "wf-ring nf-ring",
                    svg { view_box: "0 0 100 100",
                        circle { class: "ring-track", cx: "50", cy: "50", r: "44" }
                        circle {
                            class: "ring-fill",
                            cx: "50", cy: "50", r: "44",
                            stroke_dasharray: "{RING_C}",
                            stroke_dashoffset: "{offset}",
                            transform: "rotate(-90 50 50)",
                        }
                    }
                    div { class: "wf-center",
                        span { class: "wf-time", "{clock}" }
                    }
                }
                div { class: "nf-side",
                    span { class: "nf-label", Icon { i: I::Target, size: 12.0 } "{t.w_focus}" }
                    span { class: "nf-phase", "{phase}" if rounds > 0 { span { class: "nf-rounds", " · {rounds_txt}" } } }
                    div { class: "wf-ctl",
                        button {
                            class: "wf-btn main",
                            title: "{main_title}",
                            onclick: move |e: MouseEvent| { let_go_of_focus(&e); focus_toggle(app); },
                            PlayGlyph { playing: running }
                        }
                        if !idle {
                            button { class: "wf-btn ghost", title: "{t.focus_reset}", onclick: move |e: MouseEvent| { let_go_of_focus(&e); focus_reset(app); }, Icon { i: I::Refresh, size: 14.0 } }
                        }
                    }
                }
            }
            FocusSounds { inline: true }
        }
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;

    const MIN: f64 = 60_000.0;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }

    /// Wall ms → a day: 1 000 min per day, for the test.
    fn day_of(ms: f64) -> NaiveDate {
        day(1 + (ms / (1000.0 * MIN)) as u32)
    }

    #[test]
    fn a_running_session_carries_on_after_a_restart() {
        let st = FocusState { phase: Phase::Focus, ends: Some(30.0 * MIN), rounds: 2, day: Some(day(1)), ..Default::default() };
        assert_eq!(catch_up(st, 10.0 * MIN, 5.0 * MIN, day_of), (st, None), "not over yet: just goes on");
        let paused = FocusState { left: Some(7.0 * MIN), ..Default::default() };
        assert_eq!(catch_up(paused, 1e12, 5.0 * MIN, day_of), (paused, None), "a paused one waits");
    }

    #[test]
    fn a_session_that_ended_meanwhile_is_finished_as_the_timer_would_have() {
        let st = FocusState { phase: Phase::Focus, ends: Some(30.0 * MIN), rounds: 2, day: Some(day(1)), ..Default::default() };
        // Over 2 minutes ago, its 5-minute break still on.
        let (s, m) = catch_up(st, 32.0 * MIN, 5.0 * MIN, day_of);
        assert_eq!((s.phase, s.ends, s.rounds, s.day), (Phase::Break, Some(35.0 * MIN), 3, Some(day(1))));
        assert_eq!(m, Some((Missed::Focus, 30.0 * MIN)));
        // The break is over too: it waits for the next round.
        let (s, m) = catch_up(st, 40.0 * MIN, 5.0 * MIN, day_of);
        assert_eq!((s.phase, s.ends, s.left, s.rounds), (Phase::Focus, None, None, 3));
        assert_eq!(m, Some((Missed::All, 35.0 * MIN)));
        // It ended on a later day than the rounds counted: they start again.
        let late = FocusState { ends: Some(1500.0 * MIN), ..st };
        let (s, _) = catch_up(late, 1600.0 * MIN, 5.0 * MIN, day_of);
        assert_eq!((s.rounds, s.day), (1, Some(day(2))));
        // A break that ended: the timer waits.
        let brk = FocusState { phase: Phase::Break, ends: Some(10.0 * MIN), rounds: 4, day: Some(day(1)), ..Default::default() };
        let (s, m) = catch_up(brk, 11.0 * MIN, 5.0 * MIN, day_of);
        assert_eq!((s.phase, s.ends, s.rounds), (Phase::Focus, None, 4));
        assert_eq!(m, Some((Missed::All, 10.0 * MIN)));
    }

    #[test]
    fn the_saved_session_reads_back_and_odd_files_do_no_harm() {
        let st = FocusState { phase: Phase::Break, ends: Some(1.7e12), left: None, gen: 9, rounds: 3, day: Some(day(18)) };
        let back = read_saved(&saved_json(&st)).unwrap();
        assert_eq!(back, FocusState { gen: 0, ..st }, "the runner's generation is not kept");
        let paused = FocusState { left: Some(42_000.0), ..Default::default() };
        assert_eq!(read_saved(&saved_json(&paused)).unwrap(), paused);
        assert_eq!(read_saved("not json"), None);
        assert_eq!(read_saved("{}").unwrap(), FocusState::default());
        let odd = read_saved(r#"{"p":"nap","e":-5,"l":"x","r":-1,"d":"someday"}"#).unwrap();
        assert_eq!(odd, FocusState::default(), "field by field, anything odd is left out");
        assert_eq!(read_saved(r#"{"e":100,"l":50}"#).unwrap().left, None, "running wins over paused");
    }

    #[test]
    fn focus_sound_settings_read_leniently() {
        use crate::model::WidgetPrefs;
        let old = WidgetPrefs::from_value(&serde_json::json!({ "focus_min": 30, "break_min": 10 }));
        assert_eq!((old.focus_sound.as_str(), old.focus_vol, old.focus_auto), ("", 55, true), "older files: defaults");
        let w = WidgetPrefs::from_value(&serde_json::json!({ "focus_sound": "fire", "focus_vol": 140, "focus_auto": false }));
        assert_eq!((w.focus_sound.as_str(), w.focus_vol, w.focus_auto), ("fire", 100, false));
        let odd = WidgetPrefs::from_value(&serde_json::json!({ "focus_sound": 3, "focus_vol": "loud", "focus_auto": "yes" }));
        assert_eq!((odd.focus_sound.as_str(), odd.focus_vol, odd.focus_auto), ("", 55, true));
        let back = WidgetPrefs::from_value(&serde_json::to_value(&w).unwrap());
        assert_eq!(back, w, "saved and read back");
    }
}

// ---------------------------------------------------------------------------
// Countdown
// ---------------------------------------------------------------------------

#[component]
pub fn CountdownW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let now = *app.now.read();
    let today = now.date();
    let mut editing = use_signal(|| false);
    let mut f_title = use_signal(String::new);
    let mut f_date = use_signal(String::new);
    let mut f_time = use_signal(String::new);
    // (title, when, colour class, the event to open)
    let target: Option<(String, NaiveDateTime, String, Option<(crate::model::Id, NaiveDate)>)> = {
        let data = app.data.read();
        match &data.settings.widgets.countdown {
            Some(c) => Some((if c.title.trim().is_empty() { t.w_countdown.to_string() } else { c.title.clone() }, c.at, String::new(), None)),
            None => occurrences(&data, today, today + Duration::days(120))
                .into_iter()
                .filter(|o| o.start > now)
                .min_by_key(|o| o.start)
                .and_then(|o| {
                    let e = data.event(o.id)?;
                    let title = if e.title.trim().is_empty() { t.new_event.to_string() } else { e.title.clone() };
                    Some((title, o.start, data.cal_class(e.calendar), Some((o.id, o.date))))
                }),
        }
    };
    let custom = app.data.read().settings.widgets.countdown.is_some();
    let mut open_form = move |_| {
        let c = app.data.peek().settings.widgets.countdown.clone();
        let at = c.as_ref().map(|c| c.at).unwrap_or_else(|| (app.today() + Duration::days(7)).and_hms_opt(9, 0, 0).unwrap_or_default());
        f_title.set(c.map(|c| c.title).unwrap_or_default());
        f_date.set(at.format("%Y-%m-%d").to_string());
        f_time.set(at.format("%H:%M").to_string());
        editing.set(true);
    };
    let save = move |_| {
        let d = NaiveDate::parse_from_str(f_date.peek().trim(), "%Y-%m-%d").ok();
        let tm = NaiveTime::parse_from_str(f_time.peek().trim(), "%H:%M").unwrap_or(NaiveTime::MIN);
        if let Some(d) = d {
            let title = f_title.peek().trim().to_string();
            edit_widgets(app, |w| w.countdown = Some(Countdown { title, at: d.and_time(tm) }));
        }
        editing.set(false);
    };
    let head_label = if custom { t.w_countdown } else { t.cd_next };
    let body = match target.clone() {
        None => rsx! { div { class: "wg-empty", "{t.cd_none}" } },
        Some((title, at, cls, ev)) => {
            let mins = (at - now).num_minutes().max(0);
            let (d, h, m) = (mins / 1440, (mins % 1440) / 60, mins % 60);
            let when = if at.time() == NaiveTime::MIN && custom {
                fmt_relative_day(lang, at.date(), today)
            } else {
                format!("{} · {}", fmt_relative_day(lang, at.date(), today), fmt_dt_time(at, h24))
            };
            let reached = at <= now;
            let short = if d > 0 { format!("{d} {} {h} {}", t.day_short, t.hr) } else { fmt_duration(lang, mins) };
            let go = move |_| {
                if let Some((id, date)) = ev {
                    let v = app.ui.peek().view;
                    let v = if v == View::Year { View::Day } else { v };
                    app.go(date, v);
                    app.select(id, date);
                    app.reveal_time(at);
                } else {
                    app.go(at.date(), View::Day);
                }
            };
            rsx! {
                button { class: "wc-target {cls}", onclick: go,
                    if ev.is_some() { span { class: "un-dot" } }
                    span { class: "wc-title", "{title}" }
                    if size == BlockSize::S && !reached { span { class: "wc-short", "{short}" } }
                }
                if reached {
                    div { class: "wc-reached", Icon { i: I::Sparkle, size: 14.0 } "{t.cd_reached}" }
                } else if size != BlockSize::S {
                    div { class: "wc-digits",
                        div { class: "wc-cell", span { class: "wc-num", "{d}" } span { class: "wc-unit", "{t.cd_days}" } }
                        div { class: "wc-cell", span { class: "wc-num", "{h:02}" } span { class: "wc-unit", "{t.cd_hours}" } }
                        div { class: "wc-cell", span { class: "wc-num", "{m:02}" } span { class: "wc-unit", "{t.cd_mins}" } }
                    }
                }
                if size != BlockSize::S { div { class: "wc-when", "{when}" } }
            }
        }
    };
    rsx! {
        div { class: "wg wg-countdown",
            SizeBtn { block: "countdown", size }
            Head { icon: I::Flag, label: head_label.to_string(),
                button { class: if editing() { "wg-tool on" } else { "wg-tool" }, title: "{t.cd_set}", onclick: move |e| if editing() { editing.set(false) } else { open_form(e) }, Icon { i: I::Pencil, size: 12.0 } }
            }
            if editing() {
                div { class: "wc-form",
                    input { class: "wc-in", r#type: "text", placeholder: "{t.cd_title_ph}", value: "{f_title}", oninput: move |e| f_title.set(e.value()) }
                    div { class: "wc-row",
                        input { class: "wc-in", r#type: "date", value: "{f_date}", oninput: move |e| f_date.set(e.value()) }
                        input { class: "wc-in", r#type: "time", value: "{f_time}", oninput: move |e| f_time.set(e.value()) }
                    }
                    div { class: "wc-row end",
                        if custom {
                            button { class: "link-btn subtle", onclick: move |_| { edit_widgets(app, |w| w.countdown = None); editing.set(false); }, "{t.cd_next}" }
                        }
                        button { class: "wc-save", onclick: save, "{t.done}" }
                    }
                }
            } else {
                {body}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Progress: day, week, month, year
// ---------------------------------------------------------------------------

fn progress(now: NaiveDateTime, monday: bool) -> [f64; 4] {
    let mins = (now.hour() * 60 + now.minute()) as f64;
    let day = mins / 1440.0;
    let wd = if monday { now.weekday().num_days_from_monday() } else { now.weekday().num_days_from_sunday() } as f64;
    let week = (wd + day) / 7.0;
    let dim = crate::cal::days_in_month(now.year(), now.month()) as f64;
    let month = ((now.day() - 1) as f64 + day) / dim;
    let diy = if NaiveDate::from_ymd_opt(now.year(), 2, 29).is_some() { 366.0 } else { 365.0 };
    let year = ((now.ordinal() - 1) as f64 + day) / diy;
    [day, week, month, year]
}

#[component]
pub fn ProgressW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let now = *app.now.read();
    let p = progress(now, app.monday());
    let labels = [t.day, t.week, t.month, t.year];
    let pct = |v: f64| t.pct.replace("{n}", &((v * 100.0).floor() as i64).to_string());
    let items: Vec<(usize, &'static str, f64, String)> = (0..4).map(|i| (i, labels[i], p[i], pct(p[i]))).collect();
    rsx! {
        div { class: "wg wg-progress",
            SizeBtn { block: "progress", size }
            Head { icon: I::Circle, label: t.w_progress.to_string() }
            match size {
                BlockSize::S => rsx! {
                    div { class: "wp-bars",
                        for (i, label, v, txt) in items {
                            div { key: "{i}", class: "wp-bar r{i}",
                                span { class: "wp-label", "{label}" }
                                span { class: "wp-track", span { class: "wp-fill", style: "width: {v * 100.0:.2}%" } }
                                span { class: "wp-pct", "{txt}" }
                            }
                        }
                    }
                },
                BlockSize::M => rsx! {
                    div { class: "wp-rings",
                        for (i, label, v, txt) in items {
                            div { key: "{i}", class: "wp-one r{i}",
                                div { class: "wp-dial",
                                    svg { view_box: "0 0 100 100",
                                        circle { class: "ring-track", cx: "50", cy: "50", r: "42" }
                                        circle { class: "ring-fill", cx: "50", cy: "50", r: "42",
                                            stroke_dasharray: "263.89", stroke_dashoffset: "{263.89 * (1.0 - v)}",
                                            transform: "rotate(-90 50 50)" }
                                    }
                                    span { class: "wp-in", "{txt}" }
                                }
                                span { class: "wp-label", "{label}" }
                            }
                        }
                    }
                },
                BlockSize::L => rsx! {
                    div { class: "wp-big",
                        svg { class: "wp-nest", view_box: "0 0 200 200",
                            for (i, _label, v, _txt) in items.clone() {
                                {
                                    let r = 88.0 - i as f64 * 19.0;
                                    let c = std::f64::consts::TAU * r;
                                    rsx! {
                                        g { key: "{i}", class: "r{i}",
                                            circle { class: "ring-track", cx: "100", cy: "100", r: "{r}" }
                                            circle { class: "ring-fill", cx: "100", cy: "100", r: "{r}",
                                                stroke_dasharray: "{c}", stroke_dashoffset: "{c * (1.0 - v)}",
                                                transform: "rotate(-90 100 100)" }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "wp-legend",
                            for (i, label, _v, txt) in items {
                                div { key: "{i}", class: "wp-key r{i}", span { class: "wp-dot" } span { class: "wp-label", "{label}" } span { class: "wp-pct", "{txt}" } }
                            }
                        }
                    }
                },
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Moon
// ---------------------------------------------------------------------------

/// The lit part of the disc (r = 46 around 50,50) at `age` (0 new … 0.5 full … 1).
fn moon_path(age: f64) -> String {
    let r = 46.0;
    let c = (std::f64::consts::TAU * age).cos();
    let rx = (r * c.abs()).max(0.01);
    let waxing = age < 0.5;
    let outer = if waxing { 1 } else { 0 };
    let term = if waxing { if c > 0.0 { 0 } else { 1 } } else if c < 0.0 { 0 } else { 1 };
    format!("M50 4 A{r} {r} 0 0 {outer} 50 96 A{rx:.2} {r} 0 0 {term} 50 4 Z")
}

fn moon_name(t: &crate::i18n::Tr, age: f64, code: &str) -> &'static str {
    use crate::moon::{name, Phase};
    // Within about half a day of a principal phase: its own name.
    let near = |x: f64| (age - x).abs() < 0.02;
    if age < 0.02 || age > 0.98 {
        name(Phase::New, code)
    } else if near(0.25) {
        name(Phase::FirstQuarter, code)
    } else if near(0.5) {
        name(Phase::Full, code)
    } else if near(0.75) {
        name(Phase::LastQuarter, code)
    } else if age < 0.25 {
        t.moon_wax_crescent
    } else if age < 0.5 {
        t.moon_wax_gibbous
    } else if age < 0.75 {
        t.moon_wan_gibbous
    } else {
        t.moon_wan_crescent
    }
}

#[component]
pub fn MoonW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let code = lang.code();
    let h24 = app.h24();
    // Follows the minute clock (recomputed a few times an hour is plenty, but cheap anyway).
    let now = *app.now.read();
    let today = now.date();
    let utc = chrono::Utc::now().naive_utc();
    let age = crate::moon::age_fraction(utc);
    let lit = ((1.0 - (std::f64::consts::TAU * age).cos()) / 2.0 * 100.0).round() as i64;
    let name = moon_name(t, age, code);
    let lit_txt = t.moon_lit.replace("{n}", &lit.to_string());
    let next: Vec<(crate::moon::Phase, NaiveDateTime)> = crate::moon::phases_between(utc, utc + Duration::days(32))
        .into_iter()
        .map(|(at, p)| (p, crate::platform::utc_to_clock(at)))
        .collect();
    let pick = |want: crate::moon::Phase| next.iter().find(|(p, _)| *p == want).map(|(_, at)| *at);
    let full = pick(crate::moon::Phase::Full);
    let new = pick(crate::moon::Phase::New);
    let when = |at: NaiveDateTime| fmt_relative_day(lang, at.date(), today);
    let path = moon_path(age);
    rsx! {
        div { class: "wg wg-moon",
            SizeBtn { block: "moon", size }
            if size != BlockSize::S { Head { icon: I::Moon, label: t.w_moon.to_string() } }
            div { class: "wm-body",
                svg { class: "wm-disc", view_box: "0 0 100 100",
                    circle { class: "wm-dark", cx: "50", cy: "50", r: "46" }
                    path { class: "wm-lit", d: "{path}" }
                    circle { class: "wm-rim", cx: "50", cy: "50", r: "46" }
                }
                div { class: "wm-text",
                    div { class: "wm-name", "{name}" }
                    div { class: "wm-lit-pct", "{lit_txt}" }
                    if size == BlockSize::M {
                        if let Some(at) = full {
                            div { class: "wm-next", MoonIcon { phase: crate::moon::Phase::Full, size: 11.0 } span { "{when(at)}" } }
                        }
                        if let Some(at) = new {
                            div { class: "wm-next", MoonIcon { phase: crate::moon::Phase::New, size: 11.0 } span { "{when(at)}" } }
                        }
                    }
                }
            }
            if size == BlockSize::L {
                div { class: "wm-list",
                    div { class: "wm-list-h", "{t.moon_next}" }
                    for (i, (p, at)) in next.iter().take(4).enumerate() {
                        div { key: "{i}", class: "wm-row",
                            MoonIcon { phase: *p, size: 13.0 }
                            span { class: "wm-row-name", "{crate::moon::name(*p, code)}" }
                            span { class: "wm-row-when", "{when(*at)} · {fmt_dt_time(*at, h24)}" }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Quick note
// ---------------------------------------------------------------------------

#[component]
pub fn NoteW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let mut draft = use_signal(|| app.data.peek().settings.widgets.note.clone());
    let mut gen = use_signal(|| 0u64);
    let save = move || {
        let v = draft.peek().clone();
        if app.data.peek().settings.widgets.note != v {
            edit_widgets(app, |w| w.note = v);
        }
    };
    let rows = match size {
        BlockSize::S => 3,
        BlockSize::M => 6,
        BlockSize::L => 10,
    };
    rsx! {
        div { class: "wg wg-note",
            SizeBtn { block: "note", size }
            Head { icon: I::Note, label: t.w_note.to_string() }
            textarea {
                class: "wn-text",
                rows: "{rows}",
                spellcheck: "false",
                placeholder: "{t.note_ph}",
                value: "{draft}",
                oninput: move |e| {
                    draft.set(e.value());
                    let g = *gen.peek() + 1;
                    gen.set(g);
                    // Saved half a second after the last key (and when you leave the note).
                    spawn(async move {
                        crate::platform::sleep_ms(500).await;
                        if *gen.peek() == g { save(); }
                    });
                },
                onblur: move |_| save(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Week at a glance
// ---------------------------------------------------------------------------

#[component]
pub fn WeekW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let today = app.today();
    let monday = app.monday();
    let back = if monday { today.weekday().num_days_from_monday() } else { today.weekday().num_days_from_sunday() };
    let start = today - Duration::days(back as i64);
    // (day, busy minutes, events)
    let days: Vec<(NaiveDate, i64, usize)> = {
        let data = app.data.read();
        let occs = occurrences(&data, start, start + Duration::days(7));
        (0..7)
            .map(|i| {
                let d = start + Duration::days(i);
                let (a, b) = (d.and_time(NaiveTime::MIN), (d + Duration::days(1)).and_time(NaiveTime::MIN));
                let mut busy = 0;
                let mut n = 0;
                for o in occs.iter() {
                    if o.all_day {
                        if o.start.date() <= d && o.end.date() > d || o.start.date() == d {
                            n += 1;
                        }
                        continue;
                    }
                    let (s, e) = (o.start.max(a), o.end.min(b));
                    if e > s {
                        busy += (e - s).num_minutes();
                        if o.start >= a {
                            n += 1;
                        }
                    }
                }
                (d, busy, n)
            })
            .collect()
    };
    let total: usize = days.iter().map(|d| d.2).sum();
    let count = format!("{total} {}", events_word(lang, total));
    rsx! {
        div { class: "wg wg-week",
            SizeBtn { block: "week", size }
            // The short "Week" fits next to the count (the full name stays in Settings).
            Head { icon: I::Widget, label: t.week.to_string(),
                span { class: "ww-total", "{count}" }
            }
            div { class: "ww-cols",
                for (d, busy, n) in days {
                    {
                        let h = ((busy as f64 / 480.0).min(1.0) * 100.0).max(if n > 0 { 6.0 } else { 0.0 });
                        let tip = format!("{}, {} · {n} {} · {}", wd_short(lang, d.weekday()), fmt_day_month(lang, d), events_word(lang, n), fmt_duration(lang, busy));
                        rsx! {
                            button {
                                key: "{d}",
                                class: "ww-col",
                                class: if d == today { "today" },
                                class: if d < today { "past" },
                                title: "{tip}",
                                onclick: move |_| app.go(d, View::Day),
                                if size == BlockSize::L { span { class: "ww-n", if n > 0 { "{n}" } } }
                                span { class: "ww-bar", span { class: "ww-fill", style: "height: {h:.1}%" } }
                                span { class: "ww-wd", "{wd_narrow(lang, d.weekday())}" }
                                if size != BlockSize::S { span { class: "ww-day", "{d.day()}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Next event
// ---------------------------------------------------------------------------

/// An occurrence as the Next event widget shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct NextEv {
    id: Id,
    /// The occurrence's key (the day it starts).
    date: NaiveDate,
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
    title: String,
    location: String,
    /// The calendar's colour class.
    cls: String,
}

/// Open an event from the sidebar: its day in the calendar, its card next to the click.
fn open_next(app: App, ev: &NextEv, at: (f64, f64)) {
    let today = app.today();
    let v = app.ui.peek().view;
    let v = if v == View::Year { View::Day } else { v };
    // An event under way since yesterday: today, not the day it began.
    app.go(ev.start.date().max(today), v);
    app.select_at(ev.id, ev.date, at);
    if !ev.all_day {
        app.reveal_time(if ev.start.date() < today { *app.now.peek() } else { ev.start });
    }
}

/// "09:00" today, "Tomorrow 09:00", "Fri 09:00"; an all-day event: its day alone.
fn next_when(app: App, e: &NextEv, today: NaiveDate) -> String {
    let (lang, h24) = (app.lang(), app.h24());
    let d = e.start.date();
    let day = match (d - today).num_days() {
        0 => String::new(),
        1 => app.t().tomorrow.to_string(),
        2..=6 => wd_short(lang, d.weekday()).to_string(),
        _ => fmt_day_month(lang, d),
    };
    match (e.all_day, day.is_empty()) {
        (true, true) => app.t().all_day.to_string(),
        (true, false) => day,
        (false, true) => fmt_dt_time(e.start, h24),
        (false, false) => format!("{day} {}", fmt_dt_time(e.start, h24)),
    }
}

/// A small row: an optional lead ("Then", "Tomorrow"), the colour dot, the title and when.
#[component]
fn NextRow(ev: NextEv, lead: Option<String>, when: String) -> Element {
    let app = use_app();
    let cls = ev.cls.clone();
    let title = ev.title.clone();
    rsx! {
        button {
            class: "ne-row {cls}",
            onclick: move |e: MouseEvent| { let p = e.client_coordinates(); open_next(app, &ev, (p.x, p.y)); },
            if let Some(l) = lead { span { class: "ne-row-lead", "{l}" } }
            span { class: "un-dot" }
            span { class: "ne-row-title", "{title}" }
            span { class: "ne-row-time", "{when}" }
        }
    }
}

/// The event on now (with what is left of it) or the next one today; then what follows.
/// Redrawn by the minute clock only.
#[component]
pub fn NextW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let now = *app.now.read();
    let today = now.date();
    // Whole minutes: "in 25 min" until it is 24.
    let now_m = today.and_hms_opt(now.hour(), now.minute(), 0).unwrap_or(now);
    let evs: Vec<NextEv> = {
        let data = app.data.read();
        let mut occs = occurrences(&data, today, today + Duration::days(if size == BlockSize::L { 7 } else { 2 }));
        occs.retain(|o| o.end > now);
        // By start; on the same start an all-day event first.
        occs.sort_by_key(|o| (o.start, !o.all_day));
        occs.into_iter()
            .filter_map(|o| {
                let e = data.event(o.id)?;
                Some(NextEv {
                    id: o.id,
                    date: o.date,
                    start: o.start,
                    end: o.end,
                    all_day: o.all_day,
                    title: if e.title.trim().is_empty() { t.new_event.to_string() } else { e.title.trim().to_string() },
                    location: e.location.trim().to_string(),
                    cls: data.cal_class(e.calendar),
                })
            })
            .collect()
    };
    let timed = || evs.iter().filter(|e| !e.all_day);
    // What is on right now (the latest to begin), else the next one today.
    let live = timed().filter(|e| e.start <= now).max_by_key(|e| e.start).cloned();
    let is_live = live.is_some();
    let hero = live.or_else(|| timed().find(|e| e.start > now && e.start.date() == today).cloned());
    let key = |e: &NextEv| (e.id, e.date);
    let after: Vec<NextEv> = timed().filter(|e| e.start > now && hero.as_ref().map(key) != Some(key(e))).take(3).cloned().collect();
    // "Then …": the one after it, if it starts within two hours of its end, today.
    let then = hero.as_ref().and_then(|h| after.first().filter(|n| n.start.date() == today && n.start <= h.end + Duration::hours(2))).cloned();
    let later: Vec<NextEv> = evs.iter().filter(|e| e.start.date() > today).take(3).cloned().collect();
    let first_tomorrow = later.first().filter(|e| e.start.date() == today + Duration::days(1)).cloned();

    let body = match hero.clone() {
        Some(h) => {
            let mins = |a: NaiveDateTime, b: NaiveDateTime| (b - a).num_minutes();
            let status = if is_live {
                t.ne_left.replace("{t}", &fmt_duration(lang, mins(now_m, h.end).max(1)))
            } else if mins(now_m, h.start) <= 0 {
                t.starting_now.to_string()
            } else {
                t.ne_in.replace("{t}", &fmt_duration(lang, mins(now_m, h.start)))
            };
            let at = |d: NaiveDateTime| {
                if d.date() == today { fmt_dt_time(d, h24) } else { format!("{} {}", fmt_relative_day(lang, d.date(), today), fmt_dt_time(d, h24)) }
            };
            let range = format!("{} – {}", at(h.start), at(h.end));
            let dur = fmt_duration(lang, mins(h.start, h.end));
            let done = ((now - h.start).num_seconds() as f64 / (h.end - h.start).num_seconds().max(1) as f64).clamp(0.0, 1.0) * 100.0;
            let title = h.title.clone();
            let loc = h.location.clone();
            let open = move |e: MouseEvent| { let p = e.client_coordinates(); open_next(app, &h, (p.x, p.y)); };
            if size == BlockSize::S {
                rsx! {
                    button { class: "ne-s", title: "{title}", onclick: open,
                        if is_live { span { class: "live-dot ne-s-dot" } } else { span { class: "ne-s-dot" } }
                        span { class: "ne-s-title", "{title}" }
                        span { class: "ne-s-when", "{status}" }
                    }
                }
            } else {
                let when_line = if is_live { format!("{} · {status}", t.now) } else { status };
                rsx! {
                    button { class: "ne-card", onclick: open,
                        span { class: "ne-when",
                            if is_live { span { class: "live-dot" } }
                            "{when_line}"
                        }
                        span { class: "ne-title", "{title}" }
                        span { class: "ne-time", "{range}" span { class: "ne-dur", " · {dur}" } }
                        if !loc.is_empty() {
                            span { class: "ne-loc", Icon { i: I::Pin, size: 12.0 } span { class: "ne-loc-t", "{loc}" } }
                        }
                        if is_live {
                            span { class: "ne-bar", span { class: "ne-fill", style: "width: {done:.1}%" } }
                        }
                    }
                    if size == BlockSize::M {
                        if let Some(n) = then {
                            div { class: "ne-foot",
                                NextRow { when: next_when(app, &n, today), ev: n, lead: Some(t.ne_then.to_string()) }
                            }
                        }
                    } else if !after.is_empty() {
                        div { class: "ne-foot ne-list",
                            div { class: "ne-list-h", "{t.ne_later}" }
                            for n in after {
                                NextRow { key: "{n.id}-{n.date}", when: next_when(app, &n, today), ev: n, lead: None }
                            }
                        }
                    }
                }
            }
        }
        None => {
            // Nothing more today: calm, and tomorrow's first event if there is one.
            let evening = now.hour() >= 17 || now.hour() < 5;
            if size == BlockSize::S {
                match first_tomorrow {
                    Some(e) => {
                        let when = format!("{} {}", t.tomorrow, if e.all_day { String::new() } else { fmt_dt_time(e.start, h24) });
                        let title = e.title.clone();
                        let cls = e.cls.clone();
                        rsx! {
                            button { class: "ne-s free {cls}", title: "{title}",
                                onclick: move |ev: MouseEvent| { let p = ev.client_coordinates(); open_next(app, &e, (p.x, p.y)); },
                                span { class: "ne-s-title", "{t.nothing_else_today}" }
                                span { class: "ne-s-when", "{when.trim()}" }
                            }
                        }
                    }
                    None => rsx! { div { class: "ne-s free", span { class: "ne-s-title", "{t.nothing_else_today}" } } },
                }
            } else {
                rsx! {
                    div { class: "ne-free",
                        span { class: "ne-free-ic", Icon { i: if evening { I::Moon } else { I::Sun }, size: 15.0 } }
                        span { class: "ne-free-t", "{t.nothing_else_today}" }
                    }
                    if size == BlockSize::M {
                        if let Some(e) = first_tomorrow {
                            div { class: "ne-foot",
                                NextRow {
                                    when: if e.all_day { t.all_day.to_string() } else { fmt_dt_time(e.start, h24) },
                                    ev: e,
                                    lead: Some(t.tomorrow.to_string()),
                                }
                            }
                        }
                    } else if !later.is_empty() {
                        div { class: "ne-foot ne-list",
                            div { class: "ne-list-h", "{t.ne_later}" }
                            for n in later {
                                NextRow { key: "{n.id}-{n.date}", when: next_when(app, &n, today), ev: n, lead: None }
                            }
                        }
                    }
                }
            }
        }
    };
    let cls = hero.as_ref().map(|h| h.cls.as_str()).unwrap_or("");
    rsx! {
        div {
            class: "wg wg-next {cls}",
            class: if is_live { "live" },
            class: if hero.is_none() { "free" },
            SizeBtn { block: "next", size }
            if size != BlockSize::S {
                Head { icon: I::Bell, label: t.w_next.to_string() }
            }
            {body}
        }
    }
}

// ---------------------------------------------------------------------------
// Round 17 — Free time: today's open windows, then the next day with any
// ---------------------------------------------------------------------------

/// The free windows of today and of the next day that has any (within a week) where the length
/// last looked for in Find free time still fits, with its working hours, buffer and weekends,
/// and the calendars on screen counting as busy. Today is always there, even with nothing left.
fn free_days(d: &crate::model::Data, now: NaiveDateTime, zone: freetime::Zone) -> (u32, Vec<(NaiveDate, Vec<freetime::Slot>)>) {
    let p = d.settings.free_time.clone().sane();
    let today = now.date();
    let q = freetime::Query::new(&p, p.minutes, (today, today + Duration::days(8)), freetime::default_cals(d));
    let slots = freetime::find(d, &q, now, zone);
    let of = |day: NaiveDate| slots.iter().filter(|s| s.day == day).copied().collect::<Vec<_>>();
    let mut out = vec![(today, of(today))];
    if let Some(next) = slots.iter().map(|s| s.day).find(|day| *day > today) {
        out.push((next, of(next)));
    }
    (p.minutes, out)
}

/// One window: its times and how long it is; a click books it like Find free time does (the
/// suggested start, the length looked for, in the editor).
#[component]
fn FreeRow(slot: freetime::Slot) -> Element {
    let app = use_app();
    let t = app.t();
    let (lang, h24) = (app.lang(), app.h24());
    let range = format!("{} – {}", fmt_dt_time(slot.start, h24), fmt_dt_time(slot.end, h24));
    let tip = t.ft_book.replace("{t}", &format!("{}–{}", fmt_dt_time(slot.at, h24), fmt_dt_time(slot.at_end, h24)));
    rsx! {
        button { class: "wfr-row", title: "{tip}", onclick: move |_| crate::ui::freetime_sheet::book(app, slot),
            span { class: "wfr-range", "{range}" }
            span { class: "wfr-len", "{fmt_duration(lang, slot.free)}" }
            span { class: "wfr-add", Icon { i: I::Plus, size: 12.0 } }
        }
    }
}

/// A day's working hours as a thin bar, its free windows lit (and "now" on today's).
#[component]
fn FreeLine(slots: Vec<freetime::Slot>, from: u16, to: u16, now: Option<NaiveDateTime>) -> Element {
    let span = (to.saturating_sub(from)).max(1) as f64;
    let at = |t: NaiveDateTime| {
        let m = t.hour() as f64 * 60.0 + t.minute() as f64 - from as f64;
        (m / span * 100.0).clamp(0.0, 100.0)
    };
    let segs: Vec<(f64, f64)> = slots
        .iter()
        .map(|s| {
            // A window up to midnight ends at the bar's end.
            let b = if s.end.date() > s.start.date() { 100.0 } else { at(s.end) };
            let a = at(s.start);
            (a, (b - a).max(1.5))
        })
        .collect();
    let now_at = now.map(at).filter(|n| *n > 0.0 && *n < 100.0);
    rsx! {
        div { class: "wfr-line", "aria-hidden": "true",
            for (i, (a, w)) in segs.into_iter().enumerate() {
                span { key: "{i}", class: "wfr-seg", style: "left: {a:.2}%; width: {w:.2}%;" }
            }
            if let Some(n) = now_at { span { class: "wfr-now", style: "left: {n:.2}%;" } }
        }
    }
}

#[component]
pub fn FreeW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let now = *app.now.read();
    let today = now.date();
    // The clock's zone (Settings, else the system's): lengths across a time change are real.
    let tz = use_memo(move || app.data.read().settings.time_zone.clone());
    let zone = use_memo(move || freetime::Zone::named(tz().or_else(crate::platform::system_time_zone).as_deref()));
    let (minutes, days) = free_days(&app.data.read(), now, zone());
    let (from, to) = {
        let p = app.data.read().settings.free_time.clone().sane();
        (p.day_from, p.day_to)
    };
    let len = crate::ui::freetime_sheet::len_label(lang, minutes);
    let day_name = |d: NaiveDate| fmt_relative_day(lang, d, today);
    let more = move |_| crate::ui::freetime_sheet::open(freetime::Ask::default());
    let body = match size {
        BlockSize::S => {
            let first = days.iter().find_map(|(d, v)| v.first().map(|s| (*d, *s)));
            match first {
                Some((d, s)) => {
                    let lead = if d == today { t.w_free.to_string() } else { day_name(d) };
                    let range = format!("{}–{}", fmt_dt_time(s.start, h24), fmt_dt_time(s.end, h24));
                    let tip = t.ft_book.replace("{t}", &format!("{}–{}", fmt_dt_time(s.at, h24), fmt_dt_time(s.at_end, h24)));
                    rsx! {
                        button { class: "wfr-s", title: "{tip}", onclick: move |_| crate::ui::freetime_sheet::book(app, s),
                            span { class: "wfr-s-ic", Icon { i: I::FreeTime, size: 14.0 } }
                            span { class: "wfr-s-t", "{lead}" }
                            span { class: "wfr-s-when", "{range}" }
                        }
                    }
                }
                None => rsx! {
                    button { class: "wfr-s none", title: "{t.ft_title}", onclick: more,
                        span { class: "wfr-s-ic", Icon { i: I::FreeTime, size: 14.0 } }
                        span { class: "wfr-s-t", "{t.wf_none}" }
                    }
                },
            }
        }
        _ => {
            let large = size == BlockSize::L;
            // M: three windows in all; L: four a day, each day with its bar.
            let mut left = if large { usize::MAX } else { 3 };
            let groups: Vec<(NaiveDate, Vec<freetime::Slot>)> = days
                .iter()
                .map(|(d, v)| {
                    let n = v.len().min(if large { 4 } else { left });
                    left -= n.min(left);
                    (*d, v[..n].to_vec())
                })
                .filter(|(d, v)| *d == today || !v.is_empty())
                .collect();
            rsx! {
                for (d, slots) in groups {
                    div { key: "{d}", class: "wfr-day",
                        if d != today || large {
                            div { class: "wfr-day-h",
                                span { "{day_name(d)}" }
                                if large {
                                    FreeLine { slots: slots.clone(), from, to, now: if d == today { Some(now) } else { None } }
                                }
                            }
                        }
                        if slots.is_empty() {
                            div { class: "wfr-none", "{t.wf_none_today}" }
                        }
                        for s in slots {
                            FreeRow { key: "{s.start}", slot: s }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "wg wg-free",
            SizeBtn { block: "free", size }
            if size != BlockSize::S {
                // The length chip shares the header with the name, the search button and the
                // size button. A long name ("Свободное время" in capitals) needs that room, or it
                // is cut to "СВОБОДНОЕ …"; then the length moves into the button's tooltip.
                Head { icon: I::FreeTime, label: t.w_free.to_string(),
                    if t.w_free.chars().count() <= 12 {
                        span { class: "wfr-len-chip", title: "{t.ft_length}", "{len}" }
                        button { class: "wg-tool", title: "{t.ft_title}", onclick: more, Icon { i: I::Search, size: 12.0 } }
                    } else {
                        button { class: "wg-tool", title: "{t.ft_title} · {len}", onclick: more, Icon { i: I::Search, size: 12.0 } }
                    }
                }
            }
            {body}
        }
    }
}

// ---------------------------------------------------------------------------
// Round 17 — Templates: quick-add chips
// ---------------------------------------------------------------------------

#[component]
pub fn TemplatesW(size: BlockSize) -> Element {
    use crate::ui::templates_ui as tu;
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let list = app.data.read().templates.clone();
    // (id, name, colour class, icon, "10:15 · 1 h 30 min · Study")
    let rows: Vec<(u64, String, String, crate::model::CalIcon, String)> = list
        .iter()
        .map(|tp| {
            let (cls, ic, cal) = tu::cal_look(app, tp);
            (tp.id, tu::display_title(t, tp), cls, ic, tu::summary(lang, h24, tp, &cal))
        })
        .collect();
    let body = if rows.is_empty() {
        rsx! {
            div { class: "wt-empty",
                span { class: "wg-empty", "{t.wt_empty}" }
                if size != BlockSize::S {
                    button { class: "ghost-btn small", onclick: move |_| tu::manage(app), Icon { i: I::Plus, size: 13.0 } "{t.tpl_new}" }
                }
            }
        }
    } else if size == BlockSize::L {
        rsx! {
            div { class: "wt-list",
                for (id, label, cls, ic, sum) in rows {
                    button {
                        key: "{id}",
                        class: "wt-row {cls}",
                        title: "{label} · {t.tpl_use_now}",
                        onclick: move |_| tu::use_template(app, id, None),
                        span { class: "wt-tile", Icon { i: crate::ui::icons::cal_icon(ic), size: 14.0 } }
                        span { class: "wt-text",
                            span { class: "wt-name", "{label}" }
                            span { class: "wt-sum", "{sum}" }
                        }
                        span { class: "wfr-add", Icon { i: I::Plus, size: 12.0 } }
                    }
                }
            }
        }
    } else {
        rsx! {
            div { class: "wt-chips",
                for (id, label, cls, ic, sum) in rows {
                    button {
                        key: "{id}",
                        class: "wt-chip {cls}",
                        title: "{label} · {sum} · {t.tpl_use_now}",
                        onclick: move |_| tu::use_template(app, id, None),
                        span { class: "wt-ic", Icon { i: crate::ui::icons::cal_icon(ic), size: 12.0 } }
                        span { class: "wt-name", "{label}" }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "wg wg-templates",
            SizeBtn { block: "templates", size }
            if size != BlockSize::S {
                Head { icon: I::Stack, label: t.tpl_section.to_string(),
                    button { class: "wg-tool", title: "{t.tpl_manage}", onclick: move |_| tu::manage(app), Icon { i: I::Gear, size: 12.0 } }
                }
            }
            {body}
        }
    }
}

// ---------------------------------------------------------------------------
// Round 17 — Focus sounds on their own (the focus timer's picker, without the timer)
// ---------------------------------------------------------------------------

#[component]
pub fn SoundsW(size: BlockSize) -> Element {
    let t = use_app().t();
    let playing = AMB().is_some();
    rsx! {
        div { class: "wg wg-sounds", class: if playing { "playing" },
            SizeBtn { block: "sounds", size }
            if size != BlockSize::S {
                Head { icon: I::Headphones, label: t.w_sounds.to_string() }
            }
            // S: the pill and ▶ / ■ (the choices drop down); M and L: the choices laid out.
            FocusSounds { inline: size != BlockSize::S }
        }
    }
}

// ---------------------------------------------------------------------------
// Round 17 — Next public holiday (from the Holidays calendar, see `holiday_cal`)
// ---------------------------------------------------------------------------

/// A holiday as the widget shows it.
#[derive(Clone, PartialEq, Debug)]
struct Holiday {
    date: NaiveDate,
    name: String,
    /// A day off (the calendar notes it).
    off: bool,
}

/// The next holidays from today on (today's included), soonest first; None without a
/// Holidays calendar.
fn next_holidays(d: &crate::model::Data, today: NaiveDate, n: usize) -> Option<(String, Vec<Holiday>)> {
    let cal = d.calendars.iter().find(|c| crate::holiday_cal::is_holidays(c))?;
    let id = cal.id;
    let list = crate::cal::occurrences_where(d, today, today + Duration::days(400), |e| e.calendar == id)
        .into_iter()
        .filter(|(o, _)| o.date >= today)
        .take(n)
        .map(|(o, e)| Holiday { date: o.date, name: e.title.trim().to_string(), off: !e.notes.trim().is_empty() })
        .collect();
    Some((d.cal_class(id), list))
}

/// "Today", "Tomorrow", "In 5 days".
fn holiday_when(lang: crate::model::Lang, d: NaiveDate, today: NaiveDate) -> String {
    let t = crate::i18n::tr(lang);
    match (d - today).num_days() {
        0 => t.today.to_string(),
        1 => t.tomorrow.to_string(),
        n => crate::i18n::fmt_in_days(lang, n),
    }
}

#[component]
pub fn HolidayW(size: BlockSize) -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let today = app.today();
    let found = next_holidays(&app.data.read(), today, if size == BlockSize::L { 5 } else { 1 });
    let open_day = move |d: NaiveDate| {
        let v = app.ui.peek().view;
        app.go(d, if v == View::Year { View::Month } else { v });
    };
    let choose = move |_| {
        let tab = crate::ui::settings::Tab::ALL.iter().position(|x| *x == crate::ui::settings::Tab::Calendar).unwrap_or(0);
        app.open_settings_tab(tab);
        crate::ui::settings_search::reveal("holidays", None);
    };
    let (cls, list) = found.unwrap_or_default();
    let body = match list.first().cloned() {
        None => rsx! {
            div { class: "wt-empty",
                span { class: "wg-empty", "{t.wh_none}" }
                if size != BlockSize::S {
                    button { class: "ghost-btn small", onclick: choose, Icon { i: I::Flag, size: 13.0 } "{t.wh_pick}" }
                }
            }
        },
        Some(h) => {
            let when = holiday_when(lang, h.date, today);
            let date = format!("{}, {}", wd_full(lang, h.date.weekday()), fmt_day_month(lang, h.date));
            let is_today = h.date == today;
            let d = h.date;
            if size == BlockSize::S {
                rsx! {
                    button { class: "wh-s", title: "{h.name} · {date}", onclick: move |_| open_day(d),
                        span { class: "wh-s-ic", Icon { i: I::Star, size: 13.0 } }
                        span { class: "wh-s-t", "{h.name}" }
                        span { class: "wh-s-when", "{when}" }
                    }
                }
            } else {
                rsx! {
                    button { class: "wh-card", class: if is_today { "today" }, onclick: move |_| open_day(d),
                        span { class: "wh-when", "{when}" }
                        span { class: "wh-name", "{h.name}" }
                        span { class: "wh-date",
                            "{date}"
                            if h.off { span { class: "wh-off", "{t.wh_day_off}" } }
                        }
                    }
                    if size == BlockSize::L && list.len() > 1 {
                        div { class: "ne-foot ne-list",
                            div { class: "ne-list-h", "{t.ne_later}" }
                            for x in list.into_iter().skip(1) {
                                {
                                    let xd = x.date;
                                    rsx! {
                                        button { key: "{xd}", class: "ne-row", onclick: move |_| open_day(xd),
                                            span { class: "un-dot" }
                                            span { class: "ne-row-title", "{x.name}" }
                                            span { class: "ne-row-time", "{fmt_relative_day(lang, xd, today)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "wg wg-holiday {cls}",
            SizeBtn { block: "holiday", size }
            if size != BlockSize::S {
                Head { icon: I::Star, label: t.w_holiday.to_string() }
            }
            {body}
        }
    }
}

#[cfg(test)]
mod round17_tests {
    use super::*;
    use crate::model::{Data, Look, OPT_IN_BLOCKS, SIDEBAR_BLOCKS};

    #[test]
    fn the_new_widgets_are_there_to_switch_on() {
        let l = Look::default();
        for b in ["free", "templates", "sounds", "holiday"] {
            assert!(SIDEBAR_BLOCKS.contains(&b) && OPT_IN_BLOCKS.contains(&b), "{b}");
            assert!(!l.shows(b), "{b} starts hidden");
        }
        // A look saved before them lists them last, switched off; switched on, they stay on.
        let mut old = Look::from_value(&serde_json::json!({ "order": ["today", "month", "week"], "on": ["week"] }));
        assert_eq!(&old.blocks()[old.blocks().len() - 4..], &["free", "templates", "sounds", "holiday"]);
        assert!(!old.shows("free"));
        old.set_shown("holiday", true);
        let back = Look::from_value(&serde_json::to_value(&old).unwrap());
        assert!(back.shows("holiday") && back.shows("week") && !back.shows("sounds"));
    }

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        // November 2026: the 23rd is a Monday.
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn free_time_shows_today_then_the_next_day_with_room() {
        let d = Data::default();
        // Monday 10:10: the rest of the working day (from the next quarter hour), then Tuesday.
        let (mins, days) = free_days(&d, at(23, 10, 10), freetime::Zone(None));
        assert_eq!(mins, 60);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].0, at(23, 0, 0).date());
        assert_eq!((days[0].1[0].start, days[0].1[0].end), (at(23, 10, 15), at(23, 18, 0)));
        assert_eq!(days[1].0, at(24, 0, 0).date());
        // Friday evening, weekends off: nothing left today, and Monday comes next.
        let (_, days) = free_days(&d, at(27, 19, 0), freetime::Zone(None));
        assert!(days[0].1.is_empty(), "today stays, empty");
        assert_eq!(days[1].0, at(30, 0, 0).date());
    }

    #[test]
    fn holiday_when_reads_naturally() {
        let today = at(23, 0, 0).date();
        let day = |n: i64| today + Duration::days(n);
        assert_eq!(holiday_when(crate::model::Lang::En, day(0), today), "Today");
        assert_eq!(holiday_when(crate::model::Lang::Ru, day(1), today), "Завтра");
        assert_eq!(holiday_when(crate::model::Lang::Ru, day(5), today), "Через 5 дней");
        assert_eq!(holiday_when(crate::model::Lang::Uk, day(3), today), "Через 3 дні");
    }
}
