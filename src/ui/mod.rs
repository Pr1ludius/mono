//! UI root and global behaviour (keyboard, clock, persistence, drag routing).

/// Round 17 — Settings → Data → AI assistants (MCP).
pub mod assistants;
/// Round 45 — Settings → Appearance → App icon.
pub mod app_icon;
pub mod backdrop;
/// Round 44 — the app icon on Mono's own pages.
pub mod brand;
pub mod calendars;
pub mod card;
pub mod customize;
pub mod datetime;
/// Round 17 — delete animations (dust in the calendar, a trash can in Settings).
pub mod delete_fx;
pub mod editor;
pub mod effects;
pub mod freetime_sheet;
pub mod icons;
pub mod import_sheet;
/// Round 40 — keep your data (web): persistent storage, the Home Screen card.
pub mod keep_data;
pub mod keys;
pub mod launch;
/// Round 17 — magnetic sliders.
pub mod magnet;
/// Round 19 — trackpad ticks for drags and swipes (Mac app).
pub mod haptics;
/// Round 19 — the "Open at login" row (Settings → General, the first-run setup).
pub mod login_row;
pub mod month;
/// Round 15 — Now mode.
pub mod now_mode;
pub mod onboarding;
pub mod overlays;
pub mod palette;
pub mod palette_editor;
// Round 42 — a phone's quick create.
pub mod quick_create;
pub mod settings;
pub mod settings_search;
pub mod share_sheet;
/// Round 15 — send to phone.
pub mod phone_qr;
pub mod subscribe_sheet;
pub mod sync_sheet;
pub mod templates_ui;
pub mod summary;
pub mod print;
pub mod sidebar;
pub mod widgets;
pub mod timegrid;
pub mod toolbar;
/// Round 16 — Settings → About → Updates.
pub mod updates;
// Round 19 — "What's new" after an update.
pub mod whats_new;
// Round 44 — the Christmas look and its December offer.
pub mod xmas;
pub mod year;

use chrono::{Datelike, Timelike};
use dioxus::prelude::*;
use serde::Deserialize;

use crate::model::{Theme, View};
use crate::platform;
use crate::state::{use_app, Anim, App};
use launch::THEME_JS;

thread_local! {
    /// Is the page / window visible? (Not a signal: nothing should re-render because of it.)
    static VISIBLE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Is the page / window visible right now? (For timers that should rest while it isn't.)
pub fn page_visible() -> bool {
    VISIBLE.with(|v| v.get())
}

thread_local! {
    static SAVE_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// When the oldest unsaved change happened (None = everything is saved).
    static DIRTY_SINCE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Write unsaved changes now (no-op when there are none). False if storage refused them.
pub fn flush_save(app: App) -> bool {
    if DIRTY_SINCE.with(|d| d.take()).is_none() {
        return true;
    }
    // The saved calendar couldn't be read: not written over (yet, see `state::user_changed`).
    if crate::state::saves_held() {
        return true;
    }
    let ok = platform::save(&app.data.peek());
    if ok {
        // A sync base that waited for a saved calendar (storage was full) can follow now.
        crate::sync::calendar_saved();
    }
    // Saved changes go to your other devices a moment later.
    crate::sync::local_changed(app);
    ok
}

/// Round 16 — a save that failed before "Restart to update" (`update::service::restart`):
/// the changes count as unsaved again, so the next change or quitting tries once more
/// (`flush_save` takes the mark before it writes).
#[cfg(feature = "desktop")]
pub fn mark_unsaved() {
    DIRTY_SINCE.with(|d| {
        if d.get().is_none() {
            d.set(Some(platform::mono_ms()));
        }
    });
}

/// One clock step: fire due reminders, and move `now` (only while visible) when the minute changed.
fn clock_tick(app: App) {
    let n = platform::now();
    app.check_reminders(n);
    app.check_summary(n);
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    crate::mac_notify::tick(app, n);
    crate::subscribe::refresh_due(app, false);
    // Round 16 — a day since the last look for an update? (Two times compared, nothing more.)
    #[cfg(feature = "desktop")]
    crate::update::tick(app);
    // Round 18 — the next event beside the menu bar's date ("через 25 мин"), also while hidden.
    #[cfg(feature = "desktop")]
    crate::tray::minute(app);
    // Round 19 — the "What's new" card still due (a flag while nothing is).
    whats_new::tick(app);
    // Round 44 — the Christmas offer, in the season (a date compared otherwise).
    xmas::tick(app);
    // Round 40 — the Home Screen card still due (web, iPhone / iPad Safari; a flag otherwise).
    keep_data::tick(app);
    if VISIBLE.with(|v| v.get()) {
        sync_now(app);
        // Your other devices' changes, about once a minute while you look.
        crate::sync::tick(app);
    }
}

/// Bring `now` up to the real time (e.g. before a menu action on a window that was hidden
/// overnight, while the clock didn't redraw anything).
pub fn sync_now(app: App) {
    let n = platform::now();
    let mut now = app.now;
    let cur = *now.peek();
    if (n.date(), n.hour(), n.minute()) != (cur.date(), cur.hour(), cur.minute()) {
        now.set(n);
    }
}

#[component]
pub fn Root() -> Element {
    let app = use_context_provider(App::init);
    crate::desktop::use_desktop_integration(app);
    use_hook(crate::sound::install);
    // Round 17 — delete animations.
    use_hook(delete_fx::install);
    // Round 15 — a focus session running before a reload / restart goes on.
    use_hook(move || widgets::restore_focus(app));
    use_hook(move || crate::sync::install(app));
    // Round 16 — updates: the desktop app looks a minute after start and then daily; the web
    // app hears from its service worker.
    #[cfg(feature = "desktop")]
    crate::update::use_updates(app);
    #[cfg(target_arch = "wasm32")]
    crate::update::use_web_updates(app);
    // Round 19 — "What's new" once after an update (both apps).
    whats_new::use_whats_new(app);
    // Round 40 — keep your data (web): persistent storage, the Home Screen card.
    keep_data::use_keep_data(app);
    // Round 17 — AI assistants (`Mono --mcp`) reach the calendar through this window.
    #[cfg(feature = "desktop")]
    crate::mcp::bridge::use_bridge(app);
    // Round 44 — and Claude in the browser and on the phone, through Mono's connector.
    #[cfg(feature = "desktop")]
    crate::mcp::connect::use_connector(app);

    // Persist changes: 0.6 s after the last one (typing a title doesn't rewrite the whole
    // calendar per key), at least every 3 s while changes keep coming, and at once when the
    // page / window goes away (see `flush_save`). A full storage is reported, not ignored.
    let first_save = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(true)));
    use_effect(move || {
        let _ = app.data.read();
        // The first run only sees what was just loaded: nothing to write, unless start-up
        // itself changed it.
        if first_save.replace(false) && !crate::state::INIT_DIRTY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let gen = SAVE_GEN.with(|g| {
            g.set(g.get() + 1);
            g.get()
        });
        let first = DIRTY_SINCE.with(|d| {
            let t = d.get().unwrap_or_else(platform::mono_ms);
            d.set(Some(t));
            t
        });
        if platform::mono_ms() - first > 3000.0 {
            if !flush_save(app) {
                let msg = app.t().storage_full;
                app.notify(msg, false);
            }
            return;
        }
        spawn(async move {
            platform::sleep_ms(600).await;
            if SAVE_GEN.with(|g| g.get()) == gen && !flush_save(app) {
                let msg = app.t().storage_full;
                app.notify(msg, false);
            }
        });
    });
    #[cfg(target_arch = "wasm32")]
    use_hook(move || platform::on_page_leave(move || { let _ = flush_save(app); }));

    // The first frame is on screen: fade out the start-up placeholder (web).
    use_effect(move || {
        document::eval("const b = document.getElementById('boot'); if (b) { b.classList.add('gone'); setTimeout(() => b.remove(), 450); }");
    });
    // …and lift the launch veil (Settings → Appearance → Launch animation, when on).
    launch::use_launch(app);

    // The clock: wakes once a minute, right as the minute changes (now-line, "today",
    // reminders). While the window is hidden nothing is redrawn — reminders still fire —
    // and the moment it is visible again everything catches up.
    use_future(move || async move {
        loop {
            let n = platform::now();
            let into = n.second() as u64 * 1000 + (n.nanosecond() / 1_000_000).min(999) as u64;
            // Never longer than a minute: after sleep / lid-open the wall clock is re-read.
            platform::sleep_ms((60_000u64.saturating_sub(into) + 40).clamp(200, 60_040) as u32).await;
            clock_tick(app);
        }
    });
    // Subscribed calendars: read the ones older than an hour, a moment after start (the first
    // frame comes first); from then on the minute clock looks after them.
    use_hook(move || {
        spawn(async move {
            platform::sleep_ms(3000).await;
            crate::subscribe::refresh_due(app, true);
        });
    });
    // Visible / focused: the background drifts only while you look at it (`html.idle`).
    // Round 19 — and while you use it: after 3 minutes with no pointer, key or wheel input
    // the drift rests too (`html.untouched`; measured: about 3% CPU with Mono left in front).
    // Round 37 — and so do the effects (effects.js: they ease to a stop; a fifth of a core).
    // One timer per 3 minutes of use, none while untouched.
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(
                "const r = document.documentElement;
                 // Round 34 — an iPhone or an iPad (or any screen with no mouse): what shows is
                 // what you look at. There document.hasFocus() stays false after Safari's own
                 // UI (Back, the share sheet, the address bar) until a button is tapped, and the
                 // drift and the effects stood still with the page in front of you.
                 const ios = /iP(hone|ad|od)/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
                 const looked = ios || matchMedia('(hover: none) and (pointer: coarse)').matches;
                 const u = () => { r.classList.toggle('idle', document.hidden || (!looked && !document.hasFocus())); dioxus.send(!document.hidden); };
                 addEventListener('focus', u); addEventListener('blur', u); document.addEventListener('visibilitychange', u); addEventListener('pageshow', u); u();
                 const QUIET = 180000; let last = performance.now(), qt = 0;
                 const arm = (ms) => { qt = setTimeout(() => { qt = 0; const left = QUIET - (performance.now() - last); if (left > 500) arm(left); else r.classList.add('untouched'); }, ms); };
                 const touch = () => { last = performance.now(); if (r.classList.contains('untouched')) r.classList.remove('untouched'); if (!qt) arm(QUIET); };
                 for (const t of ['pointermove', 'pointerdown', 'keydown', 'wheel']) addEventListener(t, touch, { capture: true, passive: true });
                 // (A finger: its touches and the scrolling it does wake them too; iOS stops
                 // sending pointer events once a touch scrolls.)
                 if (looked) for (const t of ['touchstart', 'scroll']) addEventListener(t, touch, { capture: true, passive: true });
                 // Round 37 — coming back counts as use too (the window in front again, the page
                 // shown again: a phone unlocked, a tab switched back to; the window resized):
                 // what rested goes on at once, not at the first move of the pointer.
                 addEventListener('focus', touch); addEventListener('resize', touch, { passive: true });
                 document.addEventListener('visibilitychange', () => { if (!document.hidden) touch(); });
                 // Round 37 — untouched, the now and live dots ring no more (style.css: three
                 // beats each minute; some 8 s of frames a minute under the glass, for no one): a
                 // ring that starts then is stopped on its first frame, where it is the dot itself,
                 // so nothing shows. One in flight ends as it would; touched again, the next minute's
                 // rings as before (nothing starts over on the wake).
                 document.addEventListener('animationstart', (e) => {
                   if (e.animationName !== 'ring' || !r.classList.contains('untouched')) return;
                   try { for (const a of e.target.getAnimations({ subtree: true })) if (a.animationName === 'ring' && a.playState !== 'finished') a.cancel(); } catch (_) {}
                 }, true);
                 arm(QUIET);
                 await new Promise(() => {});",
            );
            while let Ok(visible) = ev.recv::<bool>().await {
                let was = VISIBLE.with(|v| v.replace(visible));
                if visible && !was {
                    clock_tick(app);
                }
            }
        });
    });

    // Round 19 — a sheet opening (⌘, Settings, ⌘K, import, print) closes a sidebar calendar's
    // ⋯ menu and the "+" menu: they would stay drawn above it and take the first Escape.
    let sheet_open = use_memo(move || {
        let u = app.ui.read();
        u.settings || u.palette || u.import || u.print
    });
    use_effect(move || {
        if sheet_open() {
            let open = {
                let u = app.ui.peek();
                u.cal_menu.is_some() || u.others_menu.is_some()
            };
            if open {
                app.with_ui(|u| {
                    u.cal_menu = None;
                    u.others_menu = None;
                });
            }
        }
    });

    // Public holidays as a calendar: follow the chosen country, the language and the year.
    // (The calendar's own `source` is part of the key: an undo can bring back an older
    // version of it, which is then brought up to date again.)
    let holiday_key = use_memo(move || {
        let d = app.data.read();
        let current = d.calendars.iter().find(|c| crate::holiday_cal::is_holidays(c)).and_then(|c| c.source.clone());
        (d.settings.holidays.clone(), d.settings.lang, app.today().year(), current)
    });
    use_effect(move || {
        let (pref, lang, _, _) = holiday_key();
        let country = crate::holiday_cal::chosen_country(&pref);
        let today = app.now.peek().date();
        let changed = {
            // Compare first: write (and re-render) only when something differs.
            let mut copy = app.data.peek().clone();
            crate::holiday_cal::sync(&mut copy, country.as_deref(), lang, today)
        };
        if changed {
            let mut data = app.data;
            crate::holiday_cal::sync(&mut data.write(), country.as_deref(), lang, today);
        }
    });

    // The morning summary card: on the first look at Mono each day (also when it stayed
    // open overnight — the date changes under it).
    let day = use_memo(move || {
        let n = app.now.read();
        (n.date(), n.hour() >= 5)
    });
    use_effect(move || {
        let _ = day();
        let due = crate::summary::card_due(&app.data.peek(), *app.now.peek());
        if due && !app.ui.peek().tour.is_some() {
            let today = app.now.peek().date();
            let mut data = app.data;
            data.write().settings.summary_seen = Some(today);
            app.with_ui(|u| u.summary = true);
            crate::sound::play_summary(&app.data.peek().settings, false);
        }
    });

    // Reflect the theme and palette on <html>. Switching: the panels' colours glide over and
    // the new background sweeps in as a circle from the click, under the glass (THEME_JS).
    // (Memos: these effects run when their own setting changes, not on every edit.)
    // The user's own palettes as a style sheet (Settings → Appearance; see palette_gen),
    // in place before the theme effect below may switch to one of them.
    let own_palettes = use_memo(move || app.data.read().settings.custom_palettes.clone());
    use_effect(move || {
        document::eval(&crate::palette_gen::style_js(&own_palettes()));
    });
    let theme_palette = use_memo(move || {
        let d = app.data.read();
        (d.settings.theme_at(*app.now.read()), d.settings.palette.attr(), d.settings.day_night)
    });
    // Day and night: how bright each corner's light is now (style.css, --lit1 / --lit2).
    let lit = use_memo(move || app.data.read().settings.day_night.then(|| crate::daylight::corners(*app.now.read())));
    use_effect(move || {
        let js = match lit() {
            Some((a, b)) => format!("r.dataset.lit='1';r.style.setProperty('--lit1','{:.2}');r.style.setProperty('--lit2','{:.2}');", a as f64 / 100.0, b as f64 / 100.0),
            None => "delete r.dataset.lit;".to_string(),
        };
        document::eval(&format!("const r=document.documentElement;{js}"));
    });
    use_effect(move || {
        let (theme, palette, day_night) = theme_palette();
        // (Kept for index.html, which picks the theme before the first paint.)
        let sun = match day_night {
            true => {
                let (r, s) = crate::daylight::today(*app.now.peek());
                format!("[{r:.0}, {s:.0}]")
            }
            false => "0".to_string(),
        };
        let name = match theme {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        };
        let mut origin_sig = app.theme_origin;
        let origin = *origin_sig.peek();
        if origin.is_some() {
            origin_sig.set(None);
        }
        let (x, y, animate) = match origin {
            Some((x, y)) => (x, y, true),
            None => (0.0, 0.0, false),
        };
        document::eval(&format!(
            r#"{THEME_JS}(function(){{
  const root = document.documentElement;
  try {{ localStorage.setItem('mono.look', JSON.stringify({{ t: '{name}', p: '{palette}', a: 1, s: {sun} }})); }} catch (e) {{}}
  if (root.dataset.theme === '{name}' && root.dataset.palette === '{palette}') return;
  const set = () => {{ root.dataset.theme = '{name}'; root.dataset.palette = '{palette}'; }};
  window.__monoTheme(set, {animate}, {x}, {y}, {day_night} && !{animate});
}})();"#
        ));
    });
    // Round 25 — the switch's sound: with sounds on, the audio engine starts once beforehand, at
    // rest (its first start, paid by the first sound, held the switch's first frame ~150 ms).
    let sound_on = use_memo(move || app.data.read().settings.sound);
    use_effect(move || {
        if sound_on() {
            crate::sound::warm();
        }
    });

    // The active look (Settings → Customization): background, fonts, density … on <html>.
    backdrop::use_backdrop(app);
    // Living effects (Settings → Effects): water, smoke, storm along and behind the glass.
    effects::use_effects(app);
    // Round 17 — sliders are pulled onto round values while dragged.
    magnet::use_magnets();
    // Round 19 — trackpad ticks for drags and swipes (only a test copy's self-test runs here).
    haptics::use_haptics(app);
    #[cfg(feature = "update-test")]
    login_row::use_autotest(app);
    #[cfg(feature = "update-test")]
    settings::use_test_open(app);
    // Is there a rounded system font to offer (Settings → Customization → Font)?
    use_hook(customize::detect_rounded_font);

    // The clock follows the chosen time zone.
    let tz = use_memo(move || app.data.read().settings.time_zone.clone());
    use_effect(move || {
        platform::set_time_zone(tz().as_deref());
        let n = platform::now();
        let mut now = app.now;
        if *now.peek() != n {
            now.set(n);
        }
    });

    // Text size → `--ts` on <html> (every font size in style.css is scaled by it), and a copy
    // for index.html's start-up script so the first frame already has it.
    let text_scale = use_memo(move || app.data.read().settings.text_scale());
    use_effect(move || {
        let ts = text_scale();
        document::eval(&format!(
            "const r=document.documentElement;r.style.setProperty('--ts','{ts}');r.classList.toggle('ts-big',{big});r.classList.toggle('ts-small',{small});\
             try{{localStorage.setItem('mono.ts','{ts}')}}catch(e){{}}",
            big = ts > 1.05,
            small = ts < 0.95,
        ));
    });

    // Battery saver → `html.low-power` (see style.css).
    let saver = use_memo(move || app.data.read().settings.battery_saver);
    use_effect(move || {
        document::eval(&format!("document.documentElement.classList.toggle('low-power', {});", saver()));
    });

    let lang = use_memo(move || app.data.read().settings.lang);
    use_effect(move || {
        document::eval(&format!("document.documentElement.lang='{}';", lang().code()));
    });

    // Opened through a share link (`…#share=m1.…`), at start or later in an open tab
    // (following a link to the same page only changes the hash): show the shared calendar.
    use_hook(move || {
        #[cfg(target_arch = "wasm32")]
        spawn(async move {
            let mut ev = document::eval(
                "const f = () => { if (location.hash.indexOf('share=') >= 0) dioxus.send(location.hash); };
                 f(); addEventListener('hashchange', f);
                 await new Promise(() => {});",
            );
            while let Ok(hash) = ev.recv::<String>().await {
                share_sheet::open_link(app, &hash);
            }
        });
    });

    // Follow the OS light/dark preference (resolves Theme::System).
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(
                "const m = window.matchMedia ? matchMedia('(prefers-color-scheme: dark)') : null;
                 dioxus.send(m ? m.matches : true);
                 if (m) m.addEventListener('change', e => dioxus.send(e.matches));
                 await new Promise(() => {});",
            );
            while let Ok(dark) = ev.recv::<bool>().await {
                let mut s = app.system_dark;
                s.set(dark);
            }
        });
    });

    // Pointer moves (only during a drag, at most once a frame), releases and trackpad swipes:
    // listened to in the page so idle mouse movement costs nothing (on the Mac, each event
    // sent to Rust is a round-trip between processes).
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(POINTER_JS);
            while let Ok(m) = ev.recv::<PointerMsg>().await {
                match m.t.as_str() {
                    "m" => {
                        if app.drag.peek().is_some() {
                            app.drag_move((m.x, m.y));
                            haptics::drag_moved(app);
                        }
                    }
                    "u" => {
                        haptics::drag_over();
                        if app.drag.peek().is_some() {
                            app.drag_end();
                        }
                    }
                    "c" => {
                        haptics::drag_over();
                        if app.drag.peek().is_some() {
                            app.drag_cancel();
                        }
                    }
                    // Round 19 — a finger held still: the drag it pressed on starts.
                    "lp" => {
                        if app.drag.peek().is_some() {
                            app.drag_long_press();
                        }
                    }
                    "nav" => {
                        // Round 19 — a touch swipe: whatever the finger pressed on is no drag.
                        if app.drag.peek().as_ref().is_some_and(|d| !d.active) {
                            app.drag_cancel();
                        }
                        app.navigate(if m.x > 0.0 { 1 } else { -1 });
                        haptics::page_turned(app);
                    }
                    _ => {}
                }
            }
        });
    });

    // Round 42 — a phone's new event: its box on the grid and its compact sheet.
    quick_create::use_quick_create(app);

    // Global keyboard shortcuts.
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(KEY_JS);
            while let Ok(k) = ev.recv::<KeyMsg>().await {
                handle_key(app, k);
            }
        });
    });

    let ui = app.ui.read();
    let sidebar = if ui.sidebar { "" } else { "no-sidebar" };
    // Round 19 — the sidebar slides in and out (style.css, "sidebar toggle"), but only once it
    // has been toggled: not on the first frame, whichever way it starts.
    let sb_first = use_hook(|| ui.sidebar);
    let sb_moved = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(false)));
    if ui.sidebar != sb_first {
        sb_moved.set(true);
    }
    let sb_moved = if sb_moved.get() { "sb-moved" } else { "" };
    let insp = if ui.sel.is_some() && ui.editing { "has-inspector" } else { "" };
    let dragging = use_memo(move || app.drag.read().as_ref().map(|d| d.active).unwrap_or(false))();
    let drag_class = if dragging { "is-dragging" } else { "" };
    let mut dropping = use_signal(|| false);
    let (dim_class, work) = {
        let st = &app.data.read().settings;
        (if st.dim_past { "" } else { "no-dim-past" }, st.work_hours)
    };
    // A calendar open as a project tints the main panel with its colour.
    let main_class = {
        let d = app.data.read();
        match d.focus() {
            Some(f) => format!("main focus-mode {}", d.cal_class(f)),
            None => "main".to_string(),
        }
    };
    let mut drop_seq = use_signal(|| 0u64);
    drop(ui);

    rsx! {
        div {
            class: "app {sidebar} {sb_moved} {insp} {drag_class} {dim_class}",
            style: "--work-start: {work.0}; --work-end: {work.1};",
            // Drop calendar files / task lists anywhere to import them.
            ondragover: move |e: DragEvent| {
                e.prevent_default();
                let n = *drop_seq.peek() + 1;
                drop_seq.set(n);
                if !*dropping.peek() {
                    dropping.set(true);
                }
                // dragleave is noisy across child elements: hide when dragover stops instead.
                spawn(async move {
                    platform::sleep_ms(350).await;
                    if *drop_seq.peek() == n {
                        dropping.set(false);
                    }
                });
            },
            ondrop: move |e: DragEvent| {
                e.prevent_default();
                dropping.set(false);
                let files = e.data().data_transfer().files();
                if files.is_empty() {
                    return;
                }
                spawn(async move {
                    let mut got = vec![];
                    let mut failed = vec![];
                    for f in files {
                        match f.read_bytes().await {
                            Ok(b) => got.push((f.name(), std::rc::Rc::new(b.to_vec()))),
                            // Folders, file promises, unreadable files: say so in the sheet.
                            Err(_) => failed.push(format!("{} — {}", f.name(), app.t().import_failed)),
                        }
                    }
                    app.with_ui(|u| u.import_errors.extend(failed));
                    app.open_import(got);
                });
            },
            div { class: "backdrop",
                div { class: "bg-photo" }
                div { class: "bg-anim" }
                div { class: "blob b1" }
                div { class: "blob b2" }
                div { class: "blob b3" }
                div { class: "grain" }
            }
            div { class: "sb-scrim", onclick: move |_| app.with_ui(|u| u.sidebar = false) }
            sidebar::Sidebar {}
            // Round 19 — behind the first-run setup: out of reach of Tab (see Sidebar).
            main { class: "{main_class}", inert: (!app.data.read().settings.onboarded).then_some("true"),
                toolbar::Toolbar {}
                Stage {}
            }
            card::EventCard {}
            editor::Inspector {}
            palette::Palette {}
            settings::SettingsSheet {}
            import_sheet::ImportSheet {}
            calendars::CalMenu {}
            calendars::OthersMenu {}
            summary::SummaryCard {}
            // Round 40 — "Add Mono to your Home Screen" (iPhone / iPad Safari). Off for now:
            // the installed phone version isn't ready yet, only the web one is. Set
            // `keep_data::SHOW_INSTALL_HINT` back to true to bring the card back.
            if keep_data::SHOW_INSTALL_HINT { keep_data::KeepHint {} }
            // Round 15 — Now mode (above the calendar, below sheets and the palette).
            now_mode::NowMode {}
            print::PrintSheet {}
            // Round 15 — Find free time.
            freetime_sheet::FreeTimeSheet {}
            share_sheet::ShareSheet {}
            share_sheet::IncomingSheet {}
            phone_qr::PhoneSheet {}
            subscribe_sheet::SubscribeSheet {}
            onboarding::Tour {}
            // Round 15 — "Save as template…"
            templates_ui::SaveTemplateSheet {}
            // Round 19 — "What's new" after an update.
            whats_new::WhatsNew {}
            xmas::XmasOffer {}
            overlays::Help {}
            overlays::ChoiceDialog {}
            overlays::ToastView {}
            overlays::ReminderBanner {}
            overlays::DragLayer {}
            if dropping() {
                div { class: "drop-overlay",
                    div { class: "drop-overlay-card",
                        icons::Icon { i: icons::I::Upload, size: 30.0 }
                        "{app.t().drop_files}"
                    }
                }
            }
        }
        // Round 45 — outside the app: on a computer the app shows as a small live copy of
        // itself in the first run's window (style.css, html.ob-wide .app), which a setup inside it
        // would shrink with it.
        onboarding::Onboarding {}
        // Above the first-run setup: a phone that opens a pairing link joins first.
        sync_sheet::JoinSheet {}
        // Outside the app: the only thing on paper when printing.
        print::PrintView {}
    }
}

#[component]
fn Stage() -> Element {
    let app = use_app();
    let ui = app.ui.read();
    let view = ui.view;
    let seq = ui.nav_seq;
    let anim = match ui.anim {
        Anim::Fade => "anim-fade",
        Anim::Next => "anim-next",
        Anim::Prev => "anim-prev",
        Anim::Zoom => "anim-zoom",
    };
    drop(ui);

    // Two-finger horizontal swipe on a trackpad flips to the previous / next period.
    rsx! {
        // Horizontal trackpad swipes over the stage change the period (handled in POINTER_JS).
        div { class: "stage",
            match view {
                View::Day | View::Days | View::Week => rsx! { timegrid::TimeGrid { seq, anim: anim.to_string() } },
                View::Month => rsx! { month::MonthView { key: "{seq}", anim: anim.to_string() } },
                View::Year => rsx! { year::YearView { key: "{seq}", anim: anim.to_string() } },
            }
        }
    }
}

#[derive(Deserialize, Debug)]
struct PointerMsg {
    t: String,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
}

