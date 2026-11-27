//! Round 19 — the "Open at login" row (src/login_item.rs): Settings → General, and the last
//! step of the first-run setup. Desktop only, and not shown where the system has no way for it
//! (the web app, macOS 11–12). The switch shows what the system says, read each time the row
//! appears, so a change made in System Settings (or the Windows Task Manager's Startup apps)
//! shows here too.

use dioxus::prelude::*;

use crate::login_item::{self, Status};
use crate::state::use_app;
use crate::ui::icons::{Icon, I};
use crate::ui::settings::{SRow, Switch};

#[component]
pub fn OpenAtLoginRow(#[props(default)] setup: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let mut st = use_signal(login_item::status);
    let mut failed = use_signal(|| None::<String>);
    if st() == Status::Unavailable {
        return rsx! {};
    }
    let flip = move |on: bool| {
        match login_item::set(on) {
            Ok(s) => {
                st.set(s);
                failed.set(None);
            }
            Err(e) => {
                eprintln!("mono: open at login: {e}");
                failed.set(Some(e));
                st.set(login_item::status());
            }
        }
    };
    // macOS: allowed in System Settings? Look again for a while after its button was used
    // (only then: nothing runs while the row just sits there).
    let open_settings = move |_| {
        login_item::open_settings();
        spawn(async move {
            for _ in 0..80 {
                crate::platform::sleep_ms(1500).await;
                let now = login_item::status();
                if now != st() {
                    st.set(now);
                    break;
                }
            }
        });
    };
    let on = st().switch_on();
    rsx! {
        if setup {
            div { class: "srow",
                span { class: "srow-ic t-orange", Icon { i: I::Sun, size: 14.0 } }
                div { class: "srow-text",
                    div { class: "srow-title", "{t.login_title}" }
                    div { class: "srow-desc", "{t.login_desc}" }
                }
                div { class: "srow-ctl", Switch { on, onflip: flip } }
            }
        } else {
            SRow { sid: "open_at_login", icon: I::Sun, tint: "t-orange", title: t.login_title.to_string(), desc: Some(t.login_desc.to_string()),
                Switch { on, onflip: flip }
            }
        }
        if st() == Status::NeedsApproval {
            div { class: "srow inset login-hint",
                Icon { i: I::Info, size: 13.0 }
                span { "{t.login_approve}" }
                button { class: "ghost-btn small", onclick: open_settings, "{t.login_open_settings}" }
            }
        }
        if let Some(e) = failed() {
            div { class: "srow inset login-hint", title: "{e}",
                Icon { i: I::Info, size: 13.0 }
                span { "{t.login_failed}" }
            }
        }
    }
}

/// A test copy registers itself, reads the status, and unregisters again, writing each step to
/// `update-test.log` ("update-test" builds, MONO_LOGIN_AUTOTEST=1). It always ends unregistered
/// (except with `on`, for a check across an update; `off` then unregisters).
#[cfg(feature = "update-test")]
pub fn use_autotest(app: crate::state::App) {
    use crate::update::service::note;
    use_hook(move || {
        let mode = std::env::var("MONO_LOGIN_AUTOTEST").unwrap_or_default();
        // "status" only reads it, "off" unregisters (for a test across an update of the copy).
        if mode == "status" || mode == "off" {
            spawn(async move {
                crate::platform::sleep_ms(2000).await;
                note(&format!("login test: status {:?}", login_item::status()));
                if mode == "off" {
                    note(&format!("login test: set(false) → {:?}", login_item::set(false)));
                }
                note("login test: done");
            });
            return;
        }
        if mode != "1" && mode != "on" {
            return;
        }
        spawn(async move {
            crate::platform::sleep_ms(2500).await;
            note(&format!("login test: at login {}, hidden start {}", login_item::launched_at_login(), login_item::hidden_start()));
            note(&format!("login test: status before {:?}", login_item::status()));
            let on = login_item::set(true);
            note(&format!("login test: set(true) → {on:?}"));
            crate::platform::sleep_ms(1500).await;
            note(&format!("login test: status after 1.5 s {:?}", login_item::status()));
            if mode == "on" {
                note("login test: done (left on, MONO_LOGIN_AUTOTEST=off turns it off)");
                return;
            }
            let off = login_item::set(false);
            note(&format!("login test: set(false) → {off:?}"));
            crate::platform::sleep_ms(1000).await;
            note(&format!("login test: status at the end {:?}", login_item::status()));
            // The row in Settings → General shows the same.
            app.with_ui(|u| u.settings = true);
            crate::platform::sleep_ms(1200).await;
            let row = document::eval(
                "const r = document.querySelector('[data-sid=\"open_at_login\"]');
                 return r ? r.querySelector('.srow-title').textContent + ' | switch ' + r.querySelector('.switch').className : 'no row';",
            )
            .join::<String>()
            .await;
            note(&format!("login test: settings row {row:?}"));
            note("login test: done");
        });
    });
}
