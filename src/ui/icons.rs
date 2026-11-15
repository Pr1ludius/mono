//! Thin-stroke icons in the spirit of SF Symbols.

use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub enum I {
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Plus,
    Search,
    Gear,
    Sidebar,
    Check,
    Trash,
    Repeat,
    Clock,
    Pin,
    Close,
    Calendar,
    Copy,
    Note,
    Tag,
    Keyboard,
    Download,
    Upload,
    Sun,
    Moon,
    Circle,
    Bolt,
}

#[component]
pub fn Icon(i: I, #[props(default = 16.0)] size: f64) -> Element {
    let path = match i {
        I::ChevronLeft => rsx! { path { d: "M15 5l-7 7 7 7" } },
        I::ChevronRight => rsx! { path { d: "M9 5l7 7-7 7" } },
        I::ChevronDown => rsx! { path { d: "M6 9l6 6 6-6" } },
        I::Plus => rsx! { path { d: "M12 5v14M5 12h14" } },
        I::Search => rsx! { circle { cx: "11", cy: "11", r: "6.5" } path { d: "M16 16l4.5 4.5" } },
        I::Gear => rsx! {
            circle { cx: "12", cy: "12", r: "3" }
            path { d: "M12 2.8v2.4M12 18.8v2.4M21.2 12h-2.4M5.2 12H2.8M18.5 5.5l-1.7 1.7M7.2 16.8l-1.7 1.7M18.5 18.5l-1.7-1.7M7.2 7.2L5.5 5.5" }
        },
        I::Sidebar => rsx! { rect { x: "3", y: "4.5", width: "18", height: "15", rx: "3.5" } path { d: "M9 4.5v15" } },
        I::Check => rsx! { path { d: "M5 12.5l4.5 4.5L19 7.5" } },
        I::Trash => rsx! { path { d: "M4.5 7h15M10 3.5h4M6.5 7l.9 12a2 2 0 002 1.8h5.2a2 2 0 002-1.8l.9-12" } },
        I::Repeat => rsx! { path { d: "M17 2.5l3 3-3 3M4 11.5v-1a5 5 0 015-5h11M7 21.5l-3-3 3-3M20 12.5v1a5 5 0 01-5 5H4" } },
        I::Clock => rsx! { circle { cx: "12", cy: "12", r: "8.5" } path { d: "M12 7.5V12l3 2" } },
        I::Pin => rsx! { path { d: "M12 21s-6.5-5.6-6.5-11a6.5 6.5 0 0113 0c0 5.4-6.5 11-6.5 11z" } circle { cx: "12", cy: "10", r: "2.3" } },
        I::Close => rsx! { path { d: "M6.5 6.5l11 11M17.5 6.5l-11 11" } },
        I::Calendar => rsx! { rect { x: "3.5", y: "5", width: "17", height: "15.5", rx: "3.5" } path { d: "M3.5 10h17M8 3v4M16 3v4" } },
        I::Copy => rsx! { rect { x: "8.5", y: "8.5", width: "11.5", height: "11.5", rx: "2.5" } path { d: "M15.5 8.5V6a2.5 2.5 0 00-2.5-2.5H6A2.5 2.5 0 003.5 6v7A2.5 2.5 0 006 15.5h2.5" } },
        I::Note => rsx! { path { d: "M5 5.5h14M5 10.5h14M5 15.5h9" } },
        I::Tag => rsx! { path { d: "M3.5 12.3V4.5a1 1 0 011-1h7.8l8.2 8.2a1.5 1.5 0 010 2.1l-6.7 6.7a1.5 1.5 0 01-2.1 0z" } circle { cx: "8", cy: "8", r: "1.4" } },
        I::Keyboard => rsx! { rect { x: "2.5", y: "6", width: "19", height: "12", rx: "2.5" } path { d: "M6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M7.5 14h9" } },
        I::Download => rsx! { path { d: "M12 4v11M7 10.5l5 5 5-5M5 20h14" } },
        I::Upload => rsx! { path { d: "M12 16V5M7 9.5l5-5 5 5M5 20h14" } },
        I::Sun => rsx! { circle { cx: "12", cy: "12", r: "4" } path { d: "M12 2.5v2M12 19.5v2M21.5 12h-2M4.5 12h-2M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4M18.7 18.7l-1.4-1.4M6.7 6.7L5.3 5.3" } },
        I::Moon => rsx! { path { d: "M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z" } },
        I::Circle => rsx! { circle { cx: "12", cy: "12", r: "8.5" } },
        I::Bolt => rsx! { path { d: "M13 2.5L5 13.5h6l-1 8 8-11h-6z" } },
    };
    rsx! {
        svg {
            class: "icon",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.7",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            {path}
        }
    }
}
