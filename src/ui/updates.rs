//! Round 16 — Settings → About → Updates (desktop apps): this version, what the updater is
//! doing, "Check now", the automatic check, and once an update is downloaded its notes and
//! "Restart to update". The web app updates by itself (its service worker), so there the
//! card isn't shown.
//!
//! Round 17 — `check_and_tell`: "Check for Updates…" in the Mono menu (Mac), the tray menu
//! (Windows) and ⌘K look right away and say what came of it.

use dioxus::prelude::*;

#[cfg(feature = "desktop")]
use crate::update::service::{self, Cant, Status, Why};

#[component]
pub fn UpdatesCard() -> Element {
    #[cfg(feature = "desktop")]
    {
        desktop_card()
    }
    #[cfg(not(feature = "desktop"))]
    {
        rsx! {}
    }
}

/// Megabytes with one decimal, in the language's own way ("3.1" / "3,1").
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
fn mb(lang: crate::model::Lang, bytes: u64) -> String {
    let s = format!("{:.1}", bytes as f64 / 1_000_000.0);
    if lang == crate::model::Lang::En {
        s
    } else {
        s.replace('.', ",")
    }
}

/// The status line under "Mono 0.2.0".
#[cfg(feature = "desktop")]
fn status_line(t: &'static crate::i18n::Tr, lang: crate::model::Lang, use_24h: bool, s: &Status) -> String {
    use chrono::Timelike;
    match s {
        Status::Off => t.upd_unset.to_string(),
        Status::Idle => t.upd_idle.to_string(),
        Status::Checking => t.upd_checking.to_string(),
        Status::UpToDate { at } => t.upd_latest.replace("{t}", &crate::i18n::fmt_hm((at.hour() * 60 + at.minute()) as i64, use_24h)),
        Status::Downloading { done, total, .. } => t.upd_downloading.replace("{a}", &mb(lang, *done)).replace("{b}", &mb(lang, (*total).max(1))),
        Status::Ready { version, .. } => t.upd_ready.replace("{v}", version),
        Status::Cant { version, why } => t.upd_cant.replace("{v}", version).replace(
            "{why}",
            match why {
                Cant::NotApp => t.upd_cant_not_app,
                Cant::Translocated => t.upd_cant_moved,
                Cant::ReadOnly => t.upd_cant_read_only,
            },
        ),
        Status::Failed { why } => t.upd_failed.replace("{why}", why_text(t, *why)),
        Status::Restarting => t.upd_restarting.to_string(),
    }
}

