//! Sync between devices in the UI: the section in Settings → Data (turn on, pairing code as
//! a QR code, status, turn off) and the "Join sync?" sheet that a pairing link opens.

use std::sync::atomic::{AtomicBool, Ordering};

use dioxus::prelude::*;

use crate::state::{use_app, App};
use crate::sync::{self, SyncError, STATUS};
use crate::ui::icons::{Icon, I};
use crate::ui::settings::SRow;
use crate::ui::share_sheet::copy_text;

/// Sync was just turned on here: show the pairing code right away (once).
static JUST_ON: AtomicBool = AtomicBool::new(false);

/// Ask for a pairing link or code to paste.
pub fn open_paste(app: App) {
    app.with_ui(|u| {
        u.sync_join = Some(None);
        u.settings = false;
        u.palette = false;
    });
}

pub fn close(app: App) {
    app.with_ui(|u| u.sync_join = None);
    sync::forget_link();
}

/// "Sync between devices" in Settings → Data.
#[component]
pub fn SyncSection() -> Element {
    let app = use_app();
    let t = app.t();
    let secret = app.data.read().settings.sync.as_ref().map(|c| c.secret.clone());
    rsx! {
        div { class: "set-section-title", "{t.sync_title}" }
        match secret {
            Some(secret) => rsx! { SyncOn { secret } },
            None => rsx! { SyncOff {} },
        }
    }
}

#[component]
fn SyncOff() -> Element {
    let app = use_app();
    let t = app.t();
    let typed = app.data.read().settings.sync_relay.clone();
    let relay = sync::relay_of(&app.data.read().settings);
    let built_in = !crate::links::relay_unset();
    let placeholder = if built_in { crate::links::SYNC_RELAY.to_string() } else { "https://…".to_string() };
    // No server to sync through (none built in yet, none typed): say so calmly, as a fact
    // about this version rather than something to fix.
    let unavailable = relay == Err(SyncError::NoRelay);
    // A typed address that can't be one: said under the field.
    let bad = match relay {
        Err(e) if e != SyncError::NoRelay => Some(e.message(t)),
        _ => None,
    };
    let blocked = relay.is_err();
    // A server of one's own is the advanced case: behind a disclosure, open when one is typed.
    let mut own = use_signal(|| !typed.trim().is_empty());
    let server_desc = if built_in { t.sync_server_desc } else { t.sync_server_desc_unset };
    rsx! {
        div { class: "set-card sync-card", "data-sid": "sync",
            div { class: "sync-hero",
                span { class: "srow-ic big t-blue", Icon { i: I::Devices, size: 18.0 } }
                div { class: "srow-text",
                    div { class: "srow-title", "{t.sync_off_title}" }
                    div { class: "srow-desc", "{t.sync_off_desc}" }
                    if unavailable {
                        div { class: "sync-soon", Icon { i: I::Info, size: 14.0 } span { "{t.sync_unavailable}" } }
                    }
                    div { class: "sync-actions",
                        button {
                            class: "primary-btn",
                            disabled: blocked,
                            onclick: move |_| match sync::turn_on(app) {
                                Ok(()) => {
                                    JUST_ON.store(true, Ordering::Relaxed);
                                    let msg = app.t().sync_turned_on;
                                    app.notify(msg, false);
                                }
                                Err(e) => {
                                    let msg = e.message(app.t());
                                    app.notify(msg, false);
                                }
                            },
                            Icon { i: I::Devices, size: 15.0 }
                            "{t.sync_turn_on}"
                        }
                        // A pairing link names its own server: joining works without one here.
                        // (Round 37: Settings comes back if the sheet is dismissed.)
                        button {
                            class: "ghost-btn",
                            onclick: move |_| {
                                crate::ui::settings::leave_for_sheet(app, crate::ui::settings::Tab::Data, "sync");
                                open_paste(app);
                            },
                            "{t.sync_join_btn}"
                        }
                    }
                }
            }
            button {
                class: if own() { "sync-own open" } else { "sync-own" },
                "aria-expanded": if own() { "true" } else { "false" },
                onclick: move |_| own.set(!own()),
                Icon { i: I::Gear, size: 14.0 }
                span { "{t.sync_own_server}" }
                span { class: "sync-own-chev", Icon { i: I::ChevronDown, size: 12.0 } }
            }
            div { class: if own() { "fold sync-own-fold" } else { "fold sync-own-fold shut" },
                div { class: "fold-inner",
                    SRow { icon: I::Globe, tint: "t-grey", title: t.sync_server.to_string(), desc: Some(server_desc.to_string()),
                        input {
                            class: "set-input sync-relay",
                            r#type: "url",
                            spellcheck: "false",
                            autocomplete: "off",
                            "autocapitalize": "off",
                            tabindex: if own() { "0" } else { "-1" },
                            placeholder: "{placeholder}",
                            value: "{typed}",
                            oninput: move |e| {
                                let v = e.value();
                                let mut data = app.data;
                                data.write().settings.sync_relay = v.trim().to_string();
                            },
                            onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                        }
                    }
                }
            }
            // Outside the fold: it is why "Turn on" is off, so it stays in sight.
            if let Some(n) = bad {
                div { class: "sync-note", Icon { i: I::Info, size: 14.0 } span { "{n}" } }
            }
        }
    }
}

