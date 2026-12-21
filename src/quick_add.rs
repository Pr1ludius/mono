//! Round 18 — "Quick add from anywhere": a system-wide shortcut (⌥⇧Space by default) opens a
//! small panel over whatever app is in front — one field, a live line below it with what Mono
//! makes of the text ("Tomorrow 13:00–14:00 · Personal"), Enter adds it, Esc or a click
//! elsewhere closes it. Mono stays where it was: the main window isn't shown, and on a Mac the
//! app isn't even activated (the panel is a non-activating NSPanel, like Spotlight's), so the
//! app you were in keeps its menu bar and gets the keyboard back when the panel goes.
//!
//! * The shortcut is registered through dioxus-desktop's own global-shortcut registry (the
//!   global-hotkey crate: Carbon's RegisterEventHotKey on a Mac, which needs no Accessibility
//!   permission; RegisterHotKey on Windows) while the setting is on, and dropped when it is
//!   turned off or changed. The system frees a process's hot keys when it quits.
//! * The default is ⌥⇧Space: ⌥Space is ChatGPT's, Claude's and Raycast's, and types a no-break
//!   space in many layouts; ⌃Space and ⌃⌥Space are macOS's own input-source switches (on by
//!   default); ⌘Space is Spotlight.
//! * The panel is a second Dioxus window with its own tiny page (assets/quickadd.css, not the
//!   app's 330 KB stylesheet); on a Mac that page lives in an NSPanel Mono makes itself (see
//!   `mac`). It is made hidden 1.5 s after start and then kept, so a press shows it at once —
//!   and making a web view asks macOS to activate the app, which must happen at start, not on
//!   a press over another app. While hidden its page does nothing at all.
//! * It reads the calendar the main window publishes for the widget (`desktop::shared_data`)
//!   and hands the typed line back; the main window adds it exactly as ⌘K would
//!   (`palette::parse_line`, `palette::create_from_opts`): same parser, same calendar, the
//!   usual toast with Undo and sound.
//!
//! Everything but the shortcut table and its labels (used by Settings on every target) is
//! desktop-only.

use crate::i18n::tr;
use crate::model::Lang;

/// The shortcut when none was chosen (global-hotkey's spelling, as `Settings::quick_add_key`
/// stores it).
pub const DEFAULT_CHORD: &str = "alt+shift+Space";

/// The choices in Settings, the default first. Mac: ⌃⇧Space and ⌘⇧Space aren't the system's;
/// Windows: Win+Space and Win+Shift+Space switch the keyboard layout, so none of those.
pub const CHORDS: &[&str] = if cfg!(target_os = "macos") {
    &[DEFAULT_CHORD, "control+shift+Space", "super+shift+Space", "alt+Space"]
} else {
    &[DEFAULT_CHORD, "control+shift+Space", "control+alt+Space", "alt+Space"]
};

/// The stored shortcut, or the default for "not chosen".
pub fn chord_or_default(stored: &str) -> &str {
    if stored.trim().is_empty() {
        DEFAULT_CHORD
    } else {
        stored
    }
}

/// "⌥⇧Space" on a Mac (modifiers in Apple's order ⌃⌥⇧⌘), "Alt+Shift+Space" on Windows; the
/// Space key in the interface language.
pub fn chord_label(lang: Lang, chord: &str) -> String {
    let parts: Vec<&str> = chord.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    let Some((key, mods)) = parts.split_last() else { return String::new() };
    let has = |names: &[&str]| mods.iter().any(|m| names.iter().any(|n| m.eq_ignore_ascii_case(n)));
    let (ctrl, alt, shift, cmd) = (has(&["control", "ctrl"]), has(&["alt", "option"]), has(&["shift"]), has(&["super", "cmd", "command", "meta"]));
    let key = if key.eq_ignore_ascii_case("space") {
        tr(lang).key_space.to_string()
    } else {
        key.trim_start_matches("Key").trim_start_matches("Digit").to_string()
    };
    if cfg!(target_os = "macos") {
        let mut s = String::new();
        for (on, sym) in [(ctrl, '⌃'), (alt, '⌥'), (shift, '⇧'), (cmd, '⌘')] {
            if on {
                s.push(sym);
            }
        }
        s + &key
    } else {
        let mut v: Vec<String> = Vec::new();
        for (on, name) in [(ctrl, "Ctrl"), (cmd, "Win"), (alt, "Alt"), (shift, "Shift")] {
            if on {
                v.push(name.to_string());
            }
        }
        v.push(key);
        v.join("+")
    }
}

/// Settings: the chosen shortcut couldn't be registered (another app holds it). Never on the web.
pub fn taken() -> bool {
    #[cfg(feature = "desktop")]
    {
        imp::taken()
    }
    #[cfg(not(feature = "desktop"))]
    {
        false
    }
}

#[cfg(feature = "desktop")]
pub use imp::use_quick_add;

