//! Round 19 — the "What's new" card: the first time a newer version starts, a small glass sheet
//! with the version's notes in the user's language (English otherwise) and "Got it"; once.
//! Settings → About → "What's new" opens it again. When and which notes: `update::whats_new`.
//!
//! It waits for a moment the window is seen (a Mono started into the menu bar shows it when
//! its window first comes up) and for the first-run setup and the tour to be over. Nothing
//! wakes up for that: the start, and then the minute clock and the window coming back
//! (`ui::clock_tick`) ask again.

use std::cell::Cell;

use dioxus::prelude::*;

use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};
use crate::update::whats_new;
use crate::update::VERSION;

/// The card is on screen.
static OPEN: GlobalSignal<bool> = Signal::global(|| false);

thread_local! {
    /// This version's card is still to be shown in this run (`whats_new::due` at start).
    static PENDING: Cell<bool> = const { Cell::new(false) };
    /// It was due in this run (Round 44: then no Christmas offer in it, see ui::xmas).
    static DUE_RUN: Cell<bool> = const { Cell::new(false) };
}

/// "What's new" is (or was) due in this run.
pub fn shown_this_run() -> bool {
    DUE_RUN.with(Cell::get)
}

/// ui::Root: note this start (web) and, if the card is due, show it shortly after the first
/// frame (once the launch veil is gone).
pub fn use_whats_new(app: App) {
    use_hook(move || {
        #[cfg(target_arch = "wasm32")]
        whats_new::web_started();
        if !whats_new::due() {
            return;
        }
        DUE_RUN.with(|p| p.set(true));
        spawn(async move {
            crate::platform::sleep_ms(1_800).await;
            // Only now: the window coming up during these 1.8 s also calls `tick`, and the card
            // must not open under the launch veil.
            PENDING.with(|p| p.set(true));
            tick(app);
        });
    });
}

/// From the minute clock and when the window comes back: the card, if it's still due and
/// can be seen now. Just a flag while nothing is due.
pub fn tick(app: App) {
    if !PENDING.with(Cell::get) || !crate::ui::page_visible() {
        return;
    }
    // After the first-run setup and the tour, and not into the middle of typing an event or
    // a ⌘K line (the next tick asks again).
    let busy = {
        let ui = app.ui.peek();
        ui.tour.is_some() || ui.editing || ui.palette
    };
    if busy || !app.data.peek().settings.onboarded {
        return;
    }
    PENDING.with(|p| p.set(false));
    whats_new::shown();
    if whats_new::current().is_some() {
        open(app);
        #[cfg(feature = "desktop")]
        if crate::update::service::autotest() {
            spawn(log_card());
        }
    } else {
        // No notes for this version: the desktop app still says it was updated (the web app
        // said so before the reload).
        #[cfg(feature = "desktop")]
        {
            crate::update::service::note(&format!("whats-new: no notes for {VERSION}: the toast"));
            let msg = app.t().wn_updated.replace("{v}", VERSION);
            app.notify(msg, false);
        }
    }
}

/// An update test (MONO_UPDATE_AUTOTEST): the card's text into update-test.log.
#[cfg(feature = "desktop")]
async fn log_card() {
    crate::platform::sleep_ms(400).await;
    let js = "const c = document.querySelector('.wn-sheet'); return c ? c.innerText.replace(/\\s*\\n\\s*/g, ' | ') : '(no card)';";
    if let Ok(text) = document::eval(js).join::<String>().await {
        crate::update::service::note(&format!("whats-new: card: {text}"));
    }
}

/// Are there notes for this version (Settings → About shows "What's new" then)?
pub fn available() -> bool {
    whats_new::current().is_some()
}

pub fn open(app: App) {
    *OPEN.write() = true;
    app.with_ui(|u| u.palette = false);
}

pub fn close() {
    if *OPEN.peek() {
        *OPEN.write() = false;
    }
}

pub fn is_open() -> bool {
    *OPEN.peek()
}

#[component]
pub fn WhatsNew() -> Element {
    let open = OPEN();
    rsx! {
        div {
            class: if open { "modal-wrap wn-wrap open" } else { "modal-wrap wn-wrap" },
            onclick: move |_| close(),
            if open { WhatsNewBody {} }
        }
    }
}

#[component]
fn WhatsNewBody() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    // Read once per opening: a small file (desktop) or localStorage (web).
    let notes = use_hook(whats_new::current);
    let lines = notes.as_ref().and_then(|n| whats_new::notes_in(n, lang.code())).map(whats_new::lines).unwrap_or_default();
    rsx! {
        div {
            class: "share-sheet wn-sheet glass",
            role: "dialog",
            "aria-modal": "true",
            onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "wn-head",
                crate::ui::brand::BrandMark { size: "wn-mark" }
                div { class: "wn-titles",
                    span { class: "wn-kicker", "{t.upd_notes}" }
                    h2 { "Mono {VERSION}" }
                }
                button { class: "icon-btn", title: "{t.close}", onclick: move |_| close(), Icon { i: I::Close, size: 16.0 } }
            }
            // In the notes' own order: sentences as they are, bullet lines with a dot. A long
            // list scrolls; its edges fade where there is more (`fade_edges`).
            div { class: "wn-body", onmounted: move |_| fade_edges(),
                for (i, (bullet, text)) in lines.into_iter().enumerate() {
                    if bullet {
                        div { key: "{i}", class: "wn-item", style: "--i: {i}", span { class: "wn-dot" } span { "{text}" } }
                    } else {
                        p { key: "{i}", class: "wn-text", style: "--i: {i}", "{text}" }
                    }
                }
            }
            div { class: "wn-foot",
                button {
                    class: "primary-btn",
                    // "Got it" takes the keyboard (Return closes the card) unless something
                    // else already has it.
                    onmounted: move |_| {
                        document::eval(
                            "const b = document.querySelector('.wn-foot .primary-btn'), a = document.activeElement;
                             if (b && (!a || a === document.body)) b.focus({ preventScroll: true });",
                        );
                    },
                    onclick: move |_| close(),
                    "{t.got_it}"
                }
            }
        }
    }
}

/// Round 44 — a card's text that doesn't fit scrolls (no scroll bar, as everywhere in Mono), and
/// its top and bottom edges fade out while there is more that way, so it's plain that it does
/// (style.css `.wn-body.more-up`, `.more-down`). Also the December card's (xmas.rs).
pub fn fade_edges() {
    document::eval(
        "for (const b of document.querySelectorAll('.wn-body')) {
           if (b.__fade) continue;
           b.__fade = true;
           const f = () => {
             b.classList.toggle('more-up', b.scrollTop > 2);
             b.classList.toggle('more-down', b.scrollTop + b.clientHeight < b.scrollHeight - 2);
           };
           b.addEventListener('scroll', f, { passive: true });
           new ResizeObserver(f).observe(b);
           f();
         }",
    );
}
