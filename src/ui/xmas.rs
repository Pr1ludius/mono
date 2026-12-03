//! Round 44 — Christmas: the festive look in one go, and a one-time December offer of it.
//!
//! "Christmas look" (Settings → Effects, in the season) puts the snow on the look in use, with
//! its garland, on the panels and behind the glass; a festive red accent; and, unless the
//! background is the user's own photo or video, a winter night colour drifting slowly. Only
//! that look changes, and the toast has Undo.
//!
//! The offer: a small card once a season (1 December – 7 January), asked on the user's data so
//! another device of theirs doesn't ask again. Not in a run that showed "What's new", not
//! during the first-run setup or the tour, not over anything open, not in Battery saver (the
//! effects rest there), and not when the look is festive already. Nothing wakes up for it: the
//! minute clock and the window coming back ask (`ui::clock_tick`), as for "What's new".

use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;

use crate::model::{Backdrop, FxKind, Look, CUSTOM_GRADIENT};
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

/// The look's festive red (buttons, today, selection, switches).
pub const RED: &str = "#D7463F";
/// The winter night behind the glass (the Colour background, its second colour a little
/// further round the wheel: deep blue into blue-violet).
pub const NIGHT: &str = "#24466E";

/// The card is on screen.
static OPEN: GlobalSignal<bool> = Signal::global(|| false);

/// The season a day belongs to: 1 December to 7 January, named by its December's year.
pub fn season(d: NaiveDate) -> Option<u16> {
    match (d.month(), d.day()) {
        (12, _) => Some(d.year() as u16),
        (1, 1..=7) => Some((d.year() - 1) as u16),
        _ => None,
    }
}

/// The look is festive already (snow with its garland and the red accent).
pub fn is_festive(l: &Look) -> bool {
    l.fx.kind == FxKind::Snow && l.fx.snow.garland && l.accent.eq_ignore_ascii_case(RED)
}

/// The Christmas look, onto a look.
pub fn apply(l: &mut Look) {
    l.fx.kind = FxKind::Snow;
    let s = &mut l.fx.snow;
    s.edges = true;
    s.back = true;
    s.garland = true;
    l.accent = RED.to_string();
    if l.backdrop != Backdrop::Photo {
        l.backdrop = Backdrop::Colour;
        l.gradient = CUSTOM_GRADIENT;
        l.custom = NIGHT.to_string();
        l.drift = true;
    }
}

/// "Turn on": the look in use becomes festive, with Undo in the toast.
pub fn turn_on(app: App) {
    let (i, was) = {
        let s = &app.data.peek().settings;
        let i = s.look.min(2);
        (i, s.looks.get(i).cloned().unwrap_or_default())
    };
    crate::ui::customize::edit_look(app, apply);
    app.notify_look_undo(i, was, app.t().xmas_done);
}

/// Offered this season (asked once; "Not now" and closing the card count).
fn mark_offered(app: App) {
    let Some(y) = season(app.today()) else { return };
    let mut data = app.data;
    if data.peek().settings.xmas_offered != y {
        data.write().settings.xmas_offered = y;
    }
}

/// From the minute clock and when the window comes back: the card, if it's the season and it
/// can be seen now.
pub fn tick(app: App) {
    if *OPEN.peek() || !crate::ui::page_visible() {
        return;
    }
    let Some(y) = season(app.today()) else { return };
    {
        let d = app.data.peek();
        let s = &d.settings;
        if !s.onboarded || s.xmas_offered == y || s.battery_saver || is_festive(&s.active_look()) {
            return;
        }
    }
    if crate::ui::whats_new::shown_this_run() || crate::ui::whats_new::is_open() {
        return;
    }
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
    } || crate::ui::keep_data::is_open()
        || app.banner.peek().len() > 0;
    if busy {
        return;
    }
    *OPEN.write() = true;
    app.with_ui(|u| u.palette = false);
}

pub fn is_open() -> bool {
    *OPEN.peek()
}

/// Closed without turning it on (Escape, a click outside, "Not now").
pub fn close(app: App) {
    if *OPEN.peek() {
        *OPEN.write() = false;
        mark_offered(app);
    }
}

#[component]
pub fn XmasOffer() -> Element {
    let app = use_app();
    let open = OPEN();
    rsx! {
        div {
            class: if open { "modal-wrap wn-wrap xm-wrap open" } else { "modal-wrap wn-wrap xm-wrap" },
            onclick: move |_| close(app),
            if open { XmasBody {} }
        }
    }
}

