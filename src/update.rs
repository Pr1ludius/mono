//! Round 16 — updates. The desktop apps update themselves from a signed list of files on a
//! static server (`links::UPDATES`), downloading only the files that changed; the web app
//! updates through its service worker (assets/pwa/sw.js) and says so when it would otherwise
//! reload under your hands.
//!
//! * `format` — what is published and the checks it must pass (shared with the release tool,
//!   tools/mono-update, which includes the same file).
//! * `files` — the file work: compare, stage, check, swap in, roll back; data backups.
//! * `service` — the desktop app's side: when to look, curl, Settings → About, the restart.
//!
//! Trust: the manifest's Ed25519 signature is checked against the key built into the app
//! before anything in it is read; only a version strictly newer than the running one is
//! taken (an old signed manifest can't take anyone back); every path must stay inside the
//! bundle / install folder; every downloaded file must have the size and SHA-256 the
//! manifest says. See docs/RELEASING.md for how a release is published.

#[cfg(not(target_arch = "wasm32"))]
pub mod format;
#[cfg(not(target_arch = "wasm32"))]
pub mod files;
#[cfg(feature = "desktop")]
pub mod service;
/// Round 19 — "What's new" after an update (desktop and web).
pub mod whats_new;

#[cfg(feature = "desktop")]
pub use service::{at_start, test_window, tick, use_updates};

/// This version of Mono: Cargo.toml's, unless the build sets MONO_VERSION (the release
/// workflow does, from the tag; build-desktop.sh puts the same one in Info.plist).
pub const VERSION: &str = match option_env!("MONO_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

/// Why a manifest was refused.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not signed with one of the keys Mono trusts (or not signed at all).
    Signature,
    /// Signed, but not something this version can use safely (bad paths, sizes …).
    Invalid(String),
}

/// Read a downloaded manifest: the signature first (nothing of an unsigned file is even
/// parsed), then its contents. Some(manifest) when it is a valid release newer than
/// `running`; None when it isn't newer (up to date — also for an older, replayed one), and
/// for a pre-release unless `running` is one too (`format::should_take`).
#[cfg(not(target_arch = "wasm32"))]
pub fn check_manifest(json: &[u8], sig: &[u8], keys: &[[u8; 32]], running: &str) -> Result<Option<format::Manifest>, Refused> {
    if json.len() > format::MAX_MANIFEST_BYTES || sig.len() > format::MAX_SIG_BYTES || !format::verify_signature(json, sig, keys) {
        return Err(Refused::Signature);
    }
    let m: format::Manifest = serde_json::from_slice(json).map_err(|e| Refused::Invalid(format!("not a manifest: {e}")))?;
    format::validate(&m).map_err(Refused::Invalid)?;
    Ok(format::should_take(&m.version, running).then_some(m))
}

/// Web: a new build has taken over (the service worker). Reload at once, quietly, when the
/// page isn't in use and is hidden or no one typed or clicked in it for a while; otherwise
/// the "Mono was updated · Reload" toast, and the quiet reload waits for the next moment the
/// page is hidden, or five minutes without a key or a click, while it isn't in use.
///
/// In use (`in_use`): an editor, sheet or dialog is open, a field has the focus, a focus
/// sound plays or the focus timer runs — a reload would stop the sound, and the browser
/// won't play it again without a click (a focus session is quiet for minutes on end).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn reload_quietly(hidden: bool, recent_input: bool, in_use: bool) -> bool {
    !in_use && (hidden || !recent_input)
}

