//! macOS menu bar item (status item) / Windows system tray icon: a small calendar page with
//! today's day number, and a menu with today's and tomorrow's events, "New event…", "Open Mono"
//! and "Quit Mono".
//!
//! * Created once by the main window (`desktop::use_main_integration` → [`use_tray`]) and kept
//!   for the life of the process in a thread-local (AppKit objects live on the main thread).
//! * The icon is a template image (black + alpha), so macOS tints it for a light or dark menu
//!   bar and for the pressed state. 31 frames pre-rendered by `assets/tray/make_tray.py`.
//!   Windows has no template images: there the same frame becomes dark ink on a white page,
//!   which reads on a light and a dark taskbar alike ([`paper_frame`]).
//! * Menu clicks arrive through the app's ordinary muda handler (`desktop::handle_menu`), not
//!   through `use_tray_menu_event_handler`: tray-icon's menu *is* muda, whose single global
//!   handler is a `OnceCell` that dioxus-desktop fills for the menu bar first, so tray menu
//!   events come in as `MudaMenuEvent` as well. That is why every item here has a `mono.*` id.
//! * The menu is rebuilt only when what it shows changes ([`Model`] is compared), at most once
//!   per [`DEBOUNCE_MS`]. A timer wakes at midnight (new day number) and when a listed event
//!   ends (it turns grey), capped at [`MAX_SLEEP_MS`] because monotonic timers stop while the
//!   Mac sleeps; moving the pointer onto the icon also re-checks before the menu can open.
//! * Round 18 — the next event beside the day number ("Физика · через 25 мин", then
//!   "Физика · сейчас"; Settings → General). Kept apart from the menu: it follows the main
//!   window's minute clock ([`minute`], which wakes anyway — no timer of its own), and changes
//!   to the events at once. Windows has no text beside tray icons: there it is the tip's
//!   second line.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use dioxus::core::Task;
use dioxus::desktop::muda::{Icon as MenuIcon, IconMenuItem, Menu, MenuItem, PredefinedMenuItem};
use dioxus::desktop::trayicon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use dioxus::desktop::use_tray_icon_event_handler;
use dioxus::prelude::*;

use crate::cal::{self, Occ};
use crate::i18n::{self, tr};
use crate::model::{Data, Id, View, CAL_COLORS};
use crate::platform;
use crate::state::App;

/// 31 template frames, 36×36 px (18 pt @2x): zlib of b"MTRY", w, h, count, then alpha bytes.
const DAY_FRAMES: &[u8] = include_bytes!("../assets/tray/tray-days.bin");

/// Rows listed per day before "+N more".
const MAX_TODAY: usize = 8;
const MAX_TOMORROW: usize = 5;
/// Longer titles are cut with "…" (menus grow as wide as their longest item).
const TITLE_CHARS: usize = 40;
/// Bursts of edits (typing a title, dragging) rebuild the menu once.
const DEBOUNCE_MS: u32 = 300;
/// Longest single sleep of the refresh timer.
const MAX_SLEEP_MS: i64 = 5 * 60 * 1000;

/// Menu item ids handled by [`handle`] (via `desktop::handle_menu`).
pub const EVENT_PREFIX: &str = "mono.tray.ev:";
pub const DAY_PREFIX: &str = "mono.tray.day:";

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    /// Round 18 — the next-event text as last worked out (empty: nothing to show), for an
    /// item created after it.
    static NEXT: RefCell<String> = const { RefCell::new(String::new()) };
    /// Round 18 — bumped by the main window's minute clock while the countdown is on.
    static MINUTE: Cell<Option<Signal<u64>>> = const { Cell::new(None) };
}

struct Tray {
    icon: TrayIcon,
    day: u32,
    /// The tip as set (Windows: with the next event on a second line).
    tooltip: String,
    /// Round 18 — the text beside the icon as set (macOS).
    title: String,
}

// ---------------------------------------------------------------------------
// What the menu shows (pure, tested)
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug)]
struct Row {
    id: Id,
    /// Start date of the occurrence (the key selection and exdates use).
    occ: NaiveDate,
    label: String,
    /// The calendar's colour (0xRRGGBB) for the dot.
    rgb: u32,
    /// Already over: shown greyed out.
    past: bool,
}

#[derive(Clone, PartialEq, Debug)]
struct Section {
    day: NaiveDate,
    header: String,
    rows: Vec<Row>,
    /// Occurrences left out ("+N more").
    more: usize,
}

#[derive(Clone, PartialEq, Debug)]
struct Model {
    /// Settings → General → "Show in the menu bar".
    enabled: bool,
    day: NaiveDate,
    tooltip: String,
    sections: Vec<Section>,
    empty: String,
    more_word: String,
    new_event: String,
    open_app: String,
    quit: String,
    /// Round 17 — "Check for updates…" (Windows: the tray menu is where the app menu would
    /// be; a Mac has it in the Mono menu).
    check_updates: Option<String>,
    /// When the menu changes by itself: the next midnight or the end of a listed event.
    next_change: NaiveDateTime,
}

fn midnight(d: NaiveDate) -> NaiveDateTime {
    d.and_time(NaiveTime::MIN)
}

