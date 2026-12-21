//! Round 45 — Settings → Appearance → App icon: Mono's own icon or one of five others (Black,
//! Light, Colour, New Year, Night), drawn by assets/icon/make_icon.py in the same geometry.
//!
//! Where the picked one shows: in the Dock and the app switcher on a Mac (and on the Dock while
//! Mono is quit, through its Dock tile plug-in), on Mono's windows and taskbar buttons on
//! Windows (`desktop::imp::app_icon`), and as the tab's icon on the web ([`use_tab_icon`]).
//! Finder, Launchpad and the Start menu keep Mono's own: the app is signed as it is.
use dioxus::prelude::*;

use crate::i18n::Tr;
use crate::model::AppIcon;
use crate::state::use_app;
use crate::ui::brand::BrandMark;
use crate::ui::settings::set_settings;

/// The flat drawing of each icon but Mono's own (that one is `brand::MARK_SVG`).
fn art(icon: AppIcon) -> &'static str {
    match icon {
        AppIcon::Mono => crate::ui::brand::MARK_SVG,
        AppIcon::Black => include_str!("../../assets/icon/alt/black.svg"),
        AppIcon::Light => include_str!("../../assets/icon/alt/light.svg"),
        AppIcon::Colour => include_str!("../../assets/icon/alt/colour.svg"),
        AppIcon::NewYear => include_str!("../../assets/icon/alt/newyear.svg"),
        AppIcon::Night => include_str!("../../assets/icon/alt/night.svg"),
    }
}

/// An icon's name in the user's language.
pub fn name(t: &Tr, icon: AppIcon) -> &'static str {
    match icon {
        AppIcon::Mono => "Mono",
        AppIcon::Black => t.icon_black,
        AppIcon::Light => t.icon_light,
        AppIcon::Colour => t.icon_colour,
        AppIcon::NewYear => t.icon_newyear,
        AppIcon::Night => t.icon_night,
    }
}

/// Is there anywhere to show a picked icon? The apps, and the web on a computer (a tab);
/// not a phone or a tablet, whose home screen keeps the icon it was added with.
pub fn offered() -> bool {
    cfg!(feature = "desktop") || !crate::platform::touch_only()
}

/// Where the picked icon shows, said under the choice.
fn where_it_shows(t: &Tr) -> &'static str {
    if cfg!(all(feature = "desktop", target_os = "macos")) {
        t.app_icon_mac
    } else if cfg!(all(feature = "desktop", windows)) {
        t.app_icon_win
    } else {
        t.app_icon_web
    }
}

/// The drawing of `icon` with its ids made its own (`ai-…` → `ai{n}-…`): two copies on one page
/// would otherwise share their gradients (see `brand::BrandMark`).
fn own_ids(icon: AppIcon, n: u32) -> String {
    art(icon).replace("\"ai-", &format!("\"ai{n}-")).replace("#ai-", &format!("#ai{n}-"))
}

