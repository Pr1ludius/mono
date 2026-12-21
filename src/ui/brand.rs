//! Round 44 — the app icon on Mono's own pages (About, the first-run welcome, What's new):
//! the real artwork, assets/icon/mark.svg (drawn by assets/icon/make_icon.py from the same
//! geometry as the Dock icon), instead of the CSS imitation of the old icon. One look in light
//! and dark, like the Dock icon (white paper on a black tile).
use dioxus::prelude::*;

/// The flat icon artwork (an `<svg>` that fills its box).
pub const MARK_SVG: &str = include_str!("../../assets/icon/mark.svg");

/// The icon in a `.brand-mark` box; `size` is an extra class giving its size ("big", "wn-mark").
/// Round 45 — every copy has gradient ids of its own: `url(#bm-p)` finds the page's first element
/// of that id, and when that copy was hidden (display: none: the first run's header on a phone)
/// the other copies lost their fills and showed an empty tile.
#[component]
pub fn BrandMark(size: &'static str) -> Element {
    let svg = use_hook(|| {
        thread_local!(static N: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        let n = N.with(|c| {
            c.set(c.get() + 1);
            c.get()
        });
        own_ids(n)
    });
    rsx! {
        div { class: "brand-mark {size}", role: "img", "aria-label": "Mono", dangerous_inner_html: svg }
    }
}

/// The artwork with its ids (`bm-…`) made `bm{n}-…`.
fn own_ids(n: u32) -> String {
    MARK_SVG.replace("\"bm-", &format!("\"bm{n}-")).replace("#bm-", &format!("#bm{n}-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_is_one_self_contained_svg() {
        assert!(MARK_SVG.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1024 1024\""));
        assert_eq!(MARK_SVG.trim_end().matches("</svg>").count(), 1);
        // Nothing fetched: no external references, no scripts.
        assert!(!MARK_SVG.contains("href") && !MARK_SVG.contains("<script"));
    }

    /// Round 45 — a copy's ids are its own, and every reference points at one of them.
    #[test]
    fn copies_have_their_own_ids() {
        let s = own_ids(7);
        assert!(!s.contains("\"bm-") && !s.contains("#bm-"));
        for id in ["bm7-g", "bm7-p", "bm7-h", "bm7-f", "bm7-a"] {
            assert!(s.contains(&format!("id=\"{id}\"")), "{id}");
            assert!(s.contains(&format!("url(#{id})")), "{id}");
        }
    }
}