fn short_title(title: &str, fallback: &str) -> String {
    let t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = if t.is_empty() { fallback.to_string() } else { t };
    if t.chars().count() > TITLE_CHARS {
        let cut: String = t.chars().take(TITLE_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        t
    }
}

/// "09:30", "All-day", or "– 10:00" for a timed event that began on an earlier day.
fn when(o: &Occ, day: NaiveDate, h24: bool, all_day: &str) -> String {
    let (ds, de) = (midnight(day), midnight(day) + Duration::days(1));
    if o.all_day || (o.start <= ds && o.end >= de) {
        all_day.to_string()
    } else if o.start >= ds {
        i18n::fmt_dt_time(o.start, h24)
    } else {
        format!("– {}", i18n::fmt_dt_time(o.end, h24))
    }
}

fn build_model(d: &Data, now: NaiveDateTime, dark: bool) -> Model {
    let s = &d.settings;
    let lang = s.lang;
    let t = tr(lang);
    let today = now.date();
    let tomorrow = today.succ_opt().unwrap_or(today);
    // The user's own palette: its generated colours (falls back to the built-in set).
    let own = crate::palette_gen::dots(s, dark);
    let colours = own.as_ref().unwrap_or(&DOTS[usize::from(dark)][s.palette.index().min(DOTS[0].len() - 1)]);
    // A second past midnight, so the new day is certainly "today" when the timer fires.
    let mut next_change = midnight(tomorrow) + Duration::seconds(1);

    let mut sections = Vec::with_capacity(2);
    for (day, word, max) in [(today, t.today, MAX_TODAY), (tomorrow, t.tomorrow, MAX_TOMORROW)] {
        let mut occs = cal::occurrences(d, day, day.succ_opt().unwrap_or(day));
        // All-day first, then by start (like the widget).
        occs.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)));
        let mut rows: Vec<Row> = occs
            .iter()
            .filter_map(|o| {
                let e = d.event(o.id)?;
                let slot = d.calendar(e.calendar).map(|c| c.color % CAL_COLORS).unwrap_or(5);
                let past = !o.all_day && o.end <= now;
                if !o.all_day && !past && o.end < next_change {
                    next_change = o.end;
                }
                Some(Row {
                    id: o.id,
                    occ: o.date,
                    label: format!("{}   {}", when(o, day, s.use_24h, t.all_day), short_title(&e.title, t.new_event)),
                    rgb: colours[slot as usize],
                    past,
                })
            })
            .collect();
        // A busy day: drop what is already over before cutting what is still to come.
        while rows.len() > max {
            match rows.iter().position(|r| r.past) {
                Some(i) => {
                    rows.remove(i);
                }
                None => break,
            }
        }
        let more = rows.len().saturating_sub(max);
        rows.truncate(max);
        sections.push(Section { day, header: format!("{word}, {}", i18n::fmt_day_month(lang, day)), rows, more });
    }

    Model {
        enabled: s.menu_bar,
        day: today,
        tooltip: format!("{}, {}", i18n::wd_full(lang, today.weekday()), i18n::fmt_day_month(lang, today)),
        sections,
        empty: t.free_day.to_string(),
        more_word: t.more.to_string(),
        new_event: format!("{}…", t.new_event),
        open_app: t.open_app.to_string(),
        quit: t.quit_app.to_string(),
        check_updates: cfg!(windows).then(|| format!("{}…", t.upd_check)),
        next_change,
    }
}

// ---------------------------------------------------------------------------
// Native objects
// ---------------------------------------------------------------------------

/// The icon is a template image (tinted by the system): macOS only.
const TEMPLATE: bool = cfg!(target_os = "macos");

/// Day `day`'s frame: its width, height and alpha bytes (None if the frames are unreadable).
fn day_frame(day: u32) -> Option<(usize, usize, Vec<u8>)> {
    // Inflated on demand (once a day): ~40 KB that need not stay in memory.
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(DAY_FRAMES).ok()?;
    let (head, frames) = raw.split_at_checked(7)?;
    if &head[..4] != b"MTRY" {
        return None;
    }
    let (w, h, n) = (head[4] as usize, head[5] as usize, head[6] as usize);
    let i = (day as usize).checked_sub(1).filter(|i| *i < n)?;
    let alpha = frames.get(i * w * h..(i + 1) * w * h)?;
    Some((w, h, alpha.to_vec()))
}

/// Today's number on a calendar page: a template image on macOS, ink on paper at the
/// tray's icon size on Windows.
fn day_icon(day: u32) -> Option<Icon> {
    let (w, h, alpha) = day_frame(day)?;
    if TEMPLATE {
        let rgba: Vec<u8> = alpha.iter().flat_map(|&a| [0, 0, 0, a]).collect();
        return Icon::from_rgba(rgba, w as u32, h as u32).ok();
    }
    let px = tray_icon_px();
    Icon::from_rgba(paper_frame(&alpha, w, h, px), px as u32, px as u32).ok()
}

/// Side of a tray icon in pixels at the display's scale (16 at 100 %, 24 at 150 %, …), so
/// Windows doesn't stretch it.
fn tray_icon_px() -> usize {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
        let px = unsafe { GetSystemMetrics(SM_CXSMICON) };
        if px > 0 {
            return (px as usize).clamp(16, 64);
        }
    }
    32
}

