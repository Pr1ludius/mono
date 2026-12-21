//! Mono — a calm, monochrome calendar & to-do app written in Rust (Dioxus).
//!
//! Web:     ./build.sh            (cargo → wasm32 → wasm-bindgen → dist/)
//!          open `/?widget` (or `#widget`) for the compact "Today" widget.
//! Desktop: ./build-desktop.sh    (same UI in a native macOS window)
//!          Windows: cargo build --profile desktop --no-default-features --features desktop
//!          `Mono --widget` starts with only the "Today" widget window.

// The Windows app is a window, not a console program (debug builds keep the console for logs).
#![cfg_attr(all(windows, feature = "desktop", not(debug_assertions)), windows_subsystem = "windows")]

mod cal;
mod daylight;
mod desktop;
mod freetime;
mod i18n;
mod ics;
mod holiday_cal;
mod holidays;
mod import;
mod links;
/// Round 19 — "Open at login" (macOS login item / Windows Run key) and the quiet start it makes.
mod login_item;
/// Round 17 — `Mono --mcp`: an MCP server for AI assistants (see src/mcp/mod.rs).
#[cfg(feature = "desktop")]
mod mcp;
#[cfg(all(feature = "desktop", target_os = "macos"))]
mod mac_notify;
mod model;
mod palette_gen;
// `glyph` / `age_fraction` are not used by the UI yet (it draws its own icon).
#[allow(dead_code)]
mod moon;
mod parse;
mod platform;
/// Round 18 — the system-wide quick-add panel (desktop; Settings reads its shortcut table everywhere).
mod quick_add;
mod share;
mod sound;
mod state;
mod subscribe;
mod sync;
mod templates;
#[cfg(feature = "desktop")]
mod tray;
mod summary;
mod ui;
/// Round 16 — updates (desktop: signed, only the changed files; web: the service worker).
mod update;
mod widget;
#[cfg(any(windows, test))]
mod win;

#[cfg(not(feature = "desktop"))]
fn main() {
    // Round 19 — warnings and errors only. Left to `dioxus::launch`, the logger runs at INFO
    // and its web layer turns every INFO span (one per signal made) into a Performance mark and
    // measure, which the browser keeps for the whole session. Mono logs nothing below WARN.
    #[cfg(target_arch = "wasm32")]
    let _ = dioxus::logger::init(dioxus::logger::tracing::Level::WARN);
    if wants_widget() {
        dioxus::launch(widget::WidgetRoot);
    } else {
        dioxus::launch(ui::Root);
    }
}

/// `?widget` / `#widget` in the page URL selects the widget page.
#[cfg(not(feature = "desktop"))]
fn wants_widget() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(loc) = web_sys::window().map(|w| w.location()) else { return false };
        let search = loc.search().unwrap_or_default();
        let hash = loc.hash().unwrap_or_default();
        // (A pairing link's fragment is random text: it could spell "widget" by chance.)
        search.contains("widget") || (hash.contains("widget") && !hash.contains("sync="))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

#[cfg(feature = "desktop")]
fn main() {
    // Round 17 — started by an AI assistant as its MCP server: stdin / stdout only — no window,
    // no Dock icon, nothing of AppKit or tao. The running Mono does the work (src/mcp/).
    if mcp::requested() {
        std::process::exit(mcp::run());
    }
    // Before anything reads the calendar: a backup of it when this version runs for the first
    // time; on Windows, after "Restart to update", wait for the old copy to quit.
    update::at_start();
    if std::env::args().skip(1).any(|a| a == "--widget") {
        dioxus::LaunchBuilder::desktop().with_cfg(desktop::widget_config(true)).launch(widget::WidgetRoot);
    } else {
        // Windows: Mono is already running (perhaps in the system tray) — show that one.
        #[cfg(windows)]
        if win::hand_off_to_running_copy() {
            return;
        }
        let cfg = desktop::main_config();
        // An update test runs beside the user's own work: it never comes to the front. (Round
        // 17: so does a MONO_TEST_WINDOW copy, which keeps its Dock icon.)
        #[cfg(all(feature = "update-test", target_os = "macos"))]
        let cfg = if update::test_window() {
            use dioxus::desktop::tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
            let mut el = dioxus::desktop::tao::event_loop::EventLoopBuilder::with_user_event().build();
            if update::service::autotest() {
                el.set_activation_policy(ActivationPolicy::Accessory);
            }
            el.set_activate_ignoring_other_apps(false);
            cfg.with_event_loop(el)
        } else {
            cfg
        };
        dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(ui::Root);
    }
}