/// Round 17 — web: a new build waits (the service worker brought it, the page still runs the
/// old one). ⌘K then offers "Reload to get the latest version".
#[cfg(target_arch = "wasm32")]
static WEB_WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
pub fn web_update_waiting() -> bool {
    WEB_WAITING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The web app's side (ui::Root): see `reload_quietly` and index.html.
#[cfg(target_arch = "wasm32")]
pub fn use_web_updates(app: crate::state::App) {
    use dioxus::prelude::*;
    #[derive(serde::Deserialize)]
    struct Seen {
        hidden: bool,
        recent: bool,
        open: bool,
    }
    use_hook(move || {
        spawn(async move {
            // After the toast, a page that is never hidden (a second screen) reloads once no
            // key or click came for five minutes: one timer, started again by each of them.
            let mut ev = document::eval(
                "let last = 0, waiting = false, idle = 0;
                 const ask = () => dioxus.send({ hidden: document.hidden, recent: Date.now() - last < 20000, open: open() });
                 const later = () => { clearTimeout(idle); idle = setTimeout(ask, 300000); };
                 const mark = () => { last = Date.now(); if (waiting) later(); };
                 addEventListener('keydown', mark, true); addEventListener('pointerdown', mark, true);
                 const open = () => {
                   if (document.querySelector('.modal-wrap.open, .inspector.open, .palette-wrap.open, .now-card')) return true;
                   const a = document.activeElement;
                   return !!a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.tagName === 'SELECT' || a.isContentEditable);
                 };
                 window.__monoUpdated = () => { waiting = true; ask(); later(); };
                 document.addEventListener('visibilitychange', () => { if (waiting && document.hidden) ask(); });
                 await new Promise(() => {});",
            );
            let mut toasted = false;
            while let Ok(s) = ev.recv::<Seen>().await {
                WEB_WAITING.store(true, std::sync::atomic::Ordering::Relaxed);
                let in_use = s.open || crate::ui::widgets::amb_playing() || crate::ui::widgets::focus_running();
                if reload_quietly(s.hidden, s.recent, in_use) {
                    // Unsaved changes are written as the page goes (platform::on_page_leave).
                    document::eval("location.reload();");
                    break;
                }
                if !toasted {
                    toasted = true;
                    let msg = app.t().web_updated;
                    app.notify_action(msg, crate::state::ToastAction::Reload, 20_000);
                }
            }
        });
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed(m: &serde_json::Value, key: &SigningKey) -> (Vec<u8>, Vec<u8>) {
        let json = serde_json::to_vec(m).unwrap();
        let sig = format::b64_encode(&key.sign(&json).to_bytes()).into_bytes();
        (json, sig)
    }

    fn manifest(version: &str, path: &str) -> serde_json::Value {
        serde_json::json!({
            "version": version,
            "notes": { "en": "Faster." },
            "macos": { "files": [ { "path": path, "sha256": "ab".repeat(32), "size": 5, "gz": 25, "exec": true } ] }
        })
    }

    #[test]
    fn version_is_cargos_unless_the_build_says() {
        assert!(format::parse_version(VERSION).is_some(), "{VERSION}");
        if option_env!("MONO_VERSION").is_none() {
            assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        }
    }

    #[test]
    fn manifests_are_trusted_only_when_signed_newer_and_sane() {
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let keys = [key.verifying_key().to_bytes()];
        // Newer and signed: taken.
        let (json, sig) = signed(&manifest("0.2.0", "Contents/MacOS/Mono"), &key);
        let m = check_manifest(&json, &sig, &keys, "0.1.0").unwrap().expect("an update");
        assert_eq!(m.version, "0.2.0");
        // The same or an older one (a replayed old manifest): up to date, never a step back.
        assert_eq!(check_manifest(&json, &sig, &keys, "0.2.0"), Ok(None));
        assert_eq!(check_manifest(&json, &sig, &keys, "0.3.0"), Ok(None));
        assert_eq!(check_manifest(&json, &sig, &keys, "0.2.0-beta.1").map(|m| m.is_some()), Ok(true));
        // A beta in the stable folder (published by mistake) isn't offered to stable copies.
        let (beta, beta_sig) = signed(&manifest("0.3.0-beta.1", "Contents/MacOS/Mono"), &key);
        assert_eq!(check_manifest(&beta, &beta_sig, &keys, "0.2.0"), Ok(None));
        assert_eq!(check_manifest(&beta, &beta_sig, &keys, "0.3.0-alpha.1").map(|m| m.is_some()), Ok(true));
        // A bad signature: refused before anything is read.
        let mut tampered = json.clone();
        let at = tampered.windows(5).position(|w| w == b"0.2.0").unwrap();
        tampered[at] = b'9';
        assert_eq!(check_manifest(&tampered, &sig, &keys, "0.1.0"), Err(Refused::Signature));
        let other = SigningKey::from_bytes(&[10u8; 32]);
        let (_, other_sig) = signed(&manifest("0.2.0", "Contents/MacOS/Mono"), &other);
        assert_eq!(check_manifest(&json, &other_sig, &keys, "0.1.0"), Err(Refused::Signature));
        assert_eq!(check_manifest(&json, b"", &keys, "0.1.0"), Err(Refused::Signature));
        assert_eq!(check_manifest(b"not json at all", &sig, &keys, "0.1.0"), Err(Refused::Signature));
        // Signed, but a path that leaves the bundle: refused all the same.
        for evil in ["../../Library/LaunchAgents/x.plist", "/etc/hosts", "Contents\\MacOS\\Mono", "Contents/./MacOS"] {
            let (json, sig) = signed(&manifest("0.2.0", evil), &key);
            assert!(matches!(check_manifest(&json, &sig, &keys, "0.1.0"), Err(Refused::Invalid(_))), "{evil}");
        }
        // Signed garbage.
        let junk = br#"{"version": 5}"#.to_vec();
        let junk_sig = format::b64_encode(&key.sign(&junk).to_bytes()).into_bytes();
        assert!(matches!(check_manifest(&junk, &junk_sig, &keys, "0.1.0"), Err(Refused::Invalid(_))));
    }

    #[test]
    fn the_web_app_reloads_only_when_nothing_is_lost() {
        assert!(reload_quietly(true, true, false), "hidden");
        assert!(reload_quietly(false, false, false), "idle");
        assert!(!reload_quietly(false, true, false), "typing: the toast instead");
        assert!(!reload_quietly(true, false, true), "an editor is open, a focus sound plays");
        assert!(!reload_quietly(false, false, true), "a quiet focus session");
    }
}
