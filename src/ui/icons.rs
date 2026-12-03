//! Thin-stroke icons in the spirit of SF Symbols.

use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub enum I {
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Plus,
    Minus,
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
    Pencil,
    Bell,
    Flag,
    Eye,
    EyeOff,
    Widget,
    Info,
    Globe,
    Speaker,
    Palette,
    Printer,
    Link,
    Refresh,
    /// A laptop and a phone (sync between devices).
    Devices,
    /// A phone (Send to phone).
    Phone,
    // category glyphs
    Briefcase,
    Home,
    Target,
    Heart,
    People,
    Sparkle,
    Book,
    Cap,
    Plane,
    Music,
    Code,
    Cart,
    Leaf,
    Star,
    Coffee,
    Ball,
    /// Round 15 — a calendar page with a clock (Find free time).
    FreeTime,
    /// A wand with sparkles (Settings → Effects).
    Wand,
    /// Round 15 — a card on a stack of cards (event templates).
    Stack,
    ChevronUp,
    // Round 15 — Settings → Effects options.
    /// A raindrop.
    Drop,
    /// A dial with a needle (quality / performance).
    Gauge,
    /// A mouse pointer.
    Cursor,
    /// A dot with waves spreading from it (a click's burst).
    Ripple,
    // Round 15 — focus suite (focus sounds, Now mode).
    /// A cloud with rain.
    Rain,
    /// Two waves.
    Waves,
    /// A fir tree.
    Tree,
    /// A flame.
    Flame,
    /// Bars of a noise wave.
    Noise,
    /// A cloud with a lightning bolt (thunderstorm).
    Storm,
    /// Water running over stones (a stream).
    Stream,
    /// Headphones (focus sound).
    Headphones,
    /// A viewfinder round a dot (Now mode).
    NowMode,
    /// Round 18 — a paper plane (write to the author, Settings → About).
    Send,
    // Round 44 — snow.
    Snowflake,
    Wind,
}


/// The glyph of a calendar icon choice.
pub fn cal_icon(c: crate::model::CalIcon) -> I {
    use crate::model::CalIcon::*;
    match c {
        Briefcase => I::Briefcase,
        Home => I::Home,
        Target => I::Target,
        Heart => I::Heart,
        People => I::People,
        Sparkle => I::Sparkle,
        Book => I::Book,
        Cap => I::Cap,
        Plane => I::Plane,
        Music => I::Music,
        Code => I::Code,
        Cart => I::Cart,
        Leaf => I::Leaf,
        Star => I::Star,
        Coffee => I::Coffee,
        Ball => I::Ball,
    }
}

