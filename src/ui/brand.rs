//! Round 44 — the app icon on Mono's own pages (About, the first-run welcome, What's new):
//! the real artwork, assets/icon/mark.svg (drawn by assets/icon/make_icon.py from the same
//! geometry as the Dock icon), instead of the CSS imitation of the old icon. One look in light
//! and dark, like the Dock icon (white paper on a black tile).
use dioxus::prelude::*;

/// The flat icon artwork (an `<svg>` that fills its box).
pub const MARK_SVG: &str = include_str!("../../assets/icon/mark.svg");

/// The icon in a `.brand-mark` box; `size` is an extra class giving its size ("big", "wn-mark").
#[component]
pub fn BrandMark(size: &'static str) -> Element {
    rsx! {
        div { class: "brand-mark {size}", role: "img", "aria-label": "Mono", dangerous_inner_html: MARK_SVG }
    }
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
}
