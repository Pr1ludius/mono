//! Native desktop integration: the windows, the macOS menu bar, the "Today" widget window,
//! Dock re-open and in-process data sharing with the widget.
//! On the web every public function here is a no-op (or opens the web widget).
//!
//! macOS: hidden title bar with the traffic lights inside the sidebar, full menu bar.
//! Windows: no system title bar (Round 44: the toolbar is the title bar, with Mono's own
//! — ▢ ✕), no menu bar (every action is in the window), and the window hides to the system
//! tray on close when the tray icon is on.

use crate::state::App;

// ---------------------------------------------------------------------------
// Public API (all targets)
// ---------------------------------------------------------------------------

/// Called once per render from the main UI root. Hooks only.
pub fn use_desktop_integration(app: App) {
    #[cfg(feature = "desktop")]
    imp::use_main_integration(app);
    // Round 45 — the web: the tab's icon follows Settings → Appearance → App icon.
    #[cfg(not(feature = "desktop"))]
    crate::ui::app_icon::use_tab_icon(app);
}

/// Open (or bring to front) the compact "Today" widget.
/// Desktop: a small native window. Web: the `?widget` page in a popup.
/// Must be called from inside the Dioxus runtime (e.g. an event handler).
#[allow(dead_code)]
pub fn open_widget() {
    #[cfg(feature = "desktop")]
    imp::open_widget();
    #[cfg(all(target_arch = "wasm32", not(feature = "desktop")))]
    {
        dioxus::prelude::document::eval(
            "try{const w=window.open('./?widget','mono-today','popup=yes,width=340,height=470');if(w)w.focus();}catch(e){}",
        );
    }
}

/// Show the main calendar window (creating it if this process runs as `--widget` only).
#[allow(dead_code)]
pub fn open_main_app() {
    #[cfg(feature = "desktop")]
    imp::open_main_app();
}

/// Newest data published by the main window of this process, if newer than `since`.
#[cfg(feature = "desktop")]
pub fn shared_data(since: u64) -> Option<(u64, crate::model::Data)> {
    imp::shared_data(since)
}

#[cfg(feature = "desktop")]
pub use imp::{data_changed_or, main_config, use_widget_integration, widget_config};
#[cfg(all(feature = "desktop", windows))]
pub use imp::caption;

/// Round 17 — the menu item "Check for Updates…": in the Mono menu on a Mac, in the tray
/// icon's menu on Windows (both handled by `imp::handle_menu`).
#[cfg(feature = "desktop")]
pub const CHECK_UPDATES_ID: &str = "mono.updates.check";

// ---------------------------------------------------------------------------
// Desktop implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "desktop")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};
    use std::sync::Mutex;

    #[cfg(target_os = "macos")]
    use dioxus::desktop::muda::accelerator::{Accelerator, Code, Modifiers};
    use dioxus::desktop::muda::{CheckMenuItem, MenuEvent};
    #[cfg(target_os = "macos")]
    use dioxus::desktop::muda::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
    use dioxus::desktop::tao::event::Event;
    #[cfg(target_os = "macos")]
    use dioxus::desktop::tao::platform::macos::WindowBuilderExtMacOS;
    use dioxus::desktop::{
        use_muda_event_handler, use_wry_event_handler, window, Config, DesktopService, LogicalPosition, LogicalSize,
        WindowBuilder, WindowCloseBehaviour,
    };
    use dioxus::prelude::*;

    use crate::model::{Data, Theme, View};
    use crate::state::App;

    use super::CHECK_UPDATES_ID;

    const STYLE_CSS: &str = include_str!("../assets/style.css");
    const WIDGET_CSS: &str = include_str!("../assets/widget.css");

    const WIDGET_W: f64 = 320.0;
    const WIDGET_H: f64 = 440.0;

    // ---- window bookkeeping (main thread only) ----
    thread_local! {
        static MAIN: RefCell<Weak<DesktopService>> = RefCell::new(Weak::new());
        static WIDGET: RefCell<Weak<DesktopService>> = RefCell::new(Weak::new());
        static OPENING_MAIN: Cell<bool> = const { Cell::new(false) };
        static OPENING_WIDGET: Cell<bool> = const { Cell::new(false) };
        static FULL_SCREEN: Cell<bool> = const { Cell::new(false) };
        static MENU: RefCell<Option<MenuRefs>> = const { RefCell::new(None) };
    }

    #[cfg(target_os = "macos")]
    thread_local! {
        /// Window / Help submenus to register with NSApp once the menu bar is installed
        /// (AppKit then lists open windows and adds the Help search field).
        static NS_ROLES: RefCell<Vec<(Submenu, bool)>> = const { RefCell::new(Vec::new()) };
    }

    #[cfg(target_os = "macos")]
    fn register_ns_roles() {
        NS_ROLES.with(|r| {
            for (m, help) in r.borrow_mut().drain(..) {
                if help {
                    m.set_as_help_menu_for_nsapp();
                } else {
                    m.set_as_windows_menu_for_nsapp();
                }
            }
        });
    }

    /// Items whose state follows the app (view checkmarks, "N Days" label).
    #[derive(Clone)]
    struct MenuRefs {
        views: Vec<(View, CheckMenuItem)>,
        days: CheckMenuItem,
    }

    // ---- data shared with the widget window of the same process ----
    static SHARED: Mutex<Option<(u64, Data)>> = Mutex::new(None);

    fn publish(d: Data) {
        if let Ok(mut s) = SHARED.lock() {
            let gen = s.as_ref().map(|x| x.0).unwrap_or(0) + 1;
            *s = Some((gen, d));
        }
        // Wake the widget (it waits for this instead of polling).
        changed().notify_one();
    }

    fn changed() -> &'static tokio::sync::Notify {
        static N: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
        N.get_or_init(tokio::sync::Notify::new)
    }

    /// Resolves when the main window publishes new data, or after `ms` milliseconds.
    pub async fn data_changed_or(ms: u64) {
        let _ = tokio::time::timeout(std::time::Duration::from_millis(ms), changed().notified()).await;
    }

    pub fn shared_data(since: u64) -> Option<(u64, Data)> {
        let s = SHARED.lock().ok()?;
        match s.as_ref() {
            Some((gen, d)) if *gen != since => Some((*gen, d.clone())),
            _ => None,
        }
    }

    // ---- configs ----

    fn theme_attr() -> &'static str {
        crate::platform::load()
            .map(|d| match d.settings.theme_now() {
                Theme::Dark => "dark",
                Theme::Light => "light",
                Theme::System => "system",
            })
            .unwrap_or("system")
    }

    /// The system's own appearance is dark (for Auto before the page can ask it).
    fn system_is_dark() -> bool {
        #[cfg(target_os = "macos")]
        {
            app_icon::global_string("AppleInterfaceStyle").is_some_and(|s| s.eq_ignore_ascii_case("dark"))
        }
        #[cfg(windows)]
        {
            crate::win::apps_are_dark()
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            true
        }
    }

    fn palette() -> crate::model::Palette {
        crate::platform::load().map(|d| d.settings.palette).unwrap_or_default()
    }

    /// The page's <html> classes besides "desktop": "mac" (room for the traffic lights) or "windows".
    const OS_CLASS: &str = if cfg!(target_os = "macos") { "mac" } else { "windows" };

    /// Windows' web view (Chromium) has its own reload keys and a web Notification API that
    /// would ask for a second, separate permission. Mono shows real Windows notifications and
    /// must not reload itself, so both go before the app starts. (Ctrl+Alt is AltGr there,
    /// which types characters: AltGr+R is not a reload.)
    ///
    /// It also never notices that its window was hidden to the tray or minimized:
    /// `document.hidden` stays false, so the page would go on redrawing and syncing every
    /// minute. `__monoShown(bool)` lets Rust tell it ([`mirror_shown`]): `document.hidden` /
    /// `visibilityState` then follow the window and `visibilitychange` fires, as WKWebView
    /// does by itself on a Mac.
    #[cfg(windows)]
    const PLATFORM_JS: &str = r#"<script>try{Object.defineProperty(window,'Notification',{value:undefined,configurable:true});}catch(e){}