/// "Last synced 2 min ago" (or why it didn't work).
fn status_text(app: App, st: &sync::Status) -> (String, Option<String>) {
    let t = app.t();
    let lang = app.lang();
    let when = match st.last_ok {
        None => t.sync_never.to_string(),
        Some(at) => {
            let mins = (crate::subscribe::utc_now() - at).num_minutes().max(0);
            if mins < 1 {
                t.sync_synced_now.to_string()
            } else if mins < 24 * 60 {
                let span = if mins < 60 { mins } else { mins / 60 * 60 };
                t.sync_synced_ago.replace("{t}", &crate::i18n::fmt_duration(lang, span))
            } else {
                let day = crate::platform::utc_to_clock(at).date();
                t.sync_synced_on.replace("{d}", &crate::i18n::fmt_day_month(lang, day))
            }
        }
    };
    let line = if st.busy { t.sync_syncing.to_string() } else { when };
    (line, st.error.as_deref().map(|c| SyncError::from_code(c).message(t)))
}

#[component]
fn SyncOn(secret: String) -> Element {
    let app = use_app();
    let t = app.t();
    // Re-read with the clock, so "2 min ago" moves on while Settings is open.
    let _ = app.now.read();
    let st = STATUS.read().clone();
    let (line, error) = status_text(app, &st);
    let relay = sync::relay_of(&app.data.read().settings).unwrap_or_default();
    let host = crate::subscribe::host_of(&relay);
    let mut show = use_signal(|| JUST_ON.swap(false, Ordering::Relaxed));
    let mut armed = use_signal(|| false);
    let link = sync::pairing_link(&secret, &relay);
    let svg = if show() { sync::qr_svg(&link).unwrap_or_default() } else { String::new() };
    // A long link (a long server address) makes a finer code: draw it bigger, so a phone
    // camera still reads it from arm's length.
    let qr_class = if link.len() > 240 { "sync-qr dense" } else { "sync-qr" };
    // The desktop app's link opens Mono's website, which isn't published yet: the camera can't
    // open it, pasting it into Mono on the other device works.
    let desktop_note = cfg!(not(target_arch = "wasm32")) && crate::links::site_unset();
    let add_desc = if desktop_note { t.sync_add_device_desc_paste } else { t.sync_add_device_desc };
    let busy = st.busy;
    let link2 = link.clone();
    let desc = format!("{line} · {}", t.sync_server_line.replace("{h}", &host));
    rsx! {
        div { class: "set-card sync-card on", "data-sid": "sync",
            SRow { icon: I::Devices, tint: "t-blue", title: t.sync_on_title.to_string(), desc: Some(desc),
                button {
                    class: if busy { "ghost-btn small busy" } else { "ghost-btn small" },
                    disabled: busy,
                    onclick: move |_| sync::request(app),
                    span { class: if busy { "spin-ic on" } else { "spin-ic" }, Icon { i: I::Refresh, size: 14.0 } }
                    "{t.sync_now}"
                }
            }
            if let Some(e) = error {
                div { class: "sync-note", Icon { i: I::Info, size: 14.0 } span { "{e}" } }
            }
            SRow { icon: I::Plus, tint: "t-green", title: t.sync_add_device.to_string(), desc: Some(add_desc.to_string()),
                button {
                    class: "ghost-btn small",
                    onclick: move |_| show.set(!show()),
                    if show() { "{t.sync_hide_code}" } else { "{t.sync_show_code}" }
                }
            }
            if show() {
                div { class: "sync-pair",
                    // Dark on a light tile in both themes: what phone cameras read best.
                    div { class: qr_class, role: "img", "aria-label": "{t.sync_qr_label}", dangerous_inner_html: "{svg}" }
                    div { class: "sync-pair-side",
                        if desktop_note {
                            div { class: "sync-soon", Icon { i: I::Info, size: 14.0 } span { "{t.sync_site_note}" } }
                        }
                        div { class: "share-link",
                            input {
                                r#type: "text",
                                readonly: true,
                                value: "{link}",
                                onfocus: move |_| { document::eval("document.activeElement && document.activeElement.select && document.activeElement.select();"); },
                            }
                            button {
                                class: "ghost-btn",
                                title: "{t.copy_link}",
                                onclick: move |_| {
                                    copy_text(&link2);
                                    let msg = app.t().link_copied;
                                    app.notify(msg, false);
                                },
                                Icon { i: I::Copy, size: 15.0 }
                            }
                        }
                        div { class: "sync-warn", Icon { i: I::Eye, size: 14.0 } span { "{t.sync_code_warning}" } }
                    }
                }
            }
            SRow { icon: I::Close, tint: "t-red", title: t.sync_turn_off.to_string(), desc: Some(t.sync_turn_off_desc.to_string()),
                button {
                    class: if armed() { "ghost-btn small danger armed" } else { "ghost-btn small danger" },
                    onclick: move |_| {
                        if *armed.peek() {
                            sync::turn_off(app);
                            armed.set(false);
                            let msg = app.t().sync_turned_off;
                            app.notify(msg, false);
                        } else {
                            armed.set(true);
                        }
                    },
                    if armed() { "{t.tap(t.sync_off_confirm, t.sync_off_confirm_tap)}" } else { "{t.sync_off_btn}" }
                }
            }
        }
    }
}

