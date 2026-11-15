//! Mono — a calm, monochrome calendar & to-do app written in Rust (Dioxus).
//!
//! Web:     ./build.sh            (cargo → wasm32 → wasm-bindgen → dist/)
//! Desktop: ./build-desktop.sh    (same UI in a native macOS window)

mod cal;
mod i18n;
mod ics;
mod model;
mod parse;
mod platform;
mod state;
mod ui;

#[cfg(not(feature = "desktop"))]
fn main() {
    dioxus::launch(ui::Root);
}

#[cfg(feature = "desktop")]
fn main() {
    use dioxus::desktop::tao::platform::macos::WindowBuilderExtMacOS;
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder};

    const CSS: &str = include_str!("../assets/style.css");
    let theme = platform::load()
        .map(|d| match d.settings.theme {
            model::Theme::Dark => "dark",
            model::Theme::Light => "light",
            model::Theme::System => "system",
        })
        .unwrap_or("dark");
    let head = format!(
        r#"<meta name="color-scheme" content="dark light"><style>{CSS}</style>
<script>document.documentElement.dataset.theme='{theme}';document.documentElement.classList.add('desktop');</script>"#
    );
    let window = WindowBuilder::new()
        .with_title("Mono")
        .with_inner_size(LogicalSize::new(1360.0, 860.0))
        .with_min_inner_size(LogicalSize::new(720.0, 520.0))
        .with_titlebar_transparent(true)
        .with_fullsize_content_view(true)
        .with_title_hidden(true);
    let cfg = Config::new()
        .with_window(window)
        .with_custom_head(head)
        .with_background_color((0, 0, 0, 255))
        .with_disable_context_menu(true)
        .with_menu(None);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(ui::Root);
}