document.addEventListener('keydown',(e)=>{const k=(e.key||'').toLowerCase();if(k==='f5'||((e.ctrlKey||e.metaKey)&&!e.altKey&&k==='r')||k==='browserrefresh')e.preventDefault();},true);
(()=>{let off=false;try{const P=Document.prototype,H=Object.getOwnPropertyDescriptor(P,'hidden'),S=Object.getOwnPropertyDescriptor(P,'visibilityState');
Object.defineProperty(document,'hidden',{configurable:true,get:()=>off||H.get.call(document)});
Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>off?'hidden':S.get.call(document)});}catch(e){return;}
window.__monoShown=(v)=>{if(off===!v)return;off=!v;document.dispatchEvent(new Event('visibilitychange'));};})();</script>"#;
    #[cfg(not(windows))]
    const PLATFORM_JS: &str = "";

    fn head(extra_class: &str) -> String {
        let theme = theme_attr();
        let palette = palette().attr();
        // The user's own palettes, so the first frame already wears one (see palette_gen).
        let own_css = crate::palette_gen::all_css(&saved_settings().custom_palettes);
        // The text size (Settings → Appearance) from the first frame on.
        let ts = crate::platform::load().map(|d| d.settings.text_scale()).unwrap_or(1.0);
        // The main window shows the calendar's outline (as on the web) until the first frame.
        let boot = if extra_class.is_empty() {
            "<script>document.addEventListener('DOMContentLoaded',()=>{if(document.getElementById('boot'))return;const b=document.createElement('div');b.id='boot';b.setAttribute('aria-hidden','true');b.innerHTML='<div class=\"boot-sb\"></div><div class=\"boot-main\"><div class=\"boot-tb\"></div><div class=\"boot-stage\"></div></div>';document.body.prepend(b);});</script>"
        } else {
            ""
        };
        // The launch veil over the main window (Settings → Appearance → Launch animation, off
        // unless chosen; never in Battery saver or with reduced motion), released after the
        // first frame (ui/launch.rs).
        let launch_on = crate::platform::load().map(|d| d.settings.launch_anim && !d.settings.battery_saver).unwrap_or(false);
        let launch = if extra_class.is_empty() && launch_on {
            "<script>if(!(window.matchMedia&&matchMedia('(prefers-reduced-motion: reduce)').matches)){document.documentElement.classList.add('launching');document.addEventListener('DOMContentLoaded',()=>{if(document.getElementById('launch'))return;const l=document.createElement('div');l.id='launch';l.setAttribute('aria-hidden','true');l.innerHTML='<i></i>';document.body.appendChild(l);});}</script>"
        } else {
            ""
        };
        format!(
            r#"<meta name="color-scheme" content="dark light"><style>{STYLE_CSS}</style><style>{WIDGET_CSS}</style><style id="mono-pal">{own_css}</style>
<script>document.documentElement.dataset.theme='{theme}';document.documentElement.dataset.palette='{palette}';document.documentElement.style.setProperty('--ts','{ts}');document.documentElement.classList.add('desktop','{OS_CLASS}'{extra_class});</script>{PLATFORM_JS}{boot}{launch}"#
        )
    }

    fn bg() -> (u8, u8, u8, u8) {
        let dark = match theme_attr() {
            "light" => false,
            "dark" => true,
            _ => system_is_dark(),
        };
        let (r, g, b) = crate::palette_gen::frame_bg(&saved_settings(), dark);
        (r, g, b, 255)
    }

    /// The platform's look for a Mono window: on macOS the content runs under a hidden,
    /// transparent title bar. Round 44 — on Windows there is no system title bar at all (like
    /// Telegram): the toolbar is the title bar, with Mono's own — ▢ ✕ (`use_title_bar_win`);
    /// the window keeps its shadow and resize borders. (The theme still colours the system's
    /// own parts, such as the window menu of Alt+Space.)
    fn chrome(window: WindowBuilder) -> WindowBuilder {
        #[cfg(target_os = "macos")]
        {
            window.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true)
        }
        #[cfg(windows)]
        {
            use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
            window.with_theme(title_bar_theme(saved_settings().theme_now())).with_decorations(false).with_undecorated_shadow(true)
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            window.with_theme(title_bar_theme(saved_settings().theme_now()))
        }
    }

    fn saved_settings() -> crate::model::Settings {
        crate::platform::load().map(|d| d.settings).unwrap_or_default()
    }

    /// Dark or light title bar for Mono's theme (None: follow Windows).
    #[cfg(not(target_os = "macos"))]
    fn title_bar_theme(t: Theme) -> Option<dioxus::desktop::tao::window::Theme> {
        use dioxus::desktop::tao::window::Theme as T;
        match t {
            Theme::Dark => Some(T::Dark),
            Theme::Light => Some(T::Light),
            Theme::System => None,
        }
    }

    /// Closing the main window: on a Mac it only hides (the app keeps running, like
    /// Calendar.app; the Dock icon brings it back). On Windows it hides to the system tray
    /// while Mono has an icon there, and quits otherwise (nothing would bring it back).
    fn main_close_behaviour(tray: bool) -> WindowCloseBehaviour {
        if cfg!(target_os = "macos") || tray {
            WindowCloseBehaviour::WindowHides
        } else {
            WindowCloseBehaviour::WindowCloses
        }
    }

    /// The main calendar window (with the full menu bar on a Mac).
    pub fn main_config() -> Config {
        // Before the first window: Stage Manager reads the bundle's icon when Mono starts.
        #[cfg(target_os = "macos")]
        app_icon::prepare();
        let window = chrome(
            WindowBuilder::new()
                .with_title("Mono")
                .with_inner_size(LogicalSize::new(1360.0, 860.0))
                .with_min_inner_size(LogicalSize::new(720.0, 520.0))
                // Shown by `use_main_integration` once the page has its first content, so the
                // window never appears empty (with a fallback timer).
                .with_visible(false),
        );
        // Round 16 — an update test (update-test builds only) runs in a small window that
        // never takes the focus from the user's own work.
        // (Round 44: MONO_TEST_SIZE=<w>x<h> for a look at a wider layout.)
        let window = if crate::update::test_window() {
            let (w, h) = crate::update::service::test_size();
            window.with_inner_size(LogicalSize::new(w, h)).with_min_inner_size(LogicalSize::new(300.0, 200.0)).with_focused(false)
        } else {
            window
        };
        // The traffic lights are placed by `place_traffic_lights` (tao's own inset option is
        // not applied when the web view fills the window).
        let cfg = Config::new()
            .with_window(window)
            .with_custom_head(head(""))
            .with_background_color(bg())
            .with_disable_context_menu(true)
            .with_close_behaviour(main_close_behaviour(saved_settings().menu_bar))
            // A click on the menu bar item only opens its menu (dioxus would also raise every window).
            .with_tray_icon_show_window_on_click(false)
            // Round 19 — a Mac login item learns it was opened at login from the launch's Apple
            // event, readable only now (inside applicationDidFinishLaunching:), before the first
            // window is made (src/login_item.rs).
            .with_custom_event_handler(|ev, _| {
                if let dioxus::desktop::tao::event::Event::NewEvents(dioxus::desktop::tao::event::StartCause::Init) = ev {
                    crate::login_item::note_launch();
                    // Should an earlier version's custom icon still be in the Dock's mind,
                    // hand it the bundle's picture now (the earliest the app can).
                    #[cfg(target_os = "macos")]
                    app_icon::refresh();
                    // Round 45 — the picked icon, from the first moment.
                    choose_app_icon(saved_settings().app_icon);
                }
            });
        #[cfg(target_os = "macos")]
        let cfg = cfg.with_menu(main_menu());
        // Windows: a classic menu bar would sit above Mono's own toolbar; everything it would
        // hold is in the window already (and Ctrl shortcuts work in the page).
        #[cfg(not(target_os = "macos"))]
        let cfg = cfg.with_menu(None);
        cfg
    }

    /// The small "Today" window. `standalone` = this process runs with `--widget` only
    /// (then it brings its own small menu bar).
    pub fn widget_config(standalone: bool) -> Config {
        #[cfg(target_os = "macos")]
        app_icon::prepare();
        let mut window = chrome(
            WindowBuilder::new()
                .with_title("Mono Today")
                .with_inner_size(LogicalSize::new(WIDGET_W, WIDGET_H))
                .with_min_inner_size(LogicalSize::new(260.0, 300.0))
                .with_max_inner_size(LogicalSize::new(520.0, 900.0)),
        );
        if let Some(pos) = widget_position() {
            window = window.with_position(pos);
        }
        let cfg = Config::new()
            .with_window(window)
            .with_custom_head(head(",'widget-window'"))
            .with_background_color(bg())
            .with_disable_context_menu(true)
            .with_close_behaviour(WindowCloseBehaviour::WindowCloses)
            // Read from the launch config: a `--widget` process may open the main window later.
            .with_tray_icon_show_window_on_click(false);
        #[cfg(target_os = "macos")]
        if standalone {
            return cfg.with_menu(widget_menu());
        }
        #[cfg(not(target_os = "macos"))]
        let _ = standalone;
        // Mac: keep the app's menu bar (owned by the main window). Windows: no menu bar.
        cfg.with_menu(None)
    }

    /// Top-right corner of the main window's screen, like a Notification Center widget.
    fn widget_position() -> Option<LogicalPosition<f64>> {
        let main = MAIN.with(|m| m.borrow().upgrade())?;
        let mon = main.window.current_monitor()?;
        let scale = mon.scale_factor();
        let pos = mon.position().to_logical::<f64>(scale);
        let size = mon.size().to_logical::<f64>(scale);
        Some(LogicalPosition::new(pos.x + size.width - WIDGET_W - 24.0, pos.y + 44.0))
    }

    // ---- menus (macOS) ----

    #[cfg(target_os = "macos")]
    fn acc(mods: Modifiers, key: Code) -> Option<Accelerator> {
        Some(Accelerator::new(Some(mods), key))
    }
    #[cfg(target_os = "macos")]
    const CMD: Modifiers = Modifiers::SUPER;

    #[cfg(target_os = "macos")]
    fn item(id: &str, text: &str, a: Option<Accelerator>) -> MenuItem {
        MenuItem::with_id(id, text, true, a)
    }

    #[cfg(target_os = "macos")]
    fn about() -> PredefinedMenuItem {
        PredefinedMenuItem::about(
            Some("About Mono"),
            Some(AboutMetadata {
                name: Some("Mono".into()),
                version: Some(crate::update::VERSION.into()),
                comments: Some("A calm calendar & to-do app.".into()),
                ..Default::default()
            }),
        )
    }

    #[cfg(target_os = "macos")]
    fn main_menu() -> Menu {
        let menu = Menu::new();

        let app_menu = Submenu::new("Mono", true);
        let _ = app_menu.append_items(&[
            &about(),
            // Round 17 — as Mac apps have it, right after About (`ui::updates::check_and_tell`).
            &item(CHECK_UPDATES_ID, "Check for Updates…", None),
            &PredefinedMenuItem::separator(),
            &item("mono.settings", "Settings…", acc(CMD, Code::Comma)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Mono")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Mono")),
        ]);

        let file = Submenu::new("File", true);
        let _ = file.append_items(&[
            &item("mono.palette.new", "New Event…", acc(CMD, Code::KeyN)),
            &item("mono.calendar.new", "New Calendar", acc(CMD | Modifiers::SHIFT, Code::KeyN)),
            &PredefinedMenuItem::separator(),
            &item("mono.import", "Import…", acc(CMD, Code::KeyO)),
            &item("mono.subscribe", "Subscribe to Calendar…", None),
            &item("mono.export", "Export .ics…", None),
            &PredefinedMenuItem::separator(),
            &item("mono.print", "Print…", acc(CMD, Code::KeyP)),
        ]);

        let edit = Submenu::new("Edit", true);
        let _ = edit.append_items(&[
            &item("mono.undo", "Undo", acc(CMD, Code::KeyZ)),
            &item("mono.redo", "Redo", acc(CMD | Modifiers::SHIFT, Code::KeyZ)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ]);

        let days_n = crate::platform::load().map(|d| d.settings.days_count).unwrap_or(4);
        let views: Vec<(View, CheckMenuItem)> = [
            (View::Day, "mono.view.day", "Day".to_string(), Code::Digit1),
            (View::Days, "mono.view.days", format!("{days_n} Days"), Code::Digit2),
            (View::Week, "mono.view.week", "Week".to_string(), Code::Digit3),
            (View::Month, "mono.view.month", "Month".to_string(), Code::Digit4),
            (View::Year, "mono.view.year", "Year".to_string(), Code::Digit5),
        ]
        .into_iter()
        .map(|(v, id, label, key)| (v, CheckMenuItem::with_id(id, label, true, false, acc(CMD, key))))
        .collect();
        let view = Submenu::new("View", true);
        for (_, it) in &views {
            let _ = view.append(it);
        }
        let _ = view.append_items(&[
            &PredefinedMenuItem::separator(),
            &item("mono.today", "Today", acc(CMD, Code::KeyT)),
            &item("mono.palette", "Quick Add…", acc(CMD, Code::KeyK)),
            &PredefinedMenuItem::separator(),
            &item("mono.sidebar", "Toggle Sidebar", acc(CMD, Code::Backslash)),
            &item("mono.theme", "Toggle Light/Dark", acc(CMD | Modifiers::SHIFT, Code::KeyL)),
            &PredefinedMenuItem::separator(),
            &item("mono.text.bigger", "Bigger Text", acc(CMD, Code::Equal)),
            &item("mono.text.smaller", "Smaller Text", acc(CMD, Code::Minus)),
            &item("mono.text.reset", "Actual Text Size", acc(CMD, Code::Digit0)),
        ]);
        let days = views[1].1.clone();
        MENU.with(|m| *m.borrow_mut() = Some(MenuRefs { views, days }));

        let win = Submenu::new("Window", true);
        let _ = win.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(Some("Zoom")),
            &PredefinedMenuItem::separator(),
            &item("mono.widget", "Show Today Widget", acc(CMD | Modifiers::SHIFT, Code::KeyW)),
            &item("mono.main", "Calendar", acc(CMD, Code::Digit0)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::close_window(None),
            &PredefinedMenuItem::bring_all_to_front(None),
        ]);

        let help = Submenu::new("Help", true);
        let _ = help.append_items(&[&item("mono.help", "Keyboard Shortcuts", acc(CMD, Code::Slash))]);

        let _ = menu.append_items(&[&app_menu, &file, &edit, &view, &win, &help]);
        NS_ROLES.with(|r| *r.borrow_mut() = vec![(win, false), (help, true)]);
        menu
    }

    /// Small menu bar for a `--widget`-only process.
    #[cfg(target_os = "macos")]
    fn widget_menu() -> Menu {
        let menu = Menu::new();
        let app_menu = Submenu::new("Mono", true);
        let _ = app_menu.append_items(&[
            &about(),
            &PredefinedMenuItem::separator(),
            &item("mono.w.open", "Open Mono", acc(CMD, Code::KeyO)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Mono")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Mono")),
        ]);
        let edit = Submenu::new("Edit", true);
        let _ = edit.append_items(&[&PredefinedMenuItem::copy(None), &PredefinedMenuItem::select_all(None)]);
        let win = Submenu::new("Window", true);
        let _ = win.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::close_window(None),
        ]);
        let _ = menu.append_items(&[&app_menu, &edit, &win]);
        NS_ROLES.with(|r| *r.borrow_mut() = vec![(win, false)]);
        menu
    }

    // ---- windows ----

    fn alive(w: &'static std::thread::LocalKey<RefCell<Weak<DesktopService>>>) -> Option<Rc<DesktopService>> {
        w.with(|m| m.borrow().upgrade())
    }

    fn show(w: &DesktopService) {
        if w.window.is_minimized() {
            w.window.set_minimized(false);
        }
        w.window.set_visible(true);
        w.window.set_focus();
        #[cfg(windows)]
        mirror_shown(None);
    }

    #[cfg(windows)]
    thread_local! {
        /// What the main window's page was last told: is the window on screen?
        static MAIN_SHOWN: Cell<bool> = const { Cell::new(true) };
    }

    /// Windows: tell the main window's page whether the window is on screen, i.e. neither
    /// hidden to the tray nor minimized (see `PLATFORM_JS`). Everything that rests while
    /// Mono is hidden on a Mac then rests here too: the minute clock's redraws and sync
    /// polling (`ui::clock_tick`), the background drift (`html.idle`) and the audio device;
    /// and it all catches up when the window is back. `shown`: None = ask the window.
    #[cfg(windows)]
    fn mirror_shown(shown: Option<bool>) {
        let Some(w) = alive(&MAIN) else { return };
        let shown = shown.unwrap_or_else(|| w.window.is_visible() && !w.window.is_minimized());
        if MAIN_SHOWN.with(|s| s.replace(shown)) != shown {
            let _ = w.webview.evaluate_script(&format!("window.__monoShown&&window.__monoShown({shown});"));
        }
    }

    pub fn open_main_app() {
        if let Some(w) = alive(&MAIN) {
            show(&w);
            return;
        }
        if OPENING_MAIN.with(|o| o.replace(true)) {
            return;
        }
        let pending = window().new_window(VirtualDom::new(crate::ui::Root), main_config());
        spawn(async move {
            if let Ok(w) = pending.try_resolve().await {
                MAIN.with(|m| *m.borrow_mut() = Rc::downgrade(&w));
            }
            OPENING_MAIN.with(|o| o.set(false));
        });
    }

    pub fn open_widget() {
        if let Some(w) = alive(&WIDGET) {
            show(&w);
            return;
        }
        if OPENING_WIDGET.with(|o| o.replace(true)) {
            return;
        }
        let pending = window().new_window(VirtualDom::new(crate::widget::WidgetRoot), widget_config(false));
        spawn(async move {
            if let Ok(w) = pending.try_resolve().await {
                WIDGET.with(|m| *m.borrow_mut() = Rc::downgrade(&w));
            }
            OPENING_WIDGET.with(|o| o.set(false));
        });
    }

    /// Windows: Mono was started again (see `win::hand_off_to_running_copy`): show the
    /// calendar. Every window listens; whichever hears it first opens the main one.
    #[cfg(windows)]
    fn use_show_requests() {
        use_future(|| async {
            loop {
                crate::win::show_requested().notified().await;
                open_main_app();
            }
        });
    }

    /// Dock icon clicked: show the calendar if it isn't on screen.
    fn on_reopen() {
        let visible = alive(&MAIN).map(|w| w.window.is_visible()).unwrap_or(false);
        if !visible {
            open_main_app();
        }
    }

    // ---- Round 17 — Hide in Mission Control (macOS) ----
    //
    // The "transient" collection behaviour is what keeps a window out of Mission Control
    // (Apple: "The window floats in Spaces and hides in Mission Control"; Electron's
    // `setHiddenInMissionControl` sets the same bit). Mono stays in the Dock and in ⌘-Tab:
    // those belong to the app, not to its windows. A normal window gets "managed", ⌘` cycling
    // and full screen from its level without asking; with "transient" those are asked for
    // explicitly so they stay. In full screen the window has a Space of its own (Mission
    // Control shows it in the row of Spaces, not as a window): there it is left managed.
    // Seen on a test copy (macOS 27): the window stays on its own Space (it doesn't join the
    // others), keeps its place in Stage Manager's strip, and Mono keeps its Dock icon.

    /// NSWindowCollectionBehavior bits (AppKit's NSWindow.h).
    mod cb {
        pub const MANAGED: usize = 1 << 2;
        pub const TRANSIENT: usize = 1 << 3;
        pub const STATIONARY: usize = 1 << 4;
        pub const IN_CYCLE: usize = 1 << 5;
        pub const IGNORES_CYCLE: usize = 1 << 6;
        pub const FULL_SCREEN_PRIMARY: usize = 1 << 7;
        pub const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
        pub const FULL_SCREEN_NONE: usize = 1 << 9;
    }

    /// A window's collection behaviour, kept out of Mission Control (`hide`) or not; every
    /// other bit stays. `can_full_screen`: the calendar window, which keeps its full screen.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn mission_control_bits(current: usize, hide: bool, can_full_screen: bool) -> usize {
        if !hide {
            // Only undo what hiding did: managed again, as tao makes its windows.
            return if current & cb::TRANSIENT != 0 { (current & !cb::TRANSIENT) | cb::MANAGED } else { current };
        }
        let mut b = (current & !(cb::MANAGED | cb::STATIONARY)) | cb::TRANSIENT;
        if b & cb::IGNORES_CYCLE == 0 {
            b |= cb::IN_CYCLE;
        }
        if can_full_screen && b & (cb::FULL_SCREEN_AUXILIARY | cb::FULL_SCREEN_NONE) == 0 {
            b |= cb::FULL_SCREEN_PRIMARY;
        }
        b
    }

    #[cfg(target_os = "macos")]
    thread_local! {
        /// The "Hide in Mission Control" setting as the main window last applied it (None: not
        /// read yet, e.g. a `--widget`-only process).
        static MC_HIDDEN: Cell<Option<bool>> = const { Cell::new(None) };
    }

    #[cfg(target_os = "macos")]
    fn mission_control_hidden() -> bool {
        MC_HIDDEN.with(|c| {
            c.get().unwrap_or_else(|| {
                let h = saved_settings().hide_in_mission_control;
                c.set(Some(h));
                h
            })
        })
    }

    /// Keep window `w` out of Mission Control or let it back in (main thread; applies at once).
    /// `main`: the calendar window.
    #[cfg(target_os = "macos")]
    fn apply_mission_control(w: &dioxus::desktop::tao::window::Window, hide: bool, main: bool) {
        use dioxus::desktop::tao::platform::macos::WindowExtMacOS;
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
        let ptr = w.ns_window() as *const NSWindow;
        if ptr.is_null() {
            return;
        }
        // SAFETY: tao hands out the window's live NSWindow; this runs on the main thread.
        let win: &NSWindow = unsafe { &*ptr };
        let now = win.collectionBehavior().0;
        let want = mission_control_bits(now, hide && !is_full_screen(w), main);
        if want != now {
            win.setCollectionBehavior(NSWindowCollectionBehavior(want));
        }
        // A test copy notes what it did (update-test.log in its data folder).
        #[cfg(feature = "update-test")]
        crate::update::service::note(&format!(
            "mission control: {} window {now:#x} → {:#x}, on this Space: {}",
            if main { "main" } else { "widget" },
            win.collectionBehavior().0,
            win.isOnActiveSpace()
        ));
    }

    // ---- traffic lights ----

    /// Left edge of the close button and the vertical centre of the three buttons, in points
    /// from the window's top-left corner: inside the sidebar's glass, on one line with the
    /// "Mono" wordmark and the toolbar's centre (keep in sync with `html.mac .brand`).
    #[cfg(target_os = "macos")]
    const TL_X: f64 = 27.0;
    #[cfg(target_os = "macos")]
    const TL_CENTER_Y: f64 = 39.0;

    /// Place the close / minimise / zoom buttons. wry re-applies the inset every time the
    /// window is drawn, so they stay put through resizing, focus and zoom (no flicker).
    /// wry's `y` is "title bar height minus the button height"; derive it from the button's
    /// real frame so its centre lands on `TL_CENTER_Y`.
    #[cfg(target_os = "macos")]
    fn place_traffic_lights(w: &DesktopService) {
        use dioxus::desktop::tao::platform::macos::WindowExtMacOS;
        use dioxus::desktop::wry::WebViewExtMacOS;
        use objc2_app_kit::{NSWindow, NSWindowButton};
        let ptr = w.window.ns_window() as *const NSWindow;
        if ptr.is_null() {
            return;
        }
        // SAFETY: tao hands out the window's live NSWindow; this runs on the main thread and
        // only reads the close button's frame.
        let win: &NSWindow = unsafe { &*ptr };
        let Some(close) = win.standardWindowButton(NSWindowButton::CloseButton) else { return };
        let r = close.frame();
        let y = TL_CENTER_Y + r.origin.y - r.size.height / 2.0;
        let _ = w.webview.set_traffic_light_inset(LogicalPosition::new(TL_X, y));
    }

    /// Is the window in macOS full screen (title bar and its buttons hidden)?
    #[cfg(target_os = "macos")]
    fn is_full_screen(w: &dioxus::desktop::tao::window::Window) -> bool {
        use dioxus::desktop::tao::platform::macos::WindowExtMacOS;
        use objc2_app_kit::{NSWindow, NSWindowStyleMask};
        let ptr = w.ns_window() as *const NSWindow;
        // SAFETY: as above; reads the style mask only.
        !ptr.is_null() && unsafe { &*ptr }.styleMask().contains(NSWindowStyleMask::FullScreen)
    }

    // ---- motion at the display's rate ----

    /// Round 19 — UI motion follows the screen: 120 frames a second on a ProMotion display, not
    /// 60. WebKit keeps a page's rendering updates (requestAnimationFrame, and the frames of
    /// animations it paints) near 60 a second by default, on any screen: the feature flag
    /// Safari lists as "Prefer Page Rendering Updates near 60fps". Mono's web view turns it
    /// off, so the sidebar's slide, sheets and the delete dust run at the display's rate.
    /// Effects that pace themselves for energy keep their pace (effects.js: about 30 frames a
    /// second, the smoke at 15, Balanced / Saver slower; the backdrop's drift steps a few
    /// times a second): they count time, not frames. Private WebKit (`+[WKPreferences
    /// _features]`, `-_setEnabled:forFeature:`), used only when both are there and the
    /// feature is listed; otherwise WebKit's default stays. The preferences object is the
    /// live view's own, so the page picks the change up at once.
    #[cfg(target_os = "macos")]
    fn full_frame_rate(w: &DesktopService) {
        use dioxus::desktop::wry::WebViewExtMacOS;
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send, sel};
        use objc2_foundation::NSString;
        const FEATURE: &str = "PreferPageRenderingUpdatesNear60FPSEnabled";
        let wk = w.webview.webview();
        // SAFETY: main thread (a window's first render); every private selector is checked
        // with respondsToSelector: before it is sent, and only read-only calls besides the one
        // setter.
        unsafe {
            let cls = class!(WKPreferences);
            let listed: bool = msg_send![cls, respondsToSelector: sel!(_features)];
            let cfg: Option<Retained<AnyObject>> = msg_send![&*wk, configuration];
            let prefs: Option<Retained<AnyObject>> = match cfg {
                Some(c) => msg_send![&*c, preferences],
                None => None,
            };
            let Some(prefs) = prefs else { return };
            let settable: bool = msg_send![&*prefs, respondsToSelector: sel!(_setEnabled:forFeature:)];
            if !listed || !settable {
                return;
            }
            let features: Option<Retained<AnyObject>> = msg_send![cls, _features];
            let Some(features) = features else { return };
            let n: usize = msg_send![&*features, count];
            for i in 0..n {
                let f: Retained<AnyObject> = msg_send![&*features, objectAtIndex: i];
                let has_key: bool = msg_send![&*f, respondsToSelector: sel!(key)];
                if !has_key {
                    continue;
                }
                let key: Option<Retained<NSString>> = msg_send![&*f, key];
                if key.is_some_and(|k| k.to_string() == FEATURE) {
                    let _: () = msg_send![&*prefs, _setEnabled: false, forFeature: &*f];
                    return;
                }
            }
        }
    }

    // ---- the app icon ----
    //
    // Round 44: one icon for light and dark alike ("the Page", assets/icon/make_icon.py), drawn
    // by the system: on macOS 26+ from the Icon Composer icon in Assets.car, with the system's
    // icon styles. Mono no longer swaps icons. What is left on a Mac is cleaning up after the
    // versions that did (0.1.0-0.1.3): the custom icon they gave their own bundle.

    /// What sits on Mono.app as its custom icon (the "Icon\r" file that Finder's Get Info
    /// writes too), told apart by the marks earlier versions of Mono left on that file (macOS,
    /// `app_icon::bundle_icon`).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum CustomIcon {
        /// None: the bundle shows its own icon.
        Absent,
        /// The light icon Mono 0.1.1-0.1.3 put there while macOS was light.
        Light,
        /// Mono 0.1.0's dark one, put there while macOS was dark.
        OldDark,
        /// Someone else's (Finder → Get Info): never replaced or removed.
        Foreign,
    }

    impl CustomIcon {
        /// Did Mono put it there (an earlier version)?
        #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
        fn is_monos(self) -> bool {
            matches!(self, CustomIcon::Light | CustomIcon::OldDark)
        }
    }

    /// From what is on the "Icon\r" file. The light mark wins over the old dark one (Mono
    /// only ever set it on a light icon it had just written). `pending`: the file has no mark,
    /// but an earlier Mono's write of the light icon was cut short right where this file was
    /// made (`icon_write_covers`): the system wrote a new "Icon\r" file each time, without any
    /// mark, and Mono could only mark it afterwards. Such an icon is Mono's too.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn custom_icon_kind(present: bool, light_mark: bool, old_dark_mark: bool, pending: bool) -> CustomIcon {
        match (present, light_mark, old_dark_mark, pending) {
            (false, ..) => CustomIcon::Absent,
            (true, true, ..) => CustomIcon::Light,
            (true, false, true, _) => CustomIcon::OldDark,
            (true, false, false, true) => CustomIcon::Light,
            (true, false, false, false) => CustomIcon::Foreign,
        }
    }

    /// Did the write an earlier Mono announced at `started` (seconds since 1970, the value of
    /// the pending mark on Mono.app) make the "Icon\r" file born at `icon_born`? Only a file
    /// made within the minute after it: an icon someone gave Mono.app at any other time is
    /// theirs, also while a stale pending mark is still around. Unknown times: no.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn icon_write_covers(started: Option<u64>, icon_born: Option<u64>) -> bool {
        match (started, icon_born) {
            // Two seconds of slack for clocks with whole seconds.
            (Some(started), Some(born)) => born.saturating_add(2) >= started && born <= started.saturating_add(60),
            _ => false,
        }
    }

    /// What to do with Mono.app's custom icon.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum IconChange {
        Keep,
        /// Take the custom icon off: the bundle's own icon shows again.
        Remove,
    }

    /// Mono's own custom icon from an earlier version (light or 0.1.0's dark) comes off;
    /// none, or someone else's, stays as it is.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn custom_icon_change(on: CustomIcon) -> IconChange {
        if on.is_monos() {
            IconChange::Remove
        } else {
            IconChange::Keep
        }
    }

    /// What a double-click on the top of the window does on a Mac.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum TitleDoubleClick {
        Zoom,
        Minimize,
        Nothing,
    }

    /// From the system's preferences: `AppleActionOnDoubleClick` ("Maximize" or "Fill" →
    /// zoom, "Minimize", "None" → nothing; unset → zoom), else the older yes / no
    /// `AppleMiniaturizeOnDoubleClick`.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn title_double_click(action: Option<&str>, legacy_minimize: Option<&str>) -> TitleDoubleClick {
        match action.map(str::trim) {
            Some(a) if a.eq_ignore_ascii_case("minimize") => TitleDoubleClick::Minimize,
            Some(a) if a.eq_ignore_ascii_case("none") => TitleDoubleClick::Nothing,
            Some(a) if !a.is_empty() => TitleDoubleClick::Zoom,
            _ if legacy_minimize.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "yes" | "true")) => TitleDoubleClick::Minimize,
            _ => TitleDoubleClick::Zoom,
        }
    }

    /// macOS: when a Mono window comes to the front, finish the icon's one-time clean-up
    /// (`app_icon::refresh`; cheap, does nothing after the first time).
    fn adapt_app_icon(w: &DesktopService) {
        let _ = w;
        #[cfg(target_os = "macos")]
        app_icon::refresh();
        // Round 45 — Windows: the picked icon on this window and its taskbar button.
        #[cfg(windows)]
        win_icon::apply(w);
    }

    /// Round 45 — the icon picked in Settings → Appearance → App icon: on a Mac in the Dock and
    /// the app switcher (and, through the Dock tile plug-in, on the Dock while Mono is quit);
    /// on Windows on Mono's windows and their taskbar buttons. Cheap when nothing changed.
    fn choose_app_icon(icon: crate::model::AppIcon) {
        let _ = icon;
        #[cfg(target_os = "macos")]
        app_icon::choose(icon);
        #[cfg(windows)]
        win_icon::choose(icon);
    }

    /// Round 45 — Windows: the picked icon (Mono.exe's icon resource `AppIcon::resource`,
    /// build.rs) on each of Mono's windows, small for the window and big for its taskbar button
    /// and Alt+Tab. A window keeps the one it was made with until a different one is picked.
    #[cfg(windows)]
    mod win_icon {
        use std::cell::{Cell, RefCell};

        use dioxus::desktop::tao::dpi::PhysicalSize;
        use dioxus::desktop::tao::platform::windows::{IconExtWindows, WindowExtWindows};
        use dioxus::desktop::tao::window::{Icon, WindowId};
        use dioxus::desktop::DesktopService;

        use crate::model::AppIcon;

        thread_local! {
            static PICKED: Cell<AppIcon> = const { Cell::new(AppIcon::Mono) };
            /// The icon each window was given (a window not listed has Mono's own).
            static GIVEN: RefCell<Vec<(WindowId, AppIcon)>> = const { RefCell::new(Vec::new()) };
        }

        pub fn choose(icon: AppIcon) {
            if PICKED.with(|p| p.replace(icon)) == icon {
                return;
            }
            for w in [super::alive(&super::MAIN), super::alive(&super::WIDGET)].into_iter().flatten() {
                apply(&w);
            }
        }

        pub fn apply(w: &DesktopService) {
            let icon = PICKED.with(|p| p.get());
            let id = w.window.id();
            let had = GIVEN.with(|g| g.borrow().iter().find(|(i, _)| *i == id).map(|(_, x)| *x)).unwrap_or(AppIcon::Mono);
            if had == icon {
                return;
            }
            let sf = w.window.scale_factor();
            let px = |n: f64| {
                let p = (n * sf).round().max(n) as u32;
                Some(PhysicalSize::new(p, p))
            };
            if let Ok(small) = Icon::from_resource(icon.resource(), px(16.0)) {
                w.window.set_window_icon(Some(small));
            }
            if let Ok(big) = Icon::from_resource(icon.resource(), px(32.0)) {
                w.window.set_taskbar_icon(Some(big));
            }
            GIVEN.with(|g| {
                let mut g = g.borrow_mut();
                g.retain(|(i, _)| *i != id);
                g.push((id, icon));
            });
        }
    }

    /// macOS: the app icon. The bundle's icon is the Icon Composer icon in Assets.car
    /// (`CFBundleIconName`; macOS 26+ draws it in every icon style), with MonoDark.icns
    /// (`CFBundleIconFile`) for macOS 11-25: the same picture in light and dark mode, so Mono
    /// changes nothing for the system's look (see docs/RELEASING.md, "The app icon"). Round 45:
    /// an icon picked in Settings goes in the Dock (`choose`).
    ///
    /// Up to 0.1.3 Mono gave its bundle a light custom icon while macOS was light (0.1.0 a
    /// dark one while it was dark). `bundle_icon` takes such an icon off once, at the first
    /// start of this version; for that run the Dock may still hold it, so it gets
    /// MonoDark.icns explicitly (the same picture as the bundle's).
    #[cfg(target_os = "macos")]
    mod app_icon {
        use std::cell::Cell;

        use objc2::rc::{Allocated, Retained};
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send, MainThreadMarker};
        use objc2_foundation::{NSBundle, NSString};

        use crate::model::AppIcon;

        thread_local! {
            /// The Dock was handed MonoDark.icns this run.
            static DOCK_SET: Cell<bool> = const { Cell::new(false) };
            /// Round 45 — the icon picked in Settings (None until Mono has said).
            static PICKED: Cell<Option<AppIcon>> = const { Cell::new(None) };
        }

        /// Round 45 — where Mono tells its Dock tile plug-in which icon to draw while Mono is
        /// quit: this key in Mono's own preferences (app.mono.calendar), and this distributed
        /// notification when it changes. The same names in packaging/macos/dock-tile/MonoDockTile.m.
        pub(super) const DOCK_KEY: &str = "MonoAppIcon";
        pub(super) const DOCK_NOTE: &str = "app.mono.calendar.app-icon";

        /// A string from the global preferences (NSGlobalDomain), e.g. "Dark" (a yes / no
        /// value reads as "1" / "0").
        pub(super) fn global_string(key: &str) -> Option<String> {
            // SAFETY: plain NSUserDefaults calls; `stringForKey:` returns an NSString (also for
            // a number) or nil.
            unsafe {
                let defaults: Retained<AnyObject> = msg_send![class!(NSUserDefaults), standardUserDefaults];
                let value: Option<Retained<NSString>> = msg_send![&*defaults, stringForKey: &*NSString::from_str(key)];
                value.map(|s| s.to_string())
            }
        }

        /// `<name>.icns` from the app's Resources (None outside an app bundle). Any thread.
        fn icns_image(name: &str) -> Option<Retained<AnyObject>> {
            let path = NSBundle::mainBundle().pathForResource_ofType(Some(&NSString::from_str(name)), Some(&NSString::from_str("icns")))?;
            // SAFETY: NSImage's designated way to load a file; nil if it can't be read.
            unsafe {
                let image: Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
                msg_send![image, initWithContentsOfFile: &*path]
            }
        }

        /// Round 45 — a picked icon's picture, Resources/AppIcons/<name>.png (512 px, drawn by
        /// the system as the bundle's icon is: assets/icon/make_icon.py).
        fn picked_image(name: &str) -> Option<Retained<AnyObject>> {
            let dir = NSBundle::mainBundle().resourcePath()?.to_string();
            let path = NSString::from_str(&format!("{dir}/AppIcons/{name}.png"));
            // SAFETY: as in `icns_image`.
            unsafe {
                let image: Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
                msg_send![image, initWithContentsOfFile: &*path]
            }
        }

        /// Round 45 — show the picked icon in the Dock and the app switcher (main thread): its
        /// picture, or for Mono's own the bundle's (or MonoDark.icns while an earlier version's
        /// custom icon may still be in the Dock's mind, as `refresh` does). Does nothing when
        /// nothing changed. Then tells the Dock tile plug-in.
        pub fn choose(icon: AppIcon) {
            if MainThreadMarker::new().is_none() || PICKED.with(|p| p.replace(Some(icon))) == Some(icon) {
                return;
            }
            let image = match icon.file() {
                Some(name) => picked_image(name),
                None if bundle_icon::was_custom() => icns_image("MonoDark"),
                None => None,
            };
            // A test copy says what it did (there is no looking at the Dock from here).
            if crate::update::test_window() {
                eprintln!("app icon: {} ({})", icon.key(), if image.is_some() { "picture" } else { "the bundle's" });
            }
            // SAFETY: on the main thread (checked above), as AppKit requires; nil gives the
            // Dock the bundle's own icon back.
            unsafe {
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![&*app, setApplicationIconImage: image.as_deref()];
            }
            tell_dock(icon);
        }

        /// Round 45 — the Dock tile plug-in draws the picked icon on Mono's Dock tile while Mono is
        /// quit (packaging/macos/dock-tile): it reads `DOCK_KEY` from Mono's preferences and
        /// hears `DOCK_NOTE`. A test copy (its own data folder) leaves the user's Dock alone.
        fn tell_dock(icon: AppIcon) {
            if std::env::var_os("MONO_DATA_DIR").is_some_and(|d| !d.is_empty()) || crate::update::test_window() {
                return;
            }
            // SAFETY: plain NSUserDefaults and NSDistributedNotificationCenter calls with
            // NSString arguments (nil object and user info).
            unsafe {
                let defaults: Retained<AnyObject> = msg_send![class!(NSUserDefaults), standardUserDefaults];
                let key = NSString::from_str(DOCK_KEY);
                let saved: Option<Retained<NSString>> = msg_send![&*defaults, stringForKey: &*key];
                let want = (icon != AppIcon::Mono).then(|| icon.key());
                if saved.map(|s| s.to_string()).as_deref() == want {
                    return;
                }
                match want {
                    Some(v) => {
                        let _: () = msg_send![&*defaults, setObject: &*NSString::from_str(v), forKey: &*key];
                    }
                    None => {
                        let _: () = msg_send![&*defaults, removeObjectForKey: &*key];
                    }
                }
                let center: Retained<AnyObject> = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
                let none: Option<&AnyObject> = None;
                let _: () = msg_send![&*center, postNotificationName: &*NSString::from_str(DOCK_NOTE), object: none, userInfo: none, deliverImmediately: true];
            }
        }

        /// At launch, before the first window (Stage Manager reads the bundle's icon when Mono
        /// starts): take an earlier version's custom icon off. Idempotent.
        pub fn prepare() {
            bundle_icon::clean_up();
        }

        /// Make sure the Dock shows the bundle's icon (main thread only). Cheap; runs when a
        /// window comes to the front.
        pub fn refresh() {
            if MainThreadMarker::new().is_none() {
                return;
            }
            bundle_icon::clean_up();
            // (A picked icon of Round 45 is in the Dock already: `choose`.)
            let picked = PICKED.with(|p| p.get()).is_some_and(|i| i != AppIcon::Mono);
            if picked || !bundle_icon::was_custom() || DOCK_SET.with(|d| d.replace(true)) {
                return;
            }
            let Some(image) = icns_image("MonoDark") else { return };
            // SAFETY: on the main thread (checked above), as AppKit requires.
            unsafe {
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![&*app, setApplicationIconImage: &*image];
            }
        }

        /// When a window opens. (Until Round 44 this also followed the system's look.)
        pub fn follow_system() {
            refresh();
        }

        /// Mono.app's custom icon from an earlier version, taken off. Finder, Spotlight,
        /// Launchpad and Stage Manager's strip show a custom icon over the bundle's own, so a
        /// light one left from 0.1.1-0.1.3 would hide the new icon for ever. Written off the
        /// main thread, once per run, and only on a copy that may safely change: writable, not
        /// app-translocated, not quarantined (a custom icon changes the bundle outside its code
        /// signature). A custom icon that isn't Mono's own (Finder → Get Info) is left alone.
        ///
        /// Mono's own is known by the marks those versions left on the "Icon\r" file
        /// (`LIGHT_MARK`, 0.1.0's `OLD_DARK_MARK`), or, for a write of theirs that was cut
        /// short before the mark, by the announcement on Mono.app (`PENDING_MARK`). A stale
        /// announcement is taken off too.
        mod bundle_icon {
            use std::ffi::{c_char, c_int, c_void, CString};
            use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
            use std::time::UNIX_EPOCH;

            use objc2::msg_send;
            use objc2::rc::{autoreleasepool, Retained};
            use objc2::runtime::AnyObject;
            use objc2_foundation::{NSBundle, NSString};

            use super::super::{CustomIcon, IconChange};

            extern "C" {
                fn access(path: *const c_char, mode: c_int) -> c_int;
                fn getxattr(path: *const c_char, name: *const c_char, value: *mut c_void, size: usize, position: u32, options: c_int) -> isize;
                #[cfg(test)]
                fn setxattr(path: *const c_char, name: *const c_char, value: *const c_void, size: usize, position: u32, options: c_int) -> c_int;
                fn removexattr(path: *const c_char, name: *const c_char, options: c_int) -> c_int;
            }
            const F_OK: c_int = 0;
            const W_OK: c_int = 2;
            const XATTR_NOFOLLOW: c_int = 1;
            /// On the "Icon\r" file of the light custom icon Mono 0.1.1-0.1.3 put there.
            const LIGHT_MARK: &str = "app.mono.calendar.light-icon";
            /// Mono 0.1.0's mark, on the dark custom icon it gave its bundle in dark mode.
            const OLD_DARK_MARK: &str = "app.mono.calendar.dark-icon";
            /// On Mono.app itself, while one of those versions wrote the light icon: when the
            /// write began (seconds since 1970).
            const PENDING_MARK: &str = "app.mono.calendar.icon-pending";

            /// The clean-up has been started this run.
            static STARTED: AtomicBool = AtomicBool::new(false);
            /// A custom icon of Mono's own was on the bundle at this start.
            static WAS_CUSTOM: AtomicBool = AtomicBool::new(false);

            /// Did the bundle carry a custom icon of Mono's own at this start? Then the Dock
            /// may still show it for the running app.
            pub fn was_custom() -> bool {
                WAS_CUSTOM.load(Relaxed)
            }

            fn c_path(path: &str) -> Option<CString> {
                CString::new(path).ok()
            }

            fn has_xattr(path: &CString, name: &str) -> bool {
                let Some(name) = c_path(name) else { return false };
                // SAFETY: a size query (no buffer) with NUL-terminated strings.
                unsafe { getxattr(path.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0, 0, XATTR_NOFOLLOW) >= 0 }
            }

            /// An attribute holding a number as text (None: not there, or not a number).
            fn xattr_number(path: &CString, name: &str) -> Option<u64> {
                let name = c_path(name)?;
                let mut buf = [0u8; 24];
                // SAFETY: NUL-terminated strings and a buffer of the size given; a longer
                // value is an error (-1), not an overrun.
                let n = unsafe { getxattr(path.as_ptr(), name.as_ptr(), buf.as_mut_ptr().cast(), buf.len(), 0, XATTR_NOFOLLOW) };
                let text = buf.get(..usize::try_from(n).ok()?)?;
                std::str::from_utf8(text).ok()?.trim().parse().ok()
            }

            #[cfg(test)]
            fn set_xattr(path: &CString, name: &str, value: &str) -> bool {
                let Some(name) = c_path(name) else { return false };
                // SAFETY: NUL-terminated strings and a value of the length given.
                unsafe { setxattr(path.as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0, XATTR_NOFOLLOW) == 0 }
            }

            fn remove_xattr(path: &CString, name: &str) {
                if let Some(name) = c_path(name) {
                    // SAFETY: NUL-terminated strings. Not there: nothing happens.
                    unsafe { removexattr(path.as_ptr(), name.as_ptr(), XATTR_NOFOLLOW) };
                }
            }

            /// Where Finder keeps a folder's custom icon.
            fn icon_file(bundle: &str) -> String {
                format!("{bundle}/Icon\r")
            }

            /// Mono.app's path (None: not run from an app bundle).
            fn app_path() -> Option<String> {
                let path = NSBundle::mainBundle().bundlePath().to_string();
                path.ends_with(".app").then_some(path)
            }

            /// May this copy be changed? Only one that is writable, not run from a translocated
            /// (read-only) copy and not quarantined.
            fn may_change(bundle: &str) -> bool {
                if bundle.contains("/AppTranslocation/") {
                    return false;
                }
                let Some(c) = c_path(bundle) else { return false };
                // SAFETY: plain libc call with a NUL-terminated path.
                let writable = unsafe { access(c.as_ptr(), W_OK) } == 0;
                writable && !has_xattr(&c, "com.apple.quarantine")
            }

            /// The custom icon on the bundle: none, Mono's own (by its marks) or someone
            /// else's. Only reads, so it is safe on any copy.
            fn current(bundle: &str) -> CustomIcon {
                let file = icon_file(bundle);
                let (Some(icon), Some(app)) = (c_path(&file), c_path(bundle)) else { return CustomIcon::Absent };
                // SAFETY: plain libc call with a NUL-terminated path.
                if unsafe { access(icon.as_ptr(), F_OK) } != 0 {
                    return CustomIcon::Absent;
                }
                let (light, old) = (has_xattr(&icon, LIGHT_MARK), has_xattr(&icon, OLD_DARK_MARK));
                // A file without a mark: Mono's own if a write was cut short just there.
                let pending = !light && !old && {
                    let born = std::fs::symlink_metadata(&file).and_then(|m| m.created()).ok();
                    let born = born.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
                    super::super::icon_write_covers(xattr_number(&app, PENDING_MARK), born)
                };
                super::super::custom_icon_kind(true, light, old, pending)
            }

            /// Take an earlier version's custom icon off, once per run (in the background).
            pub fn clean_up() {
                if STARTED.swap(true, Relaxed) {
                    return;
                }
                let Some(bundle) = app_path() else { return };
                // Looked at on every copy, before asking whether Mono may write here: a copy
                // Mono may not change can still carry the icon, and the Dock must then be told
                // the bundle's picture explicitly.
                if current(&bundle).is_monos() {
                    WAS_CUSTOM.store(true, Relaxed);
                }
                if !may_change(&bundle) {
                    return;
                }
                let _ = std::thread::Builder::new().name("mono-bundle-icon".into()).spawn(move || write(&bundle));
            }

            /// Take Mono.app's custom icon off (NSWorkspace, nil image). False if that failed.
            fn remove_icon(bundle: &str) -> bool {
                autoreleasepool(|_| {
                    // SAFETY: NSWorkspace's documented call (nil image = remove the custom
                    // icon); it only writes files, so any thread will do.
                    unsafe {
                        let workspace: Retained<AnyObject> = msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
                        let ok: bool = msg_send![&*workspace, setIcon: None::<&AnyObject>, forFile: &*NSString::from_str(bundle), options: 0usize];
                        ok
                    }
                })
            }

            /// Only ever called for a copy that `may_change`.
            fn write(bundle: &str) {
                let Some(app) = c_path(bundle) else { return };
                if super::super::custom_icon_change(current(bundle)) == IconChange::Remove && !remove_icon(bundle) {
                    return;
                }
                remove_xattr(&app, PENDING_MARK);
            }

            /// On real files, in a folder that stands in for Mono.app. (Never the case that
            /// removes an icon: that goes through NSWorkspace.)
            #[cfg(test)]
            mod tests {
                use super::*;
                use std::time::SystemTime;

                fn fake_app(name: &str) -> String {
                    let dir = std::env::temp_dir().join(format!("mono-icon-{name}-{}-{:x}.app", std::process::id(), crate::platform::random_u64()));
                    std::fs::create_dir_all(&dir).unwrap();
                    dir.to_string_lossy().into_owned()
                }

                fn now() -> u64 {
                    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
                }

                #[test]
                fn custom_icon_on_disk_is_told_apart_by_its_marks() {
                    let app = fake_app("marks");
                    let (app_c, file) = (c_path(&app).unwrap(), icon_file(&app));
                    assert_eq!(current(&app), CustomIcon::Absent);
                    std::fs::write(&file, b"").unwrap();
                    let icon = c_path(&file).unwrap();
                    // No mark: someone else's.
                    assert_eq!(current(&app), CustomIcon::Foreign);
                    assert!(set_xattr(&icon, OLD_DARK_MARK, "1"));
                    assert_eq!(current(&app), CustomIcon::OldDark);
                    assert!(set_xattr(&icon, LIGHT_MARK, "1"));
                    assert_eq!(current(&app), CustomIcon::Light);
                    remove_xattr(&icon, OLD_DARK_MARK);
                    assert_eq!(current(&app), CustomIcon::Light);
                    // An unmarked file made right after an announced write: Mono's.
                    remove_xattr(&icon, LIGHT_MARK);
                    assert!(set_xattr(&app_c, PENDING_MARK, &now().to_string()));
                    assert_eq!(current(&app), CustomIcon::Light);
                    let _ = std::fs::remove_dir_all(&app);
                }

                #[test]
                fn stale_announcement_goes_and_someone_elses_icon_stays() {
                    // A stale announcement next to someone else's icon: only the announcement
                    // goes; their icon is neither marked nor removed.
                    let app = fake_app("stale");
                    let (app_c, file) = (c_path(&app).unwrap(), icon_file(&app));
                    std::fs::write(&file, b"theirs").unwrap();
                    let icon = c_path(&file).unwrap();
                    assert!(set_xattr(&app_c, PENDING_MARK, &(now() - 3600).to_string()));
                    write(&app);
                    assert!(!has_xattr(&app_c, PENDING_MARK));
                    assert!(!has_xattr(&icon, LIGHT_MARK));
                    assert_eq!(std::fs::read(&file).unwrap(), b"theirs");
                    assert_eq!(current(&app), CustomIcon::Foreign);
                    let _ = std::fs::remove_dir_all(&app);

                    // Cut short before any icon was written: nothing but the announcement.
                    let app = fake_app("early");
                    let app_c = c_path(&app).unwrap();
                    assert!(set_xattr(&app_c, PENDING_MARK, &now().to_string()));
                    write(&app);
                    assert!(!has_xattr(&app_c, PENDING_MARK));
                    assert_eq!(current(&app), CustomIcon::Absent);
                    let _ = std::fs::remove_dir_all(&app);
                }

                #[test]
                fn only_a_copy_that_may_change_is_cleaned_up() {
                    use std::os::unix::fs::PermissionsExt;
                    let app = fake_app("gate");
                    let app_c = c_path(&app).unwrap();
                    assert!(may_change(&app));
                    // Run from a translocated copy.
                    assert!(!may_change("/private/var/folders/aa/T/AppTranslocation/0000/d/Mono.app"));
                    // Read-only.
                    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
                    assert!(!may_change(&app));
                    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
                    assert!(may_change(&app));
                    // Quarantined (a download), also after it has been opened once.
                    assert!(set_xattr(&app_c, "com.apple.quarantine", "01c1;00000000;Safari;"));
                    assert!(!may_change(&app));
                    let _ = std::fs::remove_dir_all(&app);
                }
            }
        }
    }

    // ---- Round 44 — Windows: the window without the system's title bar ----

    #[cfg(windows)]
    #[derive(Clone, Copy, PartialEq)]
    enum TitleBarWin {
        Main,
        Widget,
    }

    /// The page's side of the title bar on Windows (the Mac's is in `use_main_integration`; here
    /// also what the system's title bar did):
    /// - a press on an empty part of the top (the strip above the panels, the toolbar's
    ///   background, the title) moves the window once the pointer moves: a press that doesn't
    ///   move stays a click, so a second one makes a double-click, which maximizes / restores.
    ///   (Moving at once on the press, as on a Mac, would swallow the double-click: Windows
    ///   keeps the button's release for itself while it moves a window.) Dragging to a screen
    ///   edge snaps as usual (the system moves the window);
    /// - the top edge resizes (the web view covers it; tao has the other edges, outside the
    ///   page). Not while maximized;
    /// - the widget moves on any press already (widget.rs): only the top edge here.
    #[cfg(windows)]
    const TITLE_BAR_WIN_JS: &str = r#"