const POINTER_JS: &str = r#"
let drag = false, raf = 0, last = null;
window.__monoDrag = (v) => { drag = v; if (!v) last = null; };
const flush = () => { raf = 0; if (drag && last) dioxus.send({ t: 'm', x: last[0], y: last[1] }); };
// Round 19 — touch. A finger moves an event, a task or a new event's range only after a long
// press (held still for 420 ms, as in iPhone Calendar); until then the page scrolls under it
// (touch-action: pan-y in style.css), and once the press has taken, scrolling stops for that
// touch (a non-passive touchmove). A sideways swipe over the calendar turns the page (one page a
// swipe, like the trackpad's); Round 31: the page follows the finger and turns when it is let go
// (pageFollow, below). Mouse and pen drag at once, as before.
let lpT = 0, lpAt = null, tHold = false, sw = null;
const lpStop = () => { if (lpT) { clearTimeout(lpT); lpT = 0; } };
addEventListener('pointerdown', (e) => {
  if (e.pointerType !== 'touch') return;
  // (A second finger: the page that followed the first goes back.)
  if (sw && sw.on) pageFollow.end(sw, true);
  lpStop(); tHold = false;
  const t = e.target && e.target.closest ? e.target : null;
  lpAt = [e.clientX, e.clientY];
  sw = t && t.closest('.stage') && e.isPrimary ? { x: e.clientX, y: e.clientY, on: false } : null;
  if (t && t.closest('.ev, .ad-chip, .mv-chip, .task, .tg-col')) {
    lpT = setTimeout(() => {
      lpT = 0; tHold = true; sw = null;
      dioxus.send({ t: 'lp' });
      // (Chrome blocks — and logs — a vibration before the page's first tap: none then.)
      const ua = navigator.userActivation;
      try { if (navigator.vibrate && (!ua || ua.hasBeenActive)) navigator.vibrate(8); } catch (_) {}
    }, 420);
  }
}, { passive: true });
addEventListener('touchmove', (e) => { if ((tHold || (sw && sw.on) || drawer.held()) && e.cancelable) e.preventDefault(); }, { passive: false });
addEventListener('contextmenu', (e) => { if (tHold || lpT) e.preventDefault(); });
addEventListener('pointermove', (e) => {
  if (e.pointerType === 'touch' && lpAt) {
    const dx = e.clientX - lpAt[0], dy = e.clientY - lpAt[1];
    if (lpT && dx * dx + dy * dy > 64) lpStop();
    if (sw && !tHold && e.isPrimary) {
      const sx = e.clientX - sw.x, sy = e.clientY - sw.y;
      // Sideways first: the page follows from here on (and the page doesn't scroll meanwhile);
      // up or down first: it scrolls, no swipe.
      if (!sw.on) {
        if (Math.abs(sx) > 10 && Math.abs(sx) > 1.5 * Math.abs(sy)) pageFollow.on(sw);
        else if (Math.abs(sy) > 12) sw = null;
      }
      if (sw && sw.on) pageFollow.move(sw, e, sx);
    }
  }
  if (!drag) return;
  if (e.buttons === 0) { dioxus.send({ t: 'u' }); return; }   // released outside the window
  last = [e.clientX, e.clientY];
  if (!raf) {
    raf = requestAnimationFrame(flush);
    // Where frames are paused (a background window), still deliver it.
    setTimeout(() => { if (raf) { cancelAnimationFrame(raf); flush(); } }, 60);
  }
}, { passive: true });
// Every release / cancel is passed on: a press may have started a drag a moment ago.
const touchEnd = () => { lpStop(); tHold = false; sw = null; lpAt = null; };
addEventListener('pointerup', () => { if (sw && sw.on) pageFollow.end(sw, false); touchEnd(); dioxus.send({ t: 'u' }); }, { passive: true });
addEventListener('pointercancel', () => { if (sw && sw.on) pageFollow.end(sw, true); touchEnd(); dioxus.send({ t: 'c' }); }, { passive: true });
// Round 29 — iOS brings up the on-screen keyboard only for a field focused inside the touch itself,
// and a new event's title is focused once Rust has made the event (after the finger's pointerup):
// a tap on the grid made the event and its editor, with no keyboard. So a touch on the grid that
// makes an event (a tap, or a long press, moved or not) focuses a hidden stand-in field as the
// finger lifts (touchend): the keyboard comes up, and the title takes the focus from it when it is
// there (iOS keeps the keyboard up when the focus goes from one field to another). The stand-in
// goes then, or after 1.5 s if nothing took the focus. Not where a tap only closes the editor or
// the card, or deselects; never with a mouse, a pen or a trackpad (no touch events), or elsewhere.
if (/iP(hone|ad|od)/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)) {
  let kb = null;
  const kbPrime = () => {
    const f = document.createElement('input');
    f.type = 'text'; f.tabIndex = -1; f.className = 'kb-prime';
    f.setAttribute('aria-hidden', 'true'); f.setAttribute('autocomplete', 'off');
    f.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;margin:0;padding:0;border:0;opacity:0;font-size:16px;pointer-events:none;caret-color:transparent';
    document.body.appendChild(f);
    let tm = 0;
    const gone = () => { clearTimeout(tm); f.removeEventListener('blur', gone); f.remove(); };
    f.addEventListener('blur', gone);
    try { f.focus({ preventScroll: true }); } catch (_) { f.focus(); }
    tm = setTimeout(() => { if (document.activeElement === f) f.blur(); else gone(); }, 1500);
  };
  addEventListener('touchstart', (e) => {
    kb = null;
    const t = e.touches.length === 1 && e.target && e.target.closest ? e.target : null;
    if (!t || !t.closest('.stage .tg-col') || t.closest('.ev, .ad-chip, .task')) return;
    kb = { x: e.touches[0].clientX, y: e.touches[0].clientY, at: performance.now(), moved: 0 };
  }, { passive: true });
  addEventListener('touchmove', (e) => {
    if (!kb || kb.moved || !e.touches.length) return;
    const dx = e.touches[0].clientX - kb.x, dy = e.touches[0].clientY - kb.y;
    if (dx * dx + dy * dy > 64) kb.moved = performance.now() - kb.at;
  }, { passive: true });
  addEventListener('touchcancel', () => { kb = null; }, { passive: true });
  addEventListener('touchend', (e) => {
    const k = kb; kb = null;
    if (!k || e.touches.length) return;
    // (Moved before the long press: a scroll or a swipe, no event.)
    if (k.moved && k.moved < 420) return;
    if (document.querySelector('.app.has-inspector, .event-card, .stage .selected, .tour, .onboard')) return;
    // (Round 42: a phone's new event opens its compact sheet without the keyboard: its title is
    // focused only when tapped, ui/quick_create.rs.)
    if (matchMedia('(max-width: 640px)').matches) return;
    kbPrime();
  }, { passive: true });
}
// Round 35 — a tap on an event opens its card as the finger lifts (pointerup), and iOS sends the
// tap's click a moment later to whatever is under the finger then: the card, when it opens
// there. On an iPhone on its side the click landed on the card's Edit and opened the editor; in
// a card's row of buttons it could as well have been Delete. A click that comes of a touch on the
// calendar and lands in the card, the editor or a sheet that came up meanwhile is let go.
// Touch only (a mouse's click goes where it was pressed).
{
  let down = null;
  addEventListener('pointerdown', (e) => {
    down = e.pointerType === 'touch' && e.target && e.target.closest && e.target.closest('.stage') ? e.timeStamp : null;
  }, { capture: true, passive: true });
  addEventListener('click', (e) => {
    const at = down;
    down = null;
    if (at == null || e.timeStamp - at > 1000) return;
    const t = e.target && e.target.closest ? e.target : null;
    if (t && t.closest('.event-card, .inspector, .modal-wrap')) { e.preventDefault(); e.stopImmediatePropagation(); }
  }, { capture: true });
}
// Sidebar: while the pointer is over the calendar lists, showing or hiding a calendar can
// change what sits above them (the header's "next up", Up next). Hold the lists still — a gap
// above them for what shrank, scrolling for what grew — so the next click lands on the same
// row (WebKit has no scroll anchoring, and it never helps at the top). Let go on leaving.
let hold = null;
const holdFix = () => {
  if (!hold || !hold.sec.isConnected) return;
  const s = hold.sec;
  const d = s.getBoundingClientRect().top - hold.top;
  if (Math.abs(d) < 0.5) return;
  // Its own margin may change too (`.mini + .sb-section` once Up next is gone).
  const cur = parseFloat(getComputedStyle(s).marginTop) || 0;
  s.style.marginTop = '';
  const natural = parseFloat(getComputedStyle(s).marginTop) || 0;
  let want = cur - d;
  if (want < natural) { hold.sb.scrollTop += natural - want; want = natural; }
  s.style.marginTop = want > natural ? want + 'px' : '';
};
const holdEnd = () => {
  if (!hold) return;
  hold.mo.disconnect();
  hold.sb.removeEventListener('scroll', hold.onScroll);
  hold.sec.style.marginTop = '';
  hold.sb.style.overflowAnchor = '';
  hold = null;
};
addEventListener('pointerover', (e) => {
  const t = e.target;
  const sec = t && t.closest && t.closest('.sb-scroll .cat-filter');
  if (!sec || hold) return;
  const sb = sec.closest('.sb-scroll');
  const first = sb.querySelector('.cat-filter');
  const h = { sb, sec: first, top: first.getBoundingClientRect().top };
  h.onScroll = () => { if (hold === h) h.top = h.sec.getBoundingClientRect().top; };
  h.mo = new MutationObserver(holdFix);
  h.mo.observe(sb, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class'] });
  sb.addEventListener('scroll', h.onScroll, { passive: true });
  sb.style.overflowAnchor = 'none';
  hold = h;
}, { passive: true });
addEventListener('pointerout', (e) => {
  if (!hold) return;
  const to = e.relatedTarget;
  if (!to || !to.closest || !to.closest('.sb-scroll .cat-filter')) holdEnd();
}, { passive: true });
// Two-finger horizontal swipe over the calendar = previous / next period, one page a swipe.
// Round 18: after a flick the trackpad goes on sending its momentum for a second or more, and
// a fixed 0.7 s lock let a strong flick turn a second page just as the first one settled. Once
// a page has turned, the rest of that swipe turns no more: turning waits for a pause in the
// scrolling (150 ms) or a new swipe, one the other way or one pushing clearly harder than the
// momentum fading out (a new swipe starts slow, so `floor` drops under it).
let acc = 0, turned = false, turnedAt = 0, turnDir = 0, floor = 0, lastWheel = 0;
addEventListener('wheel', (e) => {
  if (drag || !e.target || !e.target.closest || !e.target.closest('.stage')) return;
  const now = performance.now(), quiet = now - lastWheel > 150;
  lastWheel = now;
  if (Math.abs(e.deltaX) <= Math.abs(e.deltaY) * 1.3) return;
  const mag = Math.abs(e.deltaX), dir = Math.sign(e.deltaX);
  if (turned) {
    if (quiet || (dir !== turnDir && mag > 4) || (now - turnedAt > 300 && mag > floor * 3 + 8)) { turned = false; acc = 0; }
    else { floor = Math.min(floor, mag); return; }
  }
  acc = (Math.sign(acc) !== dir) ? e.deltaX : acc + e.deltaX;
  if (Math.abs(acc) > 110) { dioxus.send({ t: 'nav', x: acc }); acc = 0; turned = true; turnedAt = now; turnDir = dir; floor = mag; }
}, { passive: true });
// Round 19 — where the toolbar ends, as --tb-bottom on <html>: on a tablet the editor panel and
// on a phone the toast (while a card is open) start below it (style.css, "screens").
const tbWatch = () => {
  if (!window.ResizeObserver) return;
  const tb = document.querySelector('.main .toolbar');
  if (!tb) { setTimeout(tbWatch, 400); return; }
  const put = () => {
    const b = tb.getBoundingClientRect().bottom;
    if (b > 0) document.documentElement.style.setProperty('--tb-bottom', Math.round(b) + 'px');
  };
  const ro = new ResizeObserver(() => {
    if (!tb.isConnected) { ro.disconnect(); tbMoved.off(); setTimeout(tbWatch, 100); return; }
    put();
  });
  ro.observe(tb);
  tbMoved.on(tb, put);
};
// Round 34 — the toolbar can move without changing size (a phone's safe area set late, as in the
// installed app's first run after the setup; the window turned or resized): its size alone left
// --tb-bottom 62 px short there, and the toast came in over the view switcher. Measured again
// when the window or the visible part of it changes, the page is shown again, and (on a touch
// screen) once a tap has been handled, a frame later, before anything it opens is drawn.
const tbMoved = (() => {
  let tb = null, put = null, raf = 0;
  const go = () => { raf = 0; if (tb && tb.isConnected && put) put(); };
  const soon = () => { if (!raf && put) raf = requestAnimationFrame(go); };
  const later = () => { soon(); setTimeout(soon, 350); };
  addEventListener('resize', later, { passive: true });
  addEventListener('orientationchange', later, { passive: true });
  addEventListener('pageshow', later, { passive: true });
  if (window.visualViewport) visualViewport.addEventListener('resize', later, { passive: true });
  if (matchMedia('(hover: none) and (pointer: coarse)').matches) addEventListener('pointerdown', soon, { capture: true, passive: true });
  return { on(el, f) { tb = el; put = f; later(); }, off() { tb = null; put = null; } };
})();
tbWatch();
// Round 20 — the app element, found once (it may not exist yet) and again whenever it is replaced:
// each watcher below sets itself up on the element it gets and hands back how to let go of it,
// which runs before it is set up on the next one (no observer or wrapper is left on a stale one).
const onApp = (setup) => {
  let cur = null, done = null, mo = null;
  const look = (tries) => {
    const app = document.querySelector('.app');
    if (!app) { if (tries < 60) setTimeout(() => look(tries + 1), 400); return; }
    if (app === cur) return;
    if (done) { try { done(); } catch (_) {} }
    cur = app; done = null;
    try { done = setup(app) || null; } catch (_) {}
    if (mo) mo.disconnect();
    mo = new MutationObserver(() => { if (!cur.isConnected) look(0); });
    if (app.parentNode) mo.observe(app.parentNode, { childList: true });
  };
  look(0);
};
// Round 21 — a panel's own look during the sidebar's slide (the toolbar's glass, the schedule's
// sheet): its left edge goes with the calendar column, its right end stays where the panel ends,
// rounded, with the gutter beside it, in every frame (it never reaches past the window's edge).
// Two empty copies of its look: `a` goes with the column, shown up to a line that stands still
// just before the right corners; `b` stands at the right end, shown from that line on. Their
// layer `g` stands still in the window (in `host`, before `before`; when the host goes with the
// column, `rides`, it undoes the column's slide: o0 → o1, where the column stands against its
// layout now and at the end), and `a` takes the column's slide, with the slide's own duration and
// easing on the compositor, so the line and the right end stand still in every frame the column
// moves, the left edge goes with it, and the two copies meet exactly. The
// panel's own background, border, shadow and blur are off meanwhile (.sb-ghost, style.css).
// dy0: the panel's own vertical glide (the schedule, when the toolbar changes rows), if any.
// Round 22 — ex.dh0: its height's change, if any (the copies start that much taller or shorter
// and ease to its own: the toolbar's glass taking its second row, opening, and the sheet's top
// gliding while its bottom stays where it is); ex.P: where the panel stands at the end, when that
// is not where it stands now.
const sbGhost = (panel, host, before, rides, z, o0, o1, opt0, dy0, ex) => {
  const main = panel.closest('.main');
  // Held at their end until the slide's own end lets go of them (its animationend), whichever
  // of the two a frame's timing ends first.
  const opt = { ...opt0, fill: 'forwards' };
  if (!main) return null;
  const dh0 = (ex && ex.dh0) || 0;
  const P = (ex && ex.P) || panel.getBoundingClientRect(), M = main.getBoundingClientRect();
  // The right end: the calendar column's, where it stands at the end (its layout box).
  const R = M.right - o0;
  const c = getComputedStyle(panel);
  const look = 'box-sizing:border-box;position:absolute;margin:0;padding:0;pointer-events:none;animation:none;transition:none;';
  let css = '';
  for (const p of ['background-color', 'background-image', 'background-size', 'background-position', 'background-repeat', 'box-shadow', '-webkit-backdrop-filter', 'backdrop-filter',
    'border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius']) { const v = c.getPropertyValue(p); if (v) css += p + ':' + v + ';'; }
  for (const s of ['top', 'right', 'bottom', 'left']) css += 'border-' + s + ':' + c.getPropertyValue('border-' + s + '-width') + ' ' + c.getPropertyValue('border-' + s + '-style') + ' ' + c.getPropertyValue('border-' + s + '-color') + ';';
  const rr = Math.max(parseFloat(c.borderTopRightRadius) || 0, parseFloat(c.borderBottomRightRadius) || 0);
  const g = document.createElement('div');
  g.className = 'sb-ghost-layer';
  g.setAttribute('aria-hidden', 'true');
  g.style.cssText = 'position:absolute;left:0;top:0;width:0;height:0;margin:0;padding:0;border:0;overflow:visible;pointer-events:none;z-index:' + z + ';';
  host.insertBefore(g, before);
  const gq = g.getBoundingClientRect(), gx = gq.left - (rides ? o0 : 0), gy = gq.top;
  const L0 = P.left, L1 = P.left + (o1 - o0), minL = Math.min(L0, L1), EX = 160;
  const m = Math.round(R - rr - 6), top = Math.min(P.top, P.top + dy0) - EX, h = P.height + Math.abs(dy0) + Math.max(0, dh0) + 2 * EX;
  const box = (l, t, w, hh, extra) => 'left:' + l + 'px;top:' + t + 'px;width:' + w + 'px;height:' + hh + 'px;' + extra;
  const w1 = document.createElement('div'), w2 = document.createElement('div'), a = document.createElement('div'), b = document.createElement('div');
  const wl = minL - EX;
  w1.style.cssText = look + 'overflow:hidden;' + box(wl - gx, top - gy, m - wl, h, '');
  w2.style.cssText = look + 'overflow:hidden;' + box(m - gx, top - gy, R + EX - m, h, '');
  const glass = panel.classList.contains('glass');
  // Round 24 — a frosted panel (the toolbar's glass): two copies side by side each blurred what
  // the other drew beside their line (a backdrop filter samples up to its blur's reach around
  // each point, the other copy's tint included), so the right end looked darker and more
  // saturated for the slide. Now its glass (blur, tint, sheen) is one copy, G, that stands still
  // with its own right end, inside a rounded clip, Wc, that goes with the column (its left edge
  // and corners): G is the panel's own glass in every frame. The two copies, a and b, keep only
  // what is drawn over it (border, inset lines, shadows: no backdrop, so their line never shows),
  // over G as the panel's own are over its glass.
  const bfv = c.getPropertyValue('-webkit-backdrop-filter') || c.getPropertyValue('backdrop-filter');
  const frost = !!bfv && bfv !== 'none';
  let G = null, Wc = null;
  if (frost) {
    let bg = '', rad = '', clear = '', bfc = '';
    for (const p of ['background-color', 'background-image', 'background-size', 'background-position', 'background-repeat']) { const v = c.getPropertyValue(p); if (v) bg += p + ':' + v + ';'; }
    for (const p of ['border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius']) { const v = c.getPropertyValue(p); if (v) rad += p + ':' + v + ';'; }
    for (const p of ['-webkit-backdrop-filter', 'backdrop-filter']) { const v = c.getPropertyValue(p); if (v) bfc += p + ':' + v + ';'; }
    // (G's border: the panel's widths, clear, so its tint and sheen sit as the panel's do.)
    for (const x of ['top', 'right', 'bottom', 'left']) clear += 'border-' + x + ':' + c.getPropertyValue('border-' + x + '-width') + ' solid transparent;';
    let lines = 'box-shadow:' + (c.getPropertyValue('box-shadow') || 'none') + ';' + rad;
    for (const x of ['top', 'right', 'bottom', 'left']) lines += 'border-' + x + ':' + c.getPropertyValue('border-' + x + '-width') + ' ' + c.getPropertyValue('border-' + x + '-style') + ' ' + c.getPropertyValue('border-' + x + '-color') + ';';
    // (Their line further in from the right end: b's shadow rounds the right corners as the
    // panel's own does, all the way along them.)
    const ms = Math.round(Math.max(minL + rr + 8, m - 72));
    w1.style.width = (ms - wl) + 'px'; w2.style.left = (ms - gx) + 'px'; w2.style.width = (R + EX - ms) + 'px';
    a.style.cssText = look + lines + box(L0 - wl, P.top - top, R + EX - minL, P.height, '');
    b.style.cssText = look + lines + box(minL - ms, P.top - top, R - minL, P.height, '');
    Wc = document.createElement('div'); G = document.createElement('div');
    Wc.style.cssText = look + 'overflow:hidden;' + rad + box(L0 - gx, P.top - gy, R + EX - minL, P.height, '');
    if (glass) G.className = 'glass sbg-r';
    G.style.cssText = look + bg + clear + bfc + rad + 'box-shadow:none;' + box(minL - L0, 0, R - minL, P.height, '');
    Wc.appendChild(G);
  } else {
    if (glass) { a.className = 'glass'; b.className = 'glass sbg-r'; }
    a.style.cssText = look + css + box(L0 - wl, P.top - top, R + EX - minL, P.height, '');
    b.style.cssText = look + css + box(minL - m, P.top - top, R - minL, P.height, '');
  }
  // Round 22 — the glass's sheen (its ::before, style.css) is sized by its box: on the copies it
  // is the panel's own width (where it ends), from where the panel's left edge stands to its right
  // end, and it eases from the width the panel had (scaleX on the compositor), so it matches the
  // panel's own at the slide's first frame and its last.
  // (Inside its border, as the panel's own: inset 0.)
  const bx = (parseFloat(c.borderLeftWidth) || 0) + (parseFloat(c.borderRightWidth) || 0), W0 = R - L0 - bx, W1 = R - L1 - bx;
  const sheens = frost ? (glass ? [G] : []) : glass ? [a, b] : [];
  if (W1 > 1) for (const x of sheens) x.style.setProperty('--sbg-w', W1 + 'px');
  if (Wc) g.appendChild(Wc);
  w1.appendChild(a); w2.appendChild(b); g.appendChild(w1); g.appendChild(w2);
  // Round 25 — the copy that goes with the column (its left edge), for whoever reads where the
  // look shows (inspGlide's lookOf): with the frosted glass, the layer's first child is its clip.
  g.__sbA = a;
  panel.classList.add('sb-ghost');
  // Round 24 — where the panel stands as the slide starts and as it ends (window px: x, y, w, h),
  // for the living effects (effects.js), which follow its look, not its box, meanwhile.
  const fx = { s: [L0, P.top + dy0, R - L0, P.height + dh0], e: [L1, P.top, R - L1, P.height] };
  panel.__sbFx = fx;
  // With its height changing too (dh0), the vertical glide is made by the copies' top, on the same
  // thread as their height, so an edge that stands still (the sheet's bottom) stands still in every
  // frame. (Neither is ever added onto: only these two copies are laid out again, in the layer.)
  const vy = dy0 && dh0 ? 0 : dy0;
  const anims = [a.animate([{ transform: 'translate(0px, ' + vy + 'px)' }, { transform: 'translate(' + (o1 - o0) + 'px, 0px)' }], opt)];
  if (Wc) {
    anims.push(Wc.animate([{ transform: 'translate(0px, ' + vy + 'px)' }, { transform: 'translate(' + (o1 - o0) + 'px, 0px)' }], opt));
    // G stands still in the window: it undoes its clip's slide (not its vertical glide).
    anims.push(G.animate([{ transform: 'translateX(0px)' }, { transform: 'translateX(' + (o0 - o1) + 'px)' }], opt));
  }
  if (rides) anims.push(g.animate([{ transform: 'translateX(' + (-o0) + 'px)' }, { transform: 'translateX(' + (-o1) + 'px)' }], opt));
  if (vy) anims.push(b.animate([{ transform: 'translateY(' + vy + 'px)' }, { transform: 'none' }], opt));
  if (dh0) {
    for (const x of [a, b]) anims.push(x.animate([{ top: (P.top - top + dy0 - vy) + 'px', height: (P.height + dh0) + 'px' }, { top: (P.top - top) + 'px', height: P.height + 'px' }], { ...opt, composite: 'replace' }));
    if (Wc) {
      anims.push(Wc.animate([{ top: (P.top - gy + dy0 - vy) + 'px', height: (P.height + dh0) + 'px' }, { top: (P.top - gy) + 'px', height: P.height + 'px' }], { ...opt, composite: 'replace' }));
      anims.push(G.animate([{ height: (P.height + dh0) + 'px' }, { height: P.height + 'px' }], { ...opt, composite: 'replace' }));
    }
  }
  if (W1 > 1 && Math.abs(W0 - W1) > 0.5) for (const x of sheens) {
    try { anims.push(x.animate([{ transform: 'scaleX(' + (W0 / W1) + ')' }, { transform: 'none' }], { ...opt, composite: 'replace', pseudoElement: '::before' })); } catch (_) {}
  }
  return { anims, undo: () => { for (const x of anims) x.cancel(); g.remove(); panel.classList.remove('sb-ghost'); if (panel.__sbFx === fx) delete panel.__sbFx; } };
};
// After a toggle during the slide the calendar column moves with an animation added onto its
// keyframes (sbGlide, `back`: composite 'add'), which WebKit runs on the page's main thread, not
// the compositor, and so then the whole of its move; the copies' moves (sbGhost, the sheet's) are
// then added the same way, so they are made on the same thread, frame for frame, with it.
const sbComp = (main) => main.getAnimations().some((a) => !a.animationName && a.effect && a.effect.composite === 'add' && a.playState === 'running') ? 'add' : 'replace';
// Where the calendar column stands against its layout now (o0) and as the slide ends (o1), in
// px: its slide's keyframes (style.css, sb-main-open / -close) and, after a toggle during the
// slide, what sbGlide adds to go on from where it stood.
const sbOffsets = (app, main, closing) => {
  const t = getComputedStyle(main).transform;
  const o0 = new DOMMatrixReadOnly(t === 'none' ? undefined : t).m41;
  const o1 = closing ? (parseFloat(getComputedStyle(app).paddingLeft) || 0) - (main.getBoundingClientRect().left - o0) : 0;
  return [o0, o1];
};
// Round 19 — the sidebar slides in or out (style.css, "sidebar toggle"): the toolbar's groups
// glide from where they stood to where they end, with the calendar column's own slide (its
// duration and easing, on the compositor). The view title by its left edge, the view switcher
// by its middle, each control on the right by its right edge, so those stay at the window's
// edge. Where they end with the sidebar out (opening: where they stood) is the toolbar's
// layout at the wider width, read from a hidden copy of it (the real one is laid out at the
// narrower width for the slide).
// Round 20 — what the two widths show differently changes with the slide too, never in one
// frame: the search field's width eases from the one to the other (its outer size in the row
// stays the narrow one, so nothing else is laid out again), the view switcher's width likewise;
// what shows at one width only (the search field's placeholder and ⌘K, the title's date range
// and the year after it, the Now button) fades in or out where it stands at that width, lifted
// out of the row for the slide; a title set in another size crosses over from the one to the
// other. All of it ends in the frame the slide ends, when the toolbar takes its new width.
const tbGlide = (app) => {
  const wide = matchMedia('(min-width: 981px)');
  let closed = app.classList.contains('no-sidebar'), running = [], late = [], undo = [], ghosts = [], tbEl = null, timer = 0, gen = 0, was = null, appear = [], addMo = null, wasH = null, wasSeg = null;
  const parts = (root) => {
    const tb = root.querySelector('.toolbar');
    const l = tb && tb.querySelector('.tb-left'), s = tb && tb.querySelector('.tb-center .segmented'), r = tb && tb.querySelector('.tb-right');
    // The left group's parts one by one too: the calendar switcher after the title moves within
    // it (the title's date range shows only at the wider width).
    return l && s && r ? [...[...l.children].map((c) => [c, 0]), [s, 1], ...[...r.children].map((c) => [c, 2])] : null;
  };
  const where = (ps, base) => ps.map(([el, k]) => {
    const q = el.getBoundingClientRect();
    return q.width ? { x: (k === 0 ? q.left : k === 1 ? (q.left + q.right) / 2 : q.right) - base.left, y: q.top - base.top, l: q.left - base.left, r: q.right - base.left } : null;
  });
  const rq = (el) => el.getBoundingClientRect();
  const shown = (el) => !!el && rq(el).width > 0.5;
  // Inline styles for the slide, each put back as it was when it ends.
  const set = (el, props) => {
    const old = {};
    for (const p in props) { old[p] = [el.style.getPropertyValue(p), el.style.getPropertyPriority(p)]; el.style.setProperty(p, props[p]); }
    undo.push(() => { for (const p in old) { if (old[p][0]) el.style.setProperty(p, old[p][0], old[p][1]); else el.style.removeProperty(p); } });
  };
  // `keep`: a toggle during the slide. What each part shows at that moment (its opacity, its
  // offset, its width) is kept in `was`, so the next glide starts from there, not from the
  // other width's state in one frame.
  const clear = (keep) => {
    was = null; wasH = null; wasSeg = null;
    if (keep && tbEl) {
      // Round 22 — and how tall its glass shows (its copy's, sbGhost), and where the view
      // switcher's copy stands and how much of it shows (opening with the editor open, below).
      try {
        const gl = tbEl.querySelector(':scope > .sb-ghost-layer'), gc = gl && gl.firstChild && gl.firstChild.firstChild;
        if (gc) wasH = gc.getBoundingClientRect().height;
        for (const g of ghosts) if (g.isConnected && g.classList.contains('segmented')) { const q = g.getBoundingClientRect(); wasSeg = { op: parseFloat(getComputedStyle(g).opacity), x: q.left, y: q.top }; }
      } catch (_) {}
      was = new Map();
      for (const a of [...running, ...late]) {
        const t = a.effect && a.effect.target;
        if (!t || !t.isConnected || ghosts.includes(t)) continue;
        const k = a.effect.getKeyframes()[0] || {}, c = getComputedStyle(t), e = was.get(t) || {};
        if ('opacity' in k) e.op = parseFloat(c.opacity);
        if ('transform' in k) { const m = new DOMMatrixReadOnly(c.transform === 'none' ? undefined : c.transform); e.tx = [m.m41, m.m42]; }
        if ('width' in k) e.w = parseFloat(c.width);
        if ('clipPath' in k) e.clip = c.clipPath;
        was.set(t, e);
      }
    }
    clearTimeout(timer); timer = 0;
    if (addMo) { addMo.disconnect(); addMo = null; }
    for (const a of running) a.cancel();
    for (const f of undo.reverse()) f();
    for (const g of ghosts) g.remove();
    running = []; undo = []; ghosts = [];
    // The search field's own width transition stays off one frame more: the width the row
    // takes now is the one it already shows.
    if (tbEl) { const t = tbEl, g = gen; tbEl = null; requestAnimationFrame(() => requestAnimationFrame(() => { if (g === gen) t.classList.remove('tb-glide'); })); }
  };
  const glide = (now) => {
    const main = app.querySelector('.main'), tb = main && main.querySelector(':scope > .toolbar'), ps = tb && parts(main);
    if (!ps) return;
    const cs = getComputedStyle(main), as = getComputedStyle(app);
    const dur = parseFloat(cs.animationDuration) * 1000;
    if (!/^sb-main-/.test(cs.animationName) || !(dur > 50)) return;
    const ease = cs.animationTimingFunction;
    // Before anything is read: the search field's own width transition off (opening, the
    // narrower width's rules apply from this frame; easing, the field would start from the
    // wider one and be read so).
    tbEl = tb; gen++;
    tb.classList.add('tb-glide');
    // The copy goes in first, so one layout serves both (the calendar column's width without
    // the sidebar: the window's, less the padding and the editor's room).
    const probe = document.createElement('div'), col = document.createElement('div');
    probe.className = app.className.replace(/\bsb-moved\b/, '') + ' no-sidebar';
    probe.setAttribute('aria-hidden', 'true');
    probe.style.cssText = 'visibility:hidden;pointer-events:none;z-index:-1;contain:strict;';
    col.className = 'tb-probe';
    const w = innerWidth - parseFloat(as.paddingLeft) - parseFloat(as.paddingRight) - (parseFloat(cs.marginRight) || 0);
    col.style.cssText = 'position:absolute;left:0;top:0;width:' + w + 'px;container:main / inline-size;';
    const copy = tb.cloneNode(true);
    col.appendChild(copy);
    probe.appendChild(col);
    document.body.appendChild(probe);
    // N: the real toolbar, laid out at the narrower width for the whole slide; W: the copy, at
    // the wider one. Every read first, then every write.
    const N = {}, W = {}, fades = [], diff = [];
    let at, out, cp;
    try {
      at = where(ps, rq(main));
      cp = parts(col);
      out = cp && cp.length === ps.length ? where(cp, rq(col)) : null;
      if (out) {
        for (const [S, root] of [[N, tb], [W, copy]]) {
          S.tb = rq(root);
          S.sf = root.querySelector('.search-btn'); S.seg = root.querySelector('.tb-center .segmented');
          S.title = root.querySelector('.tb-title'); S.h1 = S.title && S.title.querySelector('h1');
          S.sfq = S.sf && rq(S.sf); S.segq = S.seg && rq(S.seg); S.tq = S.title && rq(S.title); S.hq = S.h1 && rq(S.h1);
          if (S.sf) { const c = getComputedStyle(S.sf); S.sfPad = [c.paddingLeft, c.paddingRight, c.justifyContent]; }
          if (S.h1) { const c = getComputedStyle(S.h1), l = S.h1.querySelector('.tb-light'); S.font = c.fontSize; S.trunc = S.h1.scrollWidth > S.h1.clientWidth + 1; S.light = shown(l); }
          // Round 21 — the date range after the title, where it stands in the title's box.
          S.sub = S.title && S.title.querySelector(':scope > .tb-sub'); S.subx = S.sub && S.tq && shown(S.sub) ? rq(S.sub).left - S.tq.left : null;
        }
        const sfMoves = N.sfq && W.sfq && Math.abs(N.sfq.width - W.sfq.width) > 0.5;
        // What shows at one of the widths only, inside a part; and, while the search field's
        // width eases, what is inside it (where it stands at the width it ends at).
        for (const sel of ['.tb-sub', '.tb-light', '.search-btn .search-ph', '.search-btn .search-kbd']) {
          const sf = sel.startsWith('.search'), ns = tb.querySelectorAll(sel), ws = copy.querySelectorAll(sel);
          ns.forEach((el, i) => {
            const c = ws[i], inN = shown(el), inW = shown(c);
            if ((!inN && !inW) || (inN === inW && !(sf && sfMoves))) return;
            const useW = inN && inW ? now : inW, src = useW ? c : el;
            fades.push({ el, sel, inW, inN, q: rq(src), h: rq(src.closest(sf ? '.search-btn' : '.tb-title')), hostN: el.closest(sf ? '.search-btn' : '.tb-title'), disp: getComputedStyle(src).display, S: useW ? W : N });
          });
        }
        // The parts themselves that show at one width only (the Now button).
        W.disp = cp.map(([el], i) => (!!at[i] !== !!out[i] && out[i]) ? getComputedStyle(el).display : null);
        // Round 21 — anything else in the toolbar shown at one of the two widths only (the copy is
        // the toolbar's own clone: node for node in the same order). Handled below, never in one
        // frame: what the narrower width alone shows fades with the slide where it stands; what
        // the wider one alone shows, closing, fades in as the slide ends (opening, it has already
        // gone with the layout's switch, before any frame).
        const an = tb.querySelectorAll('*'), aw = copy.querySelectorAll('*');
        if (an.length === aw.length) for (let i = 0; i < an.length; i++) {
          const n = an[i].getClientRects().length > 0, w = aw[i].getClientRects().length > 0;
          if (n !== w) diff.push([an[i], w]);
        }
      }
    } finally { probe.remove(); }
    // Round 21 — the toolbar's glass: its right end stays at the window's edge (or the editor's),
    // with its rounded corners and the gutter beside it, in every frame (sbGhost); its own glass
    // is off meanwhile. The toolbar itself goes with the calendar column at its narrower width.
    // Round 22 — opening with the editor open, the toolbar takes a second row beside the sidebar
    // (one without it): its glass eases from the one row's height to the two rows' with the slide
    // (the copies' height; the schedule's top glides down with it, sbGlide), not in its first frame.
    const comp = sbComp(main);
    try {
      const [o0, o1] = sbOffsets(app, main, now);
      // (From the height it shows, after a toggle during the slide.)
      const h0 = wasH !== null ? wasH : app.__tbH0 != null ? app.__tbH0 : !now && out && W.tb ? W.tb.height : null;
      app.__tbH0 = null;
      const dh0 = h0 !== null && N.tb && Math.abs(h0 - N.tb.height) > 0.5 ? h0 - N.tb.height : 0;
      const gh = sbGhost(tb, tb, tb.firstChild, true, -1, o0, o1, { duration: dur, easing: ease, composite: comp }, 0, { dh0 });
      if (gh) { running.push(...gh.anims); undo.push(gh.undo); }
    } catch (_) {}
    if (!out) { clear(); return; }
    const add = (a) => { running.push(a); return a; };
    const prev = (el, k) => { const e = was && was.get(el); return e && e[k] !== undefined ? e[k] : null; };
    // (Gentle at the start: the first frame of the switch is a long one.) From where it stood,
    // if the slide before this one was still going.
    const fadeIn = (el) => { const o = prev(el, 'op'); return add(el.animate([{ opacity: o === null ? 0 : o }, { opacity: 1 }], { duration: dur * 0.7, delay: o === null ? dur * 0.12 : 0, easing: 'ease-in-out', fill: 'both' })); };
    const fadeOut = (el) => { const o = prev(el, 'op'); return add(el.animate([{ opacity: o === null ? 1 : o }, { opacity: 0 }], { duration: dur * 0.45, easing: 'ease-in-out', fill: 'forwards' })); };
    // Closing the slide goes from N to W, opening from W to N.
    const fade = (el, inW) => (inW === now ? fadeIn(el) : fadeOut(el));
    // The title in another size (or cut short at one width): a copy of the other one, over it,
    // crosses over with it.
    const xTitle = N.h1 && W.h1 && (N.font !== W.font || N.trunc !== W.trunc || (N.trunc && Math.abs(N.hq.width - W.hq.width) > 1));
    if (xTitle) {
      const g = W.h1.cloneNode(true);
      g.setAttribute('aria-hidden', 'true');
      const gl = g.querySelector('.tb-light');
      if (gl) gl.style.display = W.light ? 'inline' : 'none';
      g.style.cssText += ';position:absolute;margin:0;pointer-events:none;font-size:' + W.font + ';width:' + W.hq.width + 'px;max-width:none;left:'
        + (W.hq.left - W.tq.left) + 'px;top:' + (N.hq.top + N.hq.height / 2 - N.tq.top - W.hq.height / 2) + 'px;';
      set(N.title, { position: 'relative', overflow: 'visible' });
      N.title.appendChild(g); ghosts.push(g);
      const o = { duration: dur * 0.45, easing: 'ease-in-out', fill: 'both' }, h0 = prev(N.h1, 'op');
      const hs = h0 === null ? (now ? 1 : 0) : h0;
      add(g.animate([{ opacity: 1 - hs }, { opacity: now ? 1 : 0 }], o));
      add(N.h1.animate([{ opacity: hs }, { opacity: now ? 0 : 1 }], o));
    }
    // Widths: a part shown at both widths in another size there (the search field, a control
    // the row squeezes): its width eases from the one to the other; its outer size in the row
    // stays the narrow one (a margin on the side it does not hang from takes the difference),
    // so nothing beside it is laid out again (the parts glide to where the other width puts
    // them, below).
    ps.forEach(([el, k], i) => {
      if (k === 1 || !at[i] || !out[i] || el.classList.contains('tb-title')) return;
      const wN = at[i].r - at[i].l, wW = out[i].r - out[i].l;
      if (Math.abs(wN - wW) < 0.5) return;
      const [w00, w1] = now ? [wN, wW] : [wW, wN], m = k === 2 ? 'marginLeft' : 'marginRight', w0 = prev(el, 'w') ?? w00;
      set(el, { 'flex-shrink': '0' });
      add(el.animate([{ width: w0 + 'px', [m]: (wN - w0) + 'px' }, { width: w1 + 'px', [m]: (wN - w1) + 'px' }], { duration: dur, easing: ease, fill: 'forwards' }));
    });
    if (N.sf && W.sf) {
      // Its inside laid out as at the width where its placeholder shows (the icon at the left).
      const ph = fades.find((f) => f.sel === '.search-btn .search-ph' && f.inN !== f.inW);
      if (ph) { const p = (ph.inW ? W : N).sfPad; set(N.sf, { 'padding-left': p[0], 'padding-right': p[1], 'justify-content': p[2] }); }
    }
    // What shows at one width only: out of the row, where it stands at that width (the shortcut
    // by the field's right end, the rest by their left; the title's date range after the title).
    for (const f of fades) {
      if (xTitle && f.sel === '.tb-light') continue;
      const p = { display: f.disp, position: 'absolute', margin: '0', top: (f.q.top - f.h.top) + 'px', width: f.q.width + 'px', 'max-width': 'none', 'pointer-events': 'none' };
      if (f.sel === '.search-btn .search-kbd') p.right = (f.h.right - f.q.right) + 'px'; else p.left = (f.q.left - f.h.left) + 'px';
      if (!xTitle && f.S.hq && f.sel === '.tb-sub') { p.left = (N.hq.right - N.tq.left + f.q.left - f.S.hq.right) + 'px'; p.top = (N.hq.top - N.tq.top + f.q.top - f.S.hq.top) + 'px'; }
      if (!xTitle && f.S.hq && f.sel === '.tb-light') { p.left = (N.hq.left - N.tq.left + f.q.left - f.S.hq.left) + 'px'; p.top = (N.hq.top - N.tq.top + f.q.top - f.S.hq.top) + 'px'; }
      // Round 21 — the title's box clips what overflows it (style.css, .tb-title): what fades
      // in or out beside the title (the date range, the year) stands past its box at the
      // narrower width, so the clip is off for the slide (the title's own text keeps its
      // ellipsis).
      if (f.hostN && f.sel !== '.search-btn .search-kbd' && f.sel !== '.search-btn .search-ph') set(f.hostN, f.hostN.classList.contains('tb-title') ? { position: 'relative', overflow: 'visible' } : { position: 'relative' });
      set(f.el, p);
      f.pl = parseFloat(p.left);
      if (f.inN !== f.inW) fade(f.el, f.inW);
    }
    // The parts that show at one width only (the Now button): out of the row too; they move
    // with the part beside them (toward the group's edge), fading.
    const lone = [];
    ps.forEach(([el, k], i) => {
      if (!!at[i] === !!out[i] || k === 1) return;
      const inW = !!out[i];
      if (inW) { set(el.parentElement, { position: 'relative' }); set(el, { display: W.disp[i], position: 'absolute', margin: '0', left: '0px', top: '0px' }); }
      lone.push([el, k, i, inW]);
    });
    const at2 = lone.length ? where(ps, rq(main)) : at;
    for (const [el, k, i, inW] of lone) {
      let j = i; const step = k === 2 ? 1 : -1;
      do j += step; while (ps[j] && ps[j][1] === k && !(at[j] && out[j]));
      const nb = ps[j] && ps[j][1] === k ? j : -1;
      const S = inW ? out[i] : at[i];
      const d = nb < 0 ? { x: 0, y: 0 } : inW ? { x: k === 2 ? at[nb].l - out[nb].l : at[nb].r - out[nb].r, y: at[nb].y - out[nb].y }
        : { x: k === 2 ? out[nb].l - at[nb].l : out[nb].r - at[nb].r, y: out[nb].y - at[nb].y };
      let O = { x: S.x + d.x, y: S.y + d.y }, cl = null;
      // Round 25 — between two parts of its group shown at both widths (the arrows and the search
      // field, the editor open): it keeps to the middle of the room between them and shows only
      // inside it (a clip with the same timing), instead of moving with the outer one while the
      // inner one passed over it (26 px of the arrows over it as it faded).
      const nbr = (s) => { let q = i; do q += s; while (ps[q] && ps[q][1] === k && !(at[q] && out[q])); return ps[q] && ps[q][1] === k ? q : -1; };
      const pi = nbr(-1), ni = nbr(1);
      if (pi >= 0 && ni >= 0 && Math.abs(at[pi].y - at[ni].y) < 12 && Math.abs(out[pi].y - out[ni].y) < 12 && Math.abs((inW ? out : at)[ni].y - S.y) < 12) {
        const w = S.r - S.l, gS = inW ? [out[pi].r, out[ni].l] : [at[pi].r, at[ni].l], gO = inW ? [at[pi].r, at[ni].l] : [out[pi].r, out[ni].l];
        const xO = (gO[0] + gO[1] - w) / 2, ins = (g, x) => 'inset(-20px ' + (x + w - g[1]) + 'px -20px ' + (g[0] - x) + 'px)';
        O = { x: S.x + xO - S.l, y: S.y + d.y };
        cl = inW === now ? [ins(gO, xO), ins(gS, S.l)] : [ins(gS, S.l), ins(gO, xO)];
      }
      const [p0, p1] = inW === now ? [O, S] : [S, O];
      const a = at2[i], t0 = prev(el, 'tx');
      if (a) add(el.animate([{ transform: t0 ? 'translate(' + t0[0] + 'px, ' + t0[1] + 'px)' : 'translate(' + (p0.x - a.x) + 'px, ' + (p0.y - a.y) + 'px)' }, { transform: 'translate(' + (p1.x - a.x) + 'px, ' + (p1.y - a.y) + 'px)' }], { duration: dur, easing: ease, fill: 'forwards', composite: comp }));
      if (a && cl) { const c0 = prev(el, 'clip'); add(el.animate([{ clipPath: c0 || cl[0] }, { clipPath: cl[1] }], { duration: dur, easing: ease, fill: 'forwards' })); }
      fade(el, inW);
    }
    const [from, to] = now ? [at, out] : [out, at];
    ps.forEach(([el, k], i) => {
      if (!from[i] || !to[i] || !at[i]) return;
      // The view switcher changes rows (with the editor open the toolbar takes two beside the
      // sidebar, one without it): gliding between them it would pass over the title and the
      // controls. It fades into its new row instead; closing, it fades out in the lower row
      // during the slide and in again in the top one as the toolbar goes back to one row;
      // opening, a copy of it stays where it stood, fading out.
      if (k === 1 && Math.abs(from[i].y - to[i].y) > 12) {
        const e = dur / (dur + 240), o0 = prev(el, 'op');
        late.push(now
          ? el.animate([{ opacity: o0 === null ? 1 : o0 }, { opacity: 0, offset: e * 0.5 }, { opacity: 0, offset: e }, { opacity: 1 }], { duration: dur + 240 })
          : el.animate([{ opacity: o0 === null ? 0 : o0 }, { opacity: 0, offset: 0.25 }, { opacity: 1 }], { duration: dur }));
        // Round 22 — after a toggle during the slide: only if that copy still shows (closing
        // again), from where it stands and as much as it shows; none if it did not (opening
        // again: the switcher itself was in the lower row, and goes on from there).
        const sg = wasSeg;
        if (W.seg && W.segq && (was ? sg && sg.op > 0.02 : !now)) {
          const g = W.seg.cloneNode(true);
          g.setAttribute('aria-hidden', 'true'); g.inert = true;
          g.style.cssText += ';position:absolute;margin:0;pointer-events:none;z-index:1;max-width:none;left:' + (W.segq.left - W.tb.left) + 'px;top:' + (W.segq.top - W.tb.top)
            + 'px;width:' + W.segq.width + 'px;height:' + W.segq.height + 'px;';
          set(tb, { position: 'relative' });
          tb.appendChild(g); ghosts.push(g);
          // It stays put in the window while the column slides under it.
          const [g0, g1] = sbOffsets(app, main, now), gq = sg ? rq(g) : null, x0 = sg ? sg.x - gq.left : 0, y0 = sg ? sg.y - gq.top : 0;
          add(g.animate([{ transform: 'translate(' + x0 + 'px, ' + y0 + 'px)' }, { transform: 'translate(' + (x0 + g0 - g1) + 'px, ' + y0 + 'px)' }], { duration: dur, easing: ease, fill: 'forwards', composite: comp }));
          add(g.animate([{ opacity: sg ? sg.op : 1 }, { opacity: 0 }], { duration: dur * 0.45, easing: 'ease-in-out', fill: 'forwards' }));
        }
        return;
      }
      // The view switcher's width, from the one to the other (it stays centred in its track).
      if (k === 1 && N.segq && W.segq && Math.abs(N.segq.width - W.segq.width) > 0.5) {
        const [s00, s1] = now ? [N.segq.width, W.segq.width] : [W.segq.width, N.segq.width], s0 = prev(el, 'w') ?? s00;
        set(el, { 'max-width': 'none', 'flex-shrink': '0' });
        add(el.animate([{ width: s0 + 'px' }, { width: s1 + 'px' }], { duration: dur, easing: ease, fill: 'forwards' }));
      }
      const t0 = prev(el, 'tx'), a = t0 || [from[i].x - at[i].x, from[i].y - at[i].y], b = [to[i].x - at[i].x, to[i].y - at[i].y];
      if (Math.abs(a[0]) + Math.abs(a[1]) + Math.abs(b[0]) + Math.abs(b[1]) < 0.25) return;
      // (Round 22: after a toggle during the slide, on the thread the column moves on, frame for
      // frame with it: sbComp.)
      add(el.animate([{ transform: 'translate(' + a[0] + 'px, ' + a[1] + 'px)' }, { transform: 'translate(' + b[0] + 'px, ' + b[1] + 'px)' }],
        { duration: dur, easing: ease, fill: 'forwards', composite: comp }));
    });
    // Round 21 — the date range shown at both widths after a title that takes another width at
    // each (cut short at one of them, or in another size): it glides from where it stands after
    // the one to where it stands after the other, instead of moving over in the slide's last frame.
    if (N.sub && N.subx !== null && W.subx !== null && N.sub.isConnected && !fades.some((f) => f.el === N.sub)) {
      const d = W.subx - N.subx;
      if (Math.abs(d) > 0.5) {
        const t0 = prev(N.sub, 'tx');
        add(N.sub.animate([{ transform: 'translateX(' + (t0 ? t0[0] : now ? 0 : d) + 'px)' }, { transform: 'translateX(' + (now ? d : 0) + 'px)' }], { duration: dur, easing: ease, fill: 'forwards', composite: comp }));
      }
    }
    // Round 21 — what fades in or out beside the title (the date range, the year after it) is
    // where the part after the title (the calendar switcher) passes on its way: it shows only
    // up to that part's left edge (a clip that follows it, from the same positions and timing),
    // so the switcher uncovers it, closing, or covers it, opening, and never passes over its
    // text.
    const ti = ps.findIndex(([el]) => el.classList.contains('tb-title'));
    const nj = ti >= 0 && ps[ti + 1] && ps[ti + 1][1] === 0 && at[ti + 1] && out[ti + 1] && at[ti] && out[ti] ? ti + 1 : -1;
    if (nj > 0) for (const f of fades) {
      if (!(f.sel === '.tb-sub' || (f.sel === '.tb-light' && !xTitle)) || f.inN === f.inW || !(f.pl >= -1e4)) continue;
      const w = f.q.width, r0 = from[nj].l - (from[ti].l + f.pl), r1 = to[nj].l - (to[ti].l + f.pl), c0 = prev(f.el, 'clip');
      // (Round 22: after a toggle during the slide, from the clip it shows.)
      if (Math.min(r0, r1) >= w && !c0) continue;
      add(f.el.animate([{ clipPath: c0 || 'inset(-20px ' + (w - r0) + 'px -20px -20px)' }, { clipPath: 'inset(-20px ' + (w - r1) + 'px -20px -20px)' }], { duration: dur, easing: ease, fill: 'forwards' }));
    }
    // Round 21 — the rest of what shows at one width only (the diff above), outside what is
    // handled already (and inside nothing else on the list).
    const done = new Set([...fades.map((f) => f.el), ...lone.map((x) => x[0])]);
    const inSet = (el, set) => { for (let e = el; e && e !== tb; e = e.parentElement) if (set.has(e)) return true; return false; };
    const dset = new Set(diff.map((x) => x[0]));
    appear = [];
    for (const [el, w] of diff) {
      if (inSet(el, done) || (el.parentElement && inSet(el.parentElement, dset))) continue;
      if (!w) fade(el, false); else if (now) appear.push(el);
    }
    // Round 21 — what Rust puts in the toolbar while it slides (Dioxus applies its changes
    // whenever they arrive: in the desktop app, a message from the native side) fades in.
    addMo = new MutationObserver((recs) => {
      for (const r of recs) for (const n of r.addedNodes) {
        if (n.nodeType !== 1 || ghosts.includes(n) || n.closest('.sb-ghost-layer') || n.getAttribute('aria-hidden') === 'true') continue;
        n.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 240, easing: 'ease-out' });
      }
    });
    addMo.observe(tb, { childList: true, subtree: true });
    // In case the toolbar's own slide never ends (it is taken away), let go a little after.
    timer = setTimeout(clear, dur + 400);
  };
  // The slide is over in the frame the toolbar's keyframes end: it takes its new width then, and
  // everything above lets go in that same frame.
  // Round 21 — then what the wider width alone shows that nothing above brought in (closing)
  // fades in where it now stands, never in one frame.
  const end = (e) => {
    if (!(tbEl && e.target === tbEl && /^sb-main-tb-/.test(e.animationName))) return;
    const ap = appear; appear = [];
    clear();
    for (const el of ap) if (el.isConnected && el.getClientRects().length) el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: 'ease-out' });
  };
  addEventListener('animationend', end, true);
  // Round 22 — battery saver turned on during the slide: the toolbar's glides go with its
  // keyframes, in that frame (sbGlide likewise).
  const lpMo = new MutationObserver(() => {
    if (!document.documentElement.classList.contains('low-power') || !tbEl) return;
    for (const a of late) a.cancel();
    late = [];
    clear();
  });
  lpMo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  // Round 23 — the window resized during the slide, or the editor opened or closed: the slide ends
  // there (sbGlide, endNow), and its glides here with it, in that frame.
  let insp = app.classList.contains('has-inspector');
  const cut = () => { if (!tbEl) return; for (const a of late) a.cancel(); late = []; clear(); };
  addEventListener('resize', cut);
  const mo = new MutationObserver(() => {
    const now = app.classList.contains('no-sidebar'), ni = app.classList.contains('has-inspector'), ic = ni !== insp;
    insp = ni;
    if (now === closed) { if (ic) cut(); return; }
    closed = now;
    clear(true);
    for (const a of late) a.cancel();
    late = [];
    if (!wide.matches || !app.classList.contains('sb-moved') || document.documentElement.classList.contains('low-power')) { was = null; return; }
    try { glide(now); } catch (_) { clear(); }
    was = null;
  });
  mo.observe(app, { attributes: true, attributeFilter: ['class'] });
  return () => { mo.disconnect(); lpMo.disconnect(); removeEventListener('animationend', end, true); removeEventListener('resize', cut); for (const a of late) a.cancel(); late = []; clear(); };
};
onApp(tbGlide);
// Round 20 — sidebar toggle: the schedule's glide ("layout once + FLIP", style.css "Round 20 —
// sidebar: smooth grid").
// The final layout is taken once, as the toggle happens (opening: the narrow one, laid out inside
// the stage that still reaches past the window's edge, html.sbf-narrow in style.css; closing: the
// wide one, which the stage already takes at once). Every visible part of the schedule then glides
// from its old geometry to its new one with the calendar column's own slide (same duration and
// easing, same start frame):
//  - boxes (the grids of day columns / header cells / all-day cells, the month's head and grid,
//    each of the year's months): translate + scaleX from the old rect to the new one (origin
//    top-left), on the compositor; 3 in Week/Day, 2 in Month, 12 in Year. Their backgrounds, grid
//    lines and event boxes scale with them, so no strip opens anywhere.
//  - counters (the text and the round parts inside a box): `scale: calc(1 / var(--sbk)) 1` about
//    the point they hang from (style.css), with --sbk (a registered, NOT inherited number)
//    animated on each from the box's starting scale to 1 with the same timing, so they keep their
//    size and their new wrapping and glide with their box. Main-thread animations: no layer each.
//  - moves (fixed-width parts beside the grid, the Day view's side panel): translate only.
//  - the stage itself, when its top moves (the editor open: the toolbar takes two rows beside the
//    sidebar, one without it): opening, it glides down with the slide; closing, it settles up
//    after it (the toolbar changes rows as the slide ends).
// Old rects are read just before the class flips (the app element's own setAttribute is wrapped:
// Dioxus sets `class` with it; a MutationObserver runs after the flip, when a read would lay the
// new layout out); new ones after it, in the same layout tbGlide already forces.
//
// Round 27 — a text line cut short (its "…", text-overflow) in the sidebar's slide (sbGlide) and
// the editor's glide (inspGlide). Round 22 clipped such a line at its room for the glide with no
// ellipsis drawn, so a long title lost its "…" as the glide started and got it back as it ended,
// and a short one cut at one width only got or lost it in one frame. Now the line is clipped where
// its text shows and a stand-in "…" (.sbe: an element after it, styled as it is) rides that edge
// in every frame. At the glide's first and last frame both stand exactly where WebKit puts the
// real ellipsis at the old and the new width (where it cuts the text: the characters past that
// point give empty selection rects there; how far the text before it reaches: a copy of the line
// cut there, measured beside it — shaped as the cut line is), so the real one and the stand-in
// swap with nothing to see. A line cut at both widths keeps its "…" in every frame; one cut at one
// width only fades its "…" in or out on the way as the edge uncovers or covers its text. The edge,
// the "…"'s place and opacity and its own clip at the line's room (the real one is cut there in a
// very narrow event) all go with the glide's own timing (ellWrite; style.css, Round 27). Finding
// where a line is cut costs some microseconds a character (WebKit lays the whole line's text out
// again for each rect), so what is found is kept (by text, how far all of it reaches: its font,
// and room: a toggle back finds every line's old and new place) and what is not is found for the
// widest lines first, while there is time (ELL_MS: before the switch, and after it; a usual week's
// lines all fit the first time, some 20 ms, and a toggle after it, back or again, takes 1-3 ms);
// in a crowded week the rest are clipped at their room as before.
const ELL_MS = [10, 14];
const ellR = document.createRange();
const ELL_RTL = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]/;
const ellMemo = new Map();
const ellKeep = (k, v) => { if (ellMemo.size > 6000) ellMemo.clear(); ellMemo.set(k, v); return v; };
const ellText = (t) => { const w = document.createTreeWalker(t, NodeFilter.SHOW_TEXT), a = []; for (let n = w.nextNode(); n; n = w.nextNode()) if (n.length) a.push(n); return a; };
// A character's rect, taken whole with what joins it (a surrogate pair, a variation selector, a
// joiner, a combining mark: alone they have none), so a cut is found between characters only.
const ELL_JOIN = /[\u0300-\u036f\u200c\u200d\u20d0-\u20ff\ufe00-\ufe0f\udc00-\udfff]/;
const ellCh = (n, i) => {
  const d = n.data;
  let a = i, b = i + 1;
  while (a > 0 && (ELL_JOIN.test(d[a]) || d[a - 1] === '\u200d')) a--;
  while (b < d.length && (ELL_JOIN.test(d[b]) || d[b - 1] === '\u200d')) b++;
  ellR.setStart(n, a); ellR.setEnd(n, b); return ellR.getBoundingClientRect().width;
};
// How far a line's text reaches from its left edge, all of it.
const ellExt = (t, q) => { ellR.selectNodeContents(t); const a = ellR.getBoundingClientRect(); return a.width > 0 ? a.right - q.left : 0; };
// Whether WebKit cuts a line short at room `rm` (where its content ends: a tall event's time and
// place keep clear of its icon, a padding). Its layout may measure the text a hair wider than its
// rects show, so a line within a pixel of its room is asked directly: its last character, where
// the cut is, gives an empty rect.
const ellCuts = (t, tw, rm) => {
  if (tw > rm + 0.005 || t.scrollWidth > t.clientWidth) return true;
  if (tw <= rm - 1) return false;
  for (const n of ellText(t)) if (!(ellCh(n, n.length - 1) > 0)) return true;
  return false;
};
// Where WebKit cuts a line short (its text reaching `tw` past a room `rm` that ends at `r`):
// [text node, offset] of the first character not shown, or null. In the node cut part-way the
// characters past the cut are empty: from where they would be were the text shared out evenly,
// stepping out, then halving.
const ellCut = (t, r, tw, rm) => {
  const ns = ellText(t);
  for (let j = ns.length - 1; j >= 0; j--) {
    const n = ns[j], N = n.length;
    if (ns.length > 1 && ellCh(n, N - 1) > 0) continue;
    const g = Math.max(0, Math.min(N - 1, Math.floor(N * (rm - 10) / Math.max(1, tw))));
    let lo, hi, s = 1;
    if (ellCh(n, g) > 0) { lo = g + 1; while (lo + s - 1 < N - 1 && ellCh(n, lo + s - 1) > 0) { lo += s; s *= 2; } hi = Math.min(N - 1, lo + s - 1); }
    else { hi = g; while (hi - s >= 0 && !(ellCh(n, hi - s) > 0)) { hi -= s; s *= 2; } lo = Math.max(0, hi - s + 1); }
    while (lo < hi) { const m = (lo + hi) >> 1; if (ellCh(n, m) > 0) lo = m + 1; else hi = m; }
    return [j, lo];
  }
  // (No box cut part-way: the first one that ends past the room is not shown, the ↻ after a title.)
  for (let j = 0; j < ns.length; j++) { ellR.selectNodeContents(ns[j]); if (ellR.getBoundingClientRect().right > r + 0.005) return [j, 0]; }
  return null;
};
// A line's "…" as it shows: a stand-in's (where the edge and the "…" stand now: its glide's eased
// progress), a line clipped at its room (Round 22: no "…"), or the real layout: whether its text
// overflows its room (`at`, where it is cut, comes later: ellAt).
const ellNow = (t, q) => {
  const e = t.__ell, tx = t.textContent, rtl = ELL_RTL.test(tx), pr = parseFloat(getComputedStyle(t).paddingRight) || 0;
  if (e && e.f.isConnected) {
    let k = 1;
    try { const g = e.a && e.a.effect.getComputedTiming().progress; if (g !== null && g !== undefined) k = g; } catch (_) {}
    const v = (a, b) => a + (b - a) * k;
    return { live: 1, x: v(e.X0, e.X1), o: Math.max(0, Math.min(1, v(e.o0, e.o1))), rm: v(e.R0, e.R1), tw: e.tw, tx, rtl, pr };
  }
  const tw = ellExt(t, q);
  if (t.classList.contains('sbx') || t.classList.contains('ig-cut')) {
    const ci = /^inset\(\S+ (-?[\d.]+)px/.exec(getComputedStyle(t).clipPath), rm = q.width - (ci ? parseFloat(ci[1]) : 0);
    return { live: 1, x: Math.min(tw, rm), o: 0, rm, tw, tx, rtl, pr };
  }
  return { tw, rm: q.width, r: q.right - pr, cut: ellCuts(t, tw, q.width - pr), tx, rtl, pr };
};
const ellKey = (e, rm) => e.tx + '\u0001' + e.tw.toFixed(3) + '\u0001' + rm.toFixed(3);
// Where a line cut short is cut (kept, or found while there is time: `due`; else undefined).
const ellFind = (t, e, rm, r, due) => {
  const k = 'k' + ellKey(e, rm);
  if (ellMemo.has(k)) return ellMemo.get(k);
  if (performance.now() > due) return undefined;
  return ellKeep(k, ellCut(t, r, e.tw, rm));
};
// The lines cut short before the toggle, the widest first, for `ms` at most.
const ellAt = (es, ms) => {
  const due = performance.now() + ms;
  for (const [t, e] of es.filter(([, e]) => e.cut && !e.rtl).sort((a, b) => b[1].rm - a[1].rm)) e.at = ellFind(t, e, e.rm - e.pr, e.r, due);
};
// The plan for one glide (every read): `items` [line, its part, its state before (ellNow + ellAt),
// its new rect, how far it moves in its part, the part's starting scale]. Each line gets a stand-in
// ('fk'), stays as it is ('keep': its real ellipsis where it was, whole at both widths, or none at
// either), or, past the time there was, is clipped at its room as before ('old'). How far the text
// before a cut reaches (by that text and the line's font) and how wide a font's "…" is are measured
// on copies laid out together, once, and kept. At most `load` [a, b] stand-ins: a less b for each
// line in view, and ELL_MAX at least (each costs a little in every frame, the more the busier the
// frame already is, and more in the editor's glide, which has more going on: in the sidebar's
// slide a usual week's 140, all its cut lines, took under a frame a second, a crowded week's 330
// of 460 lines a fifth of the frame rate; in the editor's glide a usual week's 150 a frame and a
// half, a busier week's 250 of 270 lines three; 64 for all left half of a usual week's lines
// without their "…" for the slide, back at its end); past that a line is clipped at its room as
// before (one whose real "…" its room cuts into would change at once, kept).
const ELL_MAX = 64, ELL_LOAD = { sb: [440, 1], ig: [480, 1.5] };
const ellPlan = (items, ms, load) => {
  const due = performance.now() + ms, fk = [], old = [], keep = [], cand = [], max = Math.max(ELL_MAX, Math.round(load[0] - load[1] * items.length));
  for (const it of [...items].sort((a, b) => b[3].width - a[3].width)) {
    const [t, , o, tq] = it, e0 = o.e;
    if (!e0 || e0.rtl || (e0.cut && e0.at === undefined)) { old.push(it); continue; }
    const tw = e0.tw;
    let at1 = null;
    if (ellCuts(t, tw, tq.width - e0.pr)) { at1 = ellFind(t, e0, tq.width - e0.pr, tq.right - e0.pr, due); if (at1 === undefined) { old.push(it); continue; } }
    const at0 = e0.live ? null : e0.at || null, same = !!at0 && !!at1 && at0[0] === at1[0] && at0[1] === at1[1];
    // (Cut the same at both widths: the real ellipsis stays, unless the room cuts into it and changes.)
    if (!e0.live && ((!at0 && !at1) || (same && Math.abs(e0.rm - tq.width) < 0.5))) { keep.push(it); continue; }
    cand.push({ it, t, tw, at0, at1, e0, same });
  }
  const copy = (t, at) => {
    const c = t.cloneNode(true), ns = ellText(c), [j, i] = at, mk = document.createElement('i');
    ns[j].data = ns[j].data.slice(0, i);
    for (let n = ns[j]; n && n !== c; n = n.parentNode) while (n.nextSibling) n.nextSibling.remove();
    mk.style.cssText = 'display:inline-block;width:0;height:1px;margin:0;padding:0;border:0;';
    ns[j].after(mk);
    c.removeAttribute('id'); c.setAttribute('aria-hidden', 'true'); c.classList.add('sbe-m');
    c.style.cssText = 'position:absolute;visibility:hidden;left:0;top:0;margin:0;width:auto;min-width:0;max-width:none;overflow:visible;text-overflow:clip;pointer-events:none;animation:none;transition:none;';
    t.after(c);
    return [c, mk];
  };
  const fake = (t) => {
    const f = document.createElement(t.tagName);
    f.className = t.className; f.classList.remove('sbx', 'ig-cut', 'sbd', 'ig-mv'); f.classList.add('sbe');
    f.setAttribute('aria-hidden', 'true'); f.textContent = '\u2026';
    return f;
  };
  // (Keys: what is measured depends on the text before the cut and the font only.)
  const ek = (p, at) => { const ns = ellText(p.t); return 'e' + p.fk + '\u0001' + (ns.length > 1 ? p.e0.tx + '\u0001' + at[0] + ',' + at[1] : ns[0].data.slice(0, at[1])); };
  const probes = new Map(), copies = [];
  for (const p of cand) {
    const cs = getComputedStyle(p.t), lo = parseFloat(cs.opacity);
    p.lo = isNaN(lo) ? 1 : lo;
    p.fk = cs.font + '|' + cs.letterSpacing + '|' + cs.fontVariantNumeric + '|' + cs.fontFeatureSettings + '|' + cs.textTransform;
    for (const [at, n] of [[p.at0, 'k0'], [p.at1, 'k1']]) if (at) { const k = ek(p, at); p[n] = k; if (!ellMemo.has(k) && !copies.some((c) => c[0] === k)) copies.push([k, copy(p.t, at)]); }
    const kw = 'w' + p.fk;
    if (!ellMemo.has(kw) && !probes.has(kw)) { const f = fake(p.t); f.style.cssText = 'position:absolute;visibility:hidden;'; p.t.after(f); probes.set(kw, f); }
  }
  // (One layout for all of it.)
  for (const [k, [c, mk]] of copies) ellKeep(k, mk.getBoundingClientRect().left - c.getBoundingClientRect().left);
  for (const [k, f] of probes) ellKeep(k, f.getBoundingClientRect().width);
  for (const [, [c]] of copies) c.remove();
  for (const [, f] of probes) f.remove();
  const hosts = new Map();
  // (Those whose "…" moves or fades first, then those the room cuts into; the widest first.)
  for (const p of [...cand.filter((x) => !x.same), ...cand.filter((x) => x.same)]) {
    const tq = p.it[3], fw = ellMemo.get('w' + p.fk);
    p.X0 = p.e0.live ? p.e0.x : p.at0 ? ellMemo.get(p.k0) : p.tw; p.o0 = p.e0.live ? p.e0.o : p.at0 ? 1 : 0; p.R0 = p.e0.rm;
    p.X1 = p.at1 ? ellMemo.get(p.k1) : p.tw; p.o1 = p.at1 ? 1 : 0; p.R1 = tq.width; p.bw = tq.width; p.fw = fw;
    // (The same cut, its "…" whole at both widths: nothing changes.)
    if (p.same && p.X0 + fw <= Math.min(p.R0, p.R1) + 0.01) { keep.push(p.it); continue; }
    if (fk.length >= max) { old.push(p.it); continue; }
    // (Put where the line is, in the box it is placed in: an event's part that keeps its size
    // (.ev-inner: its scale makes it that box), or the chip, made one for the glide if need be:
    // .sbe-h. A layer each for some hundred parents cost frames.)
    const h = p.t.parentElement, cb = p.t.closest('.ev-inner') || h;
    if (!hosts.has(cb)) { const hq = cb.getBoundingClientRect(), hc = getComputedStyle(cb); hosts.set(cb, [hq.left + (parseFloat(hc.borderLeftWidth) || 0), hq.top + (parseFloat(hc.borderTopWidth) || 0), cb === h && hc.position === 'static']); }
    const hq = hosts.get(cb);
    p.h = h; p.rel = hq[2]; p.f = fake(p.t); p.l = tq.left - hq[0]; p.tp = tq.top - hq[1];
    fk.push(p);
  }
  return { fk, old, keep };
};
// A stand-in put in (the plan's `p`), with its glide's keyframes: the line's clip (its edge where the
// text shows: as Round 22's clip, a keyframed clip-path) and, on the stand-in, its place (with the
// line's own move, `dx`), its opacity (only if it fades: else its class's) and its clip at the line's
// room (only where the room cuts into the "…"), as registered variables (style.css: --sbe-x, -o,
// -c; their values at the end inline, so the stand-in stays put should the glide end a frame before
// it goes). All of it on the page's thread, with the glide's timing, so the "…" and the edge move in
// the same frames (a transform animation on each of a hundred and more stand-ins cost a third of
// the frame rate; values worked out from several variables in every frame, a fifth).
const ellWrite = (p, cls) => {
  const { t, f, h } = p, px = (v) => v.toFixed(3) + 'px', ins = (r) => 'inset(-40px ' + px(r) + ' -40px -40px)';
  const k0 = { '--sbe-x': px(p.X0 + p.it[4]) }, k1 = { '--sbe-x': px(p.X1) };
  if (Math.abs(p.o0 - p.o1) > 0.001 || p.o0 < 0.999) { k0['--sbe-o'] = (p.lo * p.o0).toFixed(4); k1['--sbe-o'] = (p.lo * p.o1).toFixed(4); f.classList.add('sbe-o'); }
  if (Math.min(p.R0 - p.X0, p.R1 - p.X1) < p.fw + 0.01) { k0['--sbe-c'] = px(p.fw - (p.R0 - p.X0)); k1['--sbe-c'] = px(p.fw - (p.R1 - p.X1)); f.classList.add('sbe-c'); }
  t.classList.add(cls);
  f.style.left = px(p.l); f.style.top = px(p.tp);
  for (const k in k1) f.style.setProperty(k, k1[k]);
  if (p.rel) h.classList.add('sbe-h');
  t.after(f);
  t.__ell = { f, h: p.rel ? h : null, X0: p.X0, X1: p.X1, o0: p.o0, o1: p.o1, R0: p.R0, R1: p.R1, tw: p.tw, a: null };
  return { line: [{ clipPath: ins(p.bw - p.X0) }, { clipPath: ins(p.bw - p.X1) }], fake: [k0, k1] };
};
// …and taken away (the line as it was).
const ellUndo = (t) => { const e = t.__ell; if (e) { e.f.remove(); if (e.h && !e.h.querySelector(':scope > .sbe')) e.h.classList.remove('sbe-h'); delete t.__ell; } };
const sbGlide = (app) => {
  if (app.__sbGlide) return null;
  app.__sbGlide = true;
  const wide = matchMedia('(min-width: 981px)');
  const root = document.documentElement;
  const TGC = '.tg-hd > *, .ev-inner, .ev-cat-ic, .now-dot, .ad-chip > .ad-t';
  const VIEWS = [
    { root: '.tg-wrap.view-Day', boxes: ['.tg-head-days', '.tg-allday-days', '.tg-days'], counters: TGC,
      anchored: [['.tg-hd > *', '.tg-hd', 'l'], ['.ev-cat-ic', '.ev', 'r'], ['.ad-chip > .ad-t', '.ad-chip', 'l']], moves: ['.tg-wrap > :not(.tg)'] },
    { root: '.tg-wrap', boxes: ['.tg-head-days', '.tg-allday-days', '.tg-days'], counters: TGC,
      anchored: [['.tg-hd > *', '.tg-hd', 'c'], ['.ev-cat-ic', '.ev', 'r'], ['.ad-chip > .ad-t', '.ad-chip', 'l']], moves: ['.tg-wrap > :not(.tg)'] },
    { root: '.mv', boxes: ['.mv-head', '.mv-grid'], counters: '.mv-wd, .mv-num-row > *, .mv-chip > *, .mv-more',
      anchored: [['.mv-num-row > *', '.mv-num-row', 'r'], ['.mv-chip > *', '.mv-chip', 'l'], ['.mv-more', '.mv-cell', 'l']], moves: [] },
    { root: '.yv', boxes: ['.ym'], counters: '.ym-title, .ym-wds > *, .yd', anchored: [['.ym-title', '.ym', 'l']], moves: [] },
  ];
  // Counters hung from their own left or centre: any difference between where that point stood and
  // where the box's scale would put it (fixed paddings, a day's aspect-ratio cap: a layout that is
  // not exactly proportional) glides out with the scale (--sbc / --sbcy, style.css).
  const OWN_L = '.ev-inner, .mv-wd', OWN_C = '.now-dot, .ym-wds > *, .yd';
  // Round 22 — an event's or a month chip's text lines (title, time, place): laid out at the new
  // width at once, a title cut short (an ellipsis) showed or lost the difference in one frame (in
  // Day view up to the sidebar's width), and in a short event the time beside it moved over with
  // it. For the slide each such line is not cut at its room's end (style.css: .sbx) but clipped
  // there as its room eases from the old width to the new one, and moves from where it stood in
  // its part to where it ends, with the slide's timing. (Round 27: its "…" rides the clip's edge,
  // ellPlan; an all-day chip's title too.)
  const TXT = ':is(.ev-title, .ev-time, .ev-loc):not(.sbe)';
  const linesOf = (el) => el.matches('.ev-inner') ? el.querySelectorAll(TXT) : el.matches('.mv-chip > .n, .ad-chip > .ad-t') && !el.classList.contains('sbe') ? [el] : [];
  let pending = null, running = [], held = [], marked = [], settleTop = null, settleA = null, tbA = null, endT = 0, back = null, sheet = null, sbA = null;
  const viewOf = (stage) => { for (const v of VIEWS) { const r = stage.querySelector(v.root); if (r) return [v, r]; } return [null, null]; };
  const rectOf = (el) => { const q = el.getBoundingClientRect(); return { l: q.left, t: q.top, w: q.width, h: q.height }; };
  const before = () => {
    const stage = app.querySelector('.main > .stage');
    if (!stage) return null;
    const [v, r] = viewOf(stage);
    if (!v) return null;
    const m = new Map(), own = new Map();
    for (const s of [...v.boxes, ...v.moves]) for (const el of r.querySelectorAll(s)) { const q = rectOf(el); if (q.w >= 1) m.set(el, q); }
    const sq = stage.getBoundingClientRect();
    for (const el of r.querySelectorAll([OWN_L, OWN_C, ...v.anchored.map((x) => x[0])].join(', '))) { if (el.classList.contains('sbe')) continue; const q = el.getBoundingClientRect(); if (q.width >= 0.5 && q.bottom > sq.top - 40 && q.top < sq.bottom + 40) own.set(el, q); }
    // Day's agenda fading in or out (below), if the slide before this one was still going.
    // (Round 25: a theme switch's colour animations, id 'mono-theme' (launch.rs), are not a glide.)
    const ag = r.querySelector(':scope > .agenda'), agOp = ag && ag.getAnimations().some((a) => !a.animationName && a.id !== 'mono-theme') ? parseFloat(getComputedStyle(ag).opacity) : null;
    // Round 22 — where the sheet's top shows (its copy's, while one draws it: the stage's own box
    // may stand elsewhere then, the margin below or the settle after the slide).
    const gl = app.querySelector(':scope > .sb-ghost-layer'), gc = gl && gl.firstChild && gl.firstChild.firstChild;
    const st = gc ? gc.getBoundingClientRect().top : sq.top;
    // Round 22 — the text lines of the events and chips shown (below, TXT): where each stands in
    // its part and how wide its room is.
    const lines = new Map();
    // (Its room as it shows, during a slide: less the clip it has then. Round 27: and its "…",
    // ellNow; where it is cut, ellAt.)
    // (None where no slide runs: battery saver, reduced motion.)
    const still = root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
    for (const [el, eq] of own) for (const t of linesOf(el)) {
      const q = t.getBoundingClientRect(), e = still ? null : ellNow(t, q);
      lines.set(t, [q.left - eq.left, e ? e.rm : q.width, e]);
    }
    if (!still) ellAt([...lines].map(([t, l]) => [t, l[2]]), ELL_MS[0]);
    return { v, r, m, own, st, agOp, lines };
  };
  const unmark = () => {
    for (const el of marked) { for (const k of ['--sbo', '--sbc', '--sbcy', '--sbd']) el.style.removeProperty(k); el.classList.remove('sbx', 'sbd'); if (el.__ell) ellUndo(el); }
    marked = [];
    if (sheet) { const f = sheet; sheet = null; f(); }
  };
  const stop = () => {
    for (const a of running) a.cancel();
    for (const a of held) a.cancel();
    if (settleA) settleA.cancel();
    if (tbA) tbA.cancel();
    clearTimeout(endT);
    running = []; held = []; settleA = null; tbA = null; settleTop = null; endT = 0;
    unmark();
    root.classList.remove('sbf', 'sbf-narrow', 'sbf-ag', 'sbf-ag-o', 'sbf-mt');
  };
  // What the slide's end lets go of (below); also, a little after it, in case the stage's own
  // keyframes never end (taken away: battery saver turned on during the slide).
  const finish = () => {
    clearTimeout(endT); endT = 0;
    // (Round 23: and the rest, ended there by now, unless the slide's keyframes ended early: reduced
    // motion turned on during it. Then what they made goes with them, in that frame.)
    for (const a of [...held, ...running]) a.cancel();
    held = []; running = [];
    unmark();
    root.classList.remove('sbf', 'sbf-narrow', 'sbf-ag', 'sbf-ag-o', 'sbf-mt');
  };
  const glide = (snap, closing) => {
    const main = app.querySelector('.main'), stage = main && main.querySelector(':scope > .stage');
    if (!stage || !snap || !snap.r.isConnected) { stop(); return; }
    const cs = getComputedStyle(main);
    const dur = parseFloat(cs.animationDuration) * 1000;
    if (!/^sb-main-/.test(cs.animationName) || !(dur > 50)) { stop(); return; }
    // Round 22 — after a toggle during the slide the column moves on the page's main thread
    // (sbComp): the schedule's glides are made there too, frame for frame with it (on the
    // compositor they ran a frame ahead of it: the grid stopped short of the sheet's right end).
    const comp = sbComp(main);
    const opt = { duration: dur, easing: cs.animationTimingFunction };
    // Opening, the schedule is laid out at its final width inside the stage that still reaches
    // past the edge by D; what sits beside the grid (Day's panel) ends its glide at -D and holds.
    const D = closing ? 0 : -(parseFloat(getComputedStyle(stage).marginRight) || 0);
    const { v, r, m, own } = snap;
    // Day's agenda shows at one of the two widths only (style.css: not in a calendar column of
    // 900 px or less): it shows for the whole slide (html.sbf-ag, style.css), so the grid glides
    // to the width it ends at; opening, out of the row at the stage's right end, which slides
    // past the window's edge. It fades in or out on the way, instead of taking or giving back
    // its room in one frame at the slide's end (closing) or start (opening).
    const ag = v.root === '.tg-wrap.view-Day' && !app.classList.contains('has-inspector') ? r.querySelector(':scope > .agenda') : null;
    let agF = 0;
    if (ag && closing && getComputedStyle(ag).display === 'none') {
      // Whether it shows at the width the calendar column ends at: a copy measured there.
      const as = getComputedStyle(app), w = innerWidth - parseFloat(as.paddingLeft) - parseFloat(as.paddingRight) - (parseFloat(cs.marginRight) || 0);
      const p = document.createElement('div'), a = document.createElement('aside');
      p.style.cssText = 'position:absolute;left:0;top:0;visibility:hidden;pointer-events:none;width:' + w + 'px;container:main / inline-size;';
      a.className = 'agenda'; p.appendChild(a); document.body.appendChild(p);
      try { if (getComputedStyle(a).display !== 'none') { root.classList.add('sbf-ag'); agF = 1; } } finally { p.remove(); }
    } else if (ag && !closing && m.has(ag) && getComputedStyle(ag).display === 'none') { root.classList.add('sbf-ag', 'sbf-ag-o'); agF = -1; }
    let sq = stage.getBoundingClientRect();
    const sdy = Math.abs(snap.st - sq.top) > 0.5 ? snap.st - sq.top : 0;
    settleTop = closing ? sq.top : null;
    // Round 22 — opening with the editor open, the toolbar takes a second row (or, after a toggle
    // during the slide or the settle after it, the sheet's top stands above where the stage is
    // laid out): the stage keeps its top and height for the slide (a margin takes the toolbar's
    // new row back) and what is in it glides down inside it, its bottom standing still at the
    // window's (the stage clips it there), instead of the whole sheet moving up and back down
    // (its bottom edge jumped up 32 px in the first frame). The margin goes as the slide ends,
    // when what is in it stands where the layout then puts it: it is the stage's own keyframes'
    // (style.css, sb-main-mt), so it goes in the very frame the toolbar changes rows (a margin
    // still there then, closing, made the stage taller for a frame, and a grid scrolled to its
    // end gave way by the margin).
    const mt = sdy < -0.5 ? sdy : 0;
    if (mt) { stage.style.setProperty('--sb-mt', mt + 'px'); root.classList.add('sbf-mt'); sq = stage.getBoundingClientRect(); }
    const ydy = mt ? 0 : sdy;
    const seen = (q) => q.width >= 0.5 && q.bottom > sq.top - 40 && q.top < sq.bottom + 40;
    // Every read first (the animations apply from the moment they are made), then every write.
    const boxes = [];
    for (const s of v.boxes) for (const el of r.querySelectorAll(s)) {
      const o = m.get(el); if (!o) continue;
      const n = rectOf(el);
      if (n.w < 1 || n.t > sq.bottom || n.t + n.h < sq.top) continue;
      const s0 = o.w / n.w, dx = o.l - n.l, dy = o.t - n.t - ydy;
      if (Math.abs(s0 - 1) < 0.002 && Math.abs(dx) < 0.3 && Math.abs(dy) < 0.3) continue;
      boxes.push([el, s0, dx, dy]);
    }
    const moves = [];
    for (const s of v.moves) for (const el of r.querySelectorAll(s)) {
      const o = m.get(el); if (!o || (agF && el === ag)) continue;
      const n = rectOf(el), dx = o.l - n.l, dy = o.t - n.t - ydy;
      if (Math.abs(dx) < 0.3 && Math.abs(dy) < 0.3 && !D) continue;
      moves.push([el, dx, dy]);
    }
    const counters = [], marks = [], fixes = [], cuts = [], items = [];
    for (const [bx, s0] of boxes) {
      if (Math.abs(s0 - 1) < 0.002) continue;
      const bo = m.get(bx), bn = bx.getBoundingClientRect();
      // Anchored ones first (their point goes in --sbo), then every counter: where it stood before
      // against where the box's scale alone would put it (a layout that is not proportional: fixed
      // paddings, a day's aspect-ratio cap, a header that stacks its label in a narrow cell); any
      // difference glides out with the scale (--sbc / --sbcy).
      const mk = new Map();
      for (const [sel, anc, side] of v.anchored) for (const el of bx.querySelectorAll(sel)) {
        const a = el.closest(anc); if (!a) continue;
        const q = el.getBoundingClientRect(); if (!seen(q)) continue;
        const aq = a.getBoundingClientRect();
        const p = (side === 'l' ? aq.left : side === 'c' ? (aq.left + aq.right) / 2 : aq.right) - q.left;
        marks.push([el, p]); mk.set(el, [p, side === 'l' ? 0 : side === 'c' ? 0.5 : 1]);
      }
      for (const el of bx.querySelectorAll(v.counters)) {
        const q = el.getBoundingClientRect(); if (!seen(q)) continue;
        counters.push([el, s0]);
        const o = own.get(el); if (!o) continue;
        let cx;
        const am = mk.get(el);
        if (am) { const [p, f] = am; cx = o.left + f * o.width - (bo.l + s0 * (q.left + p - bn.left) - p + f * q.width); }
        else { const c = el.matches(OWN_C) ? 0.5 : 0; cx = o.left + c * o.width - (bo.l + s0 * (q.left + c * q.width - bn.left)); }
        const cy = o.top + 0.5 * o.height - (bo.t + (q.top + 0.5 * q.height - bn.top));
        if (Math.abs(cx) > 1 || Math.abs(cy) > 1) fixes.push([el, cx / (s0 - 1), cy / (s0 - 1)]);
        // Its text lines (above): a line cut short at either width, or standing elsewhere in it.
        for (const t of linesOf(el)) {
          const ol = snap.lines.get(t); if (!ol) continue;
          const tq = t.getBoundingClientRect();
          items.push([t, el, { e: ol[2] }, tq, t === el ? 0 : ol[0] - (tq.left - q.left), s0, ol[1]]);
        }
      }
    }
    // Round 27 — each line's "…" (ellPlan): a stand-in riding the clip's edge, or the line as it
    // is, or (no time left) clipped at its room as before.
    const ep = ellPlan(items, ELL_MS[1], ELL_LOAD.sb);
    for (const it of ep.keep) if (Math.abs(it[4]) > 0.5) cuts.push([it[0], it[4], null, it[5]]);
    for (const p of ep.fk) cuts.push([p.t, p.it[4], p, p.it[5]]);
    for (const [t, , , tq, dx, s0, rm] of ep.old) {
      const nw = tq.width, tw = t.scrollWidth, cut = tw > nw + 0.5 || tw > rm + 0.5;
      if ((cut && Math.abs(rm - nw) > 0.5) || Math.abs(dx) > 0.5) cuts.push([t, dx, cut ? nw - rm : null, s0]);
    }
    for (const [el, p] of marks) el.style.setProperty('--sbo', p.toFixed(2) + 'px');
    for (const [el, x, y] of fixes) { el.style.setProperty('--sbc', x.toFixed(2) + 'px'); el.style.setProperty('--sbcy', y.toFixed(2) + 'px'); }
    for (const [t, dx, c, s0] of cuts) {
      if (c !== null && typeof c === 'object') {
        c.kf = ellWrite(c, 'sbx');
        // (A chip's title is a counter itself: its stand-in turns as it does.)
        if (t === c.it[1]) for (const k of ['--sbo', '--sbc', '--sbcy']) { const x = t.style.getPropertyValue(k); if (x) c.f.style.setProperty(k, x); }
      } else if (c !== null) t.classList.add('sbx');
      if (Math.abs(dx) > 0.5) { t.style.setProperty('--sbd', (dx / (1 - s0)).toFixed(3) + 'px'); t.classList.add('sbd'); }
    }
    marked = [...marks.map(([el]) => el), ...fixes.map(([el]) => el), ...cuts.map(([el]) => el)];
    // Made in the same task as the slide's own CSS animation: all start on the same frame with the
    // same start time. (Setting startTime on each again changes nothing and costs a 60-120 ms
    // hitch with ~340 animations: measured, round 20.)
    for (const [el, s0, dx, dy] of boxes) running.push(el.animate([{ transform: `translate(${dx}px, ${dy}px) scaleX(${s0})` }, { transform: 'none' }], { ...opt, composite: comp }));
    for (const [el, s0] of counters) running.push(el.animate([{ '--sbk': s0 }, { '--sbk': 1 }], opt));
    for (const [t, dx, c, s0] of cuts) {
      // (Its move is its own --sbk's, as a counter's: style.css, .sbd. A transform animation on
      // each, some hundreds of them, cost a fifth of the frame rate.)
      if (Math.abs(dx) > 0.5) running.push(t.animate([{ '--sbk': s0 }, { '--sbk': 1 }], opt));
      // (Round 27: its clip where its text shows, and its "…"'s stand-in, ellWrite; a chip's title
      // is a counter itself: its stand-in turns as it does.)
      if (c !== null && typeof c === 'object') {
        running.push(t.animate(c.kf.line, opt));
        const a = c.f.animate(c.kf.fake, opt);
        running.push(a); t.__ell.a = a;
        if (t === c.it[1]) running.push(c.f.animate([{ '--sbk': s0 }, { '--sbk': 1 }], opt));
      } else if (c !== null) running.push(t.animate([{ clipPath: `inset(-40px ${c}px -40px -40px)` }, { clipPath: 'inset(-40px 0px -40px -40px)' }], opt));
    }
    for (const [el, dx, dy] of moves) {
      const a = el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: D ? `translate(${-D}px, 0)` : 'none' }], { ...opt, fill: D ? 'forwards' : 'none', composite: comp });
      (D ? held : running).push(a);
    }
    // Round 21 — the sheet's right end stands still, rounded, with the gutter beside it, in every
    // frame: the stage reaches past the window's edge (style.css, sb-main-wide: its layout is the
    // calendar column's, wider by the sidebar's room) and does not move across meanwhile, its
    // right end held at the column's (the opposite of the column's slide, on the compositor: the
    // same duration and easing), so its own clip keeps its rounded right corners there. What is
    // in it goes with the column (the opposite move again) and keeps the rounded left corners
    // the stage's clip gives it at rest (a clip of its own, the stage's inner radius); the sheet's
    // background and border are drawn behind it, its right end standing still (sbGhost). With
    // the editor open the stage's top glides too (sdy).
    let sx = null;
    try {
      const [o0, o1] = sbOffsets(app, main, closing);
      const mr = main.getBoundingClientRect().right, c0 = mr - sq.right - o0, c1 = mr - sq.right - o1;
      const scs = getComputedStyle(stage), bl = parseFloat(scs.borderLeftWidth) || 0;
      const rt = Math.max(0, (parseFloat(scs.borderTopLeftRadius) || 0) - bl), rb = Math.max(0, (parseFloat(scs.borderBottomLeftRadius) || 0) - bl);
      const kids = [...stage.children], made = [];
      let gh = null, kmo = null;
      sheet = () => { if (kmo) kmo.disconnect(); for (const a of made) a.cancel(); for (const k of kids) k.style.removeProperty('clip-path'); if (gh) gh.undo(); if (mt) { root.classList.remove('sbf-mt'); stage.style.removeProperty('--sb-mt'); } };
      // (Held at their end until the slide's own end lets go of them, finish(); added onto the
      // column's own move's thread after a toggle during the slide, sbComp.)
      const of = { ...opt, fill: 'forwards', composite: comp };
      // With the margin (mt): the sheet's top glides down to where the stage's ends, its bottom
      // standing still (sbGhost: its end rect, the copies starting taller).
      gh = mt ? sbGhost(stage, app, main, false, 'auto', o0, o1, of, mt, { dh0: -mt, P: { left: sq.left, top: sq.top - mt, width: sq.width, height: sq.height + mt } })
        : sbGhost(stage, app, main, false, 'auto', o0, o1, of, sdy);
      const clip = (b) => `inset(0px -100000px ${b}px 0px round ${rt}px 0px 0px ${rb}px)`;
      for (const k of kids) k.style.setProperty('clip-path', clip(0));
      made.push(stage.animate([{ transform: `translate(${c0}px, ${ydy}px)` }, { transform: `translate(${c1}px, 0px)` }], of));
      for (const k of kids) made.push(k.animate([{ transform: `translateX(${-c0}px)` }, { transform: `translate(${-c1}px, ${-mt}px)` }], of));
      // (What is in it, gliding down, shows as far as the stage's bottom, rounded there.)
      if (mt) for (const k of kids) made.push(k.animate([{ clipPath: clip(0) }, { clipPath: clip(-mt) }], { ...of, composite: 'replace' }));
      // Round 23 — what the stage gets during the slide (another view): it goes with the rest, from
      // where they stand (no glide of its own: it is new), instead of standing with the stage and
      // jumping to its place as the slide ends (opening: by the sidebar's width).
      const ride = (k) => {
        kids.push(k);
        k.style.setProperty('clip-path', clip(0));
        const ks = [k.animate([{ transform: `translateX(${-c0}px)` }, { transform: `translate(${-c1}px, ${-mt}px)` }], of)];
        if (mt) ks.push(k.animate([{ clipPath: clip(0) }, { clipPath: clip(-mt) }], { ...of, composite: 'replace' }));
        for (const a of ks) { a.currentTime = made[0].currentTime; made.push(a); running.push(a); }
      };
      kmo = new MutationObserver((rs) => { for (const r of rs) for (const k of r.addedNodes) if (k.nodeType === 1 && !kids.includes(k)) try { ride(k); } catch (_) {} });
      kmo.observe(stage, { childList: true });
      running.push(...made);
      sx = made;
    } catch (_) { if (sheet) { const f = sheet; sheet = null; f(); } sx = null; }
    if (sdy && !sx) { if (mt) { root.classList.remove('sbf-mt'); stage.style.removeProperty('--sb-mt'); } running.push(stage.animate([{ transform: `translateY(${sdy}px)` }, { transform: 'none' }], { ...opt, composite: comp })); }
    const ao = snap.agOp;
    if (agF > 0) held.push(ag.animate([{ opacity: ao === null ? 0 : ao }, { opacity: 1 }], { duration: dur * 0.7, delay: ao === null ? dur * 0.2 : 0, easing: 'ease-in-out', fill: 'both' }));
    if (agF < 0) held.push(ag.animate([{ opacity: ao === null ? 1 : ao }, { opacity: 0 }], { duration: dur * 0.6, easing: 'ease-in-out', fill: 'forwards' }));
    endT = setTimeout(() => { settleTop = null; finish(); }, dur + 400);
  };
  const flip = (closing) => {
    stop();
    const snap = pending; pending = null;
    if (!wide.matches || root.classList.contains('low-power')) return;
    root.classList.add('sbf');
    if (!closing) root.classList.add('sbf-narrow');
    queueMicrotask(() => { try { glide(snap, closing); } catch (_) { stop(); } });
  };
  // The slide is over (the stage's own keyframes end): the narrow layout's padding and the held
  // glides go in that frame; closing, the stage settles to the top the one-row toolbar gives it.
  const onEnd = (e) => {
    if (!/^sb-main-wide-/.test(e.animationName) || !app.contains(e.target)) return;
    finish();
    if (e.animationName === 'sb-main-wide-c' && settleTop != null) {
      const st = e.target, t0 = settleTop; settleTop = null;
      const dy = t0 - st.getBoundingClientRect().top;
      const so = { duration: 320, easing: 'cubic-bezier(.4, 0, .2, 1)' }; // gentle start: it starts in a long frame (the toolbar's new row)
      // Round 22 — its top glides up, its bottom standing still at the window's: the sheet's look
      // drawn by copies whose top glides (sbGhost, starting that much shorter), what is in it
      // gliding up inside the stage, which already has its new place and height (its top corners
      // rounded by a clip of their own meanwhile; the stage's clip rounds the bottom ones). The
      // whole stage moving down and back up took its bottom 22 px past the window's edge.
      if (Math.abs(dy) > 0.5) {
        const main = st.parentElement, kids = [...st.children], made = [];
        let gh = null;
        try {
          const c = getComputedStyle(st), bl = parseFloat(c.borderLeftWidth) || 0;
          const r1 = Math.max(0, (parseFloat(c.borderTopLeftRadius) || 0) - bl), r2 = Math.max(0, (parseFloat(c.borderTopRightRadius) || 0) - bl);
          gh = sbGhost(st, app, main, false, 'auto', 0, 0, so, dy, { dh0: -dy });
          if (gh) for (const k of kids) k.style.setProperty('clip-path', `inset(0px round ${r1}px ${r2}px 0px 0px)`);
        } catch (_) { if (gh) gh.undo(); gh = null; }
        if (gh) for (const k of kids) made.push(k.animate([{ transform: `translateY(${dy}px)` }, { transform: 'none' }], so));
        else made.push(st.animate([{ transform: `translateY(${dy}px)` }, { transform: 'none' }], so));
        const done = () => { for (const a of made) a.cancel(); if (gh) { gh.undo(); gh = null; for (const k of kids) k.style.removeProperty('clip-path'); } };
        const me = { cancel: done };
        settleA = me;
        Promise.all(made.map((a) => a.finished)).then(() => { if (settleA === me) { settleA = null; done(); } }, () => {});
      }
      // The toolbar went back to one row: its glass keeps the two rows' height and eases to the
      // one row's with the stage (the bottom padding takes the difference, so what is inside
      // stays where it is and its content box, which tbWatch observes, keeps its size; the
      // margin below gives it back, so nothing under it is laid out again).
      const tb = st.parentElement && st.parentElement.querySelector(':scope > .toolbar');
      if (tb && dy > 0.5) {
        const c = getComputedStyle(tb), h = tb.getBoundingClientRect().height, pb = parseFloat(c.paddingBottom) || 0, mb = parseFloat(c.marginBottom) || 0;
        tbA = tb.animate([{ height: (h + dy) + 'px', paddingBottom: (pb + dy) + 'px', marginBottom: (mb - dy) + 'px' },
          { height: h + 'px', paddingBottom: pb + 'px', marginBottom: mb + 'px' }], so);
      }
    }
  };
  addEventListener('animationend', onEnd, true);
  // Round 23 — the window resized during the slide (across 981 px too), or the editor opened or
  // closed: the slide ends in that frame, everything where the new layout puts it (its glides were
  // made for the old one: they went on to the old places, and what changed came in one frame as
  // the slide ended). The toolbar's glides go in that frame too (tbGlide).
  const endNow = () => {
    if (!root.classList.contains('sbf') && !back && !sbA && !settleA && !tbA) return;
    try {
      for (const el of [app, ...app.querySelectorAll('.main, .main > .stage, .main > .toolbar')]) for (const a of el.getAnimations()) if (/^sb-main-/.test(a.animationName || '')) a.finish();
      const sb = app.querySelector(':scope > .sidebar');
      if (sb) for (const a of sb.getAnimations()) if (a.id !== 'mono-theme') a.finish();
    } catch (_) {}
    if (back) { back.cancel(); back = null; }
    if (sbA) { sbA.cancel(); sbA = null; }
    stop();
  };
  addEventListener('resize', endNow);
  // (Reduced motion turned on during it, likewise: the slide's keyframes end at once, style.css.)
  const rmq = matchMedia('(prefers-reduced-motion: reduce)'), rmc = () => { if (rmq.matches) endNow(); };
  rmq.addEventListener('change', rmc);
  // Battery saver turned off: the slide's keyframes, which it took away (style.css), would start
  // again on their own, a slide with no toggle (the calendar column sliding in from the left, the
  // grid reaching past the window's edge, then narrowing in one frame). They go before they show.
  let lp = root.classList.contains('low-power');
  const lpMo = new MutationObserver(() => {
    const now = root.classList.contains('low-power');
    if (now === lp) return;
    lp = now;
    // Round 22 — turned on during the slide: the slide's keyframes go (style.css), so the glides
    // made for it go too, in the same frame (everything stands where it ends, as with the
    // saver on from the start), the column's and the sidebar's own included.
    if (now) { stop(); if (back) { back.cancel(); back = null; } if (sbA) { sbA.cancel(); sbA = null; } return; }
    for (const el of [app, ...app.querySelectorAll('.main, .main > .stage, .main > .toolbar')]) {
      getComputedStyle(el).animationName;
      for (const a of el.getAnimations()) if (/^sb-main-/.test(a.animationName || '')) a.cancel();
    }
  });
  lpMo.observe(root, { attributes: true, attributeFilter: ['class'] });
  const set = Element.prototype.setAttribute;
  app.setAttribute = function (name, value) {
    if (name === 'class') {
      const was = this.classList.contains('no-sidebar'), now = /(^|\s)no-sidebar(\s|$)/.test(value);
      if (was !== now && /(^|\s)sb-moved(\s|$)/.test(value) && wide.matches) {
        // Round 22 — a toggle during the slide (or the settle after it): where everything stands is
        // read at one instant. WebKit gives a moving part's place at the moment it is read (the
        // clock runs on within this task), so the column, read first, and the toolbar's parts and
        // the schedule's, read some milliseconds later, did not agree: the glides that go on from
        // there started up to 28 px off. Every animation in the app is held at this instant until
        // the new glides are made (the microtask after them lets the rest go on).
        let frozen = null, sliding = false;
        try {
          const m = this.querySelector('.main');
          sliding = !!m && m.getAnimations().some((a) => a.playState === 'running' && /^sb-main-(open|close)$/.test(a.animationName || ''));
          if (m && (sliding || settleA || tbA || m.getAnimations().some((a) => a.playState === 'running' && /^sb-main-/.test(a.animationName || '')))) {
            // (Held where the last frame showed them: their current time is the frame's.)
            frozen = [];
            for (const a of document.getAnimations()) {
              const tg = a.effect && a.effect.target;
              if (a.playState !== 'running' || !tg || !this.contains(tg)) continue;
              // (Set again: a paused CSS animation is otherwise still read at the moment.)
              a.pause();
              const ct = a.currentTime;
              if (ct !== null) a.currentTime = ct;
              frozen.push(a);
            }
          }
        } catch (_) {}
        try { pending = before(); } catch (_) { pending = null; }
        // Round 22 — the toolbar's glass easing to one row after the slide (tbA, below): the height
        // it shows, for the glide that starts now (tbGlide).
        try { const tb = tbA && this.querySelector('.main > .toolbar'); this.__tbH0 = tb ? tb.getBoundingClientRect().height : null; } catch (_) { this.__tbH0 = null; }
        // A toggle during the slide: the calendar column's keyframes start over from their own
        // first frame (style.css, sb-main-open / -close), some way from where the column stands.
        // An animation added onto them takes the difference, gone with the same timing, so it
        // goes on from where it is (the sidebar's own transition turns back from where it is).
        const main = this.querySelector('.main'), sb = this.querySelector(':scope > .sidebar');
        let m0 = null, s0 = null;
        const tx = (el) => { const t = getComputedStyle(el).transform; return new DOMMatrixReadOnly(t === 'none' ? undefined : t).m41; };
        try { if (main && sliding) { m0 = main.getBoundingClientRect().left; if (sb) s0 = tx(sb); } } catch (_) {}
        set.call(this, name, value);
        if (back) { back.cancel(); back = null; }
        if (m0 !== null) try {
          const dx = m0 - main.getBoundingClientRect().left, c = getComputedStyle(main);
          const t = { duration: parseFloat(c.animationDuration) * 1000, easing: c.animationTimingFunction, composite: 'add' };
          if (Math.abs(dx) > 0.5) back = main.animate([{ transform: `translateX(${dx}px)` }, { transform: 'none' }], t);
          // Round 22 — the sidebar turns back with the column, frame for frame: its own transition
          // turning back is shorter than the column's slide (CSS shortens a reversed transition)
          // and ran on another thread, so it went over the column (or left a wider gap) on the
          // way. Once its class has changed too (Dioxus sets it in the same batch), its transform
          // goes from where it stood to where it ends with the column's timing, added the same way.
          if (sb && s0 !== null) queueMicrotask(() => { try {
            getComputedStyle(sb).transform;
            for (const a of sb.getAnimations()) if (a === sbA || a.transitionProperty === 'transform') a.cancel();
            sbA = null;
            const d = s0 - tx(sb);
            if (Math.abs(d) > 0.5) sbA = sb.animate([{ transform: `translateX(${d}px)` }, { transform: 'none' }], t);
          } catch (_) {} });
        } catch (_) {}
        flip(now);
        if (frozen) queueMicrotask(() => { for (const a of frozen) if (a.playState === 'paused') try { a.play(); } catch (_) {} });
        return;
      }
      if (was === now && this.classList.contains('has-inspector') !== /(^|\s)has-inspector(\s|$)/.test(value)) endNow();
    }
    return set.call(this, name, value);
  };
  // A new app element (onApp): this one's wrapper, listener and glides go.
  return () => { removeEventListener('animationend', onEnd, true); removeEventListener('resize', endNow); rmq.removeEventListener('change', rmc); lpMo.disconnect(); stop(); if (back) back.cancel(); back = null; if (sbA) sbA.cancel(); sbA = null; delete app.setAttribute; app.__sbGlide = false; };
};
onApp(sbGlide);
// Round 24 — the editor (inspector) opening or closing on its own, with no sidebar toggle. The
// calendar column made room for it with a margin transition: every frame WebKit laid the column
// out again at a width between the two (some 20 ms with a busy week: 45-50 frames a second), and
// its container queries switched the toolbar's layout in single frames on the way (its parts
// jumped 75-114 px; the date range, the search placeholder and the Now button popped in or out;
// the toolbar changed rows and the schedule moved 32 px at once). Now the layout switches once, as
// the class changes, and everything goes from where it stood (as it showed: a glide still going is
// taken from where it is) to where it ends with the editor's own slide, its duration and easing,
// on the compositor where it can:
//  - the panels' looks (the toolbar's glass, the schedule's sheet): drawn by copies whose left
//    edge, right end, top and bottom each go from the old place to the new one (igGhost; the
//    panels' own look is off meanwhile, .sb-ghost), rounded, with the gutter beside the editor;
//  - the toolbar's parts: each from its old place to its new one (the title by its left edge, the
//    view switcher by its middle, the controls on the right by their right edge), widths easing
//    (the search field, the switcher); what shows at one width only (the date range, the year,
//    the search placeholder and ⌘K, the Now button) fades where it stands, out of the row; a
//    title set in another size crosses over; the switcher changing rows fades into its new one;
//  - the schedule: laid out once at its new size, every box from its old rect to its new one, the
//    text and round parts keeping their size (as sbGlide: translate + scaleX, --igk); what is in
//    the sheet shows only inside its look (a clip of its own), the stage keeping the wider or
//    taller box until the end (style.css, "editor: smooth open and close");
//  - the editor's content, closing, stays in it as it slides out (a copy), instead of going in
//    the first frame.
const inspGlide = (app) => {
  if (app.__inspGlide) return null;
  app.__inspGlide = true;
  const root = document.documentElement;
  const wide = matchMedia('(min-width: 981px)'), rmq = matchMedia('(prefers-reduced-motion: reduce)');
  root.classList.add('ig-on');
  const rq = (el) => el.getBoundingClientRect();
  const R = (q) => ({ l: q.left, t: q.top, r: q.right, b: q.bottom, w: q.width, h: q.height });
  const shown = (el) => !!el && el.isConnected && el.getClientRects().length > 0 && rq(el).width > 0.5;
  const opOf = (el) => parseFloat(getComputedStyle(el).opacity);
  let cur = null, gen = 0;
  // The schedule's parts, as the sidebar's glide takes them (sbGlide): boxes that scale, counters
  // that keep their size, the point each counter hangs from, the text lines of events and chips.
  const TGC = '.tg-hd > *, .ev-inner, .ev-cat-ic, .now-dot, .ad-chip > .ad-t';
  const VIEWS = [
    { root: '.tg-wrap.view-Day', boxes: ['.tg-head-days', '.tg-allday-days', '.tg-days'], counters: TGC,
      anchored: [['.tg-hd > *', '.tg-hd', 'l'], ['.ev-cat-ic', '.ev', 'r'], ['.ad-chip > .ad-t', '.ad-chip', 'l']] },
    { root: '.tg-wrap', boxes: ['.tg-head-days', '.tg-allday-days', '.tg-days'], counters: TGC,
      anchored: [['.tg-hd > *', '.tg-hd', 'c'], ['.ev-cat-ic', '.ev', 'r'], ['.ad-chip > .ad-t', '.ad-chip', 'l']] },
    { root: '.mv', boxes: ['.mv-head', '.mv-grid'], counters: '.mv-wd, .mv-num-row > *, .mv-chip > *, .mv-more',
      anchored: [['.mv-num-row > *', '.mv-num-row', 'r'], ['.mv-chip > *', '.mv-chip', 'l'], ['.mv-more', '.mv-cell', 'l']] },
    { root: '.yv', boxes: ['.ym'], counters: '.ym-title, .ym-wds > *, .yd', anchored: [['.ym-title', '.ym', 'l']] },
  ];
  const OWN_L = '.ev-inner, .mv-wd', OWN_C = '.now-dot, .ym-wds > *, .yd';
  const TXT = ':is(.ev-title, .ev-time, .ev-loc):not(.sbe)';
  const linesOf = (el) => el.matches('.ev-inner') ? el.querySelectorAll(TXT) : el.matches('.mv-chip > .n, .ad-chip > .ad-t') && !el.classList.contains('sbe') ? [el] : [];
  const viewOf = (stage) => { for (const v of VIEWS) { const r = stage.querySelector(v.root); if (r) return [v, r]; } return [null, null]; };
  // Where a panel's look shows: its copies' while a glide draws it (this one's, or the sidebar
  // slide's: sbGhost), else its own box.
  const lookOf = (p) => {
    if (p.__igLook) return p.__igLook();
    // (The sidebar slide's copies: their left edge goes with the column, their right end stands at
    // the column's where it ends, as sbGhost puts it: its layout right less the slide's offset.)
    if (p.classList.contains('sb-ghost')) {
      const ly = p.matches('.toolbar') ? p.querySelector(':scope > .sb-ghost-layer') : app.querySelector(':scope > .sb-ghost-layer');
      const a = ly && (ly.__sbA || (ly.children[0] && ly.children[0].firstChild)), main = app.querySelector('.main');
      if (a && main) {
        const qa = rq(a), t = getComputedStyle(main).transform, o0 = new DOMMatrixReadOnly(t === 'none' ? undefined : t).m41, r = rq(main).right - o0;
        return { l: qa.left, r, t: qa.top, b: qa.bottom, w: r - qa.left, h: qa.height };
      }
    }
    return R(rq(p));
  };
  // A panel's look for the glide, from rect A to rect B (window px), its left edge, right end, top
  // and bottom each going with the easing: two empty copies of it meeting at a line that stands
  // still just past its left corners, `a` going with the left edge, `b` with the right end (on the
  // compositor), their tops and heights easing (main thread). A frosted look (the toolbar's glass)
  // is one copy, G, inside a rounded clip, Wc, that goes with the right end (two frosted copies
  // side by side blur each other's tint near their line: sbGhost, Round 24); a and b keep only the
  // outer shadow, and a cap in Wc draws the border and the fine inset lines round the right
  // corners. `Cn` (in the clip, standing still) holds stand-ins that show only inside the look.
  const igGhost = (panel, host, before, z, A, B, opt, clip) => {
    const c = getComputedStyle(panel);
    const look = 'box-sizing:border-box;position:absolute;margin:0;padding:0;pointer-events:none;animation:none;transition:none;';
    const g = document.createElement('div');
    g.className = 'sb-ghost-layer ig-layer';
    g.setAttribute('aria-hidden', 'true');
    g.style.cssText = 'position:absolute;left:0;top:0;width:0;height:0;margin:0;padding:0;border:0;overflow:visible;pointer-events:none;z-index:' + z + ';';
    host.insertBefore(g, before);
    const gq = rq(g), gx = gq.left, gy = gq.top;
    const rl = Math.max(parseFloat(c.borderTopLeftRadius) || 0, parseFloat(c.borderBottomLeftRadius) || 0);
    const rr = Math.max(parseFloat(c.borderTopRightRadius) || 0, parseFloat(c.borderBottomRightRadius) || 0);
    const EX = 160, Lmin = Math.min(A.l, B.l), Lmax = Math.max(A.l, B.l), Rmax = Math.max(A.r, B.r);
    const m = Math.round(Lmax + rl + 6), top = Math.min(A.t, B.t) - EX, hh = Math.max(A.b, B.b) - top + EX, W = Rmax - Lmin + EX;
    const box = (l, t, w, h) => 'left:' + l + 'px;top:' + t + 'px;width:' + w + 'px;height:' + h + 'px;';
    const prop = (ps) => { let s = ''; for (const p of ps) { const v = c.getPropertyValue(p); if (v) s += p + ':' + v + ';'; } return s; };
    const RAD = ['border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius'];
    const BG = ['background-color', 'background-image', 'background-size', 'background-position', 'background-repeat'];
    const BF = ['-webkit-backdrop-filter', 'backdrop-filter'];
    let bord = '';
    for (const s of ['top', 'right', 'bottom', 'left']) bord += 'border-' + s + ':' + c.getPropertyValue('border-' + s + '-width') + ' ' + c.getPropertyValue('border-' + s + '-style') + ' ' + c.getPropertyValue('border-' + s + '-color') + ';';
    const bfv = c.getPropertyValue('-webkit-backdrop-filter') || c.getPropertyValue('backdrop-filter');
    const frost = !!bfv && bfv !== 'none', glass = panel.classList.contains('glass');
    const w1 = document.createElement('div'), w2 = document.createElement('div'), a = document.createElement('div'), b = document.createElement('div');
    w1.style.cssText = look + 'overflow:hidden;' + box(Lmin - EX - gx, top - gy, m - (Lmin - EX), hh);
    w2.style.cssText = look + 'overflow:hidden;' + box(m - gx, top - gy, Rmax + EX - m, hh);
    const ax = A.l - (Lmin - EX), bx = A.r - W - m;
    let Wc = null, G = null, Kw = null, K = null, Cn = null;
    if (frost) {
      const parts = [];
      let dep = 0, cur = '';
      for (const ch of c.getPropertyValue('box-shadow') || '') {
        if (ch === '(') dep++; else if (ch === ')') dep--;
        if (ch === ',' && !dep) { parts.push(cur.trim()); cur = ''; } else cur += ch;
      }
      if (cur.trim() && cur.trim() !== 'none') parts.push(cur.trim());
      const ins = parts.filter((x) => /\binset\b/.test(x)), outer = parts.filter((x) => !/\binset\b/.test(x));
      const thin = ins.filter((x) => { const n = x.replace(/[a-z-]+\([^)]*\)/gi, '').match(/-?[\d.]+px/g) || []; return !(parseFloat(n[2]) > 0); });
      const sh = 'box-shadow:' + (outer.length ? outer.join(', ') : 'none') + ';' + prop(RAD);
      a.style.cssText = look + sh + box(ax, A.t - top, W, A.h);
      b.style.cssText = look + sh + box(bx, A.t - top, W, A.h);
      Wc = document.createElement('div'); G = document.createElement('div'); Kw = document.createElement('div'); K = document.createElement('div');
      Wc.style.cssText = look + 'overflow:hidden;' + prop(RAD) + box(A.r - W - gx, A.t - gy, W, A.h);
      if (glass) G.className = 'glass';
      G.style.cssText = look + prop(BG) + bord + prop(BF) + prop(RAD) + 'box-shadow:' + (ins.length ? ins.join(', ') : 'none') + ';' + box(W - (A.r - A.l), 0, Rmax - Lmin, A.h);
      const kw = Math.max(2, rr - 6);
      Kw.style.cssText = look + 'overflow:hidden;' + box(W - kw, 0, kw, A.h);
      K.style.cssText = look + bord + 'border-left:0;background:none;box-shadow:' + (thin.length ? thin.join(', ') : 'none') + ';border-top-right-radius:' + c.borderTopRightRadius + ';border-bottom-right-radius:' + c.borderBottomRightRadius + ';' + box(kw - (rr + 24), 0, rr + 24, A.h);
      Kw.appendChild(K); Wc.appendChild(G); Wc.appendChild(Kw);
      Cn = G;
    } else {
      const css = prop(BG) + prop(['box-shadow']) + prop(RAD) + bord;
      if (glass) { a.className = 'glass'; b.className = 'glass sbg-r'; }
      a.style.cssText = look + css + box(ax, A.t - top, W, A.h);
      b.style.cssText = look + css + box(bx, A.t - top, W, A.h);
      if (clip) {
        Wc = document.createElement('div'); Cn = document.createElement('div');
        Wc.style.cssText = look + 'overflow:hidden;' + prop(RAD) + box(A.r - W - gx, A.t - gy, W, A.h);
        Cn.style.cssText = look + box(W - (A.r - A.l), 0, Rmax - Lmin, A.h);
        Wc.appendChild(Cn);
      }
    }
    // The sheen (.glass::before) is sized by its box: the look's own width, eased (style.css,
    // "the copies' sheen": --sbg-w, scaleX).
    const bxw = (parseFloat(c.borderLeftWidth) || 0) + (parseFloat(c.borderRightWidth) || 0), W0 = A.w - bxw, W1 = B.w - bxw;
    const sheens = glass ? (frost ? [G] : [a, b]) : [];
    if (W1 > 1) for (const x of sheens) x.style.setProperty('--sbg-w', W1 + 'px');
    w1.appendChild(a); w2.appendChild(b); g.appendChild(w1); g.appendChild(w2);
    if (Wc) g.appendChild(Wc);
    panel.classList.add('sb-ghost');
    const dl = B.l - A.l, dr = B.r - A.r, anims = [];
    const tr = (x, k) => anims.push(x.animate([{ transform: 'translateX(0px)' }, { transform: 'translateX(' + k + 'px)' }], opt));
    if (Math.abs(dl) > 0.01) tr(a, dl);
    if (Math.abs(dr) > 0.01) tr(b, dr);
    if (Wc) { if (Math.abs(dr) > 0.01) tr(Wc, dr); if (Math.abs(dl - dr) > 0.01) tr(Cn, dl - dr); }
    if (Math.abs(A.t - B.t) > 0.01 || Math.abs(A.h - B.h) > 0.01) {
      const vo = { ...opt, composite: 'replace' };
      for (const x of [a, b]) anims.push(x.animate([{ top: (A.t - top) + 'px', height: A.h + 'px' }, { top: (B.t - top) + 'px', height: B.h + 'px' }], vo));
      if (Wc) anims.push(Wc.animate([{ top: (A.t - gy) + 'px', height: A.h + 'px' }, { top: (B.t - gy) + 'px', height: B.h + 'px' }], vo));
      if (frost) for (const x of [G, Kw, K]) anims.push(x.animate([{ height: A.h + 'px' }, { height: B.h + 'px' }], vo));
      else if (Cn) anims.push(Cn.animate([{ height: A.h + 'px' }, { height: B.h + 'px' }], vo));
    }
    if (W1 > 1 && Math.abs(W0 - W1) > 0.5) for (const x of sheens) {
      try { anims.push(x.animate([{ transform: 'scaleX(' + (W0 / W1) + ')' }, { transform: 'none' }], { ...opt, composite: 'replace', pseudoElement: '::before' })); } catch (_) {}
    }
    panel.__igLook = () => { const qa = rq(a), qb = rq(b); return { l: qa.left, r: qb.right, t: qa.top, b: qa.bottom, w: qb.right - qa.left, h: qa.height }; };
    // Round 25 — where the look stands as the glide starts and as it ends, for the living effects
    // (effects.js: drawn where it ends, what lies near the edges that move resting meanwhile).
    const fx = { s: [A.l, A.t, A.w, A.h], e: [B.l, B.t, B.w, B.h], ig: true };
    panel.__sbFx = fx;
    // Where a stand-in shows a point of the window at the glide's start (Cn's coordinates).
    const cb = frost ? [parseFloat(c.borderLeftWidth) || 0, parseFloat(c.borderTopWidth) || 0] : [0, 0];
    const at = (x, y) => [x - A.l - cb[0], y - A.t - cb[1]];
    return { anims, Cn, at, undo: () => { for (const x of anims) x.cancel(); g.remove(); panel.classList.remove('sb-ghost'); delete panel.__igLook; if (panel.__sbFx === fx) delete panel.__sbFx; } };
  };
  // ---- what is read before the class changes (as it shows) ----
  const partsOf = (tb) => {
    const l = tb.querySelector(':scope > .tb-left'), s = tb.querySelector(':scope > .tb-center .segmented'), r = tb.querySelector(':scope > .tb-right');
    return l && s && r ? [...[...l.children].map((c) => [c, 0]), [s, 1], ...[...r.children].map((c) => [c, 2])] : null;
  };
  // What shows at one width only, inside a part: [selector, the part-side host, anchored right].
  const INNER = [['.tb-title > .tb-sub', '.tb-title', 0], ['.tb-title .tb-light', '.tb-title', 0], ['.search-btn > .search-ph', '.search-btn', 0], ['.search-btn > .search-kbd', '.search-btn', 1], ['.scope-btn .scope-name', '.scope-btn', 0]];
  const readTb = (tb) => {
    const ps = partsOf(tb);
    if (!ps) return null;
    const o = { look: lookOf(tb), els: ps.map(([el]) => el), ks: ps.map(([, k]) => k) };
    o.ps = ps.map(([el]) => shown(el) ? { ...R(rq(el)), op: opOf(el), disp: getComputedStyle(el).display, ml: parseFloat(getComputedStyle(el).marginLeft) || 0, mr: parseFloat(getComputedStyle(el).marginRight) || 0 } : null);
    o.inner = [];
    for (const [sel, hs, right] of INNER) for (const el of tb.querySelectorAll(sel)) {
      const h = el.closest(hs);
      if (!h || el.closest('[aria-hidden="true"]')) continue;
      const cs = getComputedStyle(el), on = shown(el);
      o.inner.push({ el, sel, h, right, on, q: on ? R(rq(el)) : null, hq: shown(h) ? R(rq(h)) : null, op: on ? opOf(el) : 0, disp: cs.display, font: cs.fontSize });
    }
    const title = tb.querySelector('.tb-title'), h1 = title && title.querySelector('h1');
    if (h1 && shown(h1)) {
      const cs = getComputedStyle(h1);
      o.h1 = { el: h1, q: R(rq(h1)), tq: R(rq(title)), font: cs.fontSize, trunc: h1.scrollWidth > h1.clientWidth + 1 };
      // Its stand-in, should the title cross over (made now: what it shows at this width).
      const g = h1.cloneNode(true);
      const bake = (src, dst) => { const s = getComputedStyle(src); dst.style.cssText += ';display:' + s.display + ';font-size:' + s.fontSize + ';font-weight:' + s.fontWeight + ';letter-spacing:' + s.letterSpacing + ';color:' + s.color + ';opacity:' + s.opacity + ';'; };
      bake(h1, g);
      const sl = h1.querySelectorAll('*'), gl = g.querySelectorAll('*');
      for (let i = 0; i < sl.length && i < gl.length; i++) bake(sl[i], gl[i]);
      o.h1.g = g;
    }
    const sf = tb.querySelector('.tb-right > .search-btn');
    if (sf && shown(sf)) { const cs = getComputedStyle(sf); o.sf = { el: sf, pad: [cs.paddingLeft, cs.paddingRight, cs.justifyContent] }; }
    const seg = tb.querySelector(':scope > .tb-center .segmented');
    if (seg && shown(seg)) { const g = seg.cloneNode(true), s1 = seg.querySelector(':scope > .seg'), sc = s1 && getComputedStyle(s1); o.seg = { q: R(rq(seg)), g, op: opOf(seg), pad: sc ? [sc.paddingLeft, sc.paddingRight] : null }; }
    return o;
  };
  const readSt = (st) => {
    const [v, r] = viewOf(st);
    const o = { look: lookOf(st), v, r };
    if (!v) return o;
    const sq = rq(st), m = new Map(), own = new Map(), lines = new Map();
    for (const s of v.boxes) for (const el of r.querySelectorAll(s)) { const q = rq(el); if (q.width >= 1) m.set(el, R(q)); }
    for (const el of r.querySelectorAll([OWN_L, OWN_C, ...v.anchored.map((x) => x[0])].join(', '))) { if (el.classList.contains('sbe')) continue; const q = rq(el); if (q.width >= 0.5 && q.bottom > sq.top - 40 && q.top < sq.bottom + 40) own.set(el, q); }
    // (Round 27: each line's "…" as it shows, ellNow, and where it is cut, ellAt.)
    for (const [el, eq] of own) for (const t of linesOf(el)) { const q = rq(t), e = ellNow(t, q); lines.set(t, [q.left - eq.left, e.rm, e]); }
    ellAt([...lines].map(([t, l]) => [t, l[2]]), ELL_MS[0]);
    const ag = v.root === '.tg-wrap.view-Day' ? r.querySelector(':scope > .agenda') : null;
    Object.assign(o, { m, own, lines, ag: ag && shown(ag) ? { el: ag, op: opOf(ag) } : null });
    return o;
  };
  const prep = (opening) => {
    const main = app.querySelector('.main'), tb = main && main.querySelector(':scope > .toolbar'), st = main && main.querySelector(':scope > .stage');
    if (!tb || !st) return null;
    const p = { tb: readTb(tb), st: readSt(st), tbEl: tb, stEl: st };
    // The sidebar mid-slide (the slide ends as the editor opens or closes: sbGlide, endNow): where
    // it shows, to go on from there.
    const sb = app.querySelector(':scope > .sidebar');
    if (sb && sb.getAnimations().some((a) => a.playState === 'running' && a.id !== 'mono-theme')) { const c = getComputedStyle(sb); p.sb = { el: sb, tf: c.transform, op: c.opacity }; }
    // Closing: the editor's content, as it shows, for the slide out.
    if (!opening) {
      const ins = document.querySelector('.inspector'), body = ins && ins.querySelector(':scope > .insp');
      if (body) {
        const g = body.cloneNode(true), a = body.querySelectorAll('input, textarea, select'), b = g.querySelectorAll('input, textarea, select');
        for (let i = 0; i < a.length && i < b.length; i++) try { b[i].value = a[i].value; if (a[i].type === 'checkbox' || a[i].type === 'radio') b[i].checked = a[i].checked; } catch (_) {}
        p.insp = { ins, body, g, top: body.scrollTop };
      }
    }
    return p;
  };
  // ---- the glide ----
  const end = () => {
    const r = cur;
    cur = null;
    if (!r) return;
    clearTimeout(r.timer);
    for (const a of r.anims) try { a.cancel(); } catch (_) {}
    for (const f of r.undo.reverse()) try { f(); } catch (_) {}
    r.anims = []; r.undo = [];
  };
  const glide = (p, opening, run) => {
    if (cur !== run) return;
    const main = app.querySelector('.main'), tb = main && main.querySelector(':scope > .toolbar'), st = main && main.querySelector(':scope > .stage');
    const ins = document.querySelector('.inspector');
    if (!tb || !st || !ins || tb !== p.tbEl || st !== p.stEl) { end(); return; }
    const ic = getComputedStyle(ins), dur = parseFloat(ic.transitionDuration) * 1000;
    const em = /^\s*(cubic-bezier\([^)]*\)|steps\([^)]*\)|[a-z-]+)/.exec(ic.transitionTimingFunction);
    if (!(dur > 50)) { end(); return; }
    const easing = em ? em[1] : 'ease';
    const opt = { duration: dur, easing, fill: 'both' };
    const add = (a) => { run.anims.push(a); return a; };
    const undo = (f) => run.undo.push(f);
    // Inline styles for the glide, each put back as it was.
    const set = (el, props) => {
      const old = {};
      for (const k in props) { old[k] = [el.style.getPropertyValue(k), el.style.getPropertyPriority(k)]; el.style.setProperty(k, props[k]); }
      undo(() => { for (const k in old) { if (old[k][0]) el.style.setProperty(k, old[k][0], old[k][1]); else el.style.removeProperty(k); } });
    };
    const fadeIn = (el, o0, delay, d) => add(el.animate([{ opacity: o0 }, { opacity: 1 }], { duration: d || dur * 0.6, delay: delay || 0, easing: 'ease-in-out', fill: 'both' }));
    const fadeOut = (el, o0, d) => add(el.animate([{ opacity: o0 }, { opacity: 0 }], { duration: d || dur * 0.4, easing: 'ease-in-out', fill: 'both' }));
    // ---- every read of the new layout first ----
    const tn = p.tb ? readTb(tb) : null;
    const tbOk = tn && p.tb && tn.els.length === p.tb.els.length && tn.els.every((el, i) => el === p.tb.els[i]);
    const ntb = R(rq(tb));
    const so = p.st, nb = R(rq(st));
    // ---- the toolbar ----
    let tg = null;
    try { tg = igGhost(tb, tb, tb.firstChild, -1, p.tb ? p.tb.look : ntb, ntb, opt, true); } catch (_) { tg = null; }
    if (tg) { run.anims.push(...tg.anims); undo(tg.undo); }
    if (tbOk) {
      const o = p.tb, n = tn, ps = n.els;
      const pick = (i, k) => { const q = k === 0 ? 'l' : k === 1 ? 'c' : 'r'; return (x) => q === 'c' ? (x.l + x.r) / 2 : x[q]; };
      // The parts shown both before and after: from where they stood to where they stand.
      const both = (i) => o.ps[i] && n.ps[i];
      const ti = ps.findIndex((el) => el.classList.contains('tb-title'));
      const xTitle = o.h1 && n.h1 && (o.h1.font !== n.h1.font || o.h1.trunc !== n.h1.trunc || (o.h1.trunc && Math.abs(o.h1.q.w - n.h1.q.w) > 1));
      let rowSwap = false;
      ps.forEach((el, i) => {
        const k = n.ks[i], a = o.ps[i], b = n.ps[i];
        if (!a || !b) return;
        if (k === 1 && Math.abs(a.t - b.t) > 12) { rowSwap = true; return; }
        const f = pick(i, k), dx = f(a) - f(b), dy = a.t - b.t;
        // Widths: the search field, the view switcher, anything the row squeezes: eased; its room
        // in the row stays the new one (a margin on the side it does not hang from takes the
        // difference), so nothing beside it is laid out again.
        if (i !== ti && Math.abs(a.w - b.w) > 0.5) {
          if (k === 1) {
            // Round 25 — its room in the row stays the new one (margins on both sides take the
            // difference): above 1180 px its width is the middle column's, and the side columns
            // share what it leaves, so as it eased the title was cut short anew in every frame and
            // the calendar switcher after it started 22 px off (and moved with the layout).
            const mw = (w) => ({ width: w + 'px', marginLeft: (b.ml + (b.w - w) / 2) + 'px', marginRight: (b.mr + (b.w - w) / 2) + 'px', maxWidth: 'none', flexShrink: 0 });
            add(el.animate([mw(a.w), mw(b.w)], opt));
            // Round 25 — its segments keep the side padding they had while it widens (the wider
            // layout's, 14 px instead of 3, cut their labels short at the old width: "Week" became
            // "W…" in the glide's first frame); centred, they show the same at the end.
            const sp = o.seg && o.seg.pad, s1 = el.querySelector(':scope > .seg'), np = s1 && getComputedStyle(s1);
            if (sp && np && b.w > a.w && (parseFloat(np.paddingLeft) > parseFloat(sp[0]) + 0.5 || parseFloat(np.paddingRight) > parseFloat(sp[1]) + 0.5))
              for (const s of el.querySelectorAll(':scope > .seg')) set(s, { 'padding-left': sp[0], 'padding-right': sp[1] });
          }
          else {
            const mk = k === 2 ? 'marginLeft' : 'marginRight', base = k === 2 ? b.ml : b.mr;
            const kf = (w) => ({ width: w + 'px', [mk]: (base + b.w - w) + 'px', flexShrink: 0, minWidth: 0 });
            // The search field's inside laid out as where its placeholder shows (its icon at the left).
            const sx = n.sf && n.sf.el === el ? (o.inner.find((x) => x.el.matches('.search-ph') && x.on) ? o.sf : o.inner.find((x) => x.el.matches('.search-ph')) && n.inner.find((x) => x.el.matches('.search-ph') && x.on) ? n.sf : null) : null;
            const pad = sx ? { paddingLeft: sx.pad[0], paddingRight: sx.pad[1], justifyContent: sx.pad[2] } : {};
            add(el.animate([{ ...kf(a.w), ...pad }, { ...kf(b.w), ...pad }], opt));
          }
        }
        if (Math.abs(dx) + Math.abs(dy) > 0.25) add(el.animate([{ transform: 'translate(' + dx + 'px, ' + dy + 'px)' }, { transform: 'none' }], opt));
        if (a.op < 0.99) fadeIn(el, a.op, 0, dur * 0.5);
      });
      // The parts shown at one width only (the Now button): out of the row, moving with the part
      // beside them toward the group's edge, fading.
      ps.forEach((el, i) => {
        const k = n.ks[i], a = o.ps[i], b = n.ps[i];
        if (!!a === !!b || k === 1) return;
        let j = i; const step = k === 2 ? 1 : -1;
        do j += step; while (ps[j] && n.ks[j] === k && !both(j));
        const nb2 = ps[j] && n.ks[j] === k ? j : -1;
        const d = nb2 < 0 ? [0, 0] : k === 2 ? [n.ps[nb2].l - o.ps[nb2].l, n.ps[nb2].t - o.ps[nb2].t] : [n.ps[nb2].r - o.ps[nb2].r, n.ps[nb2].t - o.ps[nb2].t];
        // Round 25 — between two parts of its group that glide (the arrows and the search field,
        // whose width eases): it moved with the outer one and the inner one passed over it as it
        // faded (24 px of the arrows over it). Now it keeps to the middle of the room between them
        // and shows only inside it (a clip from the same positions with the same timing).
        const nbr = (s) => { let q = i; do q += s; while (ps[q] && n.ks[q] === k && !both(q)); return ps[q] && n.ks[q] === k ? q : -1; };
        const pi = nbr(-1), ni = nbr(1), E = a || b;
        if (pi >= 0 && ni >= 0 && Math.abs(o.ps[pi].t - o.ps[ni].t) < 12 && Math.abs(n.ps[pi].t - n.ps[ni].t) < 12 && Math.abs((a ? o.ps[ni] : n.ps[ni]).t - E.t) < 12) {
          const g0 = [o.ps[pi].r, o.ps[ni].l], g1 = [n.ps[pi].r, n.ps[ni].l], dy = (n.ps[pi].t - o.ps[pi].t + n.ps[ni].t - o.ps[ni].t) / 2;
          const x0 = a ? a.l : (g0[0] + g0[1] - b.w) / 2, x1 = a ? (g1[0] + g1[1] - a.w) / 2 : b.l, w = E.w;
          const cl = (g, x) => 'inset(-20px ' + (x + w - g[1]) + 'px -20px ' + (g[0] - x) + 'px)';
          if (a) {
            const g = el.parentElement, gq = R(rq(g));
            set(g, { position: 'relative' });
            set(el, { display: a.disp, position: 'absolute', margin: '0', left: (a.l - gq.l) + 'px', top: (a.t - gq.t) + 'px', width: a.w + 'px', 'pointer-events': 'none' });
            // (Its move on its own, on the compositor with its neighbours': with the clip in the
            // same animation it ran on the page's thread, behind them, and went over the field.)
            add(el.animate([{ transform: 'none' }, { transform: 'translate(' + (x1 - x0) + 'px, ' + dy + 'px)' }], opt));
            add(el.animate([{ clipPath: cl(g0, x0) }, { clipPath: cl(g1, x1) }], opt));
            fadeOut(el, a.op);
          } else {
            add(el.animate([{ transform: 'translate(' + (x0 - x1) + 'px, ' + (-dy) + 'px)' }, { transform: 'none' }], opt));
            add(el.animate([{ clipPath: cl(g0, x0) }, { clipPath: cl(g1, x1) }], opt));
            fadeIn(el, 0, dur * 0.12);
          }
          return;
        }
        if (a) {
          const g = el.parentElement, gq = R(rq(g));
          set(g, { position: 'relative' });
          set(el, { display: a.disp, position: 'absolute', margin: '0', left: (a.l - gq.l) + 'px', top: (a.t - gq.t) + 'px', width: a.w + 'px', 'pointer-events': 'none' });
          if (Math.abs(d[0]) + Math.abs(d[1]) > 0.25) add(el.animate([{ transform: 'none' }, { transform: 'translate(' + d[0] + 'px, ' + d[1] + 'px)' }], opt));
          fadeOut(el, a.op);
        } else {
          if (Math.abs(d[0]) + Math.abs(d[1]) > 0.25) add(el.animate([{ transform: 'translate(' + (-d[0]) + 'px, ' + (-d[1]) + 'px)' }, { transform: 'none' }], opt));
          fadeIn(el, 0, dur * 0.12);
        }
      });
      // The view switcher changing rows (the toolbar takes a second one, or gives it back): a
      // stand-in stays where it stood, fading out inside the glass, shown only between the parts
      // that glide past it; the switcher fades in in its new row.
      if (rowSwap && o.seg) {
        const si = ps.findIndex((el, i) => n.ks[i] === 1), el = ps[si];
        add(el.animate([{ opacity: 0 }, { opacity: 0, offset: 0.3 }, { opacity: 1 }], { duration: dur, easing: 'linear', fill: 'both' }));
        if (tg && tg.Cn) {
          const g = o.seg.g, q = o.seg.q, [x, y] = tg.at(q.l, q.t);
          g.setAttribute('aria-hidden', 'true'); g.inert = true;
          g.style.cssText += ';position:absolute;margin:0;pointer-events:none;max-width:none;animation:none;left:' + x + 'px;top:' + y + 'px;width:' + q.w + 'px;height:' + q.h + 'px;';
          tg.Cn.appendChild(g);
          // Its left part shows to the right of the left group, its right part to the left of the
          // right group, as they glide (an inset from the same positions and timing).
          let li = -1, ri = -1;
          // (Only those in its row: the ones in the other row pass above or below it.)
          const row = (j) => Math.abs(o.ps[j].t - q.t) < 12 || Math.abs(n.ps[j].t - q.t) < 12;
          ps.forEach((e, j) => { if (both(j) && row(j) && n.ks[j] === 0) li = j; if (both(j) && row(j) && n.ks[j] === 2 && ri < 0) ri = j; });
          const gap = 6;
          const L0 = li >= 0 ? o.ps[li].r + gap - q.l : -40, L1 = li >= 0 ? n.ps[li].r + gap - q.l : -40;
          const R0 = ri >= 0 ? q.r - (o.ps[ri].l - gap) : -40, R1 = ri >= 0 ? q.r - (n.ps[ri].l - gap) : -40;
          add(g.animate([{ clipPath: 'inset(-20px ' + R0 + 'px -20px ' + L0 + 'px)' }, { clipPath: 'inset(-20px ' + R1 + 'px -20px ' + L1 + 'px)' }], opt));
          fadeOut(g, o.seg.op, dur * 0.4);
        }
      }
      // The title in another size (or cut short at one width): its stand-in, over it, crosses over.
      const title = ti >= 0 ? ps[ti] : null;
      if (title && (xTitle || o.inner.some((x) => x.h === title && x.on) || n.inner.some((x) => x.h === title && x.on))) set(title, { position: 'relative', overflow: 'visible' });
      if (title && both(ti) && Math.abs(o.ps[ti].w - n.ps[ti].w) > 0.5) {
        set(title, { position: 'relative', overflow: 'visible' });
        add(title.animate([{ clipPath: 'inset(-20px ' + (n.ps[ti].w - o.ps[ti].w) + 'px -20px -20px)' }, { clipPath: 'inset(-20px 0px -20px -20px)' }], opt));
      }
      if (xTitle && title) {
        const g = o.h1.g;
        g.setAttribute('aria-hidden', 'true');
        // (Round 25: cut short as it was, its ellipsis kept: shown whole, the year after it came
        // back in the glide's first frames, half of it at once.)
        g.style.cssText += ';position:absolute;margin:0;pointer-events:none;max-width:none;animation:none;left:' + (o.h1.q.l - o.h1.tq.l) + 'px;top:' + (o.h1.q.t - o.h1.tq.t) + 'px;width:' + o.h1.q.w + 'px;';
        title.appendChild(g);
        undo(() => g.remove());
        const xo = { duration: dur * 0.45, easing: 'ease-in-out', fill: 'both' };
        add(g.animate([{ opacity: 1 }, { opacity: 0 }], xo));
        add(n.h1.el.animate([{ opacity: 0 }, { opacity: 1 }], xo));
      }
      // What shows at one width only inside a part (the date range, the year after the title, the
      // search field's placeholder and ⌘K): out of the row where it stood, fading out; or fading
      // in where it now stands. Beside the title, only up to the part after it (the calendar
      // switcher passes there).
      const nx = ti >= 0 && both(ti + 1) && n.ks[ti + 1] === 0 ? ti + 1 : -1;
      o.inner.forEach((x) => {
        const y = n.inner.find((z) => z.el === x.el);
        // Shown at both widths but cut by the title's box at one of them (the title takes another
        // width): it fades as the title's end uncovers or covers it.
        // Shown at both widths but cut by its part's box at one of them (the title or the search
        // field takes another width), or faded out as it stood (a sidebar slide cut short): it fades
        // as the part's end uncovers or covers it, or back from where it was.
        if (y && y.el === x.el && x.on && y.on) {
          const sh = (q, h) => q && h ? Math.max(0, Math.min(1, (Math.min(q.r, h.r) - Math.max(q.l, h.l)) / Math.max(1, q.w))) : 1;
          const vo = sh(x.q, x.hq) * x.op, vn = sh(y.q, y.hq);
          if (vo < 0.5 && vn >= 0.5) fadeIn(x.el, 0, dur * 0.1);
          else if (vo >= 0.5 && vn < 0.5) fadeOut(x.el, x.op, dur * 0.55);
          else if (x.op < 0.99) fadeIn(x.el, x.op, 0, dur * 0.5);
          return;
        }
        if (!y || y.el !== x.el || x.on === y.on) return;
        if (xTitle && x.sel === '.tb-title .tb-light') return;
        const el = x.el, h = x.h;
        if (x.on) {
          if (!x.hq) return;
          const pr = { display: x.disp, position: 'absolute', margin: '0', top: (x.q.t - x.hq.t) + 'px', width: x.q.w + 'px', 'max-width': 'none', 'pointer-events': 'none', 'font-size': x.font };
          if (x.right) pr.right = (x.hq.r - x.q.r) + 'px'; else pr.left = (x.q.l - x.hq.l) + 'px';
          if (getComputedStyle(h).position === 'static') set(h, { position: 'relative' });
          const h1 = el.parentElement && el.parentElement.closest('h1');
          if (h1 && h1 !== h && h.contains(h1)) set(h1, { overflow: 'visible' });
          set(el, pr);
          fadeOut(el, x.op, dur * 0.55);
        } else {
          // Round 25 — inside the search field (its width eased, so nothing outside it is laid out
          // again): out of the row where it now stands, as it fades in. In the row, ⌘K took its
          // room at once and cut the placeholder short ("Search or a…") in the glide's first frame.
          if (y.hq && h.matches('.search-btn')) {
            const pr = { display: y.disp, position: 'absolute', margin: '0', top: (y.q.t - y.hq.t) + 'px', width: y.q.w + 'px', 'max-width': 'none', 'pointer-events': 'none', 'font-size': y.font };
            if (x.right) pr.right = (y.hq.r - y.q.r) + 'px'; else pr.left = (y.q.l - y.hq.l) + 'px';
            if (getComputedStyle(h).position === 'static') set(h, { position: 'relative' });
            set(el, pr);
          }
          fadeIn(el, 0, dur * 0.15);
        }
        if (nx > 0 && h === title) {
          // The clip: its right end at the next part's left edge, as both glide.
          const q = x.on ? x.q : y.q, w = q.w, tO = o.ps[ti], tN = n.ps[ti];
          const off = q.l - (x.on ? tO.l : tN.l);
          const r0 = o.ps[nx].l - 4 - (tO.l + off), r1 = n.ps[nx].l - 4 - (tN.l + off);
          if (Math.min(r0, r1) < w) add(el.animate([{ clipPath: 'inset(-20px ' + (w - r0) + 'px -20px -20px)' }, { clipPath: 'inset(-20px ' + (w - r1) + 'px -20px -20px)' }], opt));
        }
      });
    }
    // ---- the schedule ----
    if (so && so.look) {
      const A = so.look, scs = getComputedStyle(st);
      const dR = A.r - nb.r, dT = A.t - nb.t;
      // Narrower now: the stage keeps the wider box until the glide ends, what is in it laid out at
      // the new width (the boxes that clip keep the stage's width, so the scaled grid shows whole);
      // its top lower now (the toolbar's second row): it keeps its top. Held as animations of their
      // own (a class on the root restyled the whole page: 15-20 ms), gone as the glide ends, when
      // what is in it stands where the layout then puts it.
      const hold = (el, kf) => add(el.animate([kf, kf], { duration: dur, fill: 'both' }));
      const sk = {};
      // (Round 25: again for another view the stage gets during the glide, below.)
      const held = new Set();
      const holdIn = () => { if (dR > 0.5) for (const el of st.querySelectorAll(':scope > * > * > :is(.tg-head, .tg-allday), :scope > * > * > * > .tg-body, :scope > .mv, :scope > .yv')) if (!held.has(el)) { held.add(el); hold(el, { paddingRight: (parseFloat(getComputedStyle(el).paddingRight) || 0) + dR + 'px' }); } };
      if (dR > 0.5) { sk.marginRight = -dR + 'px'; holdIn(); }
      // (Month: its grid fills the sheet's height, so it is laid out at the new one at once, the box
      // reaching up with a padding that takes it back, and its boxes scale vertically too.)
      const fill = !!st.querySelector(':scope > .mv');
      if (dT < -0.5) { sk.marginTop = dT + 'px'; if (fill) sk.paddingTop = (parseFloat(scs.paddingTop) || 0) - dT + 'px'; }
      // (Its own box takes no pointer: it reaches past its look meanwhile; what is in it does.)
      hold(st, { ...sk, pointerEvents: 'none' });
      const gb = R(rq(st));
      const bw = ['Top', 'Right', 'Bottom', 'Left'].map((x) => parseFloat(scs['border' + x + 'Width']) || 0);
      const rTL = Math.max(0, (parseFloat(scs.borderTopLeftRadius) || 0) - bw[3]), rBL = Math.max(0, (parseFloat(scs.borderBottomLeftRadius) || 0) - bw[3]);
      const pt = fill && dT < -0.5 ? -dT : 0, ty0 = A.t - gb.t - pt, ty1 = nb.t - gb.t - pt;
      const kids = [...st.children].map((k) => [k, rq(k)]);
      // Every box of the schedule from its old rect to its new one (as sbGlide).
      const { v, r, m, own } = so;
      let writeBoxes = null;
      if (v && r && r.isConnected) {
        const sq = gb, seen = (q) => q.width >= 0.5 && q.bottom > sq.t - 40 && q.top < sq.b + 40;
        const boxes = [];
        for (const s of v.boxes) for (const el of r.querySelectorAll(s)) {
          const o = m.get(el); if (!o) continue;
          const q = R(rq(el));
          if (q.w < 1 || q.t > sq.b || q.b < sq.t) continue;
          const s0 = o.w / q.w, dx = o.l - q.l, dy = o.t - q.t - ty0, sy = fill && q.h > 1 && Math.abs(o.h / q.h - 1) > 0.002 ? o.h / q.h : 1;
          if (Math.abs(s0 - 1) < 0.002 && Math.abs(dx) < 0.3 && Math.abs(dy) < 0.3 && sy === 1) continue;
          boxes.push([el, s0, dx, dy, sy]);
        }
        const counters = [], marks = [], fixes = [], cuts = [], items = [];
        for (const [bx, s0, , , sy] of boxes) {
          if (Math.abs(s0 - 1) < 0.002) continue;
          const bo = m.get(bx), bn = rq(bx);
          const mk = new Map();
          for (const [sel, anc, side] of v.anchored) for (const el of bx.querySelectorAll(sel)) {
            const an = el.closest(anc); if (!an) continue;
            const q = rq(el); if (!seen(q)) continue;
            const aq = rq(an);
            const pt = (side === 'l' ? aq.left : side === 'c' ? (aq.left + aq.right) / 2 : aq.right) - q.left;
            marks.push([el, pt]); mk.set(el, [pt, side === 'l' ? 0 : side === 'c' ? 0.5 : 1]);
          }
          for (const el of bx.querySelectorAll(v.counters)) {
            const q = rq(el); if (!seen(q)) continue;
            counters.push([el, s0, sy]);
            const ow = own.get(el); if (!ow) continue;
            let cx;
            const am = mk.get(el);
            if (am) { const [pt, f] = am; cx = ow.left + f * ow.width - (bo.l + s0 * (q.left + pt - bn.left) - pt + f * q.width); }
            else { const c0 = el.matches(OWN_C) ? 0.5 : 0; cx = ow.left + c0 * ow.width - (bo.l + s0 * (q.left + c0 * q.width - bn.left)); }
            const cy = ow.top + 0.5 * ow.height - (bo.t + sy * (q.top + 0.5 * q.height - bn.top));
            if (Math.abs(cx) > 1 || Math.abs(cy) > 1) fixes.push([el, cx / (s0 - 1), cy / (s0 - 1)]);
            for (const t of linesOf(el)) {
              const ol = so.lines.get(t); if (!ol) continue;
              const tq = rq(t);
              items.push([t, el, { e: ol[2] }, tq, t === el ? 0 : ol[0] - (tq.left - q.left), s0, ol[1], sy]);
            }
          }
        }
        // Round 27 — each line's "…" (ellPlan, as for the sidebar's slide).
        const ep = ellPlan(items, ELL_MS[1], ELL_LOAD.ig);
        for (const it of ep.keep) if (Math.abs(it[4]) > 0.5) cuts.push([it[0], it[4], null, it[5]]);
        for (const p of ep.fk) cuts.push([p.t, p.it[4], p, p.it[5]]);
        for (const [t, , , tq, ddx, s0, rm] of ep.old) {
          const nw = tq.width, tw = t.scrollWidth, cut = tw > nw + 0.5 || tw > rm + 0.5;
          if ((cut && Math.abs(rm - nw) > 0.5) || Math.abs(ddx) > 0.5) cuts.push([t, ddx, cut ? nw - rm : null, s0]);
        }
        // (Every read above; the writes below.)
        writeBoxes = () => {
          const marked = [];
          for (const [el, pt] of marks) { el.style.setProperty('--igo', pt.toFixed(2) + 'px'); marked.push(el); }
          for (const [el, x, y] of fixes) { el.style.setProperty('--igc', x.toFixed(2) + 'px'); el.style.setProperty('--igcy', y.toFixed(2) + 'px'); marked.push(el); }
          for (const [t, ddx, c, s0] of cuts) {
            if (c !== null && typeof c === 'object') {
              c.kf = ellWrite(c, 'ig-cut');
              if (t === c.it[1]) for (const k of ['--igo', '--igc', '--igcy']) { const x = t.style.getPropertyValue(k); if (x) c.f.style.setProperty(k, x); }
            } else if (c !== null) t.classList.add('ig-cut');
            if (Math.abs(ddx) > 0.5) { t.style.setProperty('--igd', (ddx / (1 - s0)).toFixed(3) + 'px'); t.classList.add('ig-mv'); }
            marked.push(t);
          }
          undo(() => { for (const el of marked) { for (const k of ['--igo', '--igc', '--igcy', '--igd']) el.style.removeProperty(k); el.classList.remove('ig-cut', 'ig-mv'); if (el.__ell) ellUndo(el); } });
          for (const [el, s0, dx, dy, sy] of boxes) add(el.animate([{ transform: sy === 1 ? `translate(${dx}px, ${dy}px) scaleX(${s0})` : `translate(${dx}px, ${dy}px) scale(${s0}, ${sy})` }, { transform: 'none' }], opt));
          for (const [el, s0, sy] of counters) add(el.animate(sy === 1 ? [{ '--igk': s0 }, { '--igk': 1 }] : [{ '--igk': s0, '--igky': sy }, { '--igk': 1, '--igky': 1 }], opt));
          for (const [t, ddx, c, s0] of cuts) {
            if (Math.abs(ddx) > 0.5) add(t.animate([{ '--igk': s0 }, { '--igk': 1 }], opt));
            if (c !== null && typeof c === 'object') {
              add(t.animate(c.kf.line, opt));
              t.__ell.a = add(c.f.animate(c.kf.fake, opt));
              const sy = c.it[7];
              if (t === c.it[1]) add(c.f.animate(sy === 1 ? [{ '--igk': s0 }, { '--igk': 1 }] : [{ '--igk': s0, '--igky': sy }, { '--igk': 1, '--igky': 1 }], opt));
            } else if (c !== null) add(t.animate([{ clipPath: `inset(-40px ${c}px -40px -40px)` }, { clipPath: 'inset(-40px 0px -40px -40px)' }], opt));
          }
        };
      }
      let sg = null;
      try { sg = igGhost(st, app, main, 'auto', A, nb, opt, false); } catch (_) { sg = null; }
      if (sg) { run.anims.push(...sg.anims); undo(sg.undo); }
      // Its right end: the stage's own clip, which goes with it (its box moved, on the compositor,
      // with the copies' right end), what is in it going the other way (and from the old top to the
      // new one), rounded at the left by a clip of its own (the stage's left corners move away).
      const sx0 = A.r - gb.r, sx1 = nb.r - gb.r;
      if (Math.abs(sx0) + Math.abs(sx1) > 0.25) add(st.animate([{ transform: 'translateX(' + sx0 + 'px)' }, { transform: 'translateX(' + sx1 + 'px)' }], opt));
      const keep = (k, kq) => {
        const cl = (l) => 'inset(0px -100000px -100000px ' + l + 'px round ' + rTL + 'px 0px 0px ' + rBL + 'px)';
        set(k, { 'clip-path': cl(0), 'pointer-events': 'auto' });
        const made = [];
        // (Its left edge moving too, after a sidebar slide cut short: the clip goes with it.)
        const l0 = A.l + bw[3] - kq.left, l1 = nb.l + bw[3] - kq.left;
        if (Math.abs(l0 - l1) > 0.5) made.push(add(k.animate([{ clipPath: cl(l0) }, { clipPath: cl(l1) }], opt)));
        if (Math.abs(sx0) + Math.abs(sx1) + Math.abs(ty0) + Math.abs(ty1) > 0.25) made.push(add(k.animate([{ transform: 'translate(' + (-sx0) + 'px, ' + ty0 + 'px)' }, { transform: 'translate(' + (-sx1) + 'px, ' + ty1 + 'px)' }], opt)));
        return made;
      };
      for (const [k, kq] of kids) keep(k, kq);
      // Round 25 — what the stage gets during the glide (another view): it goes with the rest, from
      // where they stand (as sbGlide's `ride`), instead of standing with the stage, off by its move,
      // and jumping to its place as the glide ends.
      const ref = run.anims[0] || null;
      const kmo = new MutationObserver((rs) => { for (const r of rs) for (const k of r.addedNodes) if (k.nodeType === 1 && !kids.some(([x]) => x === k)) try {
        holdIn();
        const q = rq(k), t = getComputedStyle(st).transform, sx = new DOMMatrixReadOnly(t === 'none' ? undefined : t).m41;
        kids.push([k, q]);
        for (const a of keep(k, { left: q.left - sx })) {
          if (!ref || ref.playState === 'paused') { a.pause(); a.currentTime = ref ? ref.currentTime : 0; } else a.startTime = ref.startTime;
        }
      } catch (_) {} });
      kmo.observe(st, { childList: true });
      undo(() => kmo.disconnect());
      if (writeBoxes) writeBoxes();
      // Day's agenda, gone with the editor open: it stays where it stood, out of the row, fading
      // (style.css, .igf-ag, set as the class changed).
      if (so.ag && so.ag.el.isConnected && root.classList.contains('igf-ag')) fadeOut(so.ag.el, so.ag.op, dur * 0.5);
    }
    if (p.sb && p.sb.el.isConnected) {
      const c = getComputedStyle(p.sb.el);
      if (c.transform !== p.sb.tf || c.opacity !== p.sb.op) add(p.sb.el.animate([{ transform: p.sb.tf, opacity: p.sb.op }, { transform: c.transform, opacity: c.opacity }], opt));
    }
    // ---- the editor's content, closing: it slides out with the panel ----
    if (p.insp && !p.insp.body.isConnected && p.insp.ins.isConnected && !p.insp.ins.querySelector(':scope > .insp')) {
      const g = p.insp.g;
      g.setAttribute('aria-hidden', 'true'); g.inert = true;
      g.style.cssText += ';animation:none;pointer-events:none;';
      p.insp.ins.appendChild(g);
      g.scrollTop = p.insp.top;
      undo(() => g.remove());
      // (It goes if the editor opens again meanwhile: Dioxus puts its own content in.)
      const mo = new MutationObserver(() => { if ([...p.insp.ins.children].some((c) => c !== g)) { g.remove(); mo.disconnect(); } });
      mo.observe(p.insp.ins, { childList: true });
      undo(() => mo.disconnect());
    }
    // Every glide here and the editor's own slide are held at their start until the second frame
    // after the switch (a CSS transition takes the moment its style changed, earlier in this task),
    // then go from one frame's step: the first frame is a long one (the editor's rendering, the new
    // layout's paint and the glide's own layers, 50-70 ms), and what it would have skipped of the
    // glide, a third of the way, waits for it instead.
    const ia = ins.getAnimations().filter((a) => a.transitionProperty === 'transform' || a.transitionProperty === 'opacity');
    // (The list as it is when called: what the stage gets meanwhile adds its own, above.)
    const each = (f) => { for (const a of [...run.anims, ...ia]) try { if (a.playState !== 'finished' && a.playState !== 'idle') f(a); } catch (_) {} };
    each((a) => { a.pause(); a.currentTime = 0; });
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (cur !== run) { each((a) => a.play()); return; }
      const t = document.timeline.currentTime - 1000 / 60;
      each((a) => { a.startTime = t; });
    }));
    run.timer = setTimeout(() => { if (cur === run) end(); }, dur + 80);
  };
  const prevSet = app.setAttribute;
  const wrap = app.setAttribute = function (name, value) {
    if (name !== 'class' || this !== app) return prevSet.call(this, name, value);
    const has = (s, c) => new RegExp('(^|\\s)' + c + '(\\s|$)').test(s);
    const oi = this.classList.contains('has-inspector'), ni = has(value, 'has-inspector');
    // A sidebar toggle during the glide: it ends first, the editor's slide with it, everything
    // where the layout puts it (as the sidebar's slide does when the editor opens or closes during
    // it: sbGlide, endNow), and the slide starts from there.
    if (this.classList.contains('no-sidebar') !== has(value, 'no-sidebar')) {
      // (Round 25: the editor's own slide goes on, where it was: it stands apart from the sidebar's
      // layout. Finished here, it jumped 406 px in one frame.)
      if (cur) end();
      return prevSet.call(this, name, value);
    }
    if (oi === ni) return prevSet.call(this, name, value);
    let p = null;
    if (wide.matches && !rmq.matches && !root.classList.contains('low-power')) try { p = prep(ni); } catch (_) { p = null; }
    end();
    if (!p) return prevSet.call(this, name, value);
    const run = { anims: [], undo: [], timer: 0 };
    cur = run;
    // Before the layout switches: the search field's own width transition off (its width eases
    // with the glide instead; kept off a frame more after it, so the width it then shows is the
    // one it takes).
    const tb = p.tbEl, gn = ++gen;
    tb.classList.add('ig-glide');
    run.undo.push(() => requestAnimationFrame(() => requestAnimationFrame(() => { if (gn === gen) tb.classList.remove('ig-glide'); })));
    run.tb = tb;
    const res = prevSet.call(this, name, value);
    // Day's agenda, opening: it stays shown, out of the row, never hidden for a frame (it would
    // play its entrance again when shown).
    root.classList.add('igf');
    if (ni && p.st && p.st.ag) root.classList.add('igf-ag');
    run.undo.push(() => root.classList.remove('igf', 'igf-ag'));
    queueMicrotask(() => { try { glide(p, ni, run); } catch (_) { end(); } });
    return res;
  };
  // The window resized, battery saver or reduced motion turned on during the glide: it ends there,
  // everything where the layout puts it.
  addEventListener('resize', end);
  const rmc = () => { if (rmq.matches) end(); };
  rmq.addEventListener('change', rmc);
  const lpMo = new MutationObserver(() => { if (root.classList.contains('low-power')) end(); });
  lpMo.observe(root, { attributes: true, attributeFilter: ['class'] });
  return () => { removeEventListener('resize', end); rmq.removeEventListener('change', rmc); lpMo.disconnect(); end(); if (app.setAttribute === wrap) { if (Object.prototype.hasOwnProperty.call(app, 'setAttribute') && prevSet !== Element.prototype.setAttribute) app.setAttribute = prevSet; else delete app.setAttribute; } app.__inspGlide = false; root.classList.remove('ig-on'); };
};
onApp(inspGlide);
// Round 31 — a touch swipe between periods: the page follows the finger (a little less than it,
// fading a little) and, let go, turns (past a fifth of the calendar's width, or flicked), or goes
// back. The new page then comes in as from the arrows. What moves: the parts the page switch
// itself slides (.anim-next / .anim-prev), their own entrance stopped first (held at its end, it
// would hold them still).
const pageFollow = (() => {
  const SEL = '.stage :is(.tg-head-days, .tg-allday-days, .tg-days, .agenda, .mv-grid, .yv)';
  const look = (dx, w) => [dx * 0.9, 1 - Math.min(0.5, Math.abs(dx) / w * 0.8)];
  const put = (el, tx, op) => { el.style.transform = tx ? 'translate3d(' + tx + 'px, 0, 0)' : ''; el.style.opacity = op < 1 ? String(op) : ''; };
  const still = () => document.documentElement.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Back to its place (also what a turn leaves behind, if it stays).
  const back = (els, dx, w) => {
    const [tx, op] = look(dx, w);
    for (const el of els) {
      if (!el.isConnected) continue;
      put(el, 0, 1); el.style.willChange = '';
      if (tx && !still()) el.animate([{ transform: 'translate3d(' + tx + 'px, 0, 0)', opacity: op }, { transform: 'translate3d(0, 0, 0)', opacity: 1 }], { id: 'm31', duration: 320, easing: 'cubic-bezier(.2, .8, .2, 1)' });
    }
  };
  // Round 34 — (a) iOS sends the first moves of a swipe only once it has told it from a scroll:
  // the page stood still, then caught up 35-70 px in one frame. A gap that large between where
  // the page shows and the finger now closes over two or three frames (no lag once it keeps up).
  // (b) Let go and turning: the page as it showed (moved, part faded) went in one frame and the
  // new page came in from nothing, a frame next to empty. A copy of it, where and as it showed,
  // now carries on out, fading, while the new page comes in (style.css: .pf-ghost).
  const frame = (s) => {
    s.raf = 0;
    if (!s.on) return;
    const gap = s.dx - s.shown;
    s.shown = Math.abs(gap) > 20 ? s.shown + gap * 0.5 : s.dx;
    const [tx, op] = look(s.shown, s.w);
    for (const el of s.els) put(el, tx, op);
    if (s.shown !== s.dx) s.raf = requestAnimationFrame(() => frame(s));
  };
  const ghost = (el, tx, op, dir) => {
    const par = el.offsetParent;
    if (!par || !el.isConnected || !el.offsetWidth) return;
    const c = el.cloneNode(true);
    c.classList.add('pf-ghost');
    c.setAttribute('aria-hidden', 'true');
    for (const n of [c, ...c.querySelectorAll('[id]')]) n.removeAttribute('id');
    c.style.cssText += ';position:absolute;margin:0;pointer-events:none;will-change:transform,opacity;left:' + el.offsetLeft + 'px;top:' + el.offsetTop + 'px;width:' + el.offsetWidth + 'px;height:' + el.offsetHeight + 'px;';
    par.appendChild(c);
    el.style.opacity = '0';
    const gone = () => c.remove();
    const ga = c.animate([{ transform: 'translate3d(' + tx + 'px, 0, 0)', opacity: op }, { transform: 'translate3d(' + (tx + dir * 48) + 'px, 0, 0)', opacity: 0 }], { id: 'm31', duration: 240, easing: 'cubic-bezier(.3, .6, .4, 1)', fill: 'forwards' });
    ga.finished.then(gone, gone);
    // (Counted from the first frame drawn after the new page's long one, not from before it; a
    // long frame after that holds it where it was (Round 35: starting it again played it backwards).)
    let gl = 0, gn = 0;
    const gf = () => {
      const now = document.timeline.currentTime;
      try { if (ga.playState !== 'running') return; if (!gl) ga.startTime = now; else if (now - gl > 34) ga.startTime += now - gl - 17; } catch (_) { return; }
      gl = now;
      if (++gn < 4) requestAnimationFrame(gf);
    };
    requestAnimationFrame(gf);
    setTimeout(gone, 700);
  };
  return {
    on(s) {
      s.on = true; s.dx = 0; s.shown = 0; s.raf = 0; s.h = [];
      s.els = [...document.querySelectorAll(SEL)].filter((el) => !el.classList.contains('pf-ghost'));
      s.w = (document.querySelector('.stage') || document.documentElement).clientWidth || innerWidth;
      lpStop();
      for (const el of s.els) { for (const a of el.getAnimations()) try { a.cancel(); } catch (_) {} el.style.willChange = 'transform, opacity'; }
    },
    move(s, e, dx) {
      s.dx = dx; s.h.push([e.timeStamp, e.clientX]); if (s.h.length > 5) s.h.shift();
      if (Math.abs(dx - s.shown) > 20 && !still()) { if (!s.raf) s.raf = requestAnimationFrame(() => frame(s)); return; }
      if (s.raf) { cancelAnimationFrame(s.raf); s.raf = 0; }
      s.shown = dx;
      const [tx, op] = look(dx, s.w);
      for (const el of s.els) put(el, tx, op);
    },
    end(s, cancel) {
      s.on = false;
      if (s.raf) { cancelAnimationFrame(s.raf); s.raf = 0; }
      const a = s.h[0], b = s.h[s.h.length - 1], v = a && b[0] > a[0] ? (b[1] - a[1]) / (b[0] - a[0]) : 0;
      const turn = !cancel && (Math.abs(s.dx) > s.w * 0.2 || (Math.abs(v) > 0.3 && Math.abs(s.dx) > 24 && Math.sign(v) === Math.sign(s.dx)));
      const shown = s.shown || 0;
      if (!turn) { back(s.els, shown, s.w); return; }
      const els = s.els, dx = s.dx, w = s.w;
      if (!still()) { const [tx, op] = look(shown, w); for (const el of els) try { ghost(el, tx, op, Math.sign(dx) || -1); } catch (_) {} }
      dioxus.send({ t: 'nav', x: -dx });
      // (Replaced by the new page in a frame or two; anything of the old one still there goes back.)
      setTimeout(() => back(els.filter((el) => el.isConnected && el.style.transform), dx, w), 400);
    },
  };
})();
// Round 31 — the drawer (the sidebar of a phone or a tablet standing up, over the calendar) closes
// with a swipe to the left, on it or on the dimmed calendar beside it: it follows the finger and,
// let go, closes (past a third of its width, or flicked) or slides back; either way its own slide
// (style.css) carries on from where the finger left it. Up or down first: the sidebar scrolls.
const drawer = (() => {
  let d = null;
  const parts = () => {
    const sb = document.querySelector('.app:not(.no-sidebar) > .sidebar:not(.closed)'), sc = document.querySelector('.app > .sb-scrim');
    return sb && sc && getComputedStyle(sc).display !== 'none' && getComputedStyle(sb).position === 'fixed' ? [sb, sc] : null;
  };
  const put = (g, tx) => { g.sb.style.transform = tx ? 'translate3d(' + tx + 'px, 0, 0)' : ''; g.sc.style.opacity = tx ? String(Math.max(0, 1 + tx / g.w)) : ''; };
  const free = (g) => { g.sb.style.transition = ''; g.sc.style.transition = ''; put(g, 0); };
  const end = (g, cancel) => {
    const a = g.h[0], b = g.h[g.h.length - 1], v = a && b[0] > a[0] ? (b[1] - a[1]) / (b[0] - a[0]) : 0;
    if (cancel || !(g.dx < -g.w / 3 || (v < -0.3 && g.dx < -24))) { free(g); return; }
    // (Held where the finger left it until the app has closed it: the slide then starts there.)
    const app = g.sb.closest('.app');
    let tm = 0;
    const mo = new MutationObserver(() => { if (!app || app.classList.contains('no-sidebar') || g.sb.classList.contains('closed')) { mo.disconnect(); clearTimeout(tm); free(g); } });
    if (app) mo.observe(app, { attributes: true, attributeFilter: ['class'] });
    mo.observe(g.sb, { attributes: true, attributeFilter: ['class'] });
    tm = setTimeout(() => { mo.disconnect(); free(g); }, 700);
    g.sc.click();
  };
  addEventListener('pointerdown', (e) => {
    if (e.pointerType !== 'touch') return;
    if (d && d.on) end(d, true);
    d = null;
    const t = e.isPrimary && e.target && e.target.closest ? e.target : null;
    const p = t && t.closest('.sidebar, .sb-scrim') ? parts() : null;
    if (p) d = { sb: p[0], sc: p[1], x: e.clientX, y: e.clientY, on: false, dx: 0, h: [] };
  }, { passive: true });
  addEventListener('pointermove', (e) => {
    if (!d || e.pointerType !== 'touch' || !e.isPrimary) return;
    const dx = e.clientX - d.x, dy = e.clientY - d.y;
    if (!d.on) {
      if (dx < -10 && -dx > 1.5 * Math.abs(dy)) { d.on = true; d.w = Math.max(1, d.sb.getBoundingClientRect().right); d.sb.style.transition = 'none'; d.sc.style.transition = 'none'; }
      else { if (Math.abs(dy) > 10 || dx > 10) d = null; return; }
    }
    d.dx = Math.min(0, dx); d.h.push([e.timeStamp, e.clientX]); if (d.h.length > 5) d.h.shift();
    put(d, d.dx);
  }, { passive: true });
  addEventListener('pointerup', (e) => { if (e.pointerType === 'touch' && d && d.on) end(d, false); if (e.pointerType === 'touch') d = null; }, { passive: true });
  addEventListener('pointercancel', (e) => { if (e.pointerType === 'touch' && d && d.on) end(d, true); if (e.pointerType === 'touch') d = null; }, { passive: true });
  return { held: () => !!(d && d.on) };
})();
// Round 31 — touch screens (iPhone, iPad; no mouse or trackpad). Nothing here runs elsewhere.
const touchPolish = () => {
  const touchOnly = window.matchMedia && matchMedia('(hover: none) and (pointer: coarse)');
  if (!touchOnly || !touchOnly.matches) return;
  // 1. No hover that stays. iOS gives a tapped element :hover and keeps it until something else
  // is tapped: a button stayed lit, a row raised, a chip highlighted. Each style that answers
  // :hover moves under @media (hover: hover), the same style for a mouse or a trackpad only (an
  // iPad given one gets them back at once); the other selectors of its rule stay where they were.
  const HOVER = '@media (hover: hover)';
  const split = (sel) => {
    const out = []; let depth = 0, cur = '';
    for (const ch of sel) {
      if (ch === '(' || ch === '[') depth++;
      else if (ch === ')' || ch === ']') depth--;
      if (ch === ',' && depth === 0) { out.push(cur.trim()); cur = ''; } else cur += ch;
    }
    if (cur.trim()) out.push(cur.trim());
    return out;
  };
  const fix = (list, inHover) => {
    let rules;
    try { rules = list.cssRules; } catch (_) { return; }
    if (!rules) return;
    for (let i = rules.length - 1; i >= 0; i--) {
      const r = rules[i];
      if (r.type === 1) {
        const s = r.selectorText || '';
        if (inHover || s.indexOf(':hover') < 0) continue;
        const parts = split(s), hov = parts.filter((p) => p.indexOf(':hover') >= 0), rest = parts.filter((p) => p.indexOf(':hover') < 0);
        const body = r.style.cssText;
        try {
          if (rest.length) { r.selectorText = rest.join(', '); list.insertRule(HOVER + ' { ' + hov.join(', ') + ' { ' + body + ' } }', i + 1); }
          else { list.deleteRule(i); list.insertRule(HOVER + ' { ' + s + ' { ' + body + ' } }', i); }
        } catch (_) {}
      } else if (r.cssRules) {
        fix(r, inHover || (!!r.media && /\(hover:\s*hover\)/.test(r.media.mediaText)));
      }
    }
  };
  const done = new WeakSet();
  const sweep = () => {
    for (const sh of [...document.styleSheets]) {
      const own = sh.ownerNode;
      if (!own || done.has(own)) continue;
      try { void sh.cssRules; } catch (_) { continue; }
      done.add(own);
      fix(sh, false);
    }
  };
  // (Once the start-up has passed, or at the first touch if that comes sooner: ~3500 rules read,
  // 15 ms in the simulator. A palette's own style sheet comes and goes: Settings → Appearance.)
  let swept = false;
  const first = () => {
    if (swept) return;
    swept = true;
    removeEventListener('touchstart', first, true);
    sweep();
    new MutationObserver(sweep).observe(document.head, { childList: true });
  };
  addEventListener('touchstart', first, { capture: true, passive: true });
  setTimeout(first, 800);
  // 2. An animation is never cut short by its own first frame. What a tap opens (the editor, a
  // sheet, the card) starts its slide when the tap is handled, and the frame that then builds it
  // is a long one (Mobile Safari: 40-300 ms): the first frame shown had the slide part-way or
  // done (the phone's editor stood at 110 px of its 600 px rise at once). For a moment after a
  // tap or a key, a CSS transition or animation that was never on screen yet, and would first
  // show more than two frames in, starts from the frame it first shows in instead (the page's own
  // swipe-back too: m31). `painted`: what each frame showed, read once the frame is drawn; what
  // ran before the tap counts as shown.
  const fresh = (a) => a.id === 'm31' || (!a.id && (a.transitionProperty !== undefined || a.animationName !== undefined));
  let until = 0, raf = 0, painted = new WeakSet();
  const mc = new MessageChannel();
  mc.port1.onmessage = () => { for (const a of document.getAnimations()) painted.add(a); };
  const step = () => {
    raf = 0;
    const now = document.timeline.currentTime;
    for (const a of document.getAnimations()) {
      if (painted.has(a) || !fresh(a) || a.playState !== 'running' || a.startTime == null) continue;
      if (now - a.startTime > 34) try { a.startTime = now - 1000 / 60; } catch (_) {}
    }
    mc.port2.postMessage(0);
    if (performance.now() < until) raf = requestAnimationFrame(step);
  };
  const kick = () => {
    if (!raf) { painted = new WeakSet(); for (const a of document.getAnimations()) painted.add(a); raf = requestAnimationFrame(step); }
    until = performance.now() + 800;
  };
  for (const ev of ['pointerup', 'click', 'keydown']) addEventListener(ev, kick, { capture: true, passive: true });
  // (3. The installed app's keyboard cover: Round 32 measures it against the page's real height
  // itself, index.html.)
};
touchPolish();
// Round 34 — two things that happened in one frame.
// 1. The all-day row comes with an all-day event in the days shown and goes without one (a day
// off, then the day after): it appeared or went at once, and the hours under it jumped by its
// height (31 px) while the new page slid in; it grew or shrank the same way (a second row of
// all-day events). Its height now eases to the new one, the hours following; going, a stand-in
// of it (its label only) shrinks where it stood. Everywhere (the Mac app's week too).
// 2. A phone's event card (a sheet along the foot of the screen) hid the event it was about,
// and its resize grip: the grid now scrolls the event above the card, smoothly, as iPhone
// Calendar does. Room below the last hour lets a late event go up as far (--card-room,
// style.css); once the card is gone the grid eases back within the day, then the room goes.
// Reduced motion / battery saver: no easing (the scroll is instant, the row as it was).
onApp((app) => {
  const root = document.documentElement;
  const still = () => root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const EASE = 'cubic-bezier(.2, .8, .2, 1)', MS = 360;
  // (Its clock starts with the first frame drawn after it, and again after each long one of the
  // next few: a new page takes a long frame or two to lay out, and an ease counted from before
  // them jumped half-way in one frame, 17 of 31 px. Until then it holds where it starts; Round 35:
  // after a long frame it holds where it was, as starting it again played it backwards.)
  const fresh = (a) => {
    let last = 0, n = 0;
    const f = () => {
      const now = document.timeline.currentTime;
      try { if (a.playState !== 'running') return; if (!last) a.startTime = now; else if (now - last > 34) a.startTime += now - last - 17; } catch (_) { return; }
      last = now;
      if (++n < 4) requestAnimationFrame(f);
    };
    requestAnimationFrame(f);
  };
  const ad = new WeakMap();
  const rowOf = (tg) => tg.querySelector(':scope > .tg-allday:not(.ad-ghost)');
  const hOf = (el) => (el ? el.getBoundingClientRect().height : 0);
  const adInit = (tg) => {
    if (ad.has(tg)) return;
    const row = rowOf(tg);
    ad.set(tg, { h: hOf(row), row, a: null, g: null, label: row && row.querySelector('.ad-label') });
  };
  const adCheck = (tg) => {
    const s = ad.get(tg);
    if (!s) { adInit(tg); return; }
    const row = rowOf(tg);
    // What shows now: the stand-in's height, the row's mid-ease, or the height it last had.
    let from = s.h;
    if (s.g) { from = hOf(s.g.el); try { s.g.a.cancel(); } catch (_) {} s.g.el.remove(); s.g = null; }
    else if (s.a && row && s.row === row) from = hOf(row);
    if (s.a) { try { s.a.cancel(); } catch (_) {} s.a = null; }
    const to = hOf(row);
    if (row) s.label = row.querySelector('.ad-label') || s.label;
    s.row = row; s.h = to;
    if (Math.abs(to - from) < 1 || still() || document.hidden) return;
    const bw = (h) => (h < 1 ? '0px' : '1px');
    if (row) {
      const a = row.animate([{ height: from + 'px', borderBottomWidth: bw(from) }, { height: to + 'px', borderBottomWidth: '1px' }], { id: 'm31', duration: MS, easing: EASE });
      s.a = a; fresh(a);
      a.finished.then(() => { if (s.a === a) s.a = null; }, () => {});
      return;
    }
    const g = document.createElement('div');
    g.className = 'tg-allday ad-ghost';
    g.setAttribute('aria-hidden', 'true');
    if (s.label) g.appendChild(s.label.cloneNode(true));
    const head = tg.querySelector(':scope > .tg-head');
    if (head) head.after(g); else tg.prepend(g);
    const a = g.animate([{ height: from + 'px', borderBottomWidth: '1px', opacity: 1 }, { height: '0px', borderBottomWidth: '0px', opacity: 0 }], { id: 'm31', duration: MS, easing: EASE, fill: 'forwards' });
    const me = { el: g, a };
    s.g = me; fresh(a);
    a.finished.then(() => { if (s.g === me) { s.g = null; g.remove(); } }, () => {});
  };
  // 2. The card's room.
  const phone = matchMedia('(max-width: 640px)');
  let roomSc = null, roomT = 0;
  const roomOff = (sc) => { sc.style.removeProperty('--card-room'); if (roomSc === sc) roomSc = null; };
  const roomFree = () => {
    const sc = roomSc;
    if (!sc) return;
    clearTimeout(roomT);
    if (!sc.isConnected) { roomSc = null; return; }
    const room = parseFloat(sc.style.getPropertyValue('--card-room')) || 0;
    const max = sc.scrollHeight - sc.clientHeight - room;
    if (sc.scrollTop <= max + 0.5 || still()) { roomOff(sc); return; }
    sc.scrollTo({ top: Math.max(0, max), behavior: 'smooth' });
    roomT = setTimeout(() => { if (!app.querySelector(':scope > .event-card')) roomOff(sc); }, 520);
  };
  const cardFit = () => {
    const card = app.querySelector(':scope > .event-card');
    if (!card) { if (roomSc && !app.classList.contains('has-inspector')) roomFree(); return; }
    if (!phone.matches) return;
    const ev = app.querySelector('.stage .tg-days:not(.pf-ghost) .ev.selected');
    const sc = ev && ev.closest('.tg-scroll');
    if (!sc) return;
    clearTimeout(roomT);
    if (roomSc && roomSc !== sc) roomOff(roomSc);
    // (Where the card will stand: its layout box, not its entrance's scale.)
    const cardTop = card.offsetTop;
    const room = Math.max(0, Math.round(innerHeight - cardTop));
    sc.style.setProperty('--card-room', room + 'px');
    roomSc = sc;
    const r = ev.getBoundingClientRect(), b = sc.getBoundingClientRect();
    const top = b.top + 8, bottom = Math.min(b.bottom, cardTop) - 12;
    let d = 0;
    if (r.bottom > bottom) d = Math.min(r.bottom - bottom, r.top - top);
    else if (r.top < top) d = r.top - top;
    if (Math.abs(d) < 2) return;
    const want = Math.max(0, Math.min(sc.scrollHeight - sc.clientHeight, sc.scrollTop + d));
    sc.scrollTo({ top: want, behavior: still() ? 'auto' : 'smooth' });
  };
  for (const tg of app.querySelectorAll('.tg')) adInit(tg);
  const mo = new MutationObserver((ms) => {
    const touched = new Set();
    let card = false;
    for (const m of ms) {
      const t = m.target;
      if (t.nodeType !== 1) continue;
      if (t === app) {
        for (const n of [...m.addedNodes, ...m.removedNodes]) if (n.nodeType === 1 && n.classList.contains('event-card')) card = true;
        continue;
      }
      // (Not for the stand-in coming or going: that is this code's own doing.)
      if (t.classList.contains('tg')) {
        if ([...m.addedNodes, ...m.removedNodes].some((n) => !(n.nodeType === 1 && n.classList.contains('ad-ghost')))) touched.add(t);
        continue;
      }
      // (A new page or view under an open card: its event is placed again.)
      if (t.classList.contains('tg-body') && m.addedNodes.length) { card = true; continue; }
      if (t.classList.contains('stage') || t.classList.contains('tg-wrap')) {
        if (m.addedNodes.length) card = true;
        for (const n of m.addedNodes) {
          if (n.nodeType !== 1) continue;
          const tg = n.classList.contains('tg') ? n : n.querySelector(':scope > .tg');
          if (tg) adInit(tg);
        }
        continue;
      }
      const row = t.closest('.tg-allday');
      if (row && row.parentElement) touched.add(row.parentElement);
    }
    for (const tg of touched) if (tg.isConnected) adCheck(tg);
    if (card && (roomSc || app.querySelector(':scope > .event-card'))) cardFit();
  });
  mo.observe(app, { childList: true, subtree: true });
  // (The editor closing with no card left: the room goes then.)
  const mo2 = new MutationObserver(() => { if (roomSc && !app.classList.contains('has-inspector') && !app.querySelector(':scope > .event-card')) roomFree(); });
  mo2.observe(app, { attributes: true, attributeFilter: ['class'] });
  return () => { mo.disconnect(); mo2.disconnect(); clearTimeout(roomT); };
});
await new Promise(() => {});
"#;