#[component]
pub fn Icon(i: I, #[props(default = 16.0)] size: f64) -> Element {
    let path = match i {
        I::ChevronLeft => rsx! { path { d: "M15 5l-7 7 7 7" } },
        I::ChevronRight => rsx! { path { d: "M9 5l7 7-7 7" } },
        I::ChevronDown => rsx! { path { d: "M6 9l6 6 6-6" } },
        I::Plus => rsx! { path { d: "M12 5v14M5 12h14" } },
        I::Minus => rsx! { path { d: "M5 12h14" } },
        I::Search => rsx! { circle { cx: "11", cy: "11", r: "6.5" } path { d: "M16 16l4.5 4.5" } },
        // A cog with eight square teeth (the old rays read as "brightness").
        I::Gear => rsx! {
            path { d: "M10.27 4.80 L10.50 2.52 L13.50 2.52 L13.73 4.80 L15.87 5.69 L17.64 4.23 L19.77 6.36 L18.31 8.13 L19.20 10.27 L21.48 10.50 L21.48 13.50 L19.20 13.73 L18.31 15.87 L19.77 17.64 L17.64 19.77 L15.87 18.31 L13.73 19.20 L13.50 21.48 L10.50 21.48 L10.27 19.20 L8.13 18.31 L6.36 19.77 L4.23 17.64 L5.69 15.87 L4.80 13.73 L2.52 13.50 L2.52 10.50 L4.80 10.27 L5.69 8.13 L4.23 6.36 L6.36 4.23 L8.13 5.69Z" }
            circle { cx: "12", cy: "12", r: "3.1" }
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
        I::Printer => rsx! { path { d: "M7 9V4h10v5M7 17H5a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-2" } path { d: "M7 14h10v6H7z" } },
        I::Link => rsx! { path { d: "M10 14a4.2 4.2 0 006 0l3-3a4.2 4.2 0 00-6-6l-1.3 1.3" } path { d: "M14 10a4.2 4.2 0 00-6 0l-3 3a4.2 4.2 0 006 6l1.3-1.3" } },
        I::Refresh => rsx! { path { d: "M19.5 12a7.5 7.5 0 11-2.4-5.5" } path { d: "M19.5 4v4.5H15" } },
        I::Devices => rsx! { rect { x: "2.5", y: "5", width: "13", height: "9.5", rx: "1.6" } path { d: "M1.5 18h15" } rect { x: "17.5", y: "8.5", width: "5", height: "11", rx: "1.4" } path { d: "M19.5 17h1" } },
        I::Phone => rsx! { rect { x: "6.5", y: "2.5", width: "11", height: "19", rx: "2.6" } path { d: "M10.5 18.5h3" } },
        I::Upload => rsx! { path { d: "M12 16V5M7 9.5l5-5 5 5M5 20h14" } },
        I::Sun => rsx! { circle { cx: "12", cy: "12", r: "4" } path { d: "M12 2.5v2M12 19.5v2M21.5 12h-2M4.5 12h-2M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4M18.7 18.7l-1.4-1.4M6.7 6.7L5.3 5.3" } },
        I::Moon => rsx! { path { d: "M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z" } },
        I::Circle => rsx! { circle { cx: "12", cy: "12", r: "8.5" } },
        I::Bolt => rsx! { path { d: "M13 2.5L5 13.5h6l-1 8 8-11h-6z" } },
        I::Pencil => rsx! { path { d: "M4 20l4.2-1 10.6-10.6a2.1 2.1 0 00-3-3L5.2 16 4 20z" } path { d: "M14.5 6.5l3 3" } },
        I::Bell => rsx! { path { d: "M6 16.5V11a6 6 0 0112 0v5.5l1.5 2h-15l1.5-2z" } path { d: "M10 20.5a2.2 2.2 0 004 0" } },
        I::Flag => rsx! { path { d: "M5.5 21V4M5.5 4.5h11l-2.2 4 2.2 4h-11" } },
        I::Eye => rsx! { path { d: "M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12z" } circle { cx: "12", cy: "12", r: "2.8" } },
        I::EyeOff => rsx! { path { d: "M4 4l16 16M9.9 6A9.8 9.8 0 0112 5.5c6 0 9.5 6.5 9.5 6.5a17 17 0 01-3 3.6M6.4 7.4A17 17 0 002.5 12s3.5 6.5 9.5 6.5a9.7 9.7 0 004.1-.9" } },
        I::Widget => rsx! { rect { x: "3.5", y: "3.5", width: "7.5", height: "7.5", rx: "2" } rect { x: "13", y: "3.5", width: "7.5", height: "7.5", rx: "2" } rect { x: "3.5", y: "13", width: "17", height: "7.5", rx: "2" } },
        I::Info => rsx! { circle { cx: "12", cy: "12", r: "8.5" } path { d: "M12 11v5.5M12 7.8v.2" } },
        I::Globe => rsx! { circle { cx: "12", cy: "12", r: "8.5" } path { d: "M3.5 12h17M12 3.5c2.5 2.6 3.6 5.4 3.6 8.5s-1.1 5.9-3.6 8.5c-2.5-2.6-3.6-5.4-3.6-8.5S9.5 6.1 12 3.5z" } },
        I::Speaker => rsx! { path { d: "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5H4z" } path { d: "M15.5 9a4.2 4.2 0 010 6M18 6.5a7.8 7.8 0 010 11" } },
        I::Palette => rsx! { path { d: "M12 3.5a8.5 8.5 0 000 17c1.2 0 1.8-.8 1.8-1.7 0-1.3-1-1.6-1-2.6 0-.9.7-1.5 1.7-1.5h2.2a3.8 3.8 0 003.8-3.9C20.5 6.9 16.7 3.5 12 3.5z" } circle { cx: "7.8", cy: "11", r: "1" } circle { cx: "10", cy: "7.3", r: "1" } circle { cx: "14.5", cy: "7.3", r: "1" } },
        I::Briefcase => rsx! { rect { x: "3", y: "7.5", width: "18", height: "12", rx: "2.6" } path { d: "M9 7.5V6a2 2 0 012-2h2a2 2 0 012 2v1.5M3 12.5h18M10.5 12.5v1.5h3v-1.5" } },
        I::Home => rsx! { path { d: "M4 10.5L12 4l8 6.5V19a1.5 1.5 0 01-1.5 1.5H15V15h-6v5.5H5.5A1.5 1.5 0 014 19z" } },
        I::Target => rsx! { circle { cx: "12", cy: "12", r: "8.5" } circle { cx: "12", cy: "12", r: "4.8" } circle { cx: "12", cy: "12", r: "1.3" } },
        I::Heart => rsx! { path { d: "M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0112 7a4.3 4.3 0 017.5 2.8C19.5 15.4 12 20 12 20z" } },
        I::People => rsx! { circle { cx: "9", cy: "8.5", r: "3.2" } path { d: "M3 19.5a6 6 0 0112 0M15.5 5.5a3.2 3.2 0 010 6.2M17.5 14a6 6 0 013.5 5.5" } },
        I::Sparkle => rsx! { path { d: "M12 3.5l1.9 5.2 5.1 1.9-5.1 1.9L12 17.7l-1.9-5.2L5 10.6l5.1-1.9z" } path { d: "M18.5 16v4M16.5 18h4" } },
        I::Book => rsx! { path { d: "M12 6.5c-1.8-1.4-4.4-2-7.5-2v13c3.1 0 5.7.6 7.5 2 1.8-1.4 4.4-2 7.5-2v-13c-3.1 0-5.7.6-7.5 2zM12 6.5v13" } },
        I::Cap => rsx! { path { d: "M2.5 9.5L12 5l9.5 4.5L12 14 2.5 9.5zM6.5 11.5v4c1.4 1.4 3.3 2 5.5 2s4.1-.6 5.5-2v-4M21.5 9.5v5" } },
        I::Plane => rsx! { path { d: "M10.5 13.5L4 11l1.5-1.5 7 .5 4.2-4.2a1.8 1.8 0 012.5 2.5L15 12.5l.5 7L14 21l-2.5-6.5-3 3V20l-1.5 1-1-3.5-3.5-1 1-1.5h2.5z" } },
        I::Music => rsx! { path { d: "M9 17.5V6l10-2v11.5" } circle { cx: "6.5", cy: "17.5", r: "2.5" } circle { cx: "16.5", cy: "15.5", r: "2.5" } },
        I::Code => rsx! { path { d: "M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5M13.5 5l-3 14" } },
        I::Cart => rsx! { path { d: "M3 4.5h2.5l2 10.5h10l2-7.5H6.5" } circle { cx: "9", cy: "19", r: "1.3" } circle { cx: "16.5", cy: "19", r: "1.3" } },
        I::Leaf => rsx! { path { d: "M5 19c0-8 5-13.5 14.5-14-.5 9.5-6 14.5-14 14zM5 19c3-4 6-6.5 9.5-8.5" } },
        I::Star => rsx! { path { d: "M12 4l2.4 5 5.4.7-4 3.7 1 5.4L12 16.2 7.2 18.8l1-5.4-4-3.7 5.4-.7z" } },
        I::Coffee => rsx! { path { d: "M4.5 9h11v5.5a4.5 4.5 0 01-4.5 4.5H9a4.5 4.5 0 01-4.5-4.5zM15.5 10.5h1.5a2.5 2.5 0 010 5h-1.5M8 3.5v2.5M11.5 3.5v2.5" } },
        I::Ball => rsx! { circle { cx: "12", cy: "12", r: "8.5" } path { d: "M12 3.5v17M3.5 12h17M6 6c3 3 3 9 0 12M18 6c-3 3-3 9 0 12" } },
        I::FreeTime => rsx! { path { d: "M20.5 11V8.5A3.5 3.5 0 0017 5H7a3.5 3.5 0 00-3.5 3.5V17A3.5 3.5 0 007 20.5h4M3.5 10h17M8 3v4M16 3v4" } circle { cx: "17.5", cy: "17.5", r: "4" } path { d: "M17.5 15.6v2l1.3 1" } },
        I::Stack => rsx! { rect { x: "3.5", y: "9", width: "17", height: "11.5", rx: "3" } path { d: "M6 5.75h12M8.5 2.75h7" } },
        I::ChevronUp => rsx! { path { d: "M6 15l6-6 6 6" } },
        I::Wand => rsx! { path { d: "M4 20L14.5 9.5M13 8l3 3" } path { d: "M17.5 2.5l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" } path { d: "M8 4v2.5M6.75 5.25h2.5M19.5 13.5v2.5M18.25 14.75h2.5" } },
        I::Drop => rsx! { path { d: "M12 3.5c-3.3 4.3-5.5 7.6-5.5 10.6a5.5 5.5 0 0011 0c0-3-2.2-6.3-5.5-10.6z" } path { d: "M9.6 14.6a2.6 2.6 0 002.1 2.3" } },
        I::Gauge => rsx! { path { d: "M4.8 18.5A8.5 8.5 0 1119.2 18.5" } path { d: "M12 14l3.6-4.4M12 6.6v1.4M6.9 8.9l1 1M17.1 8.9l-1 1" } circle { cx: "12", cy: "14", r: "1.4" } },
        I::Cursor => rsx! { path { d: "M6 3.5l12.5 7.4-5.4 1.4 3.3 6.2-2.4 1.3-3.3-6.2-4 3.9z" } },
        I::Ripple => rsx! { circle { cx: "12", cy: "12", r: "1.8" } path { d: "M8.3 8.3a5.2 5.2 0 000 7.4M15.7 8.3a5.2 5.2 0 010 7.4M5.2 5.2a9.6 9.6 0 000 13.6M18.8 5.2a9.6 9.6 0 010 13.6" } },
        // Round 15 — focus suite.
        I::Rain => rsx! { path { d: "M6.5 13.5h10a3.5 3.5 0 00.4-6.98A5 5 0 007.3 7.6a3 3 0 00-.8 5.9z" } path { d: "M8.8 16.5l-1.1 2.8M12.8 16.5l-1.1 2.8M16.8 16.5l-1.1 2.8" } },
        I::Waves => rsx! { path { d: "M3 9.5c1.5-1.2 3-1.2 4.5 0s3 1.2 4.5 0 3-1.2 4.5 0 3 1.2 4.5 0M3 15.5c1.5-1.2 3-1.2 4.5 0s3 1.2 4.5 0 3-1.2 4.5 0 3 1.2 4.5 0" } },
        I::Tree => rsx! { path { d: "M12 3l-5 7h3l-4 6h12l-4-6h3z" } path { d: "M12 16v4.5" } },
        I::Flame => rsx! { path { d: "M12 21c-3.6 0-6-2.4-6-5.6 0-3.4 2.6-5 3.6-8.4.4 1.8 1.4 2.8 2.4 3.4.4-2.8 1.8-5.2 4-6.9-.4 3 1.9 5 1.9 8.3 0 4.8-2.3 9.2-5.9 9.2z" } path { d: "M12 21c-1.5 0-2.6-1-2.6-2.5 0-1.6 1.3-2.4 2.1-3.9.9 1.2 3.1 2.2 3.1 4.1 0 1.3-1.1 2.3-2.6 2.3z" } },
        I::Noise => rsx! { path { d: "M4 10.5v3M7 8v8M10 5.5v13M13 9v6M16 6.5v11M19 9.5v5" } },
        I::Storm => rsx! { path { d: "M7 15.5H6.5a3 3 0 01-.4-5.97A5 5 0 0115.7 8.1a3.5 3.5 0 011.2 6.9" } path { d: "M12.8 12.5l-2.6 4h3l-2.4 4" } },
        I::Stream => rsx! { path { d: "M4 7c2.2 0 2.2-1.5 4.4-1.5S10.6 7 12.8 7s2.2-1.5 4.4-1.5S19.4 7 20 7M4 12c2.2 0 2.2-1.5 4.4-1.5s2.2 1.5 4.4 1.5 2.2-1.5 4.4-1.5S19.4 12 20 12" } path { d: "M5.5 18.5a2 1.5 0 004 0 2 1.5 0 00-4 0zM13 18a2.5 1.8 0 005 0 2.5 1.8 0 00-5 0z" } },
        I::Headphones => rsx! { path { d: "M4.5 15v-2.5a7.5 7.5 0 0115 0V15" } rect { x: "3.5", y: "14", width: "4", height: "6.5", rx: "1.8" } rect { x: "16.5", y: "14", width: "4", height: "6.5", rx: "1.8" } },
        I::NowMode => rsx! { path { d: "M4 8.5V6a2 2 0 012-2h2.5M15.5 4H18a2 2 0 012 2v2.5M20 15.5V18a2 2 0 01-2 2h-2.5M8.5 20H6a2 2 0 01-2-2v-2.5" } circle { cx: "12", cy: "12", r: "2.6" } },
        // Round 18 — a paper plane.
        // Round 44 — a six-armed snowflake, and wind as two curling lines.
        I::Snowflake => rsx! { path { d: "M12 3v18M4.2 7.5l15.6 9M4.2 16.5l15.6-9M9.8 4.8L12 6.6l2.2-1.8M9.8 19.2l2.2-1.8 2.2 1.8M4.6 10.3l2.7-1-.4-2.8M17.1 17.5l-.4-2.8 2.7-1M4.6 13.7l2.7 1-.4 2.8M17.1 6.5l-.4 2.8 2.7 1" } },
        I::Wind => rsx! { path { d: "M3.5 9h11a2.8 2.8 0 10-2.8-2.8M3.5 13.5h15a2.8 2.8 0 11-2.8 2.8M3.5 18h7" } },
        I::Send => rsx! { path { d: "M20.5 3.5L3.8 10.1c-.7.3-.7 1.3 0 1.6l6 2.5 2.5 6c.3.7 1.3.7 1.6 0z" } path { d: "M20.5 3.5l-10.7 10.7" } },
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

/// A small monochrome Moon showing one of the four main phases.
#[component]
pub fn MoonIcon(phase: crate::moon::Phase, #[props(default = 12.0)] size: f64) -> Element {
    use crate::moon::Phase;
    // The lit part (Northern Hemisphere view): right half at first quarter, left at last.
    let lit = match phase {
        Phase::New => None,
        Phase::Full => Some("M7 1.5a5.5 5.5 0 1 1 0 11a5.5 5.5 0 1 1 0-11z"),
        Phase::FirstQuarter => Some("M7 1.5a5.5 5.5 0 0 1 0 11z"),
        Phase::LastQuarter => Some("M7 1.5a5.5 5.5 0 0 0 0 11z"),
    };
    rsx! {
        svg { class: "moon-ic", width: "{size}", height: "{size}", view_box: "0 0 14 14", "aria-hidden": "true",
            circle { cx: "7", cy: "7", r: "5.5", fill: if phase == Phase::New { "currentColor" } else { "none" }, "fill-opacity": "0.18", stroke: "currentColor", "stroke-width": "1.1" }
            if let Some(d) = lit { path { d: "{d}", fill: "currentColor" } }
        }
    }
}

