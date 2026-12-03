//! Round 40 — keep your data (web only). The browser holds the calendar (localStorage and
//! IndexedDB), and a browser may let it go: iOS Safari clears what a site wrote after 7 days
//! without a visit (not for a site added to the Home Screen), and any browser may evict a
//! site's storage when space runs low (not once it is granted persistent storage). Three
//! quiet things against that:
//!
//! 1. `navigator.storage.persist()` at a sensible moment: when the first-run setup ends and
//!    when the first event or task of your own is made (both right after a tap). Chrome and
//!    Safari decide silently; Firefox asks, so Firefox is asked only once ever, at that first
//!    event or task.
//! 2. On iPhone / iPad Safari, outside the installed app: a small glass card, "Add Mono to
//!    your Home Screen", with the two steps. Never during the first-run setup or the tour, nor
//!    over anything open; once there is something of your own in the calendar, or on a later
//!    visit. "Not now" rests it for 14 days, "Got it" for good (`localStorage`).
//! 3. Settings → Data: a one-line note under Backup while storage isn't persistent.
//!
//! The apps keep their data in a file: none of this runs there.

// The apps compile the rules (and their tests) but never run them.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::cell::Cell;

use dioxus::prelude::*;

use crate::model::Data;
use crate::state::{use_app, App};

/// What this browser is, and whether its storage for Mono is persistent.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Env {
    /// Safari on an iPhone or iPad (not another browser's app, not an in-app view).
    pub ios_safari: bool,
    /// Running as the installed app (Home Screen / an installed PWA).
    pub standalone: bool,
    /// Firefox asks the user before it grants persistent storage.
    pub firefox: bool,
    /// `navigator.storage.persisted()`; None where the browser has no such thing.
    pub persisted: Option<bool>,
}

/// Known once the start has asked the browser (web); None in the apps.
static ENV: GlobalSignal<Option<Env>> = Signal::global(|| None);
/// The Home Screen card is on screen (`Some(leaving)`).
static OPEN: GlobalSignal<Option<bool>> = Signal::global(|| None);

/// "Not now" rests the card this long.
/// The "Add Mono to your Home Screen" card and the notes that point to installing. Off
/// while the installed phone version isn't ready (only the web one is): the note then just
/// suggests a backup.
pub const SHOW_INSTALL_HINT: bool = false;

pub const SNOOZE_MS: f64 = 14.0 * 24.0 * 3600.0 * 1000.0;
/// A start this long after the first one is a later visit.
pub const VISIT_GAP_MS: f64 = 3600.0 * 1000.0;
/// Chrome and Safari are asked again (silently) at most this often while they say no.
const PERSIST_RETRY_MS: f64 = 24.0 * 3600.0 * 1000.0;

// localStorage["mono.<key>"] (platform::save_side).
const HINT_KEY: &str = "keep.hint";
const FIRST_KEY: &str = "keep.first";
const PERSIST_KEY: &str = "keep.persist";

thread_local! {
    /// The card may still come in this run (Safari on an iPhone / iPad, not installed, not
    /// put away).
    static PENDING: Cell<bool> = const { Cell::new(false) };
    /// This start is a later visit (`VISIT_GAP_MS` after the first one).
    static RETURNING: Cell<bool> = const { Cell::new(false) };
    /// There was something of your own in the calendar at the last look.
    static HAD_OWN: Cell<Option<bool>> = const { Cell::new(None) };
    /// persist() was asked in this run.
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// The card's state in localStorage: put away for good, resting until a time, or neither.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Snooze {
    None,
    Until(f64),
    Never,
}

pub fn parse_snooze(v: Option<&str>) -> Snooze {
    match v.map(str::trim) {
        Some("never") => Snooze::Never,
        Some(s) => s.parse::<f64>().map(Snooze::Until).unwrap_or(Snooze::None),
        None => Snooze::None,
    }
}

/// Is the Home Screen card for this browser, at this time? (Busy screens are checked apart.)
pub fn hint_due(env: Env, snooze: Snooze, now_ms: f64, onboarded: bool, own: bool, returning: bool) -> bool {
    if !env.ios_safari || env.standalone || !onboarded {
        return false;
    }
    let resting = match snooze {
        Snooze::Never => true,
        Snooze::Until(t) => now_ms < t,
        Snooze::None => false,
    };
    !resting && (own || returning)
}