/// "Join sync?" — over everything, the first-run setup included (a phone that scans the code
/// of your Mac opens Mono for the first time right here).
#[component]
pub fn JoinSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().sync_join.is_some();
    rsx! {
        div {
            class: if open { "modal-wrap sync-join-wrap open" } else { "modal-wrap sync-join-wrap" },
            onclick: move |_| close(app),
            if open { JoinBody {} }
        }
    }
}

#[component]
fn JoinBody() -> Element {
    let app = use_app();
    let t = app.t();
    let invite = app.ui.read().sync_join.clone().flatten();
    let mut pasted = use_signal(String::new);
    // Why the pasted text can't be used (said under the field).
    let mut bad = use_signal(|| None::<&'static str>);
    let Some(inv) = invite else {
        let mut go = move || {
            let inv = sync::parse_invite(&pasted.peek());
            match inv {
                // A bare code names no server, and this device has none to offer either:
                // ask for the whole link right here instead of a "Join" that can't work.
                Some(inv) if inv.relay.is_none() && sync::relay_of(&app.data.peek().settings) == Err(SyncError::NoRelay) => {
                    bad.set(Some(app.t().sync_join_no_server));
                }
                Some(inv) => sync::offer(app, inv),
                None => bad.set(Some(app.t().sync_paste_bad)),
            }
        };
        return rsx! {
            div { class: "share-sheet glass sync-join", onclick: move |e: MouseEvent| e.stop_propagation(),
                div { class: "imp-head",
                    span { class: "imp-head-ic", Icon { i: I::Devices, size: 18.0 } }
                    div { class: "imp-head-text", h2 { "{t.sync_paste_title}" } span { "{t.sync_paste_desc}" } }
                    button { class: "icon-btn", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
                }
                div { class: "import-body",
                    div { class: "share-link",
                        input {
                            r#type: "text",
                            placeholder: "{t.sync_paste_ph}",
                            value: "{pasted}",
                            spellcheck: "false",
                            autocomplete: "off",
                            onmounted: move |e| { spawn(async move { let _ = e.data().set_focus(true).await; }); },
                            oninput: move |e| { pasted.set(e.value()); bad.set(None); },
                            onkeydown: move |e: KeyboardEvent| {
                                e.stop_propagation();
                                if e.key() == Key::Enter { go(); }
                            },
                        }
                        button { class: "primary-btn", onclick: move |_| go(), "{t.continue_btn}" }
                    }
                    if let Some(why) = bad() { div { class: "import-err", Icon { i: I::Info, size: 14.0 } span { "{why}" } } }
                }
            }
        };
    };
    let (fresh, switching, relay) = {
        let d = app.data.read();
        (sync::only_starter(&d), d.settings.sync.is_some(), inv.relay.clone().map(Ok).unwrap_or_else(|| sync::relay_of(&d.settings)))
    };
    // Without a sync server there is nothing to join (a bare code, and none here): joining
    // anyway would leave sync on with nowhere to sync to.
    let relay_missing = relay.is_err();
    let relay_note = match &relay {
        Ok(_) => None,
        Err(SyncError::NoRelay) => Some(t.sync_join_no_server.to_string()),
        Err(e) => Some(e.message(t)),
    };
    // Where this calendar would go: the server named in the link (chosen by whoever made it).
    let via = relay.ok().map(|r| t.sync_server_line.replace("{h}", &crate::subscribe::host_of(&r)));
    let inv2 = inv.clone();
    rsx! {
        div { class: "share-sheet glass sync-join", onclick: move |e: MouseEvent| e.stop_propagation(),
            div { class: "imp-head",
                span { class: "imp-head-ic", Icon { i: I::Devices, size: 18.0 } }
                div { class: "imp-head-text",
                    span { class: "incoming-kicker", "{t.sync_title}" }
                    h2 { "{t.sync_join_title}" }
                }
                button { class: "icon-btn", onclick: move |_| close(app), Icon { i: I::Close, size: 16.0 } }
            }
            div { class: "import-body",
                p { class: "incoming-desc", if fresh { "{t.sync_join_fresh}" } else { "{t.sync_join_merge}" } }
                // A pairing link from someone else would hand them this calendar: say so first.
                div { class: "sync-warn", Icon { i: I::Eye, size: 14.0 } span { "{t.sync_join_warning}" } }
                if switching { div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{t.sync_join_switch}" } } }
                if let Some(n) = relay_note { div { class: "import-note", Icon { i: I::Info, size: 14.0 } span { "{n}" } } }
                if let Some(v) = via { div { class: "sync-plain", Icon { i: I::Globe, size: 14.0 } span { "{v}" } } }
                div { class: "sync-plain", Icon { i: I::Check, size: 14.0 } span { "{t.sync_join_private}" } }
            }
            div { class: "import-foot",
                span { class: "import-sum" }
                button { class: "ghost-btn", onclick: move |_| close(app), "{t.cancel}" }
                button {
                    class: "primary-btn",
                    disabled: relay_missing,
                    onclick: move |_| {
                        if relay_missing {
                            return;
                        }
                        sync::accept(app, inv2.clone());
                        app.with_ui(|u| u.sync_join = None);
                        let msg = app.t().sync_joined;
                        app.notify(msg, false);
                    },
                    Icon { i: I::Devices, size: 15.0 }
                    "{t.sync_join}"
                }
            }
        }
    }
}