#[cfg(feature = "desktop")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use std::sync::Mutex;

    use chrono::NaiveDateTime;
    use dioxus::core::{current_scope_id, Runtime};
    use dioxus::desktop::tao::event::{Event, WindowEvent};
    use dioxus::desktop::{
        use_wry_event_handler, window, Config, DesktopService, HotKeyState, LogicalPosition, LogicalSize, ShortcutHandle, WindowBuilder,
        WindowCloseBehaviour,
    };
    use dioxus::prelude::*;
    use global_hotkey::hotkey::HotKey;

    use crate::i18n::{self, tr};
    use crate::model::{Data, Id, Theme};
    use crate::parse::{self, Kind};
    use crate::platform;
    use crate::state::App;
    use crate::ui::icons::{Icon, I};
    use crate::ui::palette;

    use super::chord_or_default;

    const CSS: &str = include_str!("../assets/quickadd.css");

    /// The panel's width (points); a test copy keeps to a small corner window.
    const WIDTH: f64 = 600.0;
    const TEST_WIDTH: f64 = 400.0;
    /// Its corners, matched by `.qa` in assets/quickadd.css.
    #[cfg(target_os = "macos")]
    const RADIUS: f64 = 16.0;

    /// Settings shows a warning while this is true (see [`super::taken`]).
    static TAKEN: GlobalSignal<bool> = Signal::global(|| false);

    pub fn taken() -> bool {
        *TAKEN.read()
    }

    thread_local! {
        /// The panel window, once made (all windows live on the main thread).
        static PANEL: RefCell<Weak<DesktopService>> = const { RefCell::new(Weak::new()) };
        static CREATING: Cell<bool> = const { Cell::new(false) };
        /// The window being made should show itself as soon as it has content.
        static SHOW_WHEN_READY: Cell<bool> = const { Cell::new(false) };
    }

    /// Bumped each time the main window asks the panel to show.
    static SHOW_GEN: AtomicU64 = AtomicU64::new(0);
    /// Lines typed in the panel, waiting for the main window to add them.
    static QUEUE: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Main window → panel: "show yourself" (the panel then reads the calendar afresh).
    fn shown() -> &'static tokio::sync::Notify {
        static N: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
        N.get_or_init(tokio::sync::Notify::new)
    }

    /// Panel → main window: a line is waiting in [`QUEUE`].
    fn queued() -> &'static tokio::sync::Notify {
        static N: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
        N.get_or_init(tokio::sync::Notify::new)
    }

    fn panel() -> Option<Rc<DesktopService>> {
        PANEL.with(|p| p.borrow().upgrade())
    }

    /// A test copy (update-test builds) notes what happens in update-test.log; a normal build
    /// says nothing unless something failed.
    fn note(msg: &str) {
        #[cfg(feature = "update-test")]
        crate::update::service::note(&format!("quick add: {msg}"));
        #[cfg(not(feature = "update-test"))]
        let _ = msg;
    }

    // ---------------------------------------------------------------------------
    // The main window's side
    // ---------------------------------------------------------------------------

    /// Hooks for the main window (from `desktop::use_main_integration`): the shortcut, the
    /// panel kept ready while the setting is on, and the lines it hands over.
    pub fn use_quick_add(app: App) {
        let want = use_memo(move || {
            let s = &app.data.read().settings;
            s.quick_add.then(|| chord_or_default(&s.quick_add_key).to_string())
        });

        // The shortcut: (re-)registered whenever the setting or the chosen keys change. A press
        // runs in this window's scope, like dioxus's own event handlers.
        let handle: Rc<Cell<Option<ShortcutHandle>>> = use_hook(|| Rc::new(Cell::new(None)));
        let (rt, scope) = use_hook(|| (Runtime::current(), current_scope_id()));
        use_effect(move || {
            let chord = want();
            if let Some(h) = handle.take() {
                window().remove_shortcut(h);
            }
            let Some(chord) = chord else {
                *TAKEN.write() = false;
                return;
            };
            let registered = match chord.parse::<HotKey>() {
                Ok(hk) => {
                    let rt = rt.clone();
                    window().create_shortcut(hk, move |state| {
                        if matches!(state, HotKeyState::Pressed) {
                            rt.in_scope(scope, toggle);
                        }
                    })
                    .map_err(|e| format!("{e:?}"))
                }
                Err(e) => Err(e.to_string()),
            };
            match registered {
                Ok(h) => {
                    handle.set(Some(h));
                    note(&format!("shortcut {chord} registered"));
                }
                Err(e) => {
                    eprintln!("mono: quick add: the shortcut {chord} could not be registered: {e}");
                    note(&format!("shortcut {chord} NOT registered: {e}"));
                }
            }
            let taken = handle.get().is_none();
            if *TAKEN.peek() != taken {
                *TAKEN.write() = taken;
            }
        });

        // Keep the panel made while the setting is on (a press then shows it at once); close it
        // when it is turned off. Not for a start in the background (an AI assistant's, or at login): there
        // the panel waits for the first press.
        let on = use_memo(move || want().is_some());
        use_effect(move || {
            if !on() {
                close_panel();
                return;
            }
            if crate::login_item::hidden_start() {
                return;
            }
            spawn(async move {
                // After the calendar's first frame, off the start-up path.
                platform::sleep_ms(1500).await;
                if on() {
                    create(false);
                }
            });
        });

        // Lines typed in the panel: added the way ⌘K adds them.
        use_future(move || async move {
            loop {
                queued().notified().await;
                let lines = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
                for raw in lines {
                    add(app, &raw);
                }
            }
        });

        // The panel goes with the calendar window (Windows without a tray icon: closing the
        // window quits Mono, and a hidden panel must not keep it running).
        use_drop(close_panel);

        #[cfg(feature = "update-test")]
        autotest::use_autotest(app);
    }

    /// The shortcut was pressed: show the panel (making it first if need be), or hide it if it
    /// is showing.
    fn toggle() {
        match panel() {
            Some(p) if is_shown(&p) => conceal(&p),
            Some(_) => ask_to_show(),
            None => create(true),
        }
    }

    fn ask_to_show() {
        SHOW_GEN.fetch_add(1, Relaxed);
        shown().notify_one();
    }

    /// Make the panel window (hidden; `show`: as soon as it has content).
    fn create(show: bool) {
        if panel().is_some() {
            if show {
                ask_to_show();
            }
            return;
        }
        if show {
            SHOW_WHEN_READY.with(|s| s.set(true));
        }
        if CREATING.with(|c| c.replace(true)) {
            return;
        }
        let pending = window().new_window(VirtualDom::new(PanelRoot), config());
        spawn(async move {
            if let Ok(w) = pending.try_resolve().await {
                PANEL.with(|p| *p.borrow_mut() = Rc::downgrade(&w));
            }
            CREATING.with(|c| c.set(false));
        });
    }

    fn close_panel() {
        #[cfg(target_os = "macos")]
        mac::drop_panel();
        if let Some(p) = panel() {
            p.close();
        }
        PANEL.with(|p| *p.borrow_mut() = Weak::new());
    }

    /// Add a line from the panel, as ⌘K would — but without opening the event's card in a
    /// window the user may not be looking at.
    fn add(app: App, raw: &str) {
        // The clock rests while the window is hidden: "in an hour" means from now.
        crate::ui::sync_now(app);
        let today = app.now.peek().date();
        let p = palette::parse_line(&app.data.peek(), raw, today);
        palette::create_from_opts(app, &p, raw, false);
        note(&format!("added “{raw}” → “{}” on {:?} {:?}", p.title, p.date, p.start));
    }

    // ---------------------------------------------------------------------------
    // The panel window
    // ---------------------------------------------------------------------------

    fn test_mode() -> bool {
        crate::update::test_window()
    }

    /// Height for a text size (the field's line, the preview's line, the padding).
    fn height(ts: f64) -> f64 {
        (40.0 + 48.0 * ts.max(0.8)).round()
    }

    fn theme_attr(t: Theme) -> &'static str {
        match t {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        }
    }

    fn config() -> Config {
        let d = fresh_data();
        let os = if cfg!(target_os = "macos") { "mac" } else { "windows" };
        let theme = theme_attr(d.settings.theme_now());
        let ts = d.settings.text_scale();
        // No reloading: the page is made once (F5 / ⌘R / Ctrl+R would leave it blank).
        let head = format!(
            r#"<meta name="color-scheme" content="light dark"><style>{CSS}</style><script>document.documentElement.dataset.theme='{theme}';document.documentElement.style.setProperty('--ts','{ts}');document.documentElement.classList.add('{os}');document.addEventListener('keydown',(e)=>{{const k=(e.key||'').toLowerCase();if(k==='f5'||((e.ctrlKey||e.metaKey)&&k==='r'))e.preventDefault();}},true);</script>"#
        );
        let width = if test_mode() { TEST_WIDTH } else { WIDTH };
        let window = WindowBuilder::new()
            .with_title("Mono Quick Add")
            .with_inner_size(LogicalSize::new(width, height(ts)))
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top(true)
            .with_visible(false)
            .with_focused(false);
        #[cfg(windows)]
        let window = {
            use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
            window.with_skip_taskbar(true)
        };
        Config::new()
            .with_window(window)
            .with_custom_head(head)
            .with_background_color((0, 0, 0, 0))
            .with_disable_context_menu(true)
            .with_close_behaviour(WindowCloseBehaviour::WindowHides)
            .with_tray_icon_show_window_on_click(false)
            // Mac: the app's menu bar stays the main window's.
            .with_menu(None)
    }

    /// The calendar as the main window last published it.
    fn fresh_data() -> Data {
        crate::desktop::shared_data(0).map(|(_, d)| d).or_else(platform::load).unwrap_or_default()
    }

    /// The panel's size for the current text size.
    fn panel_size(d: &Data) -> (f64, f64) {
        (if test_mode() { TEST_WIDTH } else { WIDTH }, height(d.settings.text_scale()))
    }

    /// Size and place a tao-window panel (Windows; a Mac whose panel couldn't be made): centred
    /// on the screen with the pointer, a little above the middle like Spotlight (a test copy:
    /// small, bottom-right, above its own window).
    fn place(w: &DesktopService, d: &Data) {
        let test = test_mode();
        let (pw, ph) = panel_size(d);
        w.window.set_inner_size(LogicalSize::new(pw, ph));
        let mon = if test {
            None
        } else {
            w.window.cursor_position().ok().and_then(|p| w.window.monitor_from_point(p.x, p.y))
        };
        let Some(mon) = mon.or_else(|| w.window.current_monitor()).or_else(|| w.window.primary_monitor()) else { return };
        let scale = mon.scale_factor();
        let pos = mon.position().to_logical::<f64>(scale);
        let size = mon.size().to_logical::<f64>(scale);
        let (x, y) = if test {
            (pos.x + size.width - 412.0, pos.y + size.height - 380.0 - ph - 12.0)
        } else {
            (pos.x + (size.width - pw) / 2.0, pos.y + (size.height - ph) * 0.3)
        };
        w.window.set_outer_position(LogicalPosition::new(x.round(), y.round()));
    }

    /// Is the panel on screen?
    fn is_shown(w: &DesktopService) -> bool {
        #[cfg(target_os = "macos")]
        if let Some(v) = mac::visible() {
            return v;
        }
        w.window.is_visible()
    }

    /// Show the panel with the keyboard (a test copy: shown, but it never takes the keyboard).
    fn reveal(w: &DesktopService, d: &Data) {
        let test = test_mode();
        #[cfg(target_os = "macos")]
        if mac::visible().is_some() {
            let fade = !d.settings.battery_saver && !mac::reduce_motion();
            mac::show(w, d.settings.theme_now(), panel_size(d), !test, fade);
            note(&format!("shown — {}", mac::describe()));
            return;
        }
        place(w, d);
        w.window.set_visible(true);
        if !test {
            w.window.set_focus();
            let _ = w.webview.focus();
        }
        note(&format!("shown (window) — visible {}, focused {}", w.window.is_visible(), w.window.is_focused()));
    }

    fn conceal(w: &DesktopService) {
        if !is_shown(w) {
            return;
        }
        #[cfg(target_os = "macos")]
        if mac::visible().is_some() {
            mac::hide();
            note("hidden");
            return;
        }
        w.window.set_visible(false);
        note("hidden");
    }

    // ---------------------------------------------------------------------------
    // What the line under the field says (pure, tested)
    // ---------------------------------------------------------------------------

    #[derive(Clone, PartialEq, Debug)]
    pub(super) struct Preview {
        pub title: String,
        /// "Tomorrow", "13:00–14:00", "Personal", "↻ Every week", "⚑ High".
        pub chips: Vec<String>,
        pub task: bool,
        /// The calendar it goes into (its dot).
        pub cal: Option<Id>,
    }

    /// What Enter would add for `raw` (None while the field is empty) — the same reading as
    /// the main window's (`add`).
    pub(super) fn preview(d: &Data, raw: &str, now: NaiveDateTime) -> Option<Preview> {
        if raw.trim().is_empty() {
            return None;
        }
        let s = &d.settings;
        let (lang, h24) = (s.lang, s.use_24h);
        let t = tr(lang);
        let today = now.date();
        let p = palette::parse_line(d, raw, today);
        let title = palette::capitalize(if p.title.trim().is_empty() { raw.trim() } else { p.title.trim() });
        let mut chips = Vec::new();
        let mut cal = None;
        match p.kind {
            Kind::Event => {
                let (start, end, all_day) = parse::resolve_event(&p, now, s.default_minutes);
                chips.push(i18n::fmt_relative_day(lang, start.date(), today));
                chips.push(if all_day {
                    t.all_day.to_string()
                } else {
                    format!("{}–{}", i18n::fmt_dt_time(start, h24), i18n::fmt_dt_time(end, h24))
                });
                let c = palette::calendar_for(d, &p, raw);
                let name = i18n::cal_name(lang, d, c);
                if !name.is_empty() {
                    chips.push(name);
                }
                cal = Some(c);
            }
            Kind::Task => {
                chips.push(t.new_task.to_string());
                if let Some(day) = p.date {
                    chips.push(i18n::fmt_relative_day(lang, day, today));
                }
                if let Some(m) = p.duration_min {
                    chips.push(i18n::fmt_duration(lang, m as i64));
                }
            }
        }
        if p.repeat != crate::model::Repeat::None {
            chips.push(format!("↻ {}", i18n::repeat_name(lang, p.repeat)));
        }
        if p.priority != crate::model::Priority::None {
            chips.push(format!("⚑ {}", i18n::priority_name(lang, p.priority)));
        }
        Some(Preview { title, chips, task: p.kind == Kind::Task, cal })
    }

    // ---------------------------------------------------------------------------
    // The panel's page
    // ---------------------------------------------------------------------------

    #[component]
    fn PanelRoot() -> Element {
        let mut data = use_signal(fresh_data);
        let mut text = use_signal(String::new);
        let mut gen = use_signal(|| SHOW_GEN.load(Relaxed));
        let first = use_hook(|| Rc::new(Cell::new(true)));

        // Remember this window; on a Mac move its page into a non-activating panel with glass
        // (its own window stays hidden for good).
        use_hook(|| {
            let w = window();
            PANEL.with(|p| *p.borrow_mut() = Rc::downgrade(&w));
            #[cfg(target_os = "macos")]
            {
                let ok = mac::adopt(&w);
                note(&format!("panel made (non-activating NSPanel: {ok}) — {}", mac::describe()));
            }
        });
        // Mac: the panel isn't tao's window, so its losing the keyboard comes from the page.
        #[cfg(target_os = "macos")]
        use_hook(|| {
            spawn(async move {
                let mut ev = document::eval("addEventListener('blur', () => dioxus.send(true)); await new Promise(() => {});");
                while ev.recv::<bool>().await.is_ok() {
                    conceal(&window());
                }
            });
        });

        // Asked to show: read the calendar afresh first (names, theme, text size), then show
        // (below) once that is on the page.
        use_future(move || async move {
            loop {
                shown().notified().await;
                let d = fresh_data();
                if *data.peek() != d {
                    data.set(d);
                }
                gen.set(SHOW_GEN.load(Relaxed));
            }
        });
        use_effect(move || {
            let _ = gen();
            // Made ahead of time: stay hidden until asked.
            if first.replace(false) && !SHOW_WHEN_READY.with(|s| s.replace(false)) {
                return;
            }
            let d = data.peek().clone();
            let w = window();
            reveal(&w, &d);
            let theme = theme_attr(d.settings.theme_now());
            let ts = d.settings.text_scale();
            // The field takes the keys (not in a test copy), with the last draft selected.
            let focus = if test_mode() { "" } else { "i.focus({preventScroll:true});i.select();" };
            document::eval(&format!(
                "const r=document.documentElement;r.dataset.theme='{theme}';r.style.setProperty('--ts','{ts}');const i=document.getElementById('qa-input');if(i){{{focus}}}"
            ));
        });

        // Clicked away, another app came forward, or the panel was hidden: gone (the tao window:
        // Windows, or a Mac whose panel couldn't be made).
        use_wry_event_handler(move |e, _| {
            if let Event::WindowEvent { event: WindowEvent::Focused(false), .. } = e {
                conceal(&window());
            }
        });

        let d = data.read();
        let s = &d.settings;
        let t = tr(s.lang);
        let raw = text.read().clone();
        let prev = preview(&d, &raw, platform::now());
        #[cfg(feature = "update-test")]
        if let Some(p) = &prev {
            note(&format!("preview “{}” · {}", p.title, p.chips.join(" · ")));
        }
        let chips = prev.as_ref().map(|p| p.chips.join(" · ")).unwrap_or_default();
        let dot = prev.as_ref().and_then(|p| p.cal).map(|c| {
            let (l, dk) = (crate::tray::calendar_rgb(&d, c, false), crate::tray::calendar_rgb(&d, c, true));
            format!("--dl: #{l:06x}; --dd: #{dk:06x};")
        });

        rsx! {
            div { class: "qa",
                div { class: "qa-field",
                    span { class: "qa-ic", Icon { i: I::Calendar, size: 20.0 } }
                    input {
                        id: "qa-input",
                        r#type: "text",
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "{t.qa_ph}",
                        value: "{raw}",
                        oninput: move |e| text.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            // (Enter that ends an input method's composition is the method's.)
                            if e.is_composing() {
                                return;
                            }
                            match e.key() {
                                Key::Enter => {
                                    e.prevent_default();
                                    submit(text);
                                }
                                Key::Escape => {
                                    e.prevent_default();
                                    conceal(&window());
                                }
                                _ => {}
                            }
                        },
                    }
                }
                div { class: "qa-line",
                    match prev {
                        Some(p) => rsx! {
                            if p.task {
                                span { class: "qa-task", Icon { i: I::Check, size: 12.0 } }
                            } else {
                                span { class: "qa-dot", style: dot.unwrap_or_default() }
                            }
                            span { class: "qa-title", "{p.title}" }
                            span { class: "qa-chips", "{chips}" }
                            span { class: "qa-kbd", "↵" }
                        },
                        None => rsx! { span { class: "qa-hint", "{t.qa_hint}" } },
                    }
                }
            }
        }
    }

    /// Enter: hand the line to the main window, clear the field, get out of the way.
    fn submit(mut text: Signal<String>) {
        let raw = text.peek().trim().to_string();
        if raw.is_empty() {
            return;
        }
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(raw);
        queued().notify_one();
        text.set(String::new());
        conceal(&window());
    }

    // ---------------------------------------------------------------------------
    // macOS: a non-activating panel with native glass
    // ---------------------------------------------------------------------------

    /// tao only makes ordinary windows, and one can't become a panel afterwards: its class can't
    /// change once WebKit observes it (key-value observing gives the object a class of its own;
    /// swapping that away would silence WebKit's notifications). So Mono makes the NSPanel
    /// itself — non-activating from birth, as AppKit wants — and moves the page Dioxus made into
    /// it. WebKit follows the page to its new window by itself; Dioxus keeps talking to the
    /// same web view. tao's window stays hidden and empty.
    #[cfg(target_os = "macos")]
    mod mac {
        use std::cell::RefCell;
        use std::sync::OnceLock;

        use dioxus::desktop::tao::platform::macos::WindowExtMacOS;
        use dioxus::desktop::wry::WebViewExtMacOS;
        use dioxus::desktop::DesktopService;
        use objc2::rc::{Allocated, Retained};
        use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
        use objc2::{class, msg_send, sel};
        use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

        use crate::model::Theme;

        /// NSWindowStyleMaskNonactivatingPanel (borderless otherwise).
        const NONACTIVATING: usize = 1 << 7;
        /// NSWindowCollectionBehavior: comes to the Space you are on, stays out of Mission
        /// Control and ⌘`, and may show over a full-screen app.
        const BEHAVIOUR: usize = (1 << 1) | (1 << 3) | (1 << 6) | (1 << 8);
        /// NSStatusWindowLevel: above other apps' floating windows and the Dock.
        const LEVEL: isize = 25;
        /// NSAutoresizingMaskOptions: width and height follow the superview.
        const SIZABLE: usize = 2 | 16;

        thread_local! {
            /// The panel (main thread only, like every AppKit object here).
            static PANEL: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
        }

        fn with_panel<R>(f: impl FnOnce(&AnyObject) -> R) -> Option<R> {
            PANEL.with(|p| p.borrow().as_deref().map(f))
        }

        extern "C" fn yes(_: &AnyObject, _: Sel) -> Bool {
            Bool::YES
        }

        /// An NSPanel that may become the key window although it has no title bar (AppKit's
        /// answer for a borderless window is no).
        fn panel_class() -> Option<&'static AnyClass> {
            static CLASS: OnceLock<Option<&'static AnyClass>> = OnceLock::new();
            *CLASS.get_or_init(|| {
                let name = c"MonoQuickAddPanel";
                if let Some(c) = AnyClass::get(name) {
                    return Some(c);
                }
                let mut b = ClassBuilder::new(name, AnyClass::get(c"NSPanel")?)?;
                // SAFETY: the signature is NSWindow's -canBecomeKeyWindow (BOOL, no arguments).
                unsafe { b.add_method(sel!(canBecomeKeyWindow), yes as extern "C" fn(_, _) -> _) };
                Some(b.register())
            })
        }

        /// Round, layer-backed corners on `view` (the shape the window's shadow follows).
        unsafe fn round(view: &AnyObject) {
            let _: () = msg_send![view, setWantsLayer: true];
            let layer: Option<Retained<AnyObject>> = msg_send![view, layer];
            if let Some(layer) = layer {
                let _: () = msg_send![&*layer, setCornerRadius: super::RADIUS];
                let _: () = msg_send![&*layer, setMasksToBounds: true];
                let _: () = msg_send![&*layer, setCornerCurve: &*NSString::from_str("continuous")];
            }
        }

        /// Make the panel and move `w`'s page into it, on glass: a vibrant material (the
        /// system's own blur of what is behind the window; a CSS backdrop-filter can't see past
        /// the page) under a page that draws no background. False: nothing changed (the tao
        /// window is then the panel — it works, but activates Mono when it takes the keyboard).
        pub fn adopt(w: &DesktopService) -> bool {
            let ptr = w.window.ns_window() as *const AnyObject;
            let Some(cls) = panel_class() else { return false };
            if ptr.is_null() || PANEL.with(|p| p.borrow().is_some()) {
                return false;
            }
            // SAFETY: tao's live NSWindow; documented NSWindow / NSPanel / NSView /
            // NSVisualEffectView calls on the main thread (this runs in the page's first render).
            // WKWebView's `_setDrawsBackground:` is the setter behind the "drawsBackground" key
            // wry sets for a transparent web view, and only called when it is there.
            unsafe {
                let tao: &AnyObject = &*ptr;
                let wk = w.webview.webview();
                let can_clear: bool = msg_send![&*wk, respondsToSelector: sel!(_setDrawsBackground:)];
                let page: Option<Retained<AnyObject>> = msg_send![tao, contentView];
                let (Some(page), true) = (page, can_clear) else { return false };
                let frame: NSRect = msg_send![tao, frame];
                let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);

                let panel: Allocated<AnyObject> = msg_send![cls, alloc];
                let panel: Option<Retained<AnyObject>> =
                    msg_send![panel, initWithContentRect: frame, styleMask: NONACTIVATING, backing: 2usize, defer: false];
                let Some(panel) = panel else { return false };
                let _: () = msg_send![&*panel, setReleasedWhenClosed: false];
                let _: () = msg_send![&*panel, setFloatingPanel: true];
                let _: () = msg_send![&*panel, setHidesOnDeactivate: false];
                let _: () = msg_send![&*panel, setBecomesKeyOnlyIfNeeded: false];
                let _: () = msg_send![&*panel, setLevel: LEVEL];
                let _: () = msg_send![&*panel, setCollectionBehavior: BEHAVIOUR];
                let _: () = msg_send![&*panel, setExcludedFromWindowsMenu: true];
                let _: () = msg_send![&*panel, setMovable: false];
                let _: () = msg_send![&*panel, setOpaque: false];
                let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
                let _: () = msg_send![&*panel, setBackgroundColor: &*clear];
                let _: () = msg_send![&*panel, setHasShadow: true];

                // NSVisualEffectMaterialPopover, blending behind the window, always active (also
                // while another app is the active one).
                let fx: Allocated<AnyObject> = msg_send![class!(NSVisualEffectView), alloc];
                let fx: Retained<AnyObject> = msg_send![fx, initWithFrame: bounds];
                let _: () = msg_send![&*fx, setMaterial: 6isize];
                let _: () = msg_send![&*fx, setBlendingMode: 0isize];
                let _: () = msg_send![&*fx, setState: 1isize];
                let _: () = msg_send![&*fx, setAutoresizingMask: SIZABLE];
                round(&fx);
                let _: () = msg_send![&*panel, setContentView: &*fx];

                // tao's window keeps an empty view; the page moves onto the glass.
                let empty: Allocated<AnyObject> = msg_send![class!(NSView), alloc];
                let empty: Retained<AnyObject> = msg_send![empty, initWithFrame: bounds];
                let _: () = msg_send![tao, setContentView: &*empty];
                let _: () = msg_send![&*page, setFrame: bounds];
                let _: () = msg_send![&*page, setAutoresizingMask: SIZABLE];
                let _: () = msg_send![&*fx, addSubview: &*page];
                let _: () = msg_send![&*wk, _setDrawsBackground: false];
                PANEL.with(|p| *p.borrow_mut() = Some(panel));
            }
            true
        }

        /// Some(on screen?) once the panel is made; None: there is none (use tao's window).
        pub fn visible() -> Option<bool> {
            // SAFETY: a plain getter.
            with_panel(|p| unsafe { msg_send![p, isVisible] })
        }

        pub fn hide() {
            // SAFETY: documented NSWindow call on the main thread.
            with_panel(|p| unsafe {
                let _: () = msg_send![p, orderOut: None::<&AnyObject>];
            });
        }

        /// System Settings → Accessibility → Display → Reduce motion.
        pub fn reduce_motion() -> bool {
            // SAFETY: a documented NSWorkspace property.
            unsafe {
                let ws: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
                msg_send![&*ws, accessibilityDisplayShouldReduceMotion]
            }
        }

        /// Where the panel goes (AppKit's coordinates: from the bottom-left of the main
        /// screen): centred on the screen with the pointer, a little above the middle like
        /// Spotlight. A test copy: small, bottom-right of the main screen, just above its own
        /// window (`desktop::test_corner`).
        unsafe fn frame_for(size: (f64, f64), test: bool) -> NSRect {
            let (pw, ph) = size;
            let screens: Retained<AnyObject> = msg_send![class!(NSScreen), screens];
            let n: usize = msg_send![&*screens, count];
            let first: Option<Retained<AnyObject>> = if n > 0 { msg_send![&*screens, objectAtIndex: 0usize] } else { None };
            let screen = if test {
                first
            } else {
                let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
                let mut hit = None;
                for i in 0..n {
                    let s: Retained<AnyObject> = msg_send![&*screens, objectAtIndex: i];
                    let f: NSRect = msg_send![&*s, frame];
                    if mouse.x >= f.origin.x && mouse.x < f.origin.x + f.size.width && mouse.y >= f.origin.y && mouse.y < f.origin.y + f.size.height {
                        hit = Some(s);
                        break;
                    }
                }
                hit.or(first)
            };
            let Some(screen) = screen else { return NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, ph)) };
            let (x, y) = if test {
                let f: NSRect = msg_send![&*screen, frame];
                (f.origin.x + f.size.width - 412.0, f.origin.y + 392.0)
            } else {
                let v: NSRect = msg_send![&*screen, visibleFrame];
                (v.origin.x + (v.size.width - pw) / 2.0, v.origin.y + v.size.height - (v.size.height - ph) * 0.3 - ph)
            };
            NSRect::new(NSPoint::new(x.round(), y.round()), NSSize::new(pw, ph))
        }

        /// Bring the panel up where it belongs, light or dark as Mono's theme says (Auto: the
        /// system's): with the keyboard (`key`) or only in front (a test copy), with a 120 ms
        /// fade of the whole window (drawn by the window server, not the page).
        pub fn show(w: &DesktopService, theme: Theme, size: (f64, f64), key: bool, fade: bool) {
            let wk = w.webview.webview();
            let name = match theme {
                Theme::Dark => Some("NSAppearanceNameDarkAqua"),
                Theme::Light => Some("NSAppearanceNameAqua"),
                Theme::System => None,
            };
            // SAFETY: documented NSAppearance / NSWindow / NSAnimationContext calls on the main
            // thread (nil appearance = the system's).
            with_panel(|p| unsafe {
                let ap: Option<Retained<AnyObject>> = match name {
                    Some(n) => msg_send![class!(NSAppearance), appearanceNamed: &*NSString::from_str(n)],
                    None => None,
                };
                let _: () = msg_send![p, setAppearance: ap.as_deref()];
                let _: () = msg_send![p, setFrame: frame_for(size, !key), display: false];
                let _: () = msg_send![p, setAlphaValue: if fade { 0.0f64 } else { 1.0f64 }];
                if key {
                    // A non-activating panel becomes key without activating Mono.
                    let _: () = msg_send![p, makeKeyAndOrderFront: None::<&AnyObject>];
                    let _: bool = msg_send![p, makeFirstResponder: &*wk];
                } else {
                    let _: () = msg_send![p, orderFrontRegardless];
                }
                if fade {
                    let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
                    let ctx: Retained<AnyObject> = msg_send![class!(NSAnimationContext), currentContext];
                    let _: () = msg_send![&*ctx, setDuration: 0.12f64];
                    let anim: Retained<AnyObject> = msg_send![p, animator];
                    let _: () = msg_send![&*anim, setAlphaValue: 1.0f64];
                    let _: () = msg_send![class!(NSAnimationContext), endGrouping];
                }
                let _: () = msg_send![p, invalidateShadow];
            });
        }

        /// For a test copy's log.
        pub fn describe() -> String {
            // SAFETY: plain getters.
            with_panel(|p| unsafe {
                let mask: usize = msg_send![p, styleMask];
                let key: bool = msg_send![p, isKeyWindow];
                let visible: bool = msg_send![p, isVisible];
                let level: isize = msg_send![p, level];
                let can_key: bool = msg_send![p, canBecomeKeyWindow];
                let frame: NSRect = msg_send![p, frame];
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let active: bool = msg_send![&*app, isActive];
                format!(
                    "class {}, non-activating {}, can be key {can_key}, key {key}, visible {visible}, level {level}, frame {:.0}×{:.0} at ({:.0}, {:.0}), Mono active {active}",
                    p.class().name().to_string_lossy(),
                    mask & NONACTIVATING != 0,
                    frame.size.width,
                    frame.size.height,
                    frame.origin.x,
                    frame.origin.y
                )
            })
            .unwrap_or_else(|| "no panel (tao window)".into())
        }

        /// Gone with the window that made it (tao's window is closing).
        pub fn drop_panel() {
            if let Some(p) = PANEL.with(|p| p.borrow_mut().take()) {
                // SAFETY: documented NSWindow call on the main thread.
                unsafe {
                    let _: () = msg_send![&*p, orderOut: None::<&AnyObject>];
                    let _: () = msg_send![&*p, close];
                }
            }
        }
    }

    // ---------------------------------------------------------------------------
    // A test copy drives the panel by itself (update-test builds, MONO_QA_AUTOTEST=1)
    // ---------------------------------------------------------------------------

    #[cfg(feature = "update-test")]
    mod autotest {
        use dioxus::prelude::*;

        use super::{note, panel, toggle};
        use crate::platform;
        use crate::state::App;

        /// Open the panel as a press would, type into it through its page, press Enter, check
        /// the event arrived; open again and press Esc. Never with the keyboard: a test copy's
        /// panel doesn't take it (`reveal`).
        pub fn use_autotest(app: App) {
            use_hook(move || {
                if !std::env::var("MONO_QA_AUTOTEST").is_ok_and(|v| v == "1") {
                    return;
                }
                spawn(async move {
                    platform::sleep_ms(4000).await;
                    note(&format!("menu bar text now “{}”", crate::tray::next_text()));
                    let before = app.data.peek().events.len();
                    toggle();
                    platform::sleep_ms(1200).await;
                    let Some(p) = panel() else {
                        note("FAIL: no panel");
                        return;
                    };
                    note(&format!("visible after press: {}", super::is_shown(&p)));
                    let line = std::env::var("MONO_QA_LINE").unwrap_or_else(|_| "Обед с Аней завтра в 13".into());
                    let js = format!(
                        "const i=document.getElementById('qa-input');i.value={};i.dispatchEvent(new Event('input',{{bubbles:true}}));",
                        serde_json::to_string(&line).unwrap_or_default()
                    );
                    let _ = p.webview.evaluate_script(&js);
                    // (The panel notes its preview line as it changes.)
                    platform::sleep_ms(700).await;
                    let _ = p.webview.evaluate_script(
                        "document.getElementById('qa-input').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',code:'Enter',bubbles:true}));",
                    );
                    platform::sleep_ms(1200).await;
                    let after = app.data.peek().events.len();
                    let made = app.data.peek().events.last().map(|e| format!("“{}” {} – {}", e.title, e.start, e.end)).unwrap_or_default();
                    note(&format!("events {before} → {after}; newest {made}; panel visible {}", super::is_shown(&p)));
                    platform::sleep_ms(600).await;
                    note(&format!("menu bar text now “{}”", crate::tray::next_text()));
                    // Again, then Esc.
                    toggle();
                    platform::sleep_ms(800).await;
                    note(&format!("visible after second press: {}", super::is_shown(&p)));
                    let _ = p.webview.evaluate_script(
                        "document.getElementById('qa-input').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',code:'Escape',bubbles:true}));",
                    );
                    platform::sleep_ms(600).await;
                    note(&format!("visible after Esc: {}", super::is_shown(&p)));
                    // A third press shows it, a fourth hides it (the shortcut toggles).
                    toggle();
                    platform::sleep_ms(500).await;
                    toggle();
                    platform::sleep_ms(400).await;
                    note(&format!("visible after press, press: {}", super::is_shown(&p)));
                    note("autotest done");
                });
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::preview;
        use crate::model::{Calendar, Category, Data, Lang};
        use chrono::NaiveDate;

        fn data(lang: Lang) -> Data {
            let mut d = Data::default();
            d.settings.lang = lang;
            d.settings.use_24h = true;
            d.calendars = vec![
                Calendar { id: 1, name: String::new(), kind: Some(Category::Work), ..Default::default() },
                Calendar { id: 2, name: "Учёба".into(), ..Default::default() },
            ];
            d
        }

        #[test]
        fn previews_what_enter_adds() {
            let now = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(10, 20, 0).unwrap();
            let d = data(Lang::Ru);
            assert_eq!(preview(&d, "   ", now), None);
            let p = preview(&d, "обед с Аней завтра в 13", now).unwrap();
            assert_eq!(p.title, "Обед с Аней");
            assert_eq!(p.chips[..2], ["Завтра".to_string(), "13:00–14:00".to_string()]);
            assert_eq!(p.cal, Some(1));
            assert!(!p.task);
            // A typed #calendar wins and is named.
            let p = preview(&d, "семинар пт в 10 #учёба", now).unwrap();
            assert_eq!(p.cal, Some(2));
            assert!(p.chips.contains(&"Учёба".to_string()), "{:?}", p.chips);
            // A bare title: the next full hour today.
            let p = preview(&d, "Физика", now).unwrap();
            assert_eq!(p.chips[..2], ["Сегодня".to_string(), "11:00–12:00".to_string()]);
        }

        #[test]
        fn every_placeholder_reads_as_tomorrow_at_one() {
            let now = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(9, 0, 0).unwrap();
            for lang in Lang::ALL {
                let d = data(lang);
                let t = crate::i18n::tr(lang);
                let p = preview(&d, t.qa_ph, now).unwrap_or_else(|| panic!("{lang:?}"));
                assert_eq!(p.chips[0], t.tomorrow, "{lang:?}: {:?}", p);
                assert!(p.chips[1].starts_with("13:00"), "{lang:?}: {:?}", p);
                assert!(!p.title.chars().any(|c| c.is_ascii_digit()), "{lang:?}: {}", p.title);
            }
        }

        #[test]
        fn shortcut_labels_and_choices() {
            use super::super::{chord_label, chord_or_default, CHORDS, DEFAULT_CHORD};
            assert_eq!(chord_or_default(""), DEFAULT_CHORD);
            assert_eq!(chord_or_default("alt+Space"), "alt+Space");
            assert_eq!(CHORDS[0], DEFAULT_CHORD);
            for c in CHORDS {
                assert!(c.parse::<global_hotkey::hotkey::HotKey>().is_ok(), "{c}");
            }
            if cfg!(target_os = "macos") {
                assert_eq!(chord_label(Lang::En, DEFAULT_CHORD), "⌥⇧Space");
                assert_eq!(chord_label(Lang::Ru, "control+shift+Space"), "⌃⇧Пробел");
                assert_eq!(chord_label(Lang::En, "super+shift+Space"), "⇧⌘Space");
            } else {
                assert_eq!(chord_label(Lang::En, DEFAULT_CHORD), "Alt+Shift+Space");
            }
            // None of the choices is one the system itself uses to switch keyboard layouts.
            let system: &[&str] = if cfg!(target_os = "macos") { &["control+Space", "control+alt+Space"] } else { &["super+Space", "super+shift+Space"] };
            assert!(CHORDS.iter().all(|c| !system.contains(c)), "{CHORDS:?}");
        }
    }
}
