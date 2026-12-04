//! Where Mono lives on the web. Replace the placeholders once the site is published
//! (see site/README.md): the desktop app uses these for share links and the legal pages,
//! and once the update server is set up (docs/RELEASING.md): `UPDATES` and `UPDATE_KEYS`.

/// The public website (one-pager + legal pages). Placeholder until published.
pub const SITE: &str = "https://monocalendar.app";
/// Source code repository. Placeholder until published.
pub const REPO: &str = "https://github.com/pr1ludius/mono";
/// The sync relay (relay/README.md): keeps only encrypted calendars. Placeholder until
/// deployed — until then sync needs a server address typed in Settings → Data.
pub const SYNC_RELAY: &str = "https://sync.monocalendar.app";
/// Round 44 — Mono's connector for Claude (connect/): people add `{CONNECT}/mcp` to Claude.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const CONNECT: &str = "https://connect.monocalendar.app";
/// Claude's own page of connectors (Customize → Connectors; the desktop app may show it under
/// Plugins), where "Add custom connector" is: the connector's first step opens it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const CLAUDE_CONNECTORS: &str = "https://claude.ai/customize/connectors";
/// Where updates for the desktop apps are published (an unlisted address on Cloudflare R2,
/// see docs/RELEASING.md): `<UPDATES>/stable/latest.json`, `<UPDATES>/files/<sha256>.gz`.
/// https only. Placeholder until the bucket is set up — until then Settings → About says
/// updates aren't set up yet and Mono never asks the network.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const UPDATES: &str = "https://dl.monocalendar.app/mono-e93691";
/// The public keys an update must be signed with (base64, the line `mono-update keygen`
/// prints). Placeholder until the owner makes the real key; updates stay off while it is.
/// Two keys only while one replaces the other (docs/RELEASING.md, "Rotating the key").
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const UPDATE_KEYS: &[&str] = &["otQhDyKFdm+FwpIesc12mzmWvPT5OCD/lqdSnsWskiA="];

/// Round 18 — the author's Telegram handle (Settings → About: "Author & contact").
pub const AUTHOR_TELEGRAM: &str = "Pr1ludius";

/// The author's Telegram chat, opened in the system browser (Telegram takes it from there).
pub fn author_telegram_url() -> String {
    format!("https://t.me/{AUTHOR_TELEGRAM}")
}

/// Where the web app lives on the website (Round 41: `/web/`; it was `/app/`, which the site
/// now redirects here, the `#` part of a link and the data in this browser kept: same origin).
pub const WEB_PATH: &str = "/web/";

/// The public web app: `SITE/web/`.
pub fn web_app_url() -> String {
    format!("{}{WEB_PATH}", SITE.trim_end_matches('/'))
}

/// The web app that opens share links: this very page on the web, `SITE/web/` on desktop.
pub fn app_url() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(loc) = web_sys::window().map(|w| w.location()) {
            if let (Ok(origin), Ok(path)) = (loc.origin(), loc.pathname()) {
                return page_url(&origin, &path);
            }
        }
    }
    web_app_url()
}

/// This page's address for a link (the web): as it is, except the website's old `/app/` (an
/// old copy still open, or the installed app started there), which becomes `/web/`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn page_url(origin: &str, path: &str) -> String {
    if origin.trim_end_matches('/') == SITE.trim_end_matches('/') && (path == "/app" || path.starts_with("/app/")) {
        return web_app_url();
    }
    format!("{origin}{path}")
}

/// A page of the website ("terms", "privacy", "aup", "" for the home page).
pub fn site_page(page: &str) -> String {
    if page.is_empty() {
        format!("{SITE}/")
    } else {
        format!("{SITE}/{page}.html")
    }
}

/// Still the placeholder (website not published yet)?
pub fn site_unset() -> bool {
    SITE.contains("example")
}

/// Still the placeholder (no sync relay deployed yet)?
pub fn relay_unset() -> bool {
    SYNC_RELAY.contains("YOUR-RELAY")
}

/// Still a placeholder (no update server, or no real key yet)? Then updates are off.
#[cfg(not(target_arch = "wasm32"))]
pub fn updates_unset() -> bool {
    UPDATES.contains("YOUR-UPDATES") || !UPDATE_KEYS.iter().any(|k| crate::update::format::decode_key(k).is_some())
}

/// Open a link in the system browser (desktop) or a new tab (web).
pub fn open(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target(url, "_blank");
        }
    }
    #[cfg(windows)]
    crate::win::open_url(url);
    #[cfg(all(not(target_arch = "wasm32"), not(windows)))]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_app_is_at_web() {
        assert_eq!(WEB_PATH, "/web/");
        assert_eq!(web_app_url(), format!("{SITE}/web/"));
        assert!(!web_app_url().contains("/app/"));
        assert!(web_app_url().starts_with("https://") && !web_app_url().contains("//web"));
        // On the desktop (no page of its own) share and pairing links go to the public web app.
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app_url(), web_app_url());
        // The web: this very page, wherever it is served; the site's old /app/ becomes /web/.
        assert_eq!(page_url(SITE, "/web/"), web_app_url());
        assert_eq!(page_url(SITE, "/app/"), web_app_url());
        assert_eq!(page_url(SITE, "/app/index.html"), web_app_url());
        assert_eq!(page_url("http://127.0.0.1:8292", "/app/"), "http://127.0.0.1:8292/app/");
        assert_eq!(page_url("http://127.0.0.1:8155", "/"), "http://127.0.0.1:8155/");
        assert_eq!(page_url("https://you.github.io", "/mono/web/"), "https://you.github.io/mono/web/");
        assert_eq!(page_url(SITE, "/apps/"), format!("{SITE}/apps/"));
    }
}