#[derive(Deserialize, Debug)]
struct KeyMsg {
    key: String,
    meta: bool,
    shift: bool,
    #[allow(dead_code)]
    alt: bool,
    typing: bool,
}

const KEY_JS: &str = r#"
// Judge by where the key was pressed (e.target): the element may already be gone
// (e.g. the palette input unmounts while handling Enter).
const typingEl = (a) => {
  if (!a || !a.tagName) return false;
  const t = a.tagName;
  return t === 'INPUT' || t === 'TEXTAREA' || t === 'SELECT' || a.isContentEditable;
};
document.addEventListener('keydown', (e) => {
  // Windows reports AltGr as Ctrl+Alt: it types characters (\ @ € ł … on many layouts), so it
  // is no Ctrl shortcut, and the character typed counts, not the key under it.
  const altGr = !e.metaKey && ((e.ctrlKey && e.altKey) || !!(e.getModifierState && e.getModifierState('AltGraph')));
  const meta = (e.metaKey || e.ctrlKey) && !altGr;
  const ty = typingEl(e.target) || typingEl(document.activeElement);
  let k = e.key || '';
  // Non-Latin layouts (e.g. Russian): use the physical key so shortcuts still work.
  if (!altGr && k.length === 1 && !/[ -~]/.test(k) && e.code) {
    if (e.code.startsWith('Key')) k = e.code.slice(3).toLowerCase();
    else if (e.code === 'Slash') k = e.shiftKey ? '?' : '/';
    else if (e.code === 'Comma') k = ',';
    else if (e.code === 'Backslash') k = '\\';
  }
  const lower = k.toLowerCase();
  if (meta && (lower === 'k' || lower === 'p' || k === ',' || k === '\\')) e.preventDefault();
  // The Windows app: Ctrl + / Ctrl − / Ctrl 0 set Mono's text size (instead of the web view's
  // zoom). The Mac app has menu items for them; the web leaves them to the browser's zoom.
  if (meta && !altGr && document.documentElement.classList.contains('windows') && (k === '=' || k === '+' || k === '-' || k === '0' || e.code === 'NumpadAdd' || e.code === 'NumpadSubtract')) {
    e.preventDefault();
    dioxus.send({ key: (k === '-' || e.code === 'NumpadSubtract') ? 'text-' : k === '0' ? 'text0' : 'text+', meta: true, shift: false, alt: false, typing: false });
    return;
  }
  if (!ty && meta && (lower === 'z' || lower === 'y')) e.preventDefault();
  if (!ty && !meta && (k === '/' || k === 'ArrowLeft' || k === 'ArrowRight')) e.preventDefault();
  // Let focused buttons/links handle their own activation keys.
  const src = e.target && e.target.closest ? e.target : document.activeElement;
  const act = src && src.closest && src.closest('button,a,[role=switch],[role=button],label,select');
  // ⌫ on a button of the event card (e.g. its focused "Edit") still deletes the selected event:
  // everything on the card acts on that event anyway.
  const onCard = !!(act && act.closest('.event-card'));
  if (act && (k === 'Enter' || k === ' ' || ((k === 'Backspace' || k === 'Delete') && !onCard))) return;
  if (ty) {
    if (k === 'Escape') { if (document.activeElement) document.activeElement.blur(); }
    else if (!(meta && (lower === 'k' || lower === 'p' || k === ','))) return;
  }
  // E / Enter (edit), N / C (quick add) move the focus into a text field before the browser
  // types the key: without this the letter (or a line break) would land in the title.
  if (!ty && !meta && (lower === 'e' || lower === 'n' || lower === 'c' || k === 'Enter')) e.preventDefault();
  dioxus.send({ key: (e.shiftKey && k.length === 1 && k !== '?') ? k.toUpperCase() : k, meta: meta, shift: e.shiftKey, alt: e.altKey, typing: ty });
});
await new Promise(() => {});
"#;