const html = document.documentElement;
const WIDGET = html.classList.contains('widget-window');
const free = (e) => {
  const t = e.target; if (e.button !== 0 || !t || !t.closest) return false;
  if (t.closest('button,input,select,textarea,a,label,[role=button],[contenteditable],.segmented,.scope-wrap,.search-btn,.plus-wrap,.win-caps')) return false;
  return e.clientY < 12 || !!t.closest('.tb-title') || t.classList.contains('toolbar') || t.classList.contains('tb-left') || t.classList.contains('tb-center')
    || t.classList.contains('tb-right') || t.classList.contains('app');
};
const EDGE = 5, CORNER = 12;
const edge = (e) => {
  if (html.classList.contains('maximized') || e.clientY >= EDGE || e.clientY < 0) return '';
  return e.clientX < CORNER ? 'nw' : e.clientX >= innerWidth - CORNER ? 'ne' : 'n';
};
let shown = '';
const cursor = (k) => {
  if (k === shown) return;
  if (shown) html.classList.remove('rz-' + shown);
  if (k) html.classList.add('rz-' + k);
  shown = k;
};
let press = null;
addEventListener('mousemove', (e) => {
  if (press && (e.buttons & 1)) {
    if (Math.abs(e.screenX - press.x) + Math.abs(e.screenY - press.y) >= 3) { press = null; dioxus.send('drag'); }
    return;
  }
  press = null;
  cursor(e.buttons ? '' : edge(e));
}, true);
addEventListener('mousedown', (e) => {
  if (e.button !== 0) return;
  const k = edge(e);
  if (k) { e.preventDefault(); e.stopPropagation(); press = null; cursor(''); dioxus.send('resize:' + k); return; }
  if (WIDGET || !free(e)) return;
  if (e.detail === 2) { press = null; dioxus.send('zoom'); return; }
  press = { x: e.screenX, y: e.screenY };
}, true);
addEventListener('mouseup', () => { press = null; }, true);
document.addEventListener('mouseleave', () => cursor(''));
await new Promise(() => {});
"#;

    /// Windows: what the system's title bar did, done by the page (`TITLE_BAR_WIN_JS`), plus
    /// rounded corners (Windows 11) and `html.maximized` (no top edge to resize then; ▢ shows
    /// "restore", style.css "Round 44").
    #[cfg(windows)]
    fn use_title_bar_win(kind: TitleBarWin) {
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        let w = use_hook(|| {
            let w = window();
            crate::win::round_corners(w.window.hwnd());
            spawn(async move {
                let mut ev = document::eval(TITLE_BAR_WIN_JS);
                while let Ok(m) = ev.recv::<String>().await {
                    let w = window();
                    match m.as_str() {
                        "drag" => w.drag(),
                        "zoom" if kind == TitleBarWin::Main => w.window.set_maximized(!w.window.is_maximized()),
                        other => {
                            if let Some(e) = other.strip_prefix("resize:").and_then(crate::win::top_edge) {
                                use crate::win::TopEdge;
                                use dioxus::desktop::tao::window::ResizeDirection as R;
                                let _ = w.window.drag_resize_window(match e {
                                    TopEdge::Top => R::North,
                                    TopEdge::TopLeft => R::NorthWest,
                                    TopEdge::TopRight => R::NorthEast,
                                });
                            }
                        }
                    }
                }
            });
            w
        });
        let was = use_hook(|| Rc::new(Cell::new(false)));
        use_wry_event_handler(move |e, _| {
            if let Event::WindowEvent { window_id, event: dioxus::desktop::tao::event::WindowEvent::Resized(_), .. } = e {
                if w.window.id() == *window_id {
                    let max = w.window.is_maximized();
                    if was.replace(max) != max {
                        let _ = w.webview.evaluate_script(&format!("document.documentElement.classList.toggle('maximized', {max});"));
                    }
                }
            }
        });
    }

    /// Round 44 — the toolbar's — ▢ ✕ on Windows (ui/toolbar.rs `CaptionButtons`, and the
    /// widget's ✕). ✕ asks the window to close the way the system's ✕ does.
    #[cfg(windows)]
    pub fn caption(c: crate::platform::Caption) {
        use crate::platform::Caption;
        use dioxus::desktop::tao::platform::windows::WindowExtWindows;
        let w = window();
        match c {
            Caption::Minimize => w.window.set_minimized(true),
            Caption::Maximize => w.window.set_maximized(!w.window.is_maximized()),
            Caption::Close => crate::win::request_close(w.window.hwnd()),
        }
    }

    // ---- hooks ----

    /// Round 16 — an update test's window: shown small in the bottom-right corner of the
    /// screen, without the focus.
    fn test_corner(w: &DesktopService) {
        if let Some(mon) = w.window.current_monitor() {
            let scale = mon.scale_factor();
            let pos = mon.position().to_logical::<f64>(scale);
            let size = mon.size().to_logical::<f64>(scale);
            let (tw, th) = crate::update::service::test_size();
            w.window.set_outer_position(LogicalPosition::new(pos.x + size.width - tw - 12.0, pos.y + size.height - th - 100.0));
        }
        // Round 44 — Stage Manager keeps a window that opens without the focus in its strip,
        // where WebKit stops drawing it: a test window keeps drawing (for its snapshots).
        #[cfg(all(feature = "update-test", target_os = "macos"))]
        {
            use dioxus::desktop::wry::WebViewExtMacOS;
            use objc2::{msg_send, sel};
            let wk = w.webview.webview();
            // SAFETY: wry's live WKWebView, on the main thread; the (private) setter is only
            // called when WebKit has it.
            unsafe {
                let can: bool = msg_send![&*wk, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
                if can {
                    let _: () = msg_send![&*wk, _setWindowOcclusionDetectionEnabled: false];
                }
            }
        }
        w.window.set_visible(true);
    }

    pub fn use_main_integration(app: App) {
        // The first content is in the page: show the (hidden) window now — and in any case
        // after half a second.
        let shown = use_hook(|| Rc::new(Cell::new(false)));
        let s1 = shown.clone();
        use_effect(move || {
            if !s1.replace(true) {
                let w = window();
                if crate::update::test_window() {
                    test_corner(&w);
                    return;
                }
                // Round 17 — started in the background for an AI assistant (`Mono --mcp`): no
                // window, no focus; the Dock icon, the menu bar or starting Mono again shows it.
                // (Round 19: a start at login too, src/login_item.rs.)
                if crate::login_item::hidden_start() {
                    #[cfg(windows)]
                    mirror_shown(None);
                    return;
                }
                w.window.set_visible(true);
                w.window.set_focus();
                // Windows: re-sync what the page has been told (a change it heard of before
                // it had loaded is lost).
                #[cfg(windows)]
                mirror_shown(None);
            }
        });
        use_hook(move || {
            let w = window();
            spawn(async move {
                crate::platform::sleep_ms(500).await;
                if !shown.replace(true) {
                    if crate::update::test_window() {
                        test_corner(&w);
                    } else if !crate::login_item::hidden_start() {
                        w.window.set_visible(true);
                    }
                    #[cfg(windows)]
                    mirror_shown(None);
                }
            });
        });
        // Like a title bar: drag the window by any empty part of the top (the strip above the
        // panels, the toolbar's background, the "Mono" row); double-click there to zoom.
        // (Windows has its real title bar for that.)
        #[cfg(target_os = "macos")]
        use_hook(|| {
            spawn(async move {
                let mut ev = document::eval(
                    "const free = (e) => {
                       const t = e.target; if (e.button !== 0 || !t || !t.closest) return false;
                       if (t.closest('button,input,select,textarea,a,label,[role=button],[contenteditable],.segmented,.scope-wrap,.search-btn,.plus-wrap')) return false;
                       return e.clientY < 12 || t.classList.contains('toolbar') || t.classList.contains('tb-left') || t.classList.contains('tb-center')
                         || t.classList.contains('tb-right') || t.classList.contains('app');
                     };
                     document.addEventListener('mousedown', (e) => { if (e.detail === 1 && free(e)) dioxus.send('drag'); }, true);
                     document.addEventListener('dblclick', (e) => { if (free(e)) dioxus.send('zoom'); }, true);
                     await new Promise(() => {});",
                );
                while let Ok(m) = ev.recv::<String>().await {
                    let w = window();
                    match m.as_str() {
                        "drag" => w.drag(),
                        // As System Settings → Desktop & Dock → "Double-click a window's title
                        // bar to" says (read each time: a change there applies at once).
                        "zoom" => match title_double_click(
                            app_icon::global_string("AppleActionOnDoubleClick").as_deref(),
                            app_icon::global_string("AppleMiniaturizeOnDoubleClick").as_deref(),
                        ) {
                            TitleDoubleClick::Zoom => w.window.set_maximized(!w.window.is_maximized()),
                            TitleDoubleClick::Minimize => w.window.set_minimized(true),
                            TitleDoubleClick::Nothing => {}
                        },
                        _ => {}
                    }
                }
            });
        });
        // Round 44 — Windows: no system title bar; the toolbar is one (see `use_title_bar_win`).
        #[cfg(windows)]
        use_title_bar_win(TitleBarWin::Main);
        // Remember this window so the widget / Dock can bring it back.
        use_hook(|| {
            let w = window();
            MAIN.with(|m| *m.borrow_mut() = Rc::downgrade(&w));
            #[cfg(target_os = "macos")]
            {
                register_ns_roles();
                place_traffic_lights(&w);
                full_frame_rate(&w);
                app_icon::follow_system();
            }
        });

        // Round 17 — Settings → General → "Hide in Mission Control": this window and the
        // Today widget, at once.
        #[cfg(target_os = "macos")]
        {
            let hide = use_memo(move || app.data.read().settings.hide_in_mission_control);
            use_effect(move || {
                let h = hide();
                MC_HIDDEN.with(|c| c.set(Some(h)));
                apply_mission_control(&window().window, h, true);
                if let Some(w) = alive(&WIDGET) {
                    apply_mission_control(&w.window, h, false);
                }
            });
        }

        // Windows: the title bar follows Mono's theme, closing follows the tray setting, and
        // starting Mono again brings this window back.
        #[cfg(not(target_os = "macos"))]
        {
            let theme = use_memo(move || app.data.read().settings.theme_at(*app.now.read()));
            use_effect(move || window().window.set_theme(title_bar_theme(theme())));
            let tray = use_memo(move || app.data.read().settings.menu_bar);
            use_effect(move || window().set_close_behavior(main_close_behaviour(tray())));
        }
        #[cfg(windows)]
        use_show_requests();

        // Publish every change to the widget window(s) of this process.
        use_effect(move || {
            let d = app.data.read().clone();
            publish(d);
        });

        // Keep the View menu in sync (checkmark on the current view, "N Days").
        let view = use_memo(move || app.ui.read().view);
        let days_n = use_memo(move || app.data.read().settings.days_count);
        use_effect(move || {
            let v = view();
            let n = days_n();
            MENU.with(|m| {
                if let Some(refs) = m.borrow().as_ref() {
                    for (vv, it) in &refs.views {
                        it.set_checked(*vv == v);
                    }
                    refs.days.set_text(format!("{n} Days"));
                }
            });
        });

        // The menu bar item. Its menu clicks arrive through the muda handler below (see tray.rs).
        crate::tray::use_tray(app);

        // Round 45 — Settings → Appearance → App icon.
        let icon = use_memo(move || app.data.read().settings.app_icon);
        use_effect(move || choose_app_icon(icon()));

        // Round 18 — quick add from anywhere: the system-wide shortcut and its panel.
        crate::quick_add::use_quick_add(app);

        // Reminders and the morning summary scheduled with macOS (they arrive while Mono is quit).
        #[cfg(target_os = "macos")]
        crate::mac_notify::use_notifications(app);

        use_muda_event_handler(move |e: &MenuEvent| handle_menu(app, e.id().0.as_str()));

        use_wry_event_handler(move |e, _| {
            if let Event::WindowEvent { event: dioxus::desktop::tao::event::WindowEvent::Focused(true) | dioxus::desktop::tao::event::WindowEvent::ThemeChanged(_), .. } = e {
                if let Some(w) = alive(&MAIN) {
                    adapt_app_icon(&w);
                }
            }
            // Unsaved changes go to disk as soon as the window loses focus, closes or the app
            // quits — and on a Mac, so do changes to the reminders scheduled with the system
            // (quitting doesn't wait for their 2 s debounce).
            match e {
                Event::LoopDestroyed => {
                    let _ = crate::ui::flush_save(app);
                    #[cfg(target_os = "macos")]
                    crate::mac_notify::flush_on_quit(app);
                }
                Event::WindowEvent { event: dioxus::desktop::tao::event::WindowEvent::Focused(false) | dioxus::desktop::tao::event::WindowEvent::CloseRequested | dioxus::desktop::tao::event::WindowEvent::Destroyed, .. } => {
                    let _ = crate::ui::flush_save(app);
                    #[cfg(target_os = "macos")]
                    crate::mac_notify::flush_soon(app);
                }
                _ => {}
            }
            match e {
                Event::Reopen { .. } => on_reopen(),
                // Full screen hides the traffic lights: the page drops the room kept for them.
                #[cfg(target_os = "macos")]
                Event::WindowEvent { window_id, event: dioxus::desktop::tao::event::WindowEvent::Resized(_), .. } => {
                    if let Some(w) = alive(&MAIN) {
                        if w.window.id() == *window_id {
                            let fs = is_full_screen(&w.window);
                            if FULL_SCREEN.with(|f| f.replace(fs)) != fs {
                                let _ = w.webview.evaluate_script(&format!("document.documentElement.classList.toggle('fullscreen', {fs});"));
                                // Round 17 — managed while in full screen, kept out of Mission Control after.
                                apply_mission_control(&w.window, mission_control_hidden(), true);
                            }
                        }
                    }
                }
                // Windows: the page learns when the window goes to the tray, is minimized
                // and comes back (see `mirror_shown`).
                #[cfg(windows)]
                Event::WindowEvent { window_id, event, .. } if alive(&MAIN).is_some_and(|m| m.window.id() == *window_id) => {
                    use dioxus::desktop::tao::event::WindowEvent as W;
                    match event {
                        // dioxus hides the window right after this handler (tray icon on) or
                        // closes it (off).
                        W::CloseRequested => {
                            if main_close_behaviour(app.data.peek().settings.menu_bar) == WindowCloseBehaviour::WindowHides {
                                mirror_shown(Some(false));
                            }
                        }
                        W::Resized(_) | W::Focused(_) => mirror_shown(None),
                        _ => {}
                    }
                }
                _ => {}
            }
        });
    }

    /// Hooks for a widget window. In a `--widget`-only process this also handles
    /// its small menu bar and the Dock icon.
    pub fn use_widget_integration() {
        let standalone = use_hook(|| alive(&MAIN).is_none() && !OPENING_MAIN.with(|o| o.get()));
        use_hook(|| {
            if alive(&WIDGET).is_none() {
                WIDGET.with(|m| *m.borrow_mut() = Rc::downgrade(&window()));
            }
            #[cfg(target_os = "macos")]
            {
                register_ns_roles();
                full_frame_rate(&window());
                app_icon::follow_system();
                // Round 17 — "Hide in Mission Control", as the main window last applied it.
                apply_mission_control(&window().window, mission_control_hidden(), false);
            }
        });
        // Round 44 — Windows: no system title bar here either.
        #[cfg(windows)]
        use_title_bar_win(TitleBarWin::Widget);
        // Windows: Mono started again while only this widget is open.
        #[cfg(windows)]
        use_show_requests();
        use_muda_event_handler(move |e: &MenuEvent| {
            if e.id().0 == "mono.w.open" {
                open_main_app();
            }
        });
        use_wry_event_handler(move |e, _| {
            // (Only this window's own window events arrive here.)
            if let Event::WindowEvent { event: dioxus::desktop::tao::event::WindowEvent::Focused(true) | dioxus::desktop::tao::event::WindowEvent::ThemeChanged(_), .. } = e {
                if let Some(w) = alive(&WIDGET) {
                    adapt_app_icon(&w);
                }
            }
            // The main window handles Reopen itself once it exists.
            if standalone && alive(&MAIN).is_none() {
                if let Event::Reopen { .. } = e {
                    on_reopen();
                }
            }
        });
    }

    const UNDO_JS: &str = r#"