/// The frame as a white calendar page with a red header, grey binder rings and dark ink,
/// scaled to `px` × `px` (RGBA): it stands out on a dark taskbar and on a light one.
/// Shapes as in assets/tray/make_tray.py (OUT_*, HEADER_B, RING_*), in 36 px units.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn paper_frame(alpha: &[u8], w: usize, h: usize, px: usize) -> Vec<u8> {
    const PAGE: (f32, f32, f32, f32, f32) = (4.0, 32.0, 6.0, 33.0, 6.0); // left, right, top, bottom, radius
    const HEADER_B: f32 = 12.0;
    const RINGS: [f32; 2] = [11.5, 24.5];
    const RING_B: f32 = 10.5; // ring bottom incl. its round cap
    const INK: [f32; 3] = [28.0, 28.0, 30.0];
    const PAPER: [f32; 3] = [255.0, 255.0, 255.0];
    const RED: [f32; 3] = [224.0, 62.0, 62.0];
    const RING: [f32; 3] = [150.0, 150.0, 156.0];
    let k = w as f32 / 36.0;
    let (l, r, t, b, rad) = (PAGE.0 * k, PAGE.1 * k, PAGE.2 * k, PAGE.3 * k, PAGE.4 * k);
    // Full-size picture, premultiplied: the artwork's ink over the page.
    let mut src = vec![[0f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded-rectangle coverage from its signed distance (½ px soft edge).
            let qx = (l + rad - cx).max(cx - (r - rad)).max(0.0);
            let qy = (t + rad - cy).max(cy - (b - rad)).max(0.0);
            let page = (rad - (qx * qx + qy * qy).sqrt() + 0.5).clamp(0.0, 1.0);
            let ink = alpha[y * w + x] as f32 / 255.0;
            let (ux, uy) = (cx / k, cy / k);
            let colour = if uy < RING_B && RINGS.iter().any(|rx| (ux - rx).abs() < 2.2) {
                RING
            } else if uy < HEADER_B {
                RED
            } else {
                INK
            };
            let p = &mut src[y * w + x];
            for c in 0..3 {
                p[c] = colour[c] * ink + PAPER[c] * page * (1.0 - ink);
            }
            p[3] = ink + page * (1.0 - ink);
        }
    }
    // Area-average down (or up) to px × px, then un-premultiply.
    let (sx, sy) = (w as f32 / px as f32, h as f32 / px as f32);
    let mut out = Vec::with_capacity(px * px * 4);
    for ty in 0..px {
        for tx in 0..px {
            let (x0, x1, y0, y1) = (tx as f32 * sx, (tx + 1) as f32 * sx, ty as f32 * sy, (ty + 1) as f32 * sy);
            let mut acc = [0f32; 4];
            let mut area = 0f32;
            for y in (y0.floor() as usize)..(y1.ceil() as usize).min(h) {
                let wy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).max(0.0);
                for x in (x0.floor() as usize)..(x1.ceil() as usize).min(w) {
                    let wgt = wy * (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
                    for c in 0..4 {
                        acc[c] += src[y * w + x][c] * wgt;
                    }
                    area += wgt;
                }
            }
            let a = if area > 0.0 { acc[3] / area } else { 0.0 };
            for premul in &acc[..3] {
                let v = if a > 0.0 { premul / area / a } else { 0.0 };
                out.push(v.round().clamp(0.0, 255.0) as u8);
            }
            out.push((a * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// Size of a menu row's dot image and the dot's radius, in pixels. macOS: 28×36 px, shown as
/// 14×18 pt with a 7 pt dot. Windows: muda draws every menu icon into a 16×16 bitmap (any
/// other size is stretched, a round dot into an oval), so the dot is drawn at that size.
const DOT: (usize, usize, f32) = if cfg!(target_os = "macos") { (28, 36, 7.0) } else { (16, 16, 4.5) };

/// A calendar-colour dot for a menu row.
fn dot_icon(rgb: u32) -> Option<MenuIcon> {
    let (w, h, radius) = DOT;
    MenuIcon::from_rgba(dot_rgba(rgb, w, h, radius), w as u32, h as u32).ok()
}

/// A `w` × `h` RGBA image with a smooth round dot of `radius` px in the middle.
fn dot_rgba(rgb: u32, w: usize, h: usize, radius: f32) -> Vec<u8> {
    let [_, r, g, b] = rgb.to_be_bytes();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            px.extend_from_slice(&[r, g, b, (cover * 255.0).round() as u8]);
        }
    }
    px
}

fn build_menu(m: &Model) -> Menu {
    let menu = Menu::new();
    for (i, s) in m.sections.iter().enumerate() {
        if i > 0 {
            let _ = menu.append(&PredefinedMenuItem::separator());
        }
        let _ = menu.append(&MenuItem::new(&s.header, false, None));
        if s.rows.is_empty() && s.more == 0 {
            let _ = menu.append(&MenuItem::new(&m.empty, false, None));
        }
        for r in &s.rows {
            let id = format!("{EVENT_PREFIX}{}:{}:{}", r.id, r.occ, s.day);
            let _ = menu.append(&IconMenuItem::with_id(id, &r.label, !r.past, dot_icon(r.rgb), None));
        }
        if s.more > 0 {
            let id = format!("{DAY_PREFIX}{}", s.day);
            let _ = menu.append(&MenuItem::with_id(id, format!("+{} {}", s.more, m.more_word), true, None));
        }
    }
    let _ = menu.append_items(&[
        &PredefinedMenuItem::separator(),
        // Same ids as File → New Event… and Window → Calendar.
        &MenuItem::with_id("mono.palette.new", &m.new_event, true, None),
        &MenuItem::with_id("mono.main", &m.open_app, true, None),
        &PredefinedMenuItem::separator(),
    ]);
    // Round 17 — handled by `desktop::handle_menu`, like the Mac's Mono → Check for Updates….
    if let Some(label) = &m.check_updates {
        let _ = menu.append(&MenuItem::with_id(crate::desktop::CHECK_UPDATES_ID, label, true, None));
    }
    let _ = menu.append(&PredefinedMenuItem::quit(Some(&m.quit)));
    menu
}

/// Create the status item the first time, then update it in place.
fn apply(m: &Model) {
    TRAY.with(|cell| {
        let mut slot = cell.borrow_mut();
        if !m.enabled {
            // Dropping the item removes it from the menu bar.
            *slot = None;
            return;
        }
        let menu = Box::new(build_menu(m));
        let day = m.day.day();
        let next = NEXT.with(|n| n.borrow().clone());
        let tooltip = tip_with(&m.tooltip, &next);
        match slot.as_mut() {
            Some(t) => {
                if t.day != day && t.icon.set_icon_with_as_template(day_icon(day), TEMPLATE).is_ok() {
                    t.day = day;
                }
                if t.tooltip != tooltip && t.icon.set_tooltip(Some(&tooltip)).is_ok() {
                    t.tooltip = tooltip;
                }
                t.icon.set_menu(Some(menu));
            }
            None => {
                let mut b = TrayIconBuilder::new()
                    .with_id("mono.tray")
                    .with_menu(menu)
                    .with_menu_on_left_click(true)
                    .with_icon_as_template(TEMPLATE)
                    .with_tooltip(&tooltip);
                b = match day_icon(day) {
                    Some(icon) => b.with_icon(icon),
                    None => b.with_title(day.to_string()),
                };
                match b.build() {
                    Ok(icon) => {
                        let mut t = Tray { icon, day, tooltip, title: String::new() };
                        set_title(&mut t, &next);
                        *slot = Some(t);
                    }
                    Err(e) => eprintln!("mono: no menu bar item: {e}"),
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Round 18 — the next event beside the date
// ---------------------------------------------------------------------------

/// Characters of the title the menu bar shows (it is shared with every other item there).
const NEXT_TITLE_CHARS: usize = 18;
/// A running event gives way to one that starts this soon (minutes).
const NEXT_SOON_MIN: i64 = 15;
/// Timed events at least this long (hours) are spans — a trip, a conference — not
/// appointments: never shown as "now".
const NEXT_SPAN_H: i64 = 12;

/// "через 25 мин" → the existing "Через {n} мин" etc. read mid-sentence.
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The text beside the menu bar's date: "Физика · через 25 мин", "Физика · в 14:30",
/// "Физика · завтра в 08:00", "Физика · сейчас"; empty when it is off or nothing timed starts
/// within the chosen hours. A running event shows until it ends, unless another starts within
/// [`NEXT_SOON_MIN`]; of two running, the one that began last.
fn next_up(d: &Data, now: NaiveDateTime) -> String {
    let s = &d.settings;
    if !s.menu_bar || s.menu_bar_next == 0 {
        return String::new();
    }
    let t = tr(s.lang);
    let horizon = now + Duration::hours(i64::from(s.menu_bar_next));
    let to = horizon.date().succ_opt().unwrap_or(horizon.date());
    // Only timed events are expanded; hidden calendars stay out (as everywhere else).
    let occs = cal::occurrences_where(d, now.date(), to, |e| !e.all_day && !d.is_hidden(e.calendar));
    let timed = || occs.iter().filter(|(o, _)| !o.all_day && o.end > now && o.start < horizon);
    let running = timed().filter(|(o, _)| o.start <= now && o.end - o.start < Duration::hours(NEXT_SPAN_H)).max_by_key(|(o, _)| o.start);
    let upcoming = timed().filter(|(o, _)| o.start > now).min_by_key(|(o, _)| o.start);
    let (o, e) = match (running, upcoming) {
        (Some(_), Some(u)) if u.0.start - now <= Duration::minutes(NEXT_SOON_MIN) => u,
        (Some(r), _) => r,
        (None, Some(u)) => u,
        (None, None) => return String::new(),
    };
    let title = {
        let t0 = e.title.split_whitespace().collect::<Vec<_>>().join(" ");
        let t0 = if t0.is_empty() { t.new_event.to_string() } else { t0 };
        if t0.chars().count() > NEXT_TITLE_CHARS {
            format!("{}…", t0.chars().take(NEXT_TITLE_CHARS - 1).collect::<String>().trim_end())
        } else {
            t0
        }
    };
    let when = if o.start <= now {
        lower_first(t.now)
    } else {
        // Whole minutes still to wait, rounded up: 24 min 59 s is "25 min", 30 s is "1 min".
        let secs = (o.start - now).num_seconds();
        let mins = (secs + 59) / 60;
        if mins < 60 {
            lower_first(&t.starts_in.replace("{n}", &mins.to_string()))
        } else {
            let at = t.at_time.replace("{t}", &i18n::fmt_dt_time(o.start, s.use_24h));
            if o.start.date() == now.date() {
                at
            } else {
                format!("{} {at}", lower_first(t.tomorrow))
            }
        }
    };
    format!("{title} · {when}")
}

/// The tip: the date, and on Windows the next event below it (no text beside a tray icon there).
fn tip_with(base: &str, next: &str) -> String {
    if cfg!(target_os = "macos") || next.is_empty() {
        base.to_string()
    } else {
        format!("{base}\n{next}")
    }
}

/// macOS: the text beside the icon (a space keeps it off the calendar page; "" removes it).
fn set_title(t: &mut Tray, next: &str) {
    if !cfg!(target_os = "macos") || t.title == next {
        return;
    }
    let shown = if next.is_empty() { String::new() } else { format!(" {next}") };
    t.icon.set_title(Some(&shown));
    t.title = next.to_string();
}

/// Show `next` on the existing item (if any), changing only what differs.
fn apply_next(next: String, base_tip: &str) {
    NEXT.with(|n| *n.borrow_mut() = next.clone());
    TRAY.with(|cell| {
        if let Some(t) = cell.borrow_mut().as_mut() {
            set_title(t, &next);
            let tip = tip_with(base_tip, &next);
            if t.tooltip != tip && t.icon.set_tooltip(Some(&tip)).is_ok() {
                t.tooltip = tip;
            }
        }
    });
    #[cfg(feature = "update-test")]
    crate::update::service::note(&format!("menu bar: next event “{next}”, item reads “{}”", shown_title()));
}

/// A test copy's log: the title the status item's button really carries (macOS).
#[cfg(feature = "update-test")]
fn shown_title() -> String {
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        let item = TRAY.with(|t| t.borrow().as_ref().and_then(|t| t.icon.ns_status_item()));
        let Some(item) = item else { return "(no item)".into() };
        // SAFETY: plain getters on the status item's button, on the main thread.
        unsafe {
            let button: Option<Retained<AnyObject>> = objc2::msg_send![&*item, button];
            let Some(button) = button else { return "(no button)".into() };
            let title: Retained<objc2_foundation::NSString> = objc2::msg_send![&*button, title];
            title.to_string()
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        TRAY.with(|t| t.borrow().as_ref().map(|t| t.tooltip.clone()).unwrap_or_default())
    }
}

/// Round 18 — the text beside the date as last set (a test copy's log).
#[cfg(feature = "update-test")]
pub fn next_text() -> String {
    NEXT.with(|n| n.borrow().clone())
}

/// Round 18 — a calendar's dot colour (0xRRGGBB) as this menu draws it; the quick-add panel
/// (src/quick_add.rs) uses it for its preview.
pub fn calendar_rgb(d: &Data, cal: Id, dark: bool) -> u32 {
    let s = &d.settings;
    let own = crate::palette_gen::dots(s, dark);
    let colours = own.as_ref().unwrap_or(&DOTS[usize::from(dark)][s.palette.index().min(DOTS[0].len() - 1)]);
    let slot = d.calendar(cal).map(|c| c.color % CAL_COLORS).unwrap_or(5);
    colours[slot as usize]
}

/// Round 18 — the main window's minute clock ticked (`ui::clock_tick`, every minute, also
/// while the window is hidden): bring the countdown up to date. Nothing while it is off.
pub fn minute(app: App) {
    {
        let s = &app.data.peek().settings;
        if !s.menu_bar || s.menu_bar_next == 0 {
            return;
        }
    }
    if let Some(mut m) = MINUTE.with(|m| m.get()) {
        *m.write() += 1;
    }
}

// ---------------------------------------------------------------------------
// Hooks / actions
// ---------------------------------------------------------------------------

/// The menu bar item. Call once from the main window's root (hooks only).
pub fn use_tray(app: App) {
    // Bumped by the timer below and when the pointer reaches the icon.
    let mut tick = use_signal(|| 0u64);

    let model = use_memo(move || {
        let _ = tick.read();
        let _ = app.now.read(); // the main window's minute clock (also follows the time zone)
        let dark = *app.system_dark.read();
        build_model(&app.data.read(), platform::now(), dark)
    });

    // Create at once (after the first render, off the startup path), then debounce updates.
    // A re-check as the pointer reaches the icon applies at once (the menu may open next);
    // other changes wait while the menu was just clicked open, since replacing the menu
    // closes it.
    let pending: Rc<Cell<Option<Task>>> = use_hook(|| Rc::new(Cell::new(None)));
    let urgent: Rc<Cell<bool>> = use_hook(|| Rc::new(Cell::new(false)));
    let clicked: Rc<Cell<f64>> = use_hook(|| Rc::new(Cell::new(f64::MIN)));
    let (u1, c1) = (urgent.clone(), clicked.clone());
    use_effect(move || {
        let _ = model.read();
        if TRAY.with(|t| t.borrow().is_none()) {
            if model.peek().enabled {
                apply(&model.peek());
            }
            return;
        }
        if let Some(old) = pending.take() {
            old.cancel();
        }
        if u1.replace(false) {
            apply(&model.peek());
            return;
        }
        let c2 = c1.clone();
        let task = spawn(async move {
            platform::sleep_ms(DEBOUNCE_MS).await;
            // Probably open (clicked in the last 20 s): wait until it has likely closed.
            loop {
                let since = platform::mono_ms() - c2.get();
                if !(0.0..20_000.0).contains(&since) {
                    break;
                }
                platform::sleep_ms((20_000.0 - since).clamp(200.0, 20_000.0) as u32).await;
            }
            apply(&model.peek());
        });
        pending.set(Some(task));
    });

    // Round 18 — the next event beside the date: every minute on the main window's clock
    // (`minute`), at once when the events or the setting change, and as the pointer reaches
    // the icon (`tick`).
    let minute_sig = use_signal(|| 0u64);
    use_hook(move || MINUTE.with(|m| m.set(Some(minute_sig))));
    let next = use_memo(move || {
        let _ = minute_sig.read();
        let _ = tick.read();
        next_up(&app.data.read(), platform::now())
    });
    use_effect(move || {
        let n = next();
        apply_next(n, &model.peek().tooltip);
    });

    // Midnight / an event ending. One sleep at a time, no polling.
    use_future(move || async move {
        loop {
            let next = model.peek().next_change;
            let ms = (next - platform::now()).num_milliseconds().clamp(1_000, MAX_SLEEP_MS);
            platform::sleep_ms(ms as u32).await;
            *tick.write() += 1;
        }
    });

    // Woke from sleep / clock changed: re-check as the pointer reaches the icon, before a click.
    use_tray_icon_event_handler(move |e| match e {
        TrayIconEvent::Enter { .. } => {
            urgent.set(true);
            *tick.write() += 1;
        }
        TrayIconEvent::Click { .. } => clicked.set(platform::mono_ms()),
        _ => {}
    });
}

/// A `mono.tray.*` menu item was chosen (the main window is already shown by the caller).
pub fn handle(app: App, id: &str) {
    if let Some(rest) = id.strip_prefix(EVENT_PREFIX) {
        let mut parts = rest.split(':');
        let eid = parts.next().and_then(|s| s.parse::<Id>().ok());
        let occ = parts.next().and_then(|s| s.parse::<NaiveDate>().ok());
        let day = parts.next().and_then(|s| s.parse::<NaiveDate>().ok());
        let (Some(eid), Some(occ)) = (eid, occ) else { return };
        if app.data.peek().event(eid).is_none() {
            return;
        }
        // The year view has no event blocks to anchor the card to.
        let view = match app.ui.peek().view {
            View::Year => View::Day,
            v => v,
        };
        app.go(day.unwrap_or(occ), view);
        app.select(eid, occ);
    } else if let Some(d) = id.strip_prefix(DAY_PREFIX) {
        if let Ok(date) = d.parse::<NaiveDate>() {
            app.go(date, View::Day);
        }
    }
}

/// Main colour of each calendar slot: [light, dark][palette (Palette::ALL order)][slot].
/// Generated from assets/palettes.py (`c[i][0]`); the menu follows the system appearance.
const DOTS: [[[u32; 12]; 7]; 2] = [
    [
        [0x2C2C2E, 0x6B6B70, 0x48484B, 0x8A8A8F, 0xA3A3A8, 0xB9B9BD, 0x3A3A3C, 0x79797D, 0x57575B, 0x98989D, 0x626266, 0xAEAEB3],
        [0x3D84DB, 0x3A9956, 0x7776D5, 0xC26900, 0xC85973, 0x808389, 0x0090BB, 0x9E8008, 0xA17A59, 0x089888, 0xCE5950, 0xA467B7],
        [0x1A73E8, 0x188038, 0x8E24AA, 0xC8500E, 0xC4405A, 0x5F6368, 0x0277BD, 0xF2B824, 0x795548, 0x0B8043, 0xC5221F, 0x3F51B5],
        [0x3F5D8C, 0x5D7A51, 0x6D5285, 0xA65A3C, 0xA6822C, 0x7A7268, 0x2F6F6C, 0x97546A, 0x7B5B40, 0x6E7836, 0xA23F33, 0x4E5488],
        [0x4F46E5, 0x0D9488, 0x9333EA, 0xD97706, 0xE11D48, 0x64748B, 0x0284C7, 0x65A30D, 0xDB2777, 0x059669, 0xDC2626, 0xC026D3],
        [0x3187C1, 0x658F3F, 0x8B70B9, 0xB96A00, 0xBC606A, 0x857F79, 0x079298, 0x9A7D03, 0xA27459, 0x389375, 0xC55C46, 0xA76799],
        [0x2E8BFF, 0x1E9E62, 0x5E5CE6, 0xC2633A, 0xDB4F6B, 0x7D8494, 0x0E93C4, 0x8D8160, 0xA1764F, 0x0E9C88, 0xD9503F, 0x8E54E0],
    ],
    [
        [0xE2E2E3, 0x9C9CA0, 0xC2C2C6, 0x78787C, 0x5C5C60, 0x48484C, 0xD2D2D5, 0xADADB1, 0x8A8A8E, 0xB8B8BC, 0x68686C, 0x535357],
        [0x6DA7F1, 0x6EB87F, 0x999BED, 0xDE8F4F, 0xE38496, 0xA2A5A9, 0x4AB2DC, 0xBEA24A, 0xBF9D81, 0x50B9A9, 0xE88479, 0xC28ED2],
        [0x83BEF0, 0x7FCAA3, 0xC0AAEC, 0xEBA484, 0xEE9EA4, 0xB9BCC1, 0x68C7DD, 0xD1B46E, 0xE7A77C, 0x8BC997, 0xEEA099, 0xA5B3F4],
        [0x93A6C4, 0x9DB394, 0xADA0C4, 0xCC977F, 0xCDB27A, 0xA79F92, 0x88B0AB, 0xC49AA8, 0xB89C82, 0xAAB283, 0xC98A7E, 0x9EA1C6],
        [0x818CF8, 0x2DD4BF, 0xC084FC, 0xFBBF24, 0xFB7185, 0x94A3B8, 0x38BDF8, 0xA3E635, 0xF472B6, 0x34D399, 0xF87171, 0xE879F9],
        [0x72B1DF, 0x93B678, 0xB29DD9, 0xDB995D, 0xDE9197, 0xADA8A3, 0x57BBC0, 0xC0A75D, 0xC6A08A, 0x78B9A0, 0xE68F7C, 0xCA96BE],
        [0x4C9BFF, 0x4FC58A, 0x8583FF, 0xE39A74, 0xF2768C, 0xA9AFBC, 0x3FB9E8, 0xCFC3A2, 0xC9A283, 0x35C4AE, 0xF5796C, 0xB07CF5],
    ],
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Lang;

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    /// Built through serde so new `Event` fields with defaults don't break the test.
    fn data(events: &[(Id, &str, NaiveDateTime, NaiveDateTime, bool)]) -> Data {
        let mut d = Data::default();
        d.settings.use_24h = true;
        for &(id, title, start, end, all_day) in events {
            let e = serde_json::json!({ "id": id, "title": title, "start": start, "end": end, "all_day": all_day });
            d.events.push(serde_json::from_value(e).unwrap());
        }
        d
    }

    #[test]
    fn frames_decode_for_every_day() {
        for day in 1..=31 {
            assert!(day_icon(day).is_some(), "day {day}");
        }
        assert!(day_icon(0).is_none() && day_icon(32).is_none());
    }

    #[test]
    fn windows_icon_is_ink_on_an_opaque_page() {
        let (w, h, alpha) = day_frame(16).unwrap();
        for px in [16, 24, 32, 36] {
            let rgba = paper_frame(&alpha, w, h, px);
            assert_eq!(rgba.len(), px * px * 4);
            let at = |x: usize, y: usize| &rgba[(y * px + x) * 4..(y * px + x) * 4 + 4];
            // Corners are outside the page; the middle of the page is opaque.
            assert_eq!(at(0, 0)[3], 0, "{px}");
            assert_eq!(at(0, px - 1)[3], 0, "{px}");
            assert_eq!(at(px / 2, px * 3 / 4)[3], 255, "{px}");
            // Paper and ink both show: some near-white and some dark opaque pixels.
            let opaque: Vec<&[u8]> = rgba.chunks(4).filter(|p| p[3] == 255).collect();
            assert!(opaque.iter().any(|p| p[0] > 240), "{px}: no paper");
            assert!(opaque.iter().any(|p| p[0] < 80), "{px}: no ink");
        }
    }

    #[test]
    fn menu_dots_are_round() {
        // Windows' 16×16 menu bitmap and the Mac's 28×36 px image.
        for (w, h, radius) in [(16, 16, 4.5), (28, 36, 7.0)] {
            let px = dot_rgba(0x00ff_3b30, w, h, radius);
            assert_eq!(px.len(), w * h * 4);
            let alpha = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
            // The colour, opaque in the middle, nothing in the corners.
            assert_eq!(&px[((h / 2) * w + w / 2) * 4..][..4], &[0xff, 0x3b, 0x30, 255]);
            assert_eq!(alpha(0, 0), 0);
            // As wide as it is tall.
            let width = (0..w).filter(|&x| alpha(x, h / 2) > 127).count();
            let height = (0..h).filter(|&y| alpha(w / 2, y) > 127).count();
            assert_eq!(width, height, "{w}×{h}");
            assert!(width.abs_diff((radius * 2.0) as usize) <= 1, "{w}×{h}: {width} px");
        }
    }

    #[test]
    fn lists_today_and_tomorrow_with_past_greyed() {
        let d = data(&[
            (1, "Standup", dt(16, 9, 0), dt(16, 9, 30), false),
            (2, "Lunch", dt(16, 12, 30), dt(16, 13, 30), false),
            (3, "Holiday", dt(16, 0, 0), dt(17, 0, 0), true),
            (4, "Dentist", dt(17, 10, 0), dt(17, 11, 0), false),
        ]);
        let m = build_model(&d, dt(16, 10, 0), false);
        assert_eq!(m.day, NaiveDate::from_ymd_opt(2026, 11, 16).unwrap());
        let today = &m.sections[0];
        let labels: Vec<&str> = today.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["All-day   Holiday", "09:00   Standup", "12:30   Lunch"]);
        assert_eq!(today.rows.iter().map(|r| r.past).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(m.sections[1].rows.len(), 1);
        assert_eq!(m.sections[1].rows[0].label, "10:00   Dentist");
        // Next self-change: Lunch ends at 13:30 (before midnight).
        assert_eq!(m.next_change, dt(16, 13, 30));
    }

    #[test]
    fn busy_day_drops_past_events_first_and_counts_the_rest() {
        let evs: Vec<(Id, String, NaiveDateTime, NaiveDateTime, bool)> =
            (0..12).map(|i| (i + 1, format!("E{i}"), dt(16, 8 + i as u32, 0), dt(16, 8 + i as u32, 30), false)).collect();
        let refs: Vec<(Id, &str, NaiveDateTime, NaiveDateTime, bool)> =
            evs.iter().map(|(a, b, c, e, f)| (*a, b.as_str(), *c, *e, *f)).collect();
        let m = build_model(&data(&refs), dt(16, 12, 0), false);
        let today = &m.sections[0];
        assert_eq!(today.rows.len(), MAX_TODAY);
        // 08–11 are over: those go first; 12:00 … 19:00 stay → E4…E11 (8 rows), nothing more.
        assert_eq!(today.rows[0].label, "12:00   E4");
        assert_eq!(today.more, 0);
        let m = build_model(&data(&refs), dt(16, 7, 0), false);
        assert_eq!(m.sections[0].more, 12 - MAX_TODAY);
        assert_eq!(m.next_change, dt(16, 8, 30));
    }

    #[test]
    fn empty_day_and_midnight() {
        let m = build_model(&data(&[]), dt(16, 23, 59), true);
        assert!(m.sections.iter().all(|s| s.rows.is_empty() && s.more == 0));
        assert_eq!(m.next_change, dt(17, 0, 0) + Duration::seconds(1));
    }

    /// Round 18 — the next event beside the date.
    #[test]
    fn next_event_beside_the_date() {
        let at = |d: u32, h: u32, m: u32, s: u32| NaiveDate::from_ymd_opt(2026, 11, d).unwrap().and_hms_opt(h, m, s).unwrap();
        let mut d = data(&[
            (1, "Физика", dt(16, 14, 0), dt(16, 15, 30), false),
            (2, "Holiday", dt(16, 0, 0), dt(17, 0, 0), true),
            (3, "Очень длинное название лекции", dt(17, 8, 0), dt(17, 9, 0), false),
            (4, "Trip", dt(15, 9, 0), dt(18, 18, 0), false),
        ]);
        d.settings.lang = Lang::Ru;
        // Off by default.
        assert_eq!(next_up(&d, dt(16, 13, 35)), "");
        d.settings.menu_bar_next = 1;
        // 24 min 59 s to go reads as 25; the all-day holiday and the four-day trip never show.
        assert_eq!(next_up(&d, at(16, 13, 35, 1)), "Физика · через 25 мин");
        assert_eq!(next_up(&d, at(16, 13, 59, 30)), "Физика · через 1 мин");
        assert_eq!(next_up(&d, dt(16, 14, 0)), "Физика · сейчас");
        assert_eq!(next_up(&d, dt(16, 15, 29)), "Физика · сейчас");
        // Nothing within the hour.
        assert_eq!(next_up(&d, dt(16, 12, 0)), "");
        assert_eq!(next_up(&d, dt(16, 15, 30)), "");
        // Within 12 hours: a time, tomorrow's with the word; the title cut short.
        d.settings.menu_bar_next = 12;
        assert_eq!(next_up(&d, dt(16, 12, 0)), "Физика · в 14:00");
        assert_eq!(next_up(&d, dt(16, 21, 0)), "Очень длинное наз… · завтра в 08:00");
        // English, 12-hour clock.
        d.settings.lang = Lang::En;
        d.settings.use_24h = false;
        assert_eq!(next_up(&d, dt(16, 12, 0)), "Физика · at 2pm");
        // The menu bar item off: nothing either.
        d.settings.menu_bar = false;
        assert_eq!(next_up(&d, dt(16, 13, 50)), "");
    }

    #[test]
    fn next_event_reads_in_every_language() {
        let mut d = data(&[(1, "Physics", dt(16, 14, 0), dt(16, 15, 0), false), (2, "Dentist", dt(17, 8, 0), dt(17, 9, 0), false)]);
        d.settings.menu_bar_next = 12;
        for lang in Lang::ALL {
            d.settings.lang = lang;
            assert!(tr(lang).at_time.contains("{t}"), "{lang:?}");
            for now in [dt(16, 13, 40), dt(16, 12, 0), dt(16, 14, 10), dt(16, 21, 0)] {
                let s = next_up(&d, now);
                assert!(!s.is_empty() && !s.contains('{') && s.contains(" · "), "{lang:?} {now}: {s}");
                // Mid-sentence: the word after the dot isn't capitalised.
                let after = s.split(" · ").nth(1).unwrap_or_default();
                assert!(!after.chars().next().is_some_and(char::is_uppercase), "{lang:?}: {s}");
            }
        }
    }

    #[test]
    fn a_running_event_gives_way_to_one_about_to_start() {
        let mut d = data(&[(1, "Work", dt(16, 9, 0), dt(16, 17, 0), false), (2, "Call", dt(16, 11, 0), dt(16, 11, 30), false)]);
        d.settings.menu_bar_next = 1;
        assert_eq!(next_up(&d, dt(16, 10, 30)), "Work · now");
        assert_eq!(next_up(&d, dt(16, 10, 45)), "Call · in 15 min");
        assert_eq!(next_up(&d, dt(16, 11, 10)), "Call · now");
        // Hidden calendars stay out.
        d.events[1].calendar = 7;
        d.settings.hidden_calendars = vec![7];
        assert_eq!(next_up(&d, dt(16, 10, 45)), "Work · now");
        // On Windows the text is the tip's second line; a Mac keeps the tip as it was.
        assert_eq!(tip_with("Monday, 16 November", ""), "Monday, 16 November");
        let tip = tip_with("Monday, 16 November", "Call · now");
        assert_eq!(tip == "Monday, 16 November", cfg!(target_os = "macos"));
    }

    #[test]
    fn long_titles_are_cut() {
        let t = short_title(&"word ".repeat(20), "New event");
        assert!(t.ends_with('…') && t.chars().count() <= TITLE_CHARS);
        assert_eq!(short_title("  ", "New event"), "New event");
    }
}