#[component]
fn XmasBody() -> Element {
    let app = use_app();
    let t = app.t();
    rsx! {
        div {
            class: "share-sheet wn-sheet xm-sheet glass",
            role: "dialog",
            "aria-modal": "true",
            onclick: move |e: MouseEvent| e.stop_propagation(),
            // A small picture of it: the Snow card's own.
            div { class: "xm-art fx-card fx-snow", aria_hidden: "true",
                span { class: "fx-art",
                    span { class: "fx-art-p side" }
                    span { class: "fx-art-p main" }
                    span { class: "fx-art-glint" }
                }
            }
            div { class: "wn-head",
                div { class: "wn-titles",
                    span { class: "wn-kicker", "{t.xmas_offer_kicker}" }
                    h2 { "{t.xmas_offer_title}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "wn-body", onmounted: move |_| crate::ui::whats_new::fade_edges(),
                p { class: "wn-text", "{t.xmas_offer_text}" }
            }
            div { class: "wn-foot",
                button { class: "ghost-btn", onclick: move |_| close(app), "{t.xmas_not_now}" }
                button {
                    class: "primary-btn",
                    onmounted: move |_| {
                        document::eval(
                            "const b = document.querySelector('.xm-sheet .primary-btn'), a = document.activeElement;
                             if (b && (!a || a === document.body)) b.focus({ preventScroll: true });",
                        );
                    },
                    onclick: move |_| {
                        *OPEN.write() = false;
                        mark_offered(app);
                        turn_on(app);
                    },
                    Icon { i: I::Snowflake, size: 14.0 }
                    "{t.xmas_turn_on}"
                }
            }
        }
    }
}

/// Settings → Effects, in the season: the Christmas look in one go (gone once it's on).
#[component]
pub fn XmasRow() -> Element {
    let app = use_app();
    let t = app.t();
    let show = {
        let d = app.data.read();
        season(app.today()).is_some() && !is_festive(&d.settings.active_look())
    };
    rsx! {
        if show {
            div { class: "set-card xm-row",
                div { class: "srow", "data-sid": "xmas",
                    span { class: "srow-ic t-red", Icon { i: I::Tree, size: 14.0 } }
                    div { class: "srow-text",
                        div { class: "srow-title", "{t.xmas_look}" }
                        div { class: "srow-desc", "{t.xmas_look_desc}" }
                    }
                    div { class: "srow-ctl",
                        button { class: "ghost-btn small", onclick: move |_| turn_on(app),
                            Icon { i: I::Snowflake, size: 13.0 }
                            "{t.xmas_turn_on}"
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn the_season_runs_from_december_to_the_seventh_of_january() {
        assert_eq!(season(d(2026, 11, 30)), None);
        assert_eq!(season(d(2026, 12, 1)), Some(2026));
        assert_eq!(season(d(2026, 12, 31)), Some(2026));
        assert_eq!(season(d(2027, 1, 7)), Some(2026));
        assert_eq!(season(d(2027, 1, 8)), None);
    }

    #[test]
    fn the_offer_is_remembered_and_old_files_have_none() {
        use crate::model::Settings;
        assert_eq!(Settings::from_value(serde_json::json!({})).xmas_offered, 0);
        let s = Settings::from_value(serde_json::json!({ "xmas_offered": 2026, "text_size": 110 }));
        assert_eq!((s.xmas_offered, s.text_size), (2026, 110));
        let s = Settings::from_value(serde_json::json!({ "xmas_offered": "soon", "text_size": 110 }));
        assert_eq!((s.xmas_offered, s.text_size), (0, 110));
    }

    #[test]
    fn the_look_turns_festive_but_keeps_a_photo() {
        let mut l = Look::default();
        assert!(!is_festive(&l));
        apply(&mut l);
        assert!(is_festive(&l));
        assert_eq!((l.backdrop, l.gradient, l.custom.as_str(), l.drift), (Backdrop::Colour, CUSTOM_GRADIENT, NIGHT, true));
        assert!(l.fx.snow.edges && l.fx.snow.back && l.fx.snow.garland);

        let mut p = Look::default();
        p.backdrop = Backdrop::Photo;
        p.media = "photo.jpg".into();
        apply(&mut p);
        assert_eq!((p.backdrop, p.media.as_str()), (Backdrop::Photo, "photo.jpg"));
        assert!(is_festive(&p));
    }
}