const a = document.activeElement;
const typing = !!a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.isContentEditable);
if (typing) { document.execCommand(__CMD__); }
return typing;
"#;

    fn text_undo_or(app: App, redo: bool) {
        let js = UNDO_JS.replace("__CMD__", if redo { "'redo'" } else { "'undo'" });
        spawn(async move {
            let typing = document::eval(&js).join::<bool>().await.unwrap_or(false);
            if !typing {
                if redo {
                    app.do_redo();
                } else {
                    app.do_undo();
                }
            }
        });
    }

    fn handle_menu(app: App, id: &str) {
        // Everything except the widget acts on the calendar: make sure it is visible.
        let to_main = |f: &dyn Fn()| {
            if let Some(w) = alive(&MAIN) {
                if !w.window.is_visible() || w.window.is_minimized() || !w.window.is_focused() {
                    show(&w);
                }
            }
            // The clock may have been resting while the window was hidden.
            crate::ui::sync_now(app);
            f();
        };
        match id {
            "mono.settings" => to_main(&|| app.with_ui(|u| u.settings = true)),
            "mono.undo" => text_undo_or(app, false),
            "mono.redo" => text_undo_or(app, true),
            "mono.view.day" => to_main(&|| app.set_view(View::Day)),
            "mono.view.days" => to_main(&|| app.set_view(View::Days)),
            "mono.view.week" => to_main(&|| app.set_view(View::Week)),
            "mono.view.month" => to_main(&|| app.set_view(View::Month)),
            "mono.view.year" => to_main(&|| app.set_view(View::Year)),
            "mono.today" => to_main(&|| app.go_today()),
            "mono.palette" | "mono.palette.new" => to_main(&|| app.open_palette()),
            "mono.import" => to_main(&|| app.open_import_as(Some(crate::state::ImportMode::Calendar), vec![])),
            "mono.subscribe" => to_main(&|| crate::ui::subscribe_sheet::open(app, "")),
            "mono.print" => to_main(&|| crate::ui::print::open(app)),
            "mono.export" => to_main(&|| {
                let ics = crate::ics::export_ics(&app.data.peek());
                app.save_file("mono.ics", "text/calendar", &ics);
            }),
            "mono.calendar.new" => to_main(&|| {
                let id = app.add_calendar(String::new(), crate::model::CalIcon::Star);
                app.with_ui(|u| u.new_cal = Some(id));
                app.open_settings_tab(crate::ui::settings::TAB_CALENDARS);
            }),
            "mono.sidebar" => to_main(&|| app.with_ui(|u| u.sidebar = !u.sidebar)),
            "mono.theme" => app.toggle_theme(None),
            "mono.text.bigger" => app.step_text_size(1),
            "mono.text.smaller" => app.step_text_size(-1),
            "mono.text.reset" => app.step_text_size(0),
            "mono.help" => to_main(&|| app.with_ui(|u| u.help = true)),
            // Round 17 — Mono → Check for Updates… (Mac), the tray menu (Windows).
            CHECK_UPDATES_ID => to_main(&|| crate::ui::updates::check_and_tell(app)),
            "mono.widget" => open_widget(),
            "mono.main" => open_main_app(),
            tray if tray.starts_with("mono.tray.") => to_main(&|| crate::tray::handle(app, tray)),
            _ => {}
        }
        // CheckMenuItems flip themselves on click; restore the real state.
        if id.starts_with("mono.view.") {
            let v = app.ui.peek().view;
            MENU.with(|m| {
                if let Some(refs) = m.borrow().as_ref() {
                    for (vv, it) in &refs.views {
                        it.set_checked(*vv == v);
                    }
                }
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{custom_icon_change, custom_icon_kind, icon_write_covers, title_double_click};
        use super::{CustomIcon, IconChange, TitleDoubleClick};

        #[test]
        fn hidden_in_mission_control_keeps_cycling_and_full_screen() {
            use super::{cb, mission_control_bits as bits};
            // A window as tao makes it (managed): transient instead, with ⌘` and full screen
            // asked for.
            assert_eq!(bits(cb::MANAGED, true, true), cb::TRANSIENT | cb::IN_CYCLE | cb::FULL_SCREEN_PRIMARY);
            // The widget: no full screen added.
            assert_eq!(bits(cb::MANAGED, true, false), cb::TRANSIENT | cb::IN_CYCLE);
            // Off and never on: untouched.
            assert_eq!(bits(cb::MANAGED, false, true), cb::MANAGED);
            assert_eq!(bits(0, false, true), 0);
            // Back: managed again, not transient; what else was there stays.
            let on = bits(cb::MANAGED | (1 << 0), true, true);
            assert_eq!(bits(on, false, true) & (cb::TRANSIENT | cb::MANAGED), cb::MANAGED);
            assert_ne!(bits(on, false, true) & (1 << 0), 0, "all Spaces stays");
            // Managed / stationary give way to transient (at most one of the three).
            assert_eq!(bits(cb::MANAGED | cb::STATIONARY, true, false) & (cb::MANAGED | cb::STATIONARY), 0);
            // A window that opted out of cycling or full screen keeps that.
            assert_eq!(bits(cb::IGNORES_CYCLE, true, true) & cb::IN_CYCLE, 0);
            assert_eq!(bits(cb::FULL_SCREEN_NONE, true, true) & cb::FULL_SCREEN_PRIMARY, 0);
            assert_eq!(bits(cb::FULL_SCREEN_AUXILIARY, true, true) & cb::FULL_SCREEN_PRIMARY, 0);
            // Applying twice changes nothing.
            assert_eq!(bits(bits(0, true, true), true, true), bits(0, true, true));
        }

        #[test]
        fn double_click_on_top_follows_the_system_setting() {
            // Unset (the default): zoom, like other windows.
            assert_eq!(title_double_click(None, None), TitleDoubleClick::Zoom);
            assert_eq!(title_double_click(Some("Maximize"), None), TitleDoubleClick::Zoom);
            assert_eq!(title_double_click(Some("Fill"), None), TitleDoubleClick::Zoom);
            assert_eq!(title_double_click(Some("Minimize"), None), TitleDoubleClick::Minimize);
            assert_eq!(title_double_click(Some("None"), None), TitleDoubleClick::Nothing);
            // The older yes / no key, only when the newer one isn't there.
            assert_eq!(title_double_click(None, Some("1")), TitleDoubleClick::Minimize);
            assert_eq!(title_double_click(None, Some("0")), TitleDoubleClick::Zoom);
            assert_eq!(title_double_click(Some("Maximize"), Some("1")), TitleDoubleClick::Zoom);
        }

        #[test]
        fn bundle_custom_icon_is_told_apart_by_its_marks() {
            // No "Icon\r" file: nothing there, whatever the marks say.
            assert_eq!(custom_icon_kind(false, false, false, false), CustomIcon::Absent);
            assert_eq!(custom_icon_kind(false, true, true, true), CustomIcon::Absent);
            // Mono's light one; Mono 0.1.0's dark one; one without a mark is someone else's.
            assert_eq!(custom_icon_kind(true, true, false, false), CustomIcon::Light);
            assert_eq!(custom_icon_kind(true, false, true, false), CustomIcon::OldDark);
            assert_eq!(custom_icon_kind(true, false, false, false), CustomIcon::Foreign);
            // Both marks on one file: the light one (only a light icon ever got that mark).
            assert_eq!(custom_icon_kind(true, true, true, false), CustomIcon::Light);
            assert!(CustomIcon::Light.is_monos() && CustomIcon::OldDark.is_monos());
            assert!(!CustomIcon::Absent.is_monos() && !CustomIcon::Foreign.is_monos());
        }

        #[test]
        fn light_icon_whose_write_was_cut_short_is_still_monos() {
            // The new "Icon\r" file is there, its mark is not, the write is still announced
            // on Mono.app: Mono's light icon, not someone else's, so it comes off.
            assert_eq!(custom_icon_kind(true, false, false, true), CustomIcon::Light);
            assert_eq!(custom_icon_change(custom_icon_kind(true, false, false, true)), IconChange::Remove);
            // Cut short before the new file was made: 0.1.0's icon is still 0.1.0's, and
            // without a file there is nothing.
            assert_eq!(custom_icon_kind(true, false, true, true), CustomIcon::OldDark);
            assert_eq!(custom_icon_kind(false, false, false, true), CustomIcon::Absent);
            // The announcement covers only a file made right then.
            assert!(icon_write_covers(Some(1_000), Some(1_000)));
            assert!(icon_write_covers(Some(1_000), Some(1_001)));
            assert!(icon_write_covers(Some(1_000), Some(999)), "whole-second clocks");
            assert!(icon_write_covers(Some(1_000), Some(1_060)));
            // An icon from before the write, or one someone set later while the stale
            // announcement was still there, is theirs.
            assert!(!icon_write_covers(Some(1_000), Some(900)));
            assert!(!icon_write_covers(Some(1_000), Some(1_061)));
            assert!(!icon_write_covers(Some(1_000), Some(90_000)));
            // Nothing announced, or a time that can't be read: not Mono's.
            assert!(!icon_write_covers(None, Some(1_000)));
            assert!(!icon_write_covers(Some(1_000), None));
            assert!(!icon_write_covers(None, None));
            assert!(!icon_write_covers(Some(u64::MAX), Some(5)));
        }

        #[test]
        fn earlier_versions_custom_icons_come_off_and_others_stay() {
            // 0.1.1-0.1.3's light one and 0.1.0's dark one: the bundle's own icon shows again.
            assert_eq!(custom_icon_change(CustomIcon::Light), IconChange::Remove);
            assert_eq!(custom_icon_change(CustomIcon::OldDark), IconChange::Remove);
            // Nothing there, or someone else's (Get Info): never touched.
            assert_eq!(custom_icon_change(CustomIcon::Absent), IconChange::Keep);
            assert_eq!(custom_icon_change(CustomIcon::Foreign), IconChange::Keep);
        }

        /// The bundle's icon is the Icon Composer icon (Assets.car, `CFBundleIconName`) with
        /// MonoDark.icns for older systems, the one `app_icon::refresh` hands the Dock: the
        /// build must keep saying so. No light Mono.icns any more. Round 45: the picked icons'
        /// pictures where `picked_image` looks, and the Dock tile plug-in (named by
        /// `NSDockTilePlugIn`) that draws one while Mono is quit, reading the key Mono writes.
        #[test]
        fn icon_names_match_the_bundle() {
            let build = include_str!("../build-desktop.sh");
            assert!(build.contains("<key>CFBundleIconFile</key><string>MonoDark</string>"));
            assert!(build.contains("<key>CFBundleIconName</key><string>Mono</string>"));
            assert!(build.contains(r#"cp assets/icon/MonoDark.icns "$APP/Contents/Resources/MonoDark.icns""#));
            assert!(build.contains("xcrun actool assets/icon/Mono.icon"));
            assert!(!build.contains("assets/icon/Mono.icns"));
            assert!(build.contains("Contents/Resources/AppIcons"));
            assert!(build.contains("NSDockTilePlugIn"));
            assert!(build.contains("MonoDockTile.docktileplugin"));
            let tile = include_str!("../packaging/macos/dock-tile/MonoDockTile.m");
            assert!(tile.contains(&format!("@\"{}\"", super::app_icon::DOCK_KEY)));
            assert!(tile.contains(&format!("@\"{}\"", super::app_icon::DOCK_NOTE)));
            assert!(tile.contains("/Contents/Resources/AppIcons/%@.png"));
        }
    }
}