fn handle_key(app: App, k: KeyMsg) {
    let mut ui_sig = app.ui;
    let key = k.key.as_str();
    let lower = key.to_lowercase();

    // First-run setup: no shortcuts until it is done.
    if !app.data.peek().settings.onboarded {
        return;
    }
    // The tour: Escape ends it, arrows step through it, nothing else.
    let tour = ui_sig.peek().tour;
    if let Some(i) = tour {
        match key {
            "Escape" => onboarding::end_tour(app),
            "ArrowRight" | "Enter" => {
                if i + 1 < 5 {
                    ui_sig.write().tour = Some(i + 1);
                } else {
                    onboarding::end_tour(app);
                }
            }
            "ArrowLeft" => ui_sig.write().tour = Some(i.saturating_sub(1)),
            _ => {}
        }
        return;
    }
    // Escape closes the top-most layer.
    if key == "Escape" {
        // Round 15 — the "Save as template" sheet sits above the card and editor.
        if templates_ui::close_top() {
            return;
        }
        // Round 15 — Now mode closes once nothing is open above it.
        if now_mode::on_escape(app) {
            return;
        }
        let ui = ui_sig.peek().clone();
        if ui.palette {
            ui_sig.write().palette = false;
        } else if freetime_sheet::is_open() {
            // Round 15 — the "Find free time" sheet.
            freetime_sheet::close();
        } else if ui.choice.is_some() {
            ui_sig.write().choice = None;
        } else if ui.help {
            ui_sig.write().help = false;
        } else if ui.cal_menu.is_some() {
            ui_sig.write().cal_menu = None;
        } else if ui.others_menu.is_some() {
            ui_sig.write().others_menu = None;
        } else if ui.sync_join.is_some() {
            sync_sheet::close(app);
        } else if ui.incoming.is_some() {
            share_sheet::close_incoming(app);
        } else if ui.subscribe.is_some() {
            subscribe_sheet::close(app);
        } else if whats_new::is_open() {
            // Round 19 — "What's new".
            whats_new::close();
        } else if xmas::is_open() {
            xmas::close(app);
        } else if phone_qr::is_open() {
            phone_qr::close();
        } else if ui.share_cal.is_some() {
            ui_sig.write().share_cal = None;
        } else if ui.print {
            print::close(app);
        } else if ui.summary {
            ui_sig.write().summary = false;
        } else if ui.import {
            let mut w = ui_sig.write();
            w.import = false;
            w.import_files.clear();
            w.import_errors.clear();
        } else if ui.settings {
            ui_sig.write().settings = false;
        } else if app.drag.peek().is_some() {
            app.drag_cancel();
        } else if ui.sel.is_some() && ui.editing && ui.quick {
            // Round 42 — a phone's new event not saved yet: Escape is its ×.
            app.quick_cancel();
        } else if ui.sel.is_some() && ui.editing {
            app.stop_editing();
        } else if ui.sel.is_some() && !k.typing {
            app.deselect();
        }
        return;
    }

    if k.meta {
        match lower.as_str() {
            "k" => {
                let mut ui = ui_sig.write();
                ui.palette = !ui.palette;
                ui.palette_seq += 1;
            }
            "," => {
                let mut ui = ui_sig.write();
                ui.settings = !ui.settings;
            }
            "\\" => {
                let mut ui = ui_sig.write();
                ui.sidebar = !ui.sidebar;
            }
            "p" => print::open(app),
            "z" if !k.typing => {
                if k.shift {
                    app.do_redo()
                } else {
                    app.do_undo()
                }
            }
            "y" if !k.typing => app.do_redo(),
            "text+" => app.step_text_size(1),
            "text-" => app.step_text_size(-1),
            "text0" => app.step_text_size(0),
            _ => {}
        }
        return;
    }
    if k.typing {
        return;
    }
    // Round 15 — no single-key shortcuts behind the "Save as template" sheet.
    if templates_ui::sheet_open() {
        return;
    }
    // Round 15 — send to phone: the sheet takes ← / → (its codes) and holds the shortcuts.
    if phone_qr::handle_key(key) {
        return;
    }
    // Single-key shortcuts can be switched off (Settings → General).
    if !app.data.peek().settings.shortcuts {
        return;
    }
    // Round 15 — no single-key shortcuts behind the "Find free time" sheet.
    if freetime_sheet::is_open() {
        return;
    }
    {
        let ui = ui_sig.peek();
        if ui.palette || ui.settings || ui.import || ui.print || ui.choice.is_some() || ui.incoming.is_some() || ui.subscribe.is_some() || ui.share_cal.is_some() || ui.cal_menu.is_some() || ui.others_menu.is_some() || ui.sync_join.is_some() {
            return;
        }
        if ui.help && key != "?" {
            return;
        }
    }
    // Round 15 — Now mode: F opens / leaves it, Space runs the focus timer in it.
    if now_mode::on_key(app, key) {
        return;
    }

    match key {
        // Like Google Calendar: k / p = previous, j = next.
        "ArrowLeft" | "k" | "p" => app.navigate(-1),
        "ArrowRight" | "j" => app.navigate(1),
        "t" | "T" => app.go_today(),
        "d" | "1" => app.set_view(View::Day),
        "x" | "2" => app.set_view(View::Days),
        "w" | "3" => app.set_view(View::Week),
        "m" | "4" => app.set_view(View::Month),
        "y" | "5" => app.set_view(View::Year),
        "e" | "Enter" => {
            if ui_sig.peek().sel.is_some() {
                app.start_editing();
            }
        }
        "n" | "c" | "/" => {
            let mut ui = ui_sig.write();
            ui.palette = true;
            ui.palette_seq += 1;
        }
        "s" | "\\" => {
            let mut ui = ui_sig.write();
            ui.sidebar = !ui.sidebar;
        }
        "?" => {
            let mut ui = ui_sig.write();
            ui.help = !ui.help;
        }
        "Backspace" | "Delete" => {
            // Copied out first: `if let` would keep the borrow alive while deleting writes Ui.
            let sel = ui_sig.peek().sel;
            if let Some(s) = sel {
                app.request_delete(s.id, s.date);
            }
        }
        _ => {}
    }
}