/// Why a check or download failed, in a few lowercase words.
#[cfg(feature = "desktop")]
fn why_text(t: &'static crate::i18n::Tr, why: Why) -> &'static str {
    match why {
        Why::Network => t.upd_why_network,
        Why::Timeout => t.upd_why_timeout,
        Why::Server => t.upd_why_server,
        Why::Secure => t.upd_why_secure,
        Why::Signature => t.upd_why_signature,
        Why::Damaged => t.upd_why_damaged,
        Why::Disk => t.upd_why_disk,
        Why::Install => t.upd_why_install,
    }
}

/// The updater's status as a signal that follows it (no polling: it waits for changes).
#[cfg(feature = "desktop")]
fn use_status() -> Signal<Status> {
    let mut sig = use_signal(service::status);
    use_future(move || async move {
        let mut rx = service::subscribe();
        sig.set(rx.borrow_and_update().clone());
        while rx.changed().await.is_ok() {
            let s = rx.borrow_and_update().clone();
            sig.set(s);
        }
    });
    sig
}

#[cfg(feature = "desktop")]
fn desktop_card() -> Element {
    use crate::ui::icons::I;
    use crate::ui::settings::{SRow, Switch};
    let app = crate::state::use_app();
    let t = app.t();
    let st = use_status();
    // Round 17 — on screen: `check_and_tell` leaves the talking to it.
    use_hook(|| CARDS.with(|c| c.set(c.get() + 1)));
    use_drop(|| CARDS.with(|c| c.set(c.get().saturating_sub(1))));
    let (lang, use_24h, auto) = {
        let d = app.data.read();
        (d.settings.lang, d.settings.use_24h, d.settings.auto_update)
    };
    let s = st();
    let line = status_line(t, lang, use_24h, &s);
    let busy = matches!(s, Status::Checking | Status::Downloading { .. } | Status::Restarting);
    let off = matches!(s, Status::Off);
    let notes = match &s {
        // Round 19 — "- " lines as bullets, as in the "What's new" card.
        Status::Ready { notes, .. } => notes.get(lang.code()).or_else(|| notes.get("en")).filter(|n| !n.trim().is_empty()).map(|n| {
            crate::update::whats_new::lines(n).into_iter().map(|(bullet, l)| if bullet { format!("• {l}") } else { l }).collect::<Vec<_>>().join("\n")
        }),
        _ => None,
    };
    let ready = matches!(s, Status::Ready { .. });
    let cant = matches!(s, Status::Cant { .. });
    let title = format!("Mono {}", crate::update::VERSION);
    rsx! {
        div { class: "set-section-title", "{t.upd_section}" }
        div { class: if ready { "set-card upd-card ready" } else { "set-card upd-card" },
            SRow { sid: "updates", icon: I::Refresh, tint: "t-green", title, desc: Some(line),
                // Round 17 — in every state: while updates aren't set up it says so (the line
                // above doesn't change, so a toast answers the click).
                button {
                    class: if busy { "ghost-btn busy" } else { "ghost-btn" },
                    disabled: busy,
                    onclick: move |_| {
                        service::check_now(true);
                        if off {
                            app.notify(t.upd_unset, false);
                        }
                    },
                    "{t.upd_check_now}"
                }
            }
            SRow { sid: "auto_update", icon: I::Download, tint: "t-blue", title: t.upd_auto.to_string(), desc: Some(t.upd_auto_desc.to_string()),
                Switch {
                    on: auto,
                    onflip: move |v: bool| {
                        crate::state::user_changed();
                        let mut data = app.data;
                        data.write().settings.auto_update = v;
                        // Turned on: look now rather than tomorrow.
                        if v {
                            service::check_now(false);
                        }
                    },
                }
            }
            if ready {
                div { class: "upd-ready",
                    if let Some(n) = notes {
                        div { class: "upd-notes-title", "{t.upd_notes}" }
                        p { class: "upd-notes", "{n}" }
                    }
                    button { class: "primary-btn", onclick: move |_| service::restart(app), "{t.upd_restart}" }
                }
            }
            if cant {
                div { class: "upd-ready",
                    button { class: "primary-btn", onclick: move |_| crate::links::open(&crate::links::site_page("")), "{t.upd_download}" }
                }
            }
        }
    }
}

// ---------- Round 17 — check now, from a menu or ⌘K ----------

#[cfg(feature = "desktop")]
thread_local! {
    /// How many Updates cards are mounted (Settings → About is open on them).
    static CARDS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Is the Updates card in front of the user (it then shows every step itself)?
#[cfg(feature = "desktop")]
fn card_on_screen() -> bool {
    CARDS.with(|c| c.get()) > 0 && crate::ui::page_visible()
}

/// Settings → About, with the Updates card lit up.
#[cfg(feature = "desktop")]
fn open_about(app: crate::state::App) {
    app.open_settings_tab(crate::ui::settings::TAB_ABOUT);
    crate::ui::settings_search::reveal("updates", None);
}

/// What to do as the check moves on.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum Say {
    /// Not finished yet: wait.
    Wait,
    /// Settings → About (an update downloading or ready, or one this copy can't install).
    OpenAbout,
    /// The toast "Mono 0.3.0 is ready · Restart" (About was opened, then closed meanwhile).
    ReadyToast,
    UpToDate,
    /// The check (`false`) or the download after it (`true`) went wrong.
    Failed(bool),
    NotSetUp,
    /// Nothing to say (the restart is under way, or About was opened already).
    Done,
}

/// The step for status `s` of a check started from a menu. `on_card`: the Updates card is
/// on screen; `opened`: this check already opened Settings → About; `downloaded`: a download
/// was seen.
#[cfg(feature = "desktop")]
fn say(s: &Status, on_card: bool, opened: bool, downloaded: bool) -> Say {
    match s {
        Status::Idle | Status::Checking => Say::Wait,
        Status::Downloading { .. } if opened || on_card => Say::Wait,
        Status::Downloading { .. } => Say::OpenAbout,
        Status::Ready { .. } | Status::Cant { .. } if on_card => Say::Done,
        Status::Ready { .. } if opened => Say::ReadyToast,
        Status::Ready { .. } | Status::Cant { .. } => Say::OpenAbout,
        Status::Restarting => Say::Done,
        Status::Off => Say::NotSetUp,
        _ if on_card => Say::Done,
        Status::UpToDate { .. } => Say::UpToDate,
        Status::Failed { .. } => Say::Failed(downloaded),
    }
}

/// Round 17 — "Check for Updates…" (the Mono menu on a Mac, the tray menu on Windows, ⌘K):
/// look right now and say what came of it — a toast for "up to date", "couldn't check" and
/// "not set up yet"; Settings → About when there is something to do there (an update
/// downloading or ready to restart into, one this copy can't install). While the Updates card
/// is on screen it says it all itself. A check already under way is followed, not repeated.
#[cfg(feature = "desktop")]
pub fn check_and_tell(app: crate::state::App) {
    service::check_now(true);
    // Not tied to the component that asked (⌘K closes as the command runs).
    dioxus::core::spawn_forever(async move {
        let mut rx = service::subscribe();
        let (mut opened, mut downloaded) = (false, false);
        loop {
            let s = rx.borrow_and_update().clone();
            downloaded |= matches!(s, Status::Downloading { .. });
            let t = app.t();
            let step = say(&s, card_on_screen(), opened, downloaded);
            match step {
                Say::Wait => {}
                Say::OpenAbout => {
                    open_about(app);
                    opened = true;
                }
                Say::ReadyToast => {
                    if let Status::Ready { version, .. } = &s {
                        app.notify_action(t.upd_ready.replace("{v}", version), crate::state::ToastAction::Restart, 12_000);
                    }
                }
                Say::UpToDate => app.notify(t.upd_is_latest.replace("{v}", crate::update::VERSION), false),
                Say::Failed(after_download) => {
                    if let Status::Failed { why } = &s {
                        let why = why_text(t, *why);
                        let line = if after_download { t.upd_failed } else { t.upd_check_failed };
                        app.notify(line.replace("{why}", why), false);
                    }
                }
                Say::NotSetUp => app.notify(t.upd_unset, false),
                Say::Done => {}
            }
            // A finished check: done (an update still downloading is followed to the end).
            let finished = !matches!(s, Status::Idle | Status::Checking | Status::Downloading { .. });
            if finished || rx.changed().await.is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn megabytes_read_like_the_language() {
        use crate::model::Lang;
        assert_eq!(super::mb(Lang::En, 3_140_000), "3.1");
        assert_eq!(super::mb(Lang::Ru, 5_200_000), "5,2");
        assert_eq!(super::mb(Lang::De, 0), "0,0");
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn a_check_from_the_menu_says_each_outcome_once() {
        use super::{say, Say};
        use crate::update::service::{Cant, Status, Why};
        let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 21).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let dl = Status::Downloading { version: "0.3.0".into(), done: 1, total: 2 };
        let ready = Status::Ready { version: "0.3.0".into(), notes: Default::default() };
        // (status, card on screen, About opened by this check, a download seen) → what to do.
        assert_eq!(say(&Status::Checking, false, false, false), Say::Wait);
        assert_eq!(say(&Status::UpToDate { at }, false, false, false), Say::UpToDate);
        assert_eq!(say(&Status::Failed { why: Why::Network }, false, false, false), Say::Failed(false));
        assert_eq!(say(&Status::Off, false, false, false), Say::NotSetUp);
        // Something to do: Settings → About once, then follow the download there.
        assert_eq!(say(&dl, false, false, true), Say::OpenAbout);
        assert_eq!(say(&dl, true, true, true), Say::Wait);
        assert_eq!(say(&ready, true, true, true), Say::Done, "the card shows Restart itself");
        assert_eq!(say(&ready, false, true, true), Say::ReadyToast, "About was closed meanwhile");
        assert_eq!(say(&ready, false, false, false), Say::OpenAbout, "ready at once (staged before)");
        assert_eq!(say(&Status::Cant { version: "0.3.0".into(), why: Cant::Translocated }, false, false, false), Say::OpenAbout);
        assert_eq!(say(&Status::Failed { why: Why::Damaged }, false, true, true), Say::Failed(true));
        // The card on screen tells it all.
        assert_eq!(say(&Status::UpToDate { at }, true, false, false), Say::Done);
        assert_eq!(say(&Status::Failed { why: Why::Timeout }, true, false, false), Say::Done);
        assert_eq!(say(&Status::Restarting, false, false, false), Say::Done);
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn every_status_reads_in_every_language() {
        use crate::update::service::{Cant, Status, Why};
        let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_hms_opt(10, 42, 0).unwrap();
        let all = [
            Status::Off,
            Status::Idle,
            Status::Checking,
            Status::UpToDate { at },
            Status::Downloading { version: "0.2.0".into(), done: 3_100_000, total: 5_200_000 },
            Status::Ready { version: "0.2.0".into(), notes: Default::default() },
            Status::Cant { version: "0.2.0".into(), why: Cant::Translocated },
            Status::Failed { why: Why::Signature },
            Status::Restarting,
        ];
        for l in crate::model::Lang::ALL {
            let t = crate::i18n::tr(l);
            for s in &all {
                let line = super::status_line(t, l, true, s);
                assert!(!line.trim().is_empty() && !line.contains('{'), "{l:?} {s:?}: {line}");
            }
        }
        let en = crate::i18n::tr(crate::model::Lang::En);
        assert_eq!(super::status_line(en, crate::model::Lang::En, true, &all[3]), "Up to date · checked 10:42");
        assert_eq!(super::status_line(en, crate::model::Lang::En, true, &all[4]), "Downloading 3.1 of 5.2 MB");
        // A copy that can't update itself still learns which version is out.
        assert_eq!(super::status_line(en, crate::model::Lang::En, true, &all[6]), "Mono 0.2.0 is out · this copy can't update itself: move Mono to Applications first");
    }
}