/// Should persist() be asked now? `gesture`: right after a tap (Firefox may show its prompt
/// then, and only then, once ever).
pub fn persist_due(env: Env, last_ask: Option<f64>, now_ms: f64, gesture: bool) -> bool {
    if env.persisted != Some(false) {
        // Granted already, or no such thing in this browser.
        return false;
    }
    if env.firefox {
        return gesture && last_ask.is_none();
    }
    last_ask.is_none_or(|t| now_ms - t >= PERSIST_RETRY_MS || now_ms < t)
}

/// Anything of your own in the calendar: an event or a task that isn't one of the examples
/// of the first run, nor from a subscribed (read-only) calendar.
pub fn own_items(d: &Data) -> bool {
    let starter = |id| d.settings.starter.iter().any(|(s, _)| *s == id);
    d.tasks.iter().any(|t| !starter(t.id)) || d.events.iter().any(|e| !starter(e.id) && !d.is_read_only(e.calendar))
}

/// The settings note's words for this browser (None: nothing to say).
pub fn note(t: &'static crate::i18n::Tr) -> Option<&'static str> {
    let env = (*ENV.read())?;
    if env.persisted == Some(true) {
        return None;
    }
    Some(if env.standalone || !SHOW_INSTALL_HINT {
        t.keep_note_installed
    } else if env.ios_safari {
        t.keep_note_ios
    } else {
        t.keep_note
    })
}

#[cfg(target_arch = "wasm32")]
const ENV_JS: &str = r#"
const ua = navigator.userAgent || '';
const ios = /iPhone|iPad|iPod/.test(ua) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
const safari = ios && /Safari\//.test(ua) && /Version\//.test(ua) && !/CriOS|FxiOS|EdgiOS|OPiOS|GSA\//.test(ua);
const standalone = (window.matchMedia && matchMedia('(display-mode: standalone)').matches) || navigator.standalone === true;
let p = -1;
try { if (navigator.storage && navigator.storage.persisted) p = (await navigator.storage.persisted()) ? 1 : 0; } catch (e) {}
return [safari ? 1 : 0, standalone ? 1 : 0, /Firefox\//.test(ua) ? 1 : 0, p];
"#;

#[cfg(target_arch = "wasm32")]
const PERSIST_JS: &str = r#"
try {
  const s = navigator.storage;
  if (!s || !s.persist) return -1;
  if (await s.persisted()) return 1;
  return (await s.persist()) ? 1 : 0;
} catch (e) { return -1; }
"#;

#[cfg(target_arch = "wasm32")]
fn persisted_of(v: i32) -> Option<bool> {
    (v >= 0).then_some(v == 1)
}

/// ui::Root: what this browser is, a later visit or not, a silent persist() where that is
/// silent, and the card shortly after the start if it's due. Nothing in the apps.
pub fn use_keep_data(app: App) {
    use_hook(move || {
        #[cfg(target_arch = "wasm32")]
        spawn(async move {
            let Ok(v) = document::eval(ENV_JS).join::<Vec<i32>>().await else { return };
            let env = Env {
                ios_safari: v.first() == Some(&1),
                standalone: v.get(1) == Some(&1),
                firefox: v.get(2) == Some(&1),
                persisted: v.get(3).and_then(|p| persisted_of(*p)),
            };
            *ENV.write() = Some(env);
            let now = crate::platform::mono_ms();
            match crate::platform::load_side(FIRST_KEY).and_then(|s| s.trim().parse::<f64>().ok()) {
                Some(first) => RETURNING.with(|r| r.set(now - first >= VISIT_GAP_MS)),
                None => {
                    crate::platform::save_side(FIRST_KEY, &format!("{now:.0}"));
                }
            }
            // The installed app and the other browsers: only persist(), silently.
            if app.data.peek().settings.onboarded && own_items(&app.data.peek()) {
                ask_persist(false);
            }
            if !env.ios_safari || env.standalone || matches!(snooze(), Snooze::Never) {
                return;
            }
            PENDING.with(|p| p.set(true));
            // After the launch veil and anything that opens with the start (the morning
            // summary, What's new): those make it wait for a later tick.
            crate::platform::sleep_ms(4_000).await;
            tick(app);
        });
        #[cfg(not(target_arch = "wasm32"))]
        let _ = app;
    });
    // The first thing of your own: ask for persistent storage (still right after the tap that
    // saved it) and bring the card a little later, once the editor is closed.
    #[cfg(target_arch = "wasm32")]
    use_effect(move || {
        if ASKED.with(Cell::get) && !PENDING.with(Cell::get) {
            return; // Nothing left to do here: no more reading (or re-running on) every change.
        }
        let d = app.data.read();
        if !d.settings.onboarded {
            return;
        }
        let own = own_items(&d);
        drop(d);
        let was = HAD_OWN.with(|h| h.replace(Some(own)));
        if own && was == Some(false) {
            ask_persist(true);
            spawn(async move {
                for _ in 0..20 {
                    crate::platform::sleep_ms(2_500).await;
                    if tick(app) || !PENDING.with(Cell::get) {
                        break;
                    }
                }
            });
        }
    });
}

fn snooze() -> Snooze {
    parse_snooze(crate::platform::load_side(HINT_KEY).as_deref())
}

/// Ask the browser to keep Mono's storage (web; never twice in a run). `may_prompt`: right
/// after the tap that saved the first thing of your own, the one time Firefox (which shows a
/// prompt) is asked; the end of the first-run setup and the start ask only where it's silent.
pub fn ask_persist(may_prompt: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(env) = *ENV.peek() else { return };
        if ASKED.with(Cell::get) {
            return;
        }
        let last = crate::platform::load_side(PERSIST_KEY).and_then(|s| s.trim().parse::<f64>().ok());
        let now = crate::platform::mono_ms();
        if !persist_due(env, last, now, may_prompt) {
            return;
        }
        ASKED.with(|a| a.set(true));
        crate::platform::save_side(PERSIST_KEY, &format!("{now:.0}"));
        // Synchronously inside the tap's handler: the eval starts the call right away.
        let ev = document::eval(PERSIST_JS);
        spawn(async move {
            if let Ok(v) = ev.join::<i32>().await {
                let p = persisted_of(v);
                let mut e = ENV.write();
                if let Some(env) = e.as_mut() {
                    env.persisted = p;
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = may_prompt;
}

/// The Home Screen card is on screen (Round 44: no Christmas offer over it).
pub fn is_open() -> bool {
    OPEN.peek().is_some()
}

/// From the start, the minute clock and after the first thing of your own: show the card if
/// it is due and nothing else is in the way. True when it opened.
pub fn tick(app: App) -> bool {
    if !PENDING.with(Cell::get) || !crate::ui::page_visible() || OPEN.peek().is_some() {
        return false;
    }
    let Some(env) = *ENV.peek() else { return false };
    let busy = {
        let ui = app.ui.peek();
        ui.tour.is_some()
            || ui.editing
            || ui.palette
            || ui.settings
            || ui.help
            || ui.summary
            || ui.import
            || ui.print
            || ui.sel.is_some()
            || ui.choice.is_some()
            || ui.incoming.is_some()
            || ui.sync_join.is_some()
            || ui.subscribe.is_some()
            || ui.share_cal.is_some()
    } || crate::ui::whats_new::is_open()
        || app.banner.peek().len() > 0;
    if busy {
        return false;
    }
    let (onboarded, own) = {
        let d = app.data.peek();
        (d.settings.onboarded, own_items(&d))
    };
    let now = crate::platform::mono_ms();
    if !hint_due(env, snooze(), now, onboarded, own, RETURNING.with(Cell::get)) {
        return false;
    }
    PENDING.with(|p| p.set(false));
    *OPEN.write() = Some(false);
    true
}

/// Put the card away: for good ("Got it") or for `SNOOZE_MS` ("Not now").
fn dismiss(forever: bool) {
    let v = if forever { "never".to_string() } else { format!("{:.0}", crate::platform::mono_ms() + SNOOZE_MS) };
    crate::platform::save_side(HINT_KEY, &v);
    *OPEN.write() = Some(true);
    spawn(async move {
        crate::platform::sleep_ms(280).await;
        *OPEN.write() = None;
    });
}

/// The Home Screen card (iPhone / iPad Safari).
#[component]
pub fn KeepHint() -> Element {
    let Some(leaving) = OPEN() else { return rsx! {} };
    let app = use_app();
    let t = app.t();
    rsx! {
        div {
            class: if leaving { "keep-hint glass leaving" } else { "keep-hint glass" },
            role: "dialog",
            aria_label: "{t.keep_title}",
            div { class: "kh-head",
                // A phone with Mono's tile on its Home Screen.
                span { class: "kh-art", "aria-hidden": "true",
                    svg { view_box: "0 0 40 52", width: "34", height: "44", fill: "none",
                        rect { class: "kh-phone", x: "2", y: "1.5", width: "36", height: "49", rx: "8" }
                        for (x, y) in [(9.0, 9.0), (17.0, 9.0), (25.0, 9.0), (9.0, 17.0), (25.0, 17.0)] {
                            rect { class: "kh-app", x: "{x}", y: "{y}", width: "6", height: "6", rx: "1.8" }
                        }
                        rect { class: "kh-mono", x: "16", y: "16", width: "8", height: "8", rx: "2.2" }
                    }
                }
                div { class: "kh-titles",
                    span { class: "kh-title", "{t.keep_title}" }
                    span { class: "kh-text", "{t.keep_body}" }
                }
            }
            ol { class: "kh-steps",
                li {
                    span { class: "kh-glyph", "aria-hidden": "true",
                        // Safari's Share: a box with an arrow out of it.
                        svg { view_box: "0 0 24 24", width: "16", height: "16", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
                            path { d: "M12 3.5v11M8 7.2l4-3.7 4 3.7M8.5 10H7a2 2 0 00-2 2v6.5a2 2 0 002 2h10a2 2 0 002-2V12a2 2 0 00-2-2h-1.5" }
                        }
                    }
                    span { "{t.keep_step_share}" }
                }
                li {
                    span { class: "kh-glyph", "aria-hidden": "true",
                        // "Add to Home Screen": a plus in a rounded square.
                        svg { view_box: "0 0 24 24", width: "16", height: "16", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round",
                            rect { x: "4", y: "4", width: "16", height: "16", rx: "4.5" }
                            path { d: "M12 8.5v7M8.5 12h7" }
                        }
                    }
                    span { "{t.keep_step_add}" }
                }
            }
            div { class: "kh-foot",
                button { class: "ghost-btn", onclick: move |_| dismiss(false), "{t.keep_not_now}" }
                button { class: "primary-btn", onclick: move |_| dismiss(true), "{t.got_it}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IOS: Env = Env { ios_safari: true, standalone: false, firefox: false, persisted: Some(false) };

    #[test]
    fn the_card_is_only_for_safari_outside_the_installed_app() {
        assert!(hint_due(IOS, Snooze::None, 0.0, true, true, false));
        assert!(!hint_due(Env { standalone: true, ..IOS }, Snooze::None, 0.0, true, true, true), "installed");
        assert!(!hint_due(Env { ios_safari: false, ..IOS }, Snooze::None, 0.0, true, true, true), "desktop, Android");
        assert!(!hint_due(IOS, Snooze::None, 0.0, false, true, true), "during the first-run setup");
    }

    #[test]
    fn the_card_waits_for_something_of_yours_or_a_later_visit() {
        assert!(!hint_due(IOS, Snooze::None, 0.0, true, false, false));
        assert!(hint_due(IOS, Snooze::None, 0.0, true, false, true));
        assert!(hint_due(IOS, Snooze::None, 0.0, true, true, false));
    }

    #[test]
    fn not_now_rests_it_got_it_ends_it() {
        let now = 1_000_000.0;
        assert!(!hint_due(IOS, Snooze::Until(now + SNOOZE_MS), now, true, true, true));
        assert!(hint_due(IOS, Snooze::Until(now + SNOOZE_MS), now + SNOOZE_MS + 1.0, true, true, true));
        assert!(!hint_due(IOS, Snooze::Never, now * 1e6, true, true, true));
        assert_eq!(parse_snooze(Some("never")), Snooze::Never);
        assert_eq!(parse_snooze(Some("1234")), Snooze::Until(1234.0));
        assert_eq!(parse_snooze(Some("junk")), Snooze::None);
        assert_eq!(parse_snooze(None), Snooze::None);
    }

    #[test]
    fn firefox_is_asked_once_after_a_tap_the_others_quietly() {
        let ff = Env { firefox: true, ios_safari: false, ..IOS };
        assert!(!persist_due(ff, None, 0.0, false), "no prompt without a tap");
        assert!(persist_due(ff, None, 0.0, true));
        assert!(!persist_due(ff, Some(0.0), 1e12, true), "once ever");
        assert!(persist_due(IOS, None, 0.0, false));
        assert!(!persist_due(IOS, Some(0.0), 1000.0, true), "not again the same day");
        assert!(persist_due(IOS, Some(0.0), PERSIST_RETRY_MS, false));
        assert!(!persist_due(Env { persisted: Some(true), ..IOS }, None, 0.0, true), "granted");
        assert!(!persist_due(Env { persisted: None, ..IOS }, None, 0.0, true), "no API");
    }

    #[test]
    fn the_examples_are_not_your_own() {
        let mut d = Data::demo(chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap().and_hms_opt(9, 0, 0).unwrap());
        assert!(!own_items(&d), "the first run's examples");
        d.settings.starter.clear();
        assert!(own_items(&d));
    }
}