/// One icon, drawn flat in a `.brand-mark` box; `size` is its extra class (default "ai-pic").
#[component]
pub fn AppIconPic(icon: AppIcon, #[props(default = "ai-pic")] size: &'static str) -> Element {
    // (This copy's number, for its ids; the drawing follows `icon` when it changes.)
    let n = use_hook(|| {
        thread_local!(static N: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        N.with(|c| {
            c.set(c.get() + 1);
            c.get()
        })
    });
    if icon == AppIcon::Mono {
        return rsx! { BrandMark { size } };
    }
    rsx! {
        div { class: "brand-mark {size}", "aria-hidden": "true", dangerous_inner_html: own_ids(icon, n) }
    }
}

/// The icons to pick from, each with its name (Settings, and the first run's "Make it yours").
#[component]
pub fn AppIconPicker() -> Element {
    let app = use_app();
    let t = app.t();
    let cur = app.data.read().settings.app_icon;
    rsx! {
        // (A container of its own: six in a row, or two rows of three where that is narrow.)
        div { class: "ai-wrap",
            div { class: "ai-grid", role: "radiogroup", "aria-label": "{t.app_icon}",
                for icon in AppIcon::ALL {
                    button {
                        key: "{icon.key()}",
                        class: if icon == cur { "ai-tile on" } else { "ai-tile" },
                        role: "radio",
                        "aria-checked": if icon == cur { "true" } else { "false" },
                        onclick: move |_| set_settings(app, move |s| s.app_icon = icon),
                        AppIconPic { icon }
                        span { class: "ai-name", "{name(&t, icon)}" }
                    }
                }
            }
        }
    }
}

/// Settings → Appearance → App icon.
#[component]
pub fn AppIconSection() -> Element {
    let app = use_app();
    let t = app.t();
    if !offered() {
        return rsx! {};
    }
    rsx! {
        div { class: "set-section-title", "{t.app_icon}" }
        div { class: "set-card pad", "data-sid": "app_icon",
            AppIconPicker {}
            div { class: "theme-hint", "{where_it_shows(&t)}" }
        }
    }
}

/// The web: the tab's icon follows the pick (index.html's own favicon for Mono's). Hooks only.
#[allow(dead_code)]
pub fn use_tab_icon(app: crate::state::App) {
    let icon = use_memo(move || app.data.read().settings.app_icon);
    use_effect(move || {
        let icon = icon();
        // Mono's own is the favicon index.html came with (kept aside the first time).
        let href = match icon {
            AppIcon::Mono => String::new(),
            _ => data_uri(art(icon)),
        };
        // Every icon link (a PNG and an SVG one): the picked one's drawing, typed as SVG, or
        // each link's own address and type back.
        let js = format!(
            "const h = {href:?}; for (const l of document.querySelectorAll('link[rel=\"icon\"]')) {{ if (!('mono' in l.dataset)) {{ l.dataset.mono = l.getAttribute('href') || ''; l.dataset.monoType = l.getAttribute('type') || ''; }} if (h) {{ l.setAttribute('type', 'image/svg+xml'); l.setAttribute('href', h); }} else {{ l.setAttribute('href', l.dataset.mono); if (l.dataset.monoType) l.setAttribute('type', l.dataset.monoType); else l.removeAttribute('type'); }} }}"
        );
        document::eval(&js);
    });
}

/// An SVG as a `data:` address (the characters a URL can't carry as they are, escaped).
fn data_uri(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml,");
    for c in svg.trim().chars() {
        match c {
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '"' => out.push('\''),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon has a drawing that is one self-contained SVG with ids of its own.
    #[test]
    fn every_icon_has_its_drawing() {
        for icon in AppIcon::ALL {
            let s = art(icon);
            assert!(s.trim_start().starts_with("<svg"), "{icon:?}");
            assert_eq!(s.trim_end().matches("</svg>").count(), 1, "{icon:?}");
            assert!(!s.contains("href") && !s.contains("<script"), "{icon:?}");
            if let Some(f) = icon.file() {
                // make_icon.py names the ids after the icon; a copy makes them its own.
                assert!(s.contains(&format!("id=\"ai-{f}-")), "{icon:?}");
                let own = own_ids(icon, 3);
                assert!(!own.contains("\"ai-") && !own.contains("#ai-") && own.contains(&format!("url(#ai3-{f}-")), "{icon:?}");
            }
        }
    }

    /// Windows: build.rs embeds each icon under the id `AppIcon::resource` names, and each
    /// .ico holds every size Windows asks for (as Mono's own, src/win.rs).
    #[test]
    fn windows_gets_every_icon() {
        let build = include_str!("../../build.rs");
        assert_eq!(AppIcon::Mono.resource(), 32512);
        let icos: [(&str, &[u8]); 5] = [
            ("black", include_bytes!("../../assets/icon/alt/black.ico")),
            ("light", include_bytes!("../../assets/icon/alt/light.ico")),
            ("colour", include_bytes!("../../assets/icon/alt/colour.ico")),
            ("newyear", include_bytes!("../../assets/icon/alt/newyear.ico")),
            ("night", include_bytes!("../../assets/icon/alt/night.ico")),
        ];
        for icon in AppIcon::ALL {
            let Some(f) = icon.file() else { continue };
            assert!(build.contains(&format!("({}, \"{f}\")", icon.resource())), "{icon:?}");
            let ico = icos.iter().find(|(n, _)| *n == f).unwrap().1;
            assert_eq!(&ico[..4], &[0, 0, 1, 0]);
            let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
            let sizes: Vec<u32> = (0..count).map(|i| if ico[6 + 16 * i] == 0 { 256 } else { u32::from(ico[6 + 16 * i]) }).collect();
            assert_eq!(sizes, vec![16, 20, 24, 32, 40, 48, 64, 128, 256], "{icon:?}");
        }
    }

    #[test]
    fn a_tab_icon_is_a_plain_data_address() {
        let u = data_uri(art(AppIcon::Night));
        assert!(u.starts_with("data:image/svg+xml,%3Csvg"));
        assert!(!u.contains('"') && !u.contains('#') && !u.contains('<') && !u.contains('\n'));
    }

    /// Saved by name; a name this Mono doesn't know (a newer one's) reads as Mono's own.
    #[test]
    fn the_pick_is_saved_by_name() {
        assert_eq!(serde_json::to_string(&AppIcon::NewYear).unwrap(), "\"newyear\"");
        for icon in AppIcon::ALL {
            let back: AppIcon = serde_json::from_str(&format!("\"{}\"", icon.key())).unwrap();
            assert_eq!(back, icon);
        }
        assert_eq!(serde_json::from_str::<AppIcon>("\"aurora\"").unwrap(), AppIcon::Mono);
        let s = crate::model::Settings::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("app_icon"), "Mono's own isn't written");
    }
}
