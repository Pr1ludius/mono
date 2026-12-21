//! Settings — a macOS "System Settings"-style sheet with sections on the left.

use dioxus::prelude::*;

use crate::i18n::{category_default_name, fmt_duration, locale, reminder_label};
use crate::model::{Data, Lang, Settings, Theme};
use crate::state::{use_app, ImportMode};
use crate::ui::editor::REMINDERS;
use crate::ui::icons::{cal_icon, Icon, I};
use crate::ui::settings_search as search;

/// Index of the Calendars tab in `Tab::ALL` (for "open settings on this tab").
pub const TAB_CALENDARS: usize = Tab::pos(Tab::Categories);
/// Index of the About tab (Round 16: an update test shows its Updates card).
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub const TAB_ABOUT: usize = Tab::pos(Tab::About);

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    General,
    Appearance,
    Customize,
    /// Round 17 — the sidebar's blocks and widgets (they were a section of Customization).
    Sidebar,
    Effects,
    Calendar,
    Categories,
    Notify,
    Data,
    About,
}

impl Tab {
    pub(crate) const ALL: [Tab; 10] = [
        Tab::General,
        Tab::Appearance,
        Tab::Customize,
        Tab::Sidebar,
        Tab::Effects,
        Tab::Calendar,
        Tab::Categories,
        Tab::Notify,
        Tab::Data,
        Tab::About,
    ];
    /// The name above a group of tabs, said before its first one (Round 48; it was a bare gap):
    /// how Mono looks, the calendar itself, your data. General stands on its own.
    fn group(self, t: &'static crate::i18n::Tr) -> Option<&'static str> {
        match self {
            Tab::Appearance => Some(t.set_group_look),
            Tab::Calendar => Some(t.set_group_plan),
            Tab::Data => Some("Mono"),
            _ => None,
        }
    }
    /// Where tab `t` is in `ALL`.
    const fn pos(t: Tab) -> usize {
        let mut i = 0;
        while i < Tab::ALL.len() {
            if Tab::ALL[i] as u8 == t as u8 {
                return i;
            }
            i += 1;
        }
        0
    }
    pub(crate) fn icon(self) -> I {
        match self {
            Tab::General => I::Gear,
            Tab::Appearance => I::Palette,
            Tab::Customize => I::Sparkle,
            Tab::Sidebar => I::Sidebar,
            Tab::Effects => I::Wand,
            Tab::Calendar => I::Calendar,
            Tab::Categories => I::Tag,
            Tab::Notify => I::Bell,
            Tab::Data => I::Download,
            Tab::About => I::Info,
        }
    }
    /// Fixed colour of the tab's icon tile (like System Settings), independent of the palette.
    pub(crate) fn tint(self) -> &'static str {
        match self {
            Tab::General => "t-grey",
            Tab::Appearance => "t-blue",
            Tab::Customize => "t-pink",
            Tab::Sidebar => "t-yellow",
            Tab::Effects => "t-purple",
            Tab::Calendar => "t-red",
            Tab::Categories => "t-orange",
            Tab::Notify => "t-teal",
            Tab::Data => "t-green",
            Tab::About => "t-indigo",
        }
    }
    pub(crate) fn label(self, t: &'static crate::i18n::Tr) -> &'static str {
        match self {
            Tab::General => t.general,
            Tab::Appearance => t.appearance,
            Tab::Customize => t.customization,
            Tab::Sidebar => t.sidebar_blocks,
            Tab::Effects => t.fx_tab,
            Tab::Calendar => t.tab_calendar,
            Tab::Categories => t.tab_calendars,
            Tab::Notify => t.tab_notify,
            Tab::Data => t.data,
            Tab::About => t.about,
        }
    }
}

/// Open tab `to` and bring the row `sid` into view; it lights up for a moment (the
/// "Choose sounds…"-style links between tabs).
pub fn open_row(mut tab: Signal<Tab>, to: Tab, sid: &'static str) {
    tab.set(to);
    let near = search::INDEX.iter().find(|e| e.id == sid).and_then(|e| e.near);
    search::reveal(sid, near);
}

/// Round 44 — a test copy ("update-test" builds) opens Settings at a row by itself, for a look
/// at a desktop change in a window that never takes the focus (so nothing can be clicked in it):
/// MONO_TEST_OPEN=<a search entry's id>; then each step of MONO_TEST_STEPS (scripts for the page,
/// one per line) runs in turn, and with MONO_TEST_SNAP=<prefix> the page is saved as a picture
/// after each (`<prefix>-1.png` …, from the web view itself: macOS, no screen recording needed).
#[cfg(feature = "update-test")]
pub fn use_test_open(app: crate::state::App) {
    use_hook(move || {
        let Ok(sid) = std::env::var("MONO_TEST_OPEN") else { return };
        let Some(e) = search::INDEX.iter().find(|e| e.id == sid) else { return };
        spawn(async move {
            crate::platform::sleep_ms(1500).await;
            app.open_settings_tab(Tab::pos(e.tab));
            search::reveal(e.id, e.near);
            let steps = std::env::var("MONO_TEST_STEPS").unwrap_or_default();
            let snap = std::env::var("MONO_TEST_SNAP").ok().filter(|s| !s.is_empty());
            let mut steps: Vec<&str> = steps.lines().collect();
            if steps.is_empty() {
                steps.push("");
            }
            for (n, js) in steps.iter().enumerate() {
                if !js.trim().is_empty() {
                    document::eval(js);
                }
                crate::platform::sleep_ms(1800).await;
                #[cfg(target_os = "macos")]
                if let Some(prefix) = &snap {
                    test_snapshot(std::path::PathBuf::from(format!("{prefix}-{}.png", n + 1)));
                    crate::platform::sleep_ms(400).await;
                }
            }
        });
    });
}

/// The page as it is shown, saved as a PNG by the web view (WKWebView takeSnapshot).
#[cfg(all(feature = "update-test", target_os = "macos"))]
fn test_snapshot(path: std::path::PathBuf) {
    use block2::RcBlock;
    use dioxus::desktop::wry::WebViewExtMacOS;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    let wk = dioxus::desktop::window().webview.webview();
    let done = RcBlock::new(move |img: *mut AnyObject, _err: *mut AnyObject| {
        if img.is_null() {
            crate::update::service::note(&format!("snapshot {}: no picture", path.display()));
            return;
        }
        // SAFETY: the NSImage WebKit hands over, converted with documented AppKit calls on the
        // main thread (where WebKit calls this back); the bytes are read while `png` lives.
        unsafe {
            let tiff: Option<Retained<AnyObject>> = msg_send![img, TIFFRepresentation];
            let Some(tiff) = tiff else { return };
            let rep: Option<Retained<AnyObject>> = msg_send![class!(NSBitmapImageRep), imageRepWithData: &*tiff];
            let Some(rep) = rep else { return };
            let props: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
            // NSBitmapImageFileTypePNG
            let png: Option<Retained<AnyObject>> = msg_send![&*rep, representationUsingType: 4usize, properties: &*props];
            let Some(png) = png else { return };
            let len: usize = msg_send![&*png, length];
            let bytes: *const u8 = msg_send![&*png, bytes];
            if !bytes.is_null() {
                let _ = std::fs::write(&path, std::slice::from_raw_parts(bytes, len));
            }
        }
    });
    // SAFETY: wry's live WKWebView; a nil configuration means "what is shown".
    unsafe {
        let _: () = msg_send![&*wk, takeSnapshotWithConfiguration: std::ptr::null::<AnyObject>(), completionHandler: &*done];
    }
}

/// Round 37 — the tab row (a phone's, sideways) or column (a short screen's) that does not fit
/// says so: `.ovf` on its box while it scrolls, `.more-a` / `.more-b` while there are tabs before /
/// after what shows (the edge fades and its chevron shows: style.css, Round 37), `.ovf-col` when it
/// is a column. A chevron takes the row most of a page on; a mouse's wheel (its notches, not a
/// trackpad's glide, which scrolls sideways itself) turns the row sideways. Nothing is drawn or
/// listened to beyond this where every tab fits. Reduced motion / battery saver: no glide.
const TABS_JS: &str = r#"(() => {
  const n = document.querySelector('.settings .set-tabs');
  if (!n || n.__tf) return;
  n.__tf = 1;
  const box = n.parentElement;
  const col = () => getComputedStyle(n).flexDirection === 'column';
  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power');
  let ro = null;
  const upd = () => {
    if (!n.isConnected) { if (ro) ro.disconnect(); return; }
    const c = col();
    const max = c ? n.scrollHeight - n.clientHeight : n.scrollWidth - n.clientWidth;
    const at = c ? n.scrollTop : n.scrollLeft;
    const o = max > 2;
    box.classList.toggle('ovf', o);
    box.classList.toggle('ovf-col', o && c);
    box.classList.toggle('more-a', o && at > 2);
    box.classList.toggle('more-b', o && at < max - 2);
    // (Round 39: the longer fade, see `peek`, only with the row at its start.)
    const fb = touch && !c && o && at < 4 ? fadeB : 0;
    if (fb) n.style.setProperty('--tf-b', fb + 'px'); else if (n.style.getPropertyValue('--tf-b')) n.style.removeProperty('--tf-b');
  };
  // Round 39 — under a finger (no arrows there, style.css) the row's only hints are its faded
  // edge and the next tab peeking in: about a third of it, at every width and in every language.
  // With the row at its start, the tabs' side padding (--tab-px, 6-18 px around the usual 10) is
  // chosen so that the tab the row's edge cuts shows 24-56 % of itself, nearest to 40 % (the edge's
  // 30 px fade takes some of it: about a third shows clearly). Where no padding gets there (a tab
  // ends right at the edge), the padding stays and the edge's fade starts a third of the way into
  // that tab instead (`fadeB`, at the row's start only).
  const touch = matchMedia('(hover: none) and (pointer: coarse)').matches;
  let fadeB = 0;
  const peek = () => {
    if (!touch || !n.isConnected) return;
    const tabs = [...n.querySelectorAll(':scope > .set-tab')];
    const p0 = parseFloat(n.style.getPropertyValue('--tab-px')) || 10;
    const cw = n.clientWidth;
    fadeB = 0;
    if (col() || !tabs.length || !cw) { if (n.style.getPropertyValue('--tab-px')) n.style.removeProperty('--tab-px'); return; }
    const L = tabs.map((t, i) => t.offsetLeft - 2 * (p0 - 10) * i), Wd = tabs.map((t) => t.offsetWidth - 2 * (p0 - 10));
    const end = L[L.length - 1] + Wd[Wd.length - 1];
    const cut = (d) => {
      for (let i = 0; i < tabs.length; i++) {
        const l = L[i] + 2 * d * i, w = Wd[i] + 2 * d;
        if (l + w > cw) return [(cw - l) / w, l, w];
      }
      return null;
    };
    let best = 10, score = Infinity;
    for (let p = 6; p <= 18; p += 0.5) {
      const d = p - 10;
      if (end + 2 * d * tabs.length + 10 <= cw) continue;
      const c = cut(d);
      if (!c || c[0] < 0.24 || c[0] > 0.56) continue;
      const sc = Math.abs(c[0] - 0.4) + Math.abs(d) * 0.006;
      if (sc < score) { score = sc; best = p; }
    }
    if (score === Infinity && end + 10 > cw) {
      const c = cut(0);
      if (c && c[0] > 0.56) fadeB = Math.round(Math.max(30, Math.min(130, cw - (c[1] + 0.33 * c[2]))));
    }
    if (best !== p0) { if (best === 10) n.style.removeProperty('--tab-px'); else n.style.setProperty('--tab-px', best + 'px'); }
  };
  n.addEventListener('scroll', upd, { passive: true });
  ro = new ResizeObserver(() => { peek(); upd(); });
  ro.observe(n);
  if (touch) for (const t of n.querySelectorAll(':scope > .set-tab')) ro.observe(t);
  // Round 38 — desktop guard: a trackpad's glide passes through deltas that read as notches (its
  // wheelDeltaY is three times its delta: 40, 80, 120 px, and the sums of coalesced ones), and a
  // glide up or down over the row jerked it sideways (WebKit, real AppKit input: 278-554 px in
  // one glide). A notch within 300 ms of any other delta is part of a glide and turns nothing.
  let glide = -1e9;
  n.addEventListener('wheel', (e) => {
    if (e.ctrlKey || col()) return;
    const dy = e.deltaY;
    const notch = e.deltaMode !== 0 || (Math.abs(e.wheelDeltaY || 0) >= 120 && e.wheelDeltaY % 120 === 0);
    const now = performance.now(), inGlide = now - glide < 300;
    if (!notch) glide = now;
    if (!dy || Math.abs(e.deltaX) >= Math.abs(dy)) return;
    const max = n.scrollWidth - n.clientWidth;
    if (!notch || inGlide || max <= 2) return;
    e.preventDefault();
    const px = e.deltaMode === 1 ? dy * 40 : e.deltaMode === 2 ? dy * n.clientWidth : dy;
    go(false, Math.sign(px) * Math.max(Math.abs(px), 90));
  }, { passive: false });
  // (To a place inside the row: iOS Safari's gliding scrollBy ran past the row's end, the last
  // tabs left at its start with an empty band after them.)
  const go = (c, by) => {
    const max = c ? n.scrollHeight - n.clientHeight : n.scrollWidth - n.clientWidth;
    const at = c ? n.scrollTop : n.scrollLeft;
    const to = Math.round(Math.max(0, Math.min(max, at + by)));
    if (to !== Math.round(at)) n.scrollTo({ [c ? 'top' : 'left']: to, behavior: calm() ? 'auto' : 'smooth' });
  };
  box.addEventListener('click', (e) => {
    const b = e.target.closest && e.target.closest('.tabs-chev');
    if (!b) return;
    const c = col(), d = b.classList.contains('a') ? -1 : 1;
    go(c, d * Math.round((c ? n.clientHeight : n.clientWidth) * 0.7));
  });
  peek();
  upd();
})();"#;

/// Round 37 — Subscribe, Join and Import opened from Settings take its place (one sheet at a
/// time). Dismissed with nothing done (Esc, Cancel, ×, a tap beside it), Settings comes back on
/// the tab and at the row it was opened from, so Esc steps back one sheet, not out to the
/// calendar; after an import or a subscription (calendars or events came in) the calendar shows
/// what came, as before. (tab, row's data-sid, calendars and events then.)
static BACK: GlobalSignal<Option<(usize, &'static str, (usize, usize))>> = Signal::global(|| None);

fn back_mark(d: &Data) -> (usize, usize) {
    (d.calendars.len(), d.events.len())
}

/// Call before opening one of those sheets from Settings: `from` is the open tab, `sid` the row.
pub(crate) fn leave_for_sheet(app: crate::state::App, from: Tab, sid: &'static str) {
    *BACK.write() = Some((Tab::pos(from), sid, back_mark(&app.data.peek())));
}

/// The city / time-zone list opened in Settings comes into view: it opens downward under its row
/// and ran past the foot of the sheet (61-72 px hidden on a phone, iPad and computer; most of it on
/// a phone on its side). Only the sheet's own list scrolls, once per opening.
/// (Once its entrance has ended: scaled, it reached less far, and the sheet could not scroll as far
/// as its foot.)
const TZ_REVEAL_JS: &str = r#"requestAnimationFrame(() => requestAnimationFrame(() => {
  const m = document.querySelector('.settings .tz-menu');
  if (!m || m.__rv) return;
  m.__rv = 1;
  const c = m.closest('.set-content');
  if (!c) return;
  let done = false;
  const go = () => {
    if (done || !m.isConnected) return;
    done = true;
    const p = m.offsetParent;
    if (!p) return;
    const b = c.getBoundingClientRect(), top = p.getBoundingClientRect().top + m.offsetTop;
    const over = top + m.offsetHeight + 12 - b.bottom;
    if (over <= 0) return;
    const calm = matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power');
    c.scrollBy({ top: Math.min(over, Math.max(0, top - b.top - 8)), behavior: calm ? 'auto' : 'smooth' });
  };
  m.addEventListener('animationend', (e) => { if (e.target === m) go(); });
  setTimeout(go, 400);
}));"#;

/// The open tab in the middle of a tab row or column that scrolls (laid-out offsets: the sheet's
/// entrance scales it). At once the first time (the sheet opening on it), gliding after.
const TAB_CENTRE_JS: &str = r#"requestAnimationFrame(() => {
  const n = document.querySelector('.settings .set-tabs'), e = n && n.querySelector('.set-tab.on');
  if (!e) return;
  const c = getComputedStyle(n).flexDirection === 'column';
  const max = c ? n.scrollHeight - n.clientHeight : n.scrollWidth - n.clientWidth;
  const first = !n.__ct;
  n.__ct = 1;
  if (max <= 2) return;
  const to = c ? e.offsetTop - (n.clientHeight - e.offsetHeight) / 2 : e.offsetLeft - (n.clientWidth - e.offsetWidth) / 2;
  const calm = first || matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power');
  n.scrollTo({ [c ? 'top' : 'left']: Math.round(Math.max(0, Math.min(max, to))), behavior: calm ? 'auto' : 'smooth' });
});"#;

/// Round 39 (verifier) — Settings closed while it was still coming in (within about half a second):
/// its entrance went on to the end and the sheet then went in one frame (WebKit and Chromium
/// alike: a running animation keeps the closing fade from starting). It hands over where it is
/// now: held there for a frame (no transition, the entrance stopped), then the closing fade
/// (style.css, Round 39) runs from there.
const LEAVE_JS: &str = r#"(() => {
  const s = document.querySelector('.modal-wrap.set-wrap > .settings');
  if (!s || !s.getAnimations) return;
  const a = s.getAnimations().filter((x) => x.animationName && x.playState === 'running');
  if (!a.length) return;
  const cs = getComputedStyle(s);
  s.style.transition = 'none'; s.style.opacity = cs.opacity; s.style.transform = cs.transform;
  for (const x of a) x.cancel();
  requestAnimationFrame(() => {
    s.style.removeProperty('transition');
    getComputedStyle(s).opacity;
    s.style.removeProperty('opacity'); s.style.removeProperty('transform');
  });
})();"#;

/// `narrow`: Round 37 — shorter words for a phone's row (style.css shows them under 641 px), one
/// per option, or none.
#[component]
fn Seg<T: Clone + PartialEq + 'static>(options: Vec<(T, String)>, value: T, onpick: EventHandler<T>, #[props(default)] narrow: Vec<String>) -> Element {
    let n = options.len();
    let i = options.iter().position(|(v, _)| *v == value).unwrap_or(0);
    rsx! {
        div { class: "segmented small", style: "--n: {n}; --i: {i};",
            div { class: "seg-pill" }
            for (k, (v, label)) in options.into_iter().enumerate() {
                {
                    let active = v == value;
                    let v2 = v.clone();
                    let short = narrow.get(k).filter(|s| **s != label).cloned();
                    rsx! {
                        button {
                            class: if active { "seg active" } else { "seg" },
                            onclick: move |_| onpick.call(v2.clone()),
                            if let Some(s) = short {
                                span { class: "seg-w", "{label}" }
                                span { class: "seg-n", "{s}" }
                            } else {
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn Switch(on: bool, onflip: EventHandler<bool>) -> Element {
    rsx! {
        button {
            class: if on { "switch on" } else { "switch" },
            role: "switch",
            // Round 19 — on or off, for screen readers.
            aria_checked: "{on}",
            onclick: move |_| onflip.call(!on),
            span { class: "knob" }
        }
    }
}

#[component]
pub fn SettingsSheet() -> Element {
    let app = use_app();
    let open = app.ui.read().settings;
    let seq = app.ui.read().settings_seq;
    // Round 39 — closing, the sheet fades out with what is under it coming back (style.css): it
    // stays a moment longer (`leaving`), then goes. It went in one frame before.
    let mut leaving = use_signal(|| false);
    let mut was_open = use_signal(|| open);
    let mut gen = use_signal(|| 0u64);
    if *was_open.peek() != open {
        was_open.set(open);
        let g = *gen.peek() + 1;
        gen.set(g);
        leaving.set(!open);
        if !open {
            document::eval(LEAVE_JS);
            spawn(async move {
                crate::platform::sleep_ms(260).await;
                if *gen.peek() == g {
                    leaving.set(false);
                }
            });
        }
    }
    // Round 37 — back from a sheet opened here (BACK): once nothing is open any more.
    use_effect(move || {
        let ui = app.ui.read();
        let sheet = ui.import || ui.subscribe.is_some() || ui.sync_join.is_some();
        let other = ui.settings || ui.palette || ui.help || ui.print || ui.choice.is_some() || ui.incoming.is_some() || ui.share_cal.is_some();
        drop(ui);
        if sheet || BACK.peek().is_none() {
            return;
        }
        let Some((tab, sid, mark)) = BACK.write().take() else { return };
        if other || back_mark(&app.data.peek()) != mark {
            return;
        }
        app.open_settings_tab(tab);
        document::eval(&format!(
            "(() => {{ let n = 0; const go = () => {{ const c = document.querySelector('.settings .set-content'); \
               const e = c && c.querySelector('[data-sid=\"{sid}\"], [data-back=\"{sid}\"]'); \
               if (!e) {{ if (n++ < 30) setTimeout(go, 40); return; }} \
               const r = e.getBoundingClientRect(), b = c.getBoundingClientRect(); \
               c.scrollTop = Math.max(0, c.scrollTop + r.top - b.top - Math.max(16, (c.clientHeight - r.height) / 2)); }}; \
             setTimeout(go, 0); }})();"
        ));
    });
    rsx! {
        // Round 39 — `set-wrap`: what lies under Settings is blurred more strongly (style.css),
        // and the effects ease away under it (effects.js).
        div {
            class: if open { "modal-wrap set-wrap open" } else { "modal-wrap set-wrap" },
            onclick: move |_| app.with_ui(|u| u.settings = false),
            if open || leaving() { SettingsBody { key: "{seq}" } }
        }
    }
}

#[component]
fn SettingsBody() -> Element {
    let app = use_app();
    let t = app.t();
    // Opened on a specific tab (e.g. "+ calendar" in the sidebar)? Use it once.
    let mut tab = use_signal(|| {
        let i = app.ui.peek().settings_tab;
        Tab::ALL.get(i).copied().unwrap_or(Tab::General)
    });
    use_hook(move || app.with_ui(|u| u.settings_tab = 0));
    // Tabs may send you to another (Customization's "Choose sounds…").
    use_context_provider(|| tab);
    // Search: what is typed, and the result picked with the arrows (⌘F, or just start typing).
    let mut query = use_signal(String::new);
    let mut sel = use_signal(|| 0usize);
    use_hook(|| {
        document::eval(search::KEYS_JS);
    });
    let desktop = cfg!(feature = "desktop");
    let count = use_memo(move || search::search(&query(), app.t(), desktop).len());
    let searching = !query().trim().is_empty();
    let results_title = t.set_results.replace("{q}", query().trim());
    let mut pick = move |n: usize| {
        let hits = search::search(&query.peek(), app.t(), desktop);
        if let Some(h) = hits.get(n) {
            let e = &search::INDEX[h.i];
            query.set(String::new());
            sel.set(0);
            tab.set(e.tab);
            search::reveal(e.id, e.near);
        }
    };
    let cur = tab();
    // On a phone the tabs are a row that scrolls sideways (a short screen: a column that
    // scrolls): the open one comes to the middle of it (only that row moves, never the sheet).
    // Round 37: centred, where it was only brought into view at an edge; at once when the sheet
    // opens on it, gliding after.
    use_effect(move || {
        let _ = tab();
        document::eval(TAB_CENTRE_JS);
    });
    rsx! {
        div { class: "settings glass", onclick: move |e: MouseEvent| e.stop_propagation(),
            nav { class: "set-nav",
                div { class: "set-nav-title", "{t.settings}" }
                search::SearchField { query, sel, count: count(), onpick: move |_| pick(sel()) }
                // Round 37 — the tabs that do not fit show that they scroll: the row's edge
                // fades where more tabs wait, and a small glass chevron there takes it most of a
                // page on (TABS_JS; nothing shows where every tab fits).
                div { class: "set-tabs-box",
                    onmounted: move |_| { document::eval(TABS_JS); },
                    div { class: "set-tabs",
                        for tb in Tab::ALL {
                            if let Some(g) = tb.group(t) {
                                div { key: "gap-{Tab::pos(tb)}", class: "set-tab-gap", span { "{g}" } }
                            }
                            button {
                                key: "{Tab::pos(tb)}",
                                class: if tb == cur && !searching { "set-tab on" } else { "set-tab" },
                                onclick: move |_| {
                                    query.set(String::new());
                                    tab.set(tb);
                                },
                                span { class: "set-tab-ic {tb.tint()}", Icon { i: tb.icon(), size: 14.0 } }
                                span { class: "set-tab-name", "{tb.label(t)}" }
                            }
                        }
                    }
                    // (A hint for the eye and the pointer: the tabs themselves are what the
                    // keyboard and a screen reader reach, and the row follows them.)
                    button { class: "tabs-chev a", tabindex: "-1", aria_hidden: "true", Icon { i: I::ChevronRight, size: 13.0 } }
                    button { class: "tabs-chev b", tabindex: "-1", aria_hidden: "true", Icon { i: I::ChevronRight, size: 13.0 } }
                }
            }
            div { class: "set-main",
                div { class: "set-head",
                    if searching {
                        span { class: "set-head-ic t-grey", Icon { i: I::Search, size: 16.0 } }
                        h2 { class: "set-head-q", "{results_title}" }
                    } else {
                        span { class: "set-head-ic {cur.tint()}", Icon { i: cur.icon(), size: 16.0 } }
                        h2 { "{cur.label(t)}" }
                    }
                    button { class: "icon-btn", aria_label: "{t.close}", onclick: move |_| app.with_ui(|u| u.settings = false), Icon { i: I::Close, size: 16.0 } }
                }
                if searching {
                    div { class: "set-content sr-content", key: "{-1}",
                        search::SearchResults { query: query(), sel, onpick: move |n: usize| pick(n) }
                    }
                } else {
                    SectionNav { key: "nav-{Tab::pos(cur)}" }
                    div { class: "set-content", key: "{Tab::pos(cur)}",
                        match cur {
                            Tab::General => rsx! { GeneralTab {} },
                            Tab::Appearance => rsx! { AppearanceTab {} },
                            Tab::Customize => rsx! { crate::ui::customize::CustomizeTab {} },
                            Tab::Sidebar => rsx! { crate::ui::customize::SidebarTab {} },
                            Tab::Effects => rsx! { crate::ui::effects::EffectsTab {} },
                            Tab::Calendar => rsx! { CalendarTab {} },
                            Tab::Categories => rsx! { CategoriesTab {} },
                            Tab::Notify => rsx! { NotifyTab {} },
                            Tab::Data => rsx! { DataTab {} },
                            Tab::About => rsx! { AboutTab {} },
                        }
                    }
                }
            }
        }
    }
}

/// Round 48 — what is on the open page, as a row of names under its title: a click glides to
/// that part, and the one being read is lit. Taken from the page's own section titles, so it
/// always says what is there (the Effects page changes with the effect). Nothing for a page
/// with fewer than three.
#[component]
fn SectionNav() -> Element {
    let mut names = use_signal(Vec::<String>::new);
    let mut on = use_signal(|| 0usize);
    use_effect(move || {
        spawn(async move {
            let mut ev = document::eval(SECTIONS_JS);
            while let Ok((n, i)) = ev.recv::<(Vec<String>, usize)>().await {
                if *names.peek() != n {
                    names.set(n);
                }
                if *on.peek() != i {
                    on.set(i);
                }
            }
        });
    });
    if names.read().len() < 3 {
        return rsx! {};
    }
    rsx! {
        div { class: "set-secs", role: "navigation",
            for (i, n) in names().into_iter().enumerate() {
                button {
                    key: "{i}",
                    class: if i == on() { "set-sec on" } else { "set-sec" },
                    onclick: move |_| { document::eval(&format!("window.__monoSec && window.__monoSec({i});")); },
                    "{n}"
                }
            }
        }
    }
}

const SECTIONS_JS: &str = r#"
  const box = document.querySelector('.settings .set-content');
  if (!box) return;
  const heads = () => [...box.querySelectorAll('.set-section-title')].filter((h) => h.offsetParent && h.textContent.trim());
  let raf = 0, last = '', pin = -1, pinT = 0;
  const send = () => {
    raf = 0;
    if (!box.isConnected) { mo.disconnect(); return; }
    const hs = heads(), top = box.getBoundingClientRect().top + 60;
    let i = 0;
    hs.forEach((h, k) => { if (h.getBoundingClientRect().top <= top) i = k; });
    // (At the very end the last part may never reach the top.)
    if (hs.length && box.scrollTop > 4 && box.scrollTop + box.clientHeight >= box.scrollHeight - 2) i = hs.length - 1;
    if (pin >= 0) i = Math.min(pin, hs.length - 1);
    const msg = [hs.map((h) => h.textContent.trim()), Math.max(0, i)], key = JSON.stringify(msg);
    if (key === last) return;
    last = key;
    dioxus.send(msg);
    requestAnimationFrame(() => requestAnimationFrame(() => {
      const n = document.querySelector('.set-secs'), b = n && n.querySelector('.on');
      if (b) n.scrollTo({ left: b.offsetLeft - (n.clientWidth - b.offsetWidth) / 2, behavior: 'smooth' });
    }));
  };
  const ask = () => { if (!raf) raf = requestAnimationFrame(send); };
  const mo = new MutationObserver(ask);
  mo.observe(box, { childList: true, subtree: true });
  box.addEventListener('scroll', ask, { passive: true });
  for (const k of ['wheel', 'touchmove']) box.addEventListener(k, () => { pin = -1; }, { passive: true });
  window.__monoSec = (i) => {
    const h = heads()[i];
    if (!h) return;
    pin = i; clearTimeout(pinT); pinT = setTimeout(() => { pin = -1; }, 900);
    const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    box.scrollTo({ top: i ? box.scrollTop + h.getBoundingClientRect().top - box.getBoundingClientRect().top - 14 : 0, behavior: calm ? 'auto' : 'smooth' });
    ask();
  };
  send();
  await new Promise(() => {});
"#;

/// One settings row: a tinted icon, a title with an optional description, the control on the right.
/// `sid` is the row's id for Settings search (see `settings_search::INDEX`).
#[component]
pub(crate) fn SRow(icon: I, tint: &'static str, title: String, desc: Option<String>, #[props(default)] sid: Option<&'static str>, children: Element) -> Element {
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title", "{title}" }
                if let Some(d) = desc { div { class: "srow-desc", "{d}" } }
            }
            div { class: "srow-ctl", {children} }
        }
    }
}

/// "America/New_York" → "New York"
pub fn city_of(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

pub(crate) fn set_settings(app: crate::state::App, f: impl FnOnce(&mut Settings)) {
    crate::state::user_changed();
    let mut data = app.data;
    f(&mut data.write().settings);
}

#[component]
fn GeneralTab() -> Element {
    let app = use_app();
    let t = app.t();
    let s = app.data.read().settings.clone();
    let lang = s.lang;
    // The desktop app's icon with today's date: the menu bar on a Mac, the system tray on Windows.
    let (tray_title, tray_desc) = if cfg!(windows) { (t.tray_item, t.tray_item_desc) } else { (t.menu_bar_item, t.menu_bar_item_desc) };
    // Round 18 — beside the date on a Mac; Windows has only the icon's tip for it.
    let next_title = if cfg!(windows) { t.tray_next } else { t.mb_next };
    rsx! {
        div { class: "set-card",
            SRow { sid: "name", icon: I::People, tint: "t-blue", title: t.your_name.to_string(), desc: Some(t.your_name_ph.to_string()),
                input {
                    class: "set-input",
                    r#type: "text",
                    maxlength: "40",
                    value: "{s.name}",
                    oninput: move |e| { let v = e.value(); set_settings(app, move |s| s.name = v); },
                    onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                }
            }
        }
        div { class: "set-section-title", "{t.language}" }
        div { class: "set-card pad", "data-sid": "language",
            div { class: "lang-grid",
                for l in Lang::ALL {
                    button {
                        class: if l == lang { "lang-opt on" } else { "lang-opt" },
                        onclick: move |_| { let mut d = app.data; crate::i18n::switch_lang(&mut d.write(), l); },
                        span { class: "lang-code", "{l.code().to_uppercase()}" }
                        span { "{locale(l).name}" }
                    }
                }
            }
        }
        div { class: "set-section-title", "{t.region}" }
        div { class: "set-card",
            // Round 37 — a zone or city list just opened here comes into view (TZ_REVEAL_JS).
            onclick: move |_| { document::eval(TZ_REVEAL_JS); },
            SRow { sid: "time_zone", icon: I::Globe, tint: "t-indigo", title: t.time_zone.to_string(), desc: None,
                crate::ui::onboarding::TimeZonePicker {}
            }
            SRow { sid: "week_start", icon: I::Calendar, tint: "t-red", title: t.week_starts.to_string(), desc: None,
                Seg {
                    options: vec![(true, t.monday.to_string()), (false, t.sunday.to_string())],
                    value: s.week_starts_monday,
                    onpick: move |v: bool| set_settings(app, |s| s.week_starts_monday = v),
                }
            }
            SRow { sid: "time_format", icon: I::Clock, tint: "t-blue", title: t.time_format.to_string(), desc: None,
                Seg {
                    options: vec![(true, "24h".to_string()), (false, "12h".to_string())],
                    value: s.use_24h,
                    onpick: move |v: bool| set_settings(app, |s| s.use_24h = v),
                }
            }
            SRow { sid: "second_tz", icon: I::Clock, tint: "t-blue", title: t.secondary_tz.to_string(), desc: Some(t.secondary_tz_desc.to_string()),
                crate::ui::onboarding::TimeZonePicker { second: true }
            }
            SRow { sid: "world_clock", icon: I::Globe, tint: "t-green", title: t.world_clock.to_string(), desc: Some(t.world_clock_desc.to_string()),
                crate::ui::onboarding::TimeZonePicker { add_city: true }
            }
            if !s.world_clock.is_empty() {
                div { class: "srow inset wc-list",
                    for z in s.world_clock.clone() {
                        span { key: "{z}", class: "wc-chip",
                            "{city_of(&z)}"
                            button {
                                class: "wc-x",
                                onclick: move |_| {
                                    // Round 17 — the city drops into a small trash can (src/ui/delete_fx.rs).
                                    crate::ui::delete_fx::trash_row(".wc-chip", None);
                                    let zz = z.clone();
                                    set_settings(app, move |s| s.world_clock.retain(|w| *w != zz));
                                },
                                Icon { i: I::Close, size: 11.0 }
                            }
                        }
                    }
                }
            }
        }
        div { class: "set-section-title", "{t.sec_features}" }
        div { class: "set-card",
            SRow { sid: "tasks", icon: I::Note, tint: "t-orange", title: t.tasks_feature.to_string(), desc: Some(t.tasks_feature_desc.to_string()),
                Switch { on: s.tasks_enabled, onflip: move |v: bool| set_settings(app, |s| s.tasks_enabled = v) }
            }
            SRow { sid: "shortcuts", icon: I::Keyboard, tint: "t-grey", title: t.shortcuts_on.to_string(), desc: Some(t.shortcuts_on_desc.to_string()),
                // Round 17 — the whole list, right here. It opens over Settings: Esc (or a click
                // beside it) comes back to this row.
                button {
                    class: "ghost-btn small keys-all",
                    title: "{t.shortcuts}",
                    onclick: move |_| app.with_ui(|u| u.help = true),
                    Icon { i: I::Keyboard, size: 13.0 }
                    "{t.shortcuts_all}"
                }
                Switch { on: s.shortcuts, onflip: move |v: bool| set_settings(app, |s| s.shortcuts = v) }
            }
            if cfg!(feature = "desktop") {
                // Round 19 — start with the computer, quietly in the background (src/login_item.rs).
                crate::ui::login_row::OpenAtLoginRow {}
                SRow { sid: "menu_bar", icon: I::Calendar, tint: "t-blue", title: tray_title.to_string(), desc: Some(tray_desc.to_string()),
                    Switch { on: s.menu_bar, onflip: move |v: bool| set_settings(app, |s| s.menu_bar = v) }
                }
                // Round 18 — the next event beside the date (src/tray.rs): off, within an hour,
                // within 12 hours.
                if s.menu_bar {
                    SRow { sid: "menu_bar_next", icon: I::Clock, tint: "t-orange", title: next_title.to_string(), desc: Some(t.mb_next_desc.to_string()),
                        Seg {
                            options: vec![(0u8, t.off.to_string()), (1u8, fmt_duration(lang, 60)), (12u8, fmt_duration(lang, 12 * 60))],
                            value: s.menu_bar_next,
                            onpick: move |v: u8| set_settings(app, move |s| s.menu_bar_next = v),
                        }
                    }
                }
                // Round 18 — quick add from anywhere (src/quick_add.rs): on / off, and its shortcut.
                SRow { sid: "quick_add", icon: I::Bolt, tint: "t-purple", title: t.qa_title.to_string(), desc: Some(t.qa_desc.to_string()),
                    Switch { on: s.quick_add, onflip: move |v: bool| set_settings(app, move |s| s.quick_add = v) }
                }
                if s.quick_add {
                    div { class: "srow inset qa-keys",
                        span { class: "qa-keys-label", "{t.qa_shortcut}" }
                        Seg {
                            options: crate::quick_add::CHORDS.iter().map(|c| (c.to_string(), crate::quick_add::chord_label(lang, c))).collect::<Vec<_>>(),
                            value: crate::quick_add::chord_or_default(&s.quick_add_key).to_string(),
                            onpick: move |v: String| set_settings(app, move |s| s.quick_add_key = if v == crate::quick_add::DEFAULT_CHORD { String::new() } else { v }),
                        }
                    }
                    if crate::quick_add::taken() {
                        div { class: "srow inset qa-taken", Icon { i: I::Info, size: 13.0 } span { "{t.qa_taken}" } }
                    }
                }
            }
            // Round 17 — macOS: Mono's windows stay out of Mission Control (desktop.rs, at once).
            if cfg!(all(feature = "desktop", target_os = "macos")) {
                SRow { sid: "hide_mc", icon: I::EyeOff, tint: "t-indigo", title: t.hide_mc.to_string(), desc: Some(t.hide_mc_desc.to_string()),
                    Switch { on: s.hide_in_mission_control, onflip: move |v: bool| set_settings(app, |s| s.hide_in_mission_control = v) }
                }
            }
            // Round 18 — macOS: the trackpad ticks on a slider's magnets (src/ui/magnet.rs).
            if cfg!(all(feature = "desktop", target_os = "macos")) {
                SRow { sid: "haptics", icon: I::Ripple, tint: "t-teal", title: t.haptics.to_string(), desc: Some(t.haptics_desc.to_string()),
                    Switch { on: s.haptics, onflip: move |v: bool| set_settings(app, |s| s.haptics = v) }
                }
            }
        }
    }
}

/// Reminders & sounds: notifications, the default reminder, the morning summary, then every
/// sound (packs, volume, each one).
#[component]
fn NotifyTab() -> Element {
    let app = use_app();
    let t = app.t();
    let s = app.data.read().settings.clone();
    let lang = s.lang;
    let summary_at = chrono::NaiveTime::from_hms_opt((s.summary_at / 60 % 24) as u32, (s.summary_at % 60) as u32, 0).unwrap_or_default();
    let mut blocked = use_signal(|| false);
    // "default" = not asked yet, "granted", "denied", or "none" (no Notification API, e.g. the
    // desktop webview); empty until the page has answered.
    let mut perm = use_signal(String::new);
    use_hook(move || {
        spawn(async move {
            if let Ok(p) = document::eval("return window.Notification ? Notification.permission : 'none';").join::<String>().await {
                blocked.set(p == "denied");
                perm.set(p);
            }
        });
    });
    // The Mac app schedules notifications with macOS, which keeps Mono's own permission
    // (its web view has no Notification API).
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    let (os_denied, os_ask, os_scheduled) = {
        use crate::mac_notify::Auth;
        let a = crate::mac_notify::auth();
        (a == Auth::Denied, a == Auth::NotAsked, a == Auth::Allowed)
    };
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let (os_denied, os_ask, os_scheduled) = (false, false, false);
    // Round 45 — allowed is not enough: macOS may show them only in Notification Center, hold
    // them for a scheduled summary, or show them nowhere (System Settings → Notifications → Mono).
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    let os_quiet = {
        use crate::mac_notify::Shown;
        match crate::mac_notify::shown() {
            Shown::CenterOnly => Some(t.notifications_quiet_mac),
            Shown::Summary => Some(t.notifications_summary_mac),
            Shown::Nowhere => Some(t.notifications_hidden_mac),
            Shown::PopUp | Shown::Unknown => None,
        }
    };
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let os_quiet: Option<&'static str> = None;
    // Round 45 — the test notification's note (on the Mac, as macOS answered).
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let mut test_sent = use_signal(|| false);
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    let test_note = {
        use crate::mac_notify::TestNote;
        match crate::mac_notify::test_note() {
            TestNote::Idle | TestNote::Sending => None,
            TestNote::Sent => Some(t.notif_test_sent.to_string()),
            TestNote::NotAllowed => Some(t.notif_test_denied.to_string()),
            TestNote::Failed(e) if e.is_empty() => Some(t.notif_test_failed.to_string()),
            TestNote::Failed(e) => Some(format!("{}: {e}", t.notif_test_failed)),
        }
    };
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let test_note = test_sent().then(|| t.notif_test_sent.to_string());
    let notif_desc = if blocked() {
        t.notifications_blocked
    } else if os_denied {
        t.notifications_denied_mac
    } else if let (true, Some(q)) = (os_scheduled, os_quiet) {
        q
    } else if os_scheduled {
        t.notifications_desc_mac
    } else if cfg!(all(feature = "desktop", windows)) {
        // Windows: Mono itself shows them, so only while it runs (window or tray).
        t.notifications_desc_win
    } else {
        t.notifications_desc
    };
    // The morning summary's notification can't be shown here (notifications off, or not
    // allowed by the browser / macOS): say that the card brings it instead.
    let web_quiet = cfg!(target_arch = "wasm32") && matches!(perm().as_str(), "default" | "denied" | "none");
    let summary_quiet = !s.notifications || os_denied || web_quiet;
    rsx! {
        div { class: "set-section-title", "{t.notifications}" }
        div { class: "set-card",
            SRow { sid: "notifications", icon: I::Bell, tint: "t-red", title: t.notifications.to_string(), desc: Some(notif_desc.to_string()),
                Switch {
                    on: s.notifications,
                    onflip: move |v: bool| {
                        set_settings(app, |s| s.notifications = v);
                        if v {
                            // The Mac app: macOS's own prompt, if it was never answered.
                            #[cfg(all(feature = "desktop", target_os = "macos"))]
                            crate::mac_notify::sync(app, true);
                            // Ask the browser for permission (no-op where unsupported).
                            spawn(async move {
                                let r = document::eval(
                                    "if(!window.Notification){return 'none'}; if(Notification.permission==='default'){return await Notification.requestPermission()}; return Notification.permission;",
                                )
                                .join::<String>()
                                .await
                                .unwrap_or_default();
                                blocked.set(r == "denied");
                                perm.set(r);
                            });
                        }
                    },
                }
            }
            if s.notifications && (perm() == "default" || os_ask) {
                div { class: "srow inset",
                    button {
                        class: "ghost-btn",
                        onclick: move |_| {
                            if os_ask {
                                #[cfg(all(feature = "desktop", target_os = "macos"))]
                                crate::mac_notify::sync(app, true);
                                return;
                            }
                            spawn(async move {
                                let r = document::eval("return window.Notification ? await Notification.requestPermission() : 'none';")
                                    .join::<String>()
                                    .await
                                    .unwrap_or_default();
                                blocked.set(r == "denied");
                                perm.set(r);
                            });
                        },
                        Icon { i: I::Bell, size: 15.0 }
                        "{t.allow_notifications}"
                    }
                }
            }
            if s.notifications && (os_denied || (os_scheduled && os_quiet.is_some())) {
                div { class: "srow inset",
                    button {
                        class: "ghost-btn",
                        onclick: move |_| {
                            #[cfg(all(feature = "desktop", target_os = "macos"))]
                            crate::mac_notify::open_system_settings();
                        },
                        Icon { i: I::Gear, size: 15.0 }
                        "{t.open_system_settings}"
                    }
                }
            }
            // Round 45 — see how a reminder arrives (a banner, its sound), right now.
            // (In a browser only once it may: before, nothing would come.)
            if s.notifications && !blocked() && !os_denied && (!cfg!(target_arch = "wasm32") || perm() == "granted") {
                SRow { sid: "notif_test", icon: I::Send, tint: "t-blue", title: t.notif_test.to_string(), desc: Some(test_note.clone().unwrap_or_else(|| t.notif_test_desc.to_string())),
                    button {
                        class: "ghost-btn small",
                        aria_label: "{t.notif_test}",
                        onclick: move |_| {
                            #[cfg(all(feature = "desktop", target_os = "macos"))]
                            crate::mac_notify::send_test(app);
                            #[cfg(not(all(feature = "desktop", target_os = "macos")))]
                            {
                                crate::platform::notify(t.notif_test_title, t.notif_test_body);
                                test_sent.set(true);
                            }
                        },
                        Icon { i: I::Send, size: 13.0 }
                        "{t.notif_test_btn}"
                    }
                }
            }
            SRow { sid: "default_reminder", icon: I::Clock, tint: "t-grey", title: t.default_reminder.to_string(), desc: None,
                div { class: "select-wrap",
                    select {
                        onchange: move |e| {
                            let idx: usize = e.value().parse().unwrap_or(0);
                            let r = REMINDERS.get(idx).copied().flatten();
                            let mut data = app.data;
                            let mut d = data.write();
                            d.settings.default_reminder = r;
                            // Subscribed calendars set to "As in General" follow at once.
                            let inherit: Vec<crate::model::Id> = d.calendars.iter().filter(|c| c.is_subscribed() && c.reminder == crate::model::CalReminder::Inherit).map(|c| c.id).collect();
                            for id in inherit {
                                crate::subscribe::apply_reminders(&mut d, id);
                            }
                        },
                        for (i, r) in REMINDERS.iter().enumerate() {
                            option { value: "{i}", selected: *r == s.default_reminder, "{reminder_label(lang, *r)}" }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            SRow { sid: "summary", icon: I::Sun, tint: "t-orange", title: t.morning_summary.to_string(), desc: Some(t.morning_summary_desc.to_string()),
                Switch { on: s.morning_summary, onflip: move |v: bool| set_settings(app, |s| s.morning_summary = v) }
            }
            if s.morning_summary {
                div { class: "srow inset",
                    // Written on Mono's clock (a native time field follows the system's language).
                    crate::ui::datetime::TimeField {
                        class: "time-input",
                        value: summary_at,
                        on_commit: move |at: chrono::NaiveTime| {
                            use chrono::Timelike;
                            let (h, m) = (at.hour() as u16, at.minute() as u16);
                            let now = *app.now.peek();
                            let now_min = (now.hour() * 60 + now.minute()) as u16;
                            set_settings(app, |s| {
                                s.summary_at = h * 60 + m;
                                // A time still ahead today may send today's summary —
                                // but never a second one.
                                if s.summary_at > now_min && s.summary_sent == Some(now.date()) {
                                    s.summary_sent = None;
                                }
                            });
                        },
                    }
                    if summary_quiet {
                        span { class: "srow-desc summary-quiet", "{t.summary_no_notif}" }
                    }
                }
            }
        }
        crate::ui::customize::SoundSection {}
    }
}

#[component]
fn AppearanceTab() -> Element {
    let app = use_app();
    let t = app.t();
    let (theme, day_night) = {
        let d = app.data.read();
        (d.settings.theme, d.settings.day_night)
    };
    // (None: "Day and night", Round 48.)
    let cards = [
        (Some(Theme::Light), t.theme_light, "light"),
        (Some(Theme::Dark), t.theme_dark, "dark"),
        (Some(Theme::System), t.theme_system, "system"),
        (None, t.theme_day_night, "daynight"),
    ];
    let hint = if day_night { t.theme_day_night_hint } else { t.theme_auto_hint };
    rsx! {
        div { class: "set-section-title", "{t.theme}" }
        div { class: "set-card pad", "data-sid": "theme",
            div { class: "theme-cards four",
                for (th, label, cls) in cards {
                    button {
                        class: if th.map_or(day_night, |th| !day_night && th == theme) { "theme-card on" } else { "theme-card" },
                        onclick: move |e: MouseEvent| {
                            let p = e.client_coordinates();
                            match th {
                                Some(th) => app.set_theme(th, Some((p.x, p.y))),
                                None => app.set_day_night(Some((p.x, p.y))),
                            }
                        },
                        // Auto: the light window with its dark twin across the diagonal; Day and
                        // night: day passing into night, in Mono's blue and violet.
                        div { class: "theme-prev {cls}",
                            if cls == "system" {
                                ThemeMini { cls: "light" }
                                ThemeMini { cls: "dark" }
                                span { class: "tp-seam" }
                            } else if cls == "daynight" {
                                ThemeMini { cls: "light" }
                                ThemeMini { cls: "dark" }
                                span { class: "tp-sun", Icon { i: I::Sun, size: 15.0 } }
                                span { class: "tp-moon", Icon { i: I::Moon, size: 15.0 } }
                            } else {
                                ThemeMini { cls }
                            }
                        }
                        span { class: "theme-name", "{label}" }
                    }
                }
            }
            div { class: "theme-hint", "{hint}" }
        }
        // Round 45.
        super::app_icon::AppIconSection {}
        TextSizeCard {}
        super::palette_editor::PaletteSection {}
        div { class: "set-section-title", "{t.sec_motion}" }
        div { class: "set-card",
            // Mono opens out of a soft blur (see #launch in style.css).
            SRow { sid: "launch_anim", icon: I::Sparkle, tint: "t-purple", title: t.launch_anim.to_string(), desc: Some(t.launch_anim_desc.to_string()),
                Switch { on: app.data.read().settings.launch_anim, onflip: move |v: bool| set_settings(app, |s| s.launch_anim = v) }
            }
            SRow { sid: "battery", icon: I::Bolt, tint: "t-green", title: t.battery_saver.to_string(), desc: Some(t.battery_saver_desc.to_string()),
                Switch { on: app.data.read().settings.battery_saver, onflip: move |v: bool| set_settings(app, |s| s.battery_saver = v) }
            }
        }
    }
}

/// The little window on a theme card.
#[component]
pub(crate) fn ThemeMini(cls: &'static str) -> Element {
    rsx! {
        div { class: "tp-layer {cls}",
            div { class: "tp-side" }
            div { class: "tp-main",
                div { class: "tp-bar" }
                div { class: "tp-ev a" }
                div { class: "tp-ev b" }
                div { class: "tp-ev c" }
            }
        }
    }
}

/// Settings → Appearance → Text size: six steps, a live preview (the whole sheet follows).
#[component]
fn TextSizeCard() -> Element {
    let app = use_app();
    let t = app.t();
    let size = app.data.read().settings.text_size;
    let pct = |n: u16| t.pct.replace("{n}", &n.to_string());
    let options: Vec<(u16, String)> = crate::model::TEXT_SIZES.iter().map(|n| (*n, pct(*n))).collect();
    let keys_hint = if cfg!(feature = "desktop") {
        use crate::ui::keys::keys;
        t.text_size_keys.replace("{bigger}", &keys("⌘+")).replace("{smaller}", &keys("⌘−")).replace("{reset}", &keys("⌘0"))
    } else {
        String::new()
    };
    let now = pct(size);
    rsx! {
        div { class: "set-section-title", "{t.text_size}" }
        div { class: "set-card pad ts-card", "data-sid": "text_size",
            div { class: "ts-preview",
                span { class: "ts-aa", "Aa" }
                div { class: "ts-lines",
                    span { class: "ts-sample", "{t.text_size_sample}" }
                    span { class: "ts-now", "{now}" }
                }
            }
            div { class: "ts-row",
                button { class: "ts-a small", title: "{t.text_smaller}", onclick: move |_| app.set_text_size(app.data.peek().settings.text_size_step(-1)), "A" }
                Seg { options, value: size, onpick: move |n: u16| app.set_text_size(n) }
                button { class: "ts-a big", title: "{t.text_bigger}", onclick: move |_| app.set_text_size(app.data.peek().settings.text_size_step(1)), "A" }
            }
            if !keys_hint.is_empty() {
                div { class: "ts-keys", "{keys_hint}" }
            }
        }
    }
}

#[component]
fn CalendarTab() -> Element {
    let app = use_app();
    let t = app.t();
    let s = app.data.read().settings.clone();
    let lang = s.lang;
    // Holidays: "Automatic · Belgium", "Off", then every country by its name.
    let holiday_auto = match crate::holiday_cal::system_country() {
        Some(c) => format!("{} · {}", t.automatic, crate::holidays::country_name(c, lang.code())),
        None => t.automatic.to_string(),
    };
    let mut countries: Vec<(&'static str, &'static str)> =
        crate::holidays::COUNTRIES.iter().map(|c| (*c, crate::holidays::country_name(c, lang.code()))).collect();
    countries.sort_by_key(|c| (collate(c.1), c.1));
    rsx! {
        div { class: "set-section-title", "{t.view_options}" }
        div { class: "set-card",
            SRow { sid: "weekends", icon: I::Calendar, tint: "t-orange", title: t.show_weekends.to_string(), desc: Some(t.show_weekends_desc.to_string()),
                Switch { on: s.show_weekends, onflip: move |v: bool| set_settings(app, |s| s.show_weekends = v) }
            }
            SRow { sid: "week_numbers", icon: I::Note, tint: "t-grey", title: t.week_numbers.to_string(), desc: None,
                Switch { on: s.show_week_numbers, onflip: move |v: bool| set_settings(app, |s| s.show_week_numbers = v) }
            }
            SRow { sid: "dim_past", icon: I::Moon, tint: "t-grey", title: t.dim_past.to_string(), desc: None,
                Switch { on: s.dim_past, onflip: move |v: bool| set_settings(app, |s| s.dim_past = v) }
            }
            SRow { sid: "multi_day", icon: I::Sidebar, tint: "t-indigo", title: t.multi_day.to_string(), desc: None,
                Seg {
                    options: (2u8..=7).map(|n| (n, n.to_string())).collect::<Vec<_>>(),
                    value: s.days_count,
                    onpick: move |v: u8| set_settings(app, |s| s.days_count = v),
                }
            }
            SRow { sid: "work_hours", icon: I::Briefcase, tint: "t-green", title: t.working_hours.to_string(), desc: Some(t.working_hours_desc.to_string()),
                div { class: "hours-pick",
                    div { class: "select-wrap",
                        select {
                            onchange: move |e| { let v: u8 = e.value().parse().unwrap_or(7); set_settings(app, move |s| { s.work_hours.0 = v; if s.work_hours.1 <= v { s.work_hours.1 = (v + 1).min(24); } }); },
                            for h in 0..24u8 { option { value: "{h}", selected: h == s.work_hours.0, "{crate::i18n::fmt_hour(h as u32, s.use_24h)}" } }
                        }
                        Icon { i: I::ChevronDown, size: 12.0 }
                    }
                    span { "–" }
                    div { class: "select-wrap",
                        select {
                            onchange: move |e| { let v: u8 = e.value().parse().unwrap_or(21); set_settings(app, move |s| { s.work_hours.1 = v; if s.work_hours.0 >= v { s.work_hours.0 = v.saturating_sub(1); } }); },
                            for h in 1..=24u8 { option { value: "{h}", selected: h == s.work_hours.1, "{crate::i18n::fmt_hour((h % 24) as u32, s.use_24h)}" } }
                        }
                        Icon { i: I::ChevronDown, size: 12.0 }
                    }
                }
            }
        }
        div { class: "set-section-title", "{t.sec_on_calendar}" }
        div { class: "set-card",
            SRow { sid: "holidays", icon: I::Flag, tint: "t-red", title: t.holidays.to_string(), desc: Some(t.holidays_desc.to_string()),
                div { class: "select-wrap",
                    select {
                        onchange: move |e| {
                            let v = e.value();
                            let pref = match v.as_str() {
                                "auto" => crate::model::HolidayPref::Auto,
                                "off" => crate::model::HolidayPref::Off,
                                c => crate::model::HolidayPref::Country(c.to_string()),
                            };
                            set_settings(app, |s| s.holidays = pref);
                        },
                        option { value: "auto", selected: s.holidays == crate::model::HolidayPref::Auto, "{holiday_auto}" }
                        option { value: "off", selected: s.holidays == crate::model::HolidayPref::Off, "{t.off}" }
                        for (code, name) in countries.clone() {
                            option { key: "{code}", value: "{code}", selected: s.holidays == crate::model::HolidayPref::Country(code.to_string()), "{name}" }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            SRow { sid: "moon", icon: I::Moon, tint: "t-indigo", title: t.moon_phases.to_string(), desc: Some(t.moon_phases_desc.to_string()),
                Switch { on: s.moon_phases, onflip: move |v: bool| set_settings(app, |s| s.moon_phases = v) }
            }
        }
        div { class: "set-section-title", "{t.sec_new_events}" }
        div { class: "set-card",
            SRow { sid: "default_len", icon: I::Plus, tint: "t-green", title: t.default_len.to_string(), desc: None,
                Seg {
                    options: [15u32, 30, 45, 60, 90].iter().map(|m| (*m, fmt_duration(lang, *m as i64))).collect::<Vec<_>>(),
                    // Round 37 — "1 h 30 min" ("1 Std. 30 Min.") took two lines in a phone's fifth
                    // of the row: "1½ h" there.
                    narrow: [15u32, 30, 45, 60, 90].iter().map(|m| if *m == 90 { format!("1½ {}", t.hr) } else { fmt_duration(lang, *m as i64) }).collect::<Vec<_>>(),
                    value: s.default_minutes,
                    onpick: move |v: u32| set_settings(app, |s| s.default_minutes = v),
                }
            }
        }
        // Round 15 — event templates (src/ui/templates_ui.rs).
        crate::ui::templates_ui::TemplatesSection {}
    }
}

#[component]
fn CategoriesTab() -> Element {
    let app = use_app();
    let t = app.t();
    let (lang, hidden, cals) = {
        let d = app.data.read();
        // "My calendars" first, then the ones shared with you.
        let mut cals = d.calendars.clone();
        cals.sort_by_key(|c| c.other);
        (d.settings.lang, d.settings.hidden_calendars.clone(), cals)
    };
    let first_other = cals.iter().position(|c| c.other);
    // The "keep at least one calendar" rule counts your own calendars only (not ones shared
    // with you, not the holidays).
    let only_one = cals.iter().filter(|c| !c.read_only && !crate::holiday_cal::is_holidays(c)).count() <= 1;
    // Which row is expanded (colour / icon / delete). A just-created calendar opens itself.
    let mut open = use_signal(|| app.ui.peek().new_cal.or(app.ui.peek().cal_open));
    // (A row opened from elsewhere — "Calendar settings" in a calendar's ⋯ menu — is also
    // scrolled into view: further down the list it would open off screen.)
    let (fresh, reveal) = use_hook(move || {
        let (f, o) = (app.ui.peek().new_cal, app.ui.peek().cal_open);
        app.with_ui(|u| {
            u.new_cal = None;
            u.cal_open = None;
        });
        (f, o.or(f))
    });
    rsx! {
        div { class: "set-desc", "{t.categories_desc}" }
        div { class: "set-section-title", "{t.my_calendars}" }
        div { class: "cal-edit", "data-sid": "calendars",
            for (i, c) in cals.into_iter().enumerate() {
                // Round 19 — keyed at the item's root (the header and the row are one item):
                // a deleted calendar's row is the one that leaves, the rows after it stay
                // (unkeyed, every row from it on was replaced, and the can's room went in after
                // the next one).
                Fragment { key: "{c.id}",
                if Some(i) == first_other {
                    div { key: "other-head-{i}", class: "set-section-title", "{t.other_calendars}" }
                }
                {
                    let id = c.id;
                    let off = hidden.contains(&id);
                    let is_open = open() == Some(id);
                    let cls = c.class();
                    let count = app.data.peek().events.iter().filter(|e| e.calendar == id).count();
                    let placeholder = c.kind.map(|k| category_default_name(lang, k).to_string()).unwrap_or_else(|| t.calendar_name_ph.to_string());
                    rsx! {
                        div { key: "{id}", class: if off { "cal-row hidden" } else { "cal-row" },
                            onmounted: move |e: MountedEvent| {
                                if reveal == Some(id) {
                                    spawn(async move {
                                        // After the sheet has laid out (its details are open by now).
                                        crate::platform::sleep_ms(60).await;
                                        use dioxus::html::{ScrollBehavior, ScrollLogicalPosition, ScrollToOptions};
                                        let to = ScrollToOptions { behavior: ScrollBehavior::Smooth, vertical: ScrollLogicalPosition::Center, horizontal: ScrollLogicalPosition::Nearest };
                                        let _ = e.data().scroll_to_with_options(to).await;
                                    });
                                }
                            },
                            div { class: "cal-row-main",
                                button {
                                    class: "swatch big {cls}",
                                    title: "{t.color} · {t.icon}",
                                    onclick: move |_| open.set(if is_open { None } else { Some(id) }),
                                    Icon { i: cal_icon(c.icon), size: 14.0 }
                                }
                                input {
                                    r#type: "text",
                                    placeholder: "{placeholder}",
                                    value: "{c.name}",
                                    // A just-created calendar: put the cursor in its name.
                                    onmounted: move |e| {
                                        if fresh == Some(id) {
                                            spawn(async move { let _ = e.data().set_focus(true).await; });
                                        }
                                    },
                                    // Saved as you type (closing Settings never loses a name).
                                    oninput: move |e| {
                                        let v = e.value();
                                        let mut data = app.data;
                                        let mut w = data.write(); if let Some(c) = w.calendar_mut(id) { c.name = v; }
                                    },
                                    onchange: move |e| {
                                        let v = e.value().trim().to_string();
                                        let mut data = app.data;
                                        let mut w = data.write(); if let Some(c) = w.calendar_mut(id) { c.name = v; }
                                    },
                                    onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                                }
                                button {
                                    class: "icon-btn sm",
                                    onclick: move |_| app.toggle_calendar(id),
                                    Icon { i: if off { I::EyeOff } else { I::Eye }, size: 15.0 }
                                }
                                button {
                                    class: if is_open { "icon-btn sm chev open" } else { "icon-btn sm chev" },
                                    onclick: move |_| open.set(if is_open { None } else { Some(id) }),
                                    Icon { i: I::ChevronDown, size: 15.0 }
                                }
                            }
                            if is_open {
                                CalendarDetails { id, color: c.color, icon: c.icon, count, only_one: only_one && !c.read_only, description: c.description.clone(), reminder: c.reminder, read_only: c.read_only, holidays: crate::holiday_cal::is_holidays(&c), feed: c.subscription.clone() }
                            }
                        }
                    }
                }
                }
            }
        }
        // (`data-back`: where Settings comes back to from Import, BACK; not a search row.)
        div { class: "data-btns cal-actions", "data-back": "cal_actions",
            button {
                class: "primary-btn",
                onclick: move |_| {
                    let id = app.add_calendar(String::new(), crate::model::CalIcon::Star);
                    open.set(Some(id));
                },
                Icon { i: I::Plus, size: 15.0 }
                "{t.new_calendar}"
            }
            button {
                class: "ghost-btn",
                onclick: move |_| {
                    leave_for_sheet(app, Tab::Categories, "cal_actions");
                    app.open_import_as(Some(ImportMode::Calendar), vec![]);
                },
                Icon { i: I::Upload, size: 15.0 }
                "{t.import_cal}…"
            }
        }
    }
}

/// Colour, icon and delete for one calendar.
#[component]
#[allow(clippy::too_many_arguments)]
fn CalendarDetails(
    id: crate::model::Id,
    color: u8,
    icon: crate::model::CalIcon,
    count: usize,
    only_one: bool,
    /// The public holidays calendar: made by Mono, so not editable or exportable.
    #[props(default)]
    holidays: bool,
    description: String,
    reminder: crate::model::CalReminder,
    read_only: bool,
    /// Subscribed by link: where it comes from and how its last refresh went.
    #[props(default)]
    feed: Option<crate::model::Subscription>,
) -> Element {
    let app = use_app();
    let t = app.t();
    let mut armed = use_signal(|| false);
    let subscribed = feed.is_some();
    let confirm = if subscribed { t.tap(t.sub_unsubscribe_confirm, t.sub_unsubscribe_confirm_tap) } else { t.tap(t.delete_cal_confirm, t.delete_cal_confirm_tap) }.replace("{n}", &count.to_string());
    let lang = app.lang();
    // Reminder choices: "as in General", then the usual list.
    let rem_value = match reminder {
        crate::model::CalReminder::Inherit => "inherit".to_string(),
        crate::model::CalReminder::Off => "off".to_string(),
        crate::model::CalReminder::Before(m) => m.to_string(),
    };
    rsx! {
        div { class: "cal-details",
            if let Some(f) = feed {
                FeedBox { id, feed: f }
            } else if read_only && !holidays {
                div { class: "cal-ro-note",
                    Icon { i: I::Eye, size: 14.0 }
                    span { "{t.read_only_hint}" }
                    button {
                        class: "ghost-btn small",
                        onclick: move |_| app.commit(|d| if let Some(c) = d.calendar_mut(id) { c.read_only = false; }),
                        "{t.make_editable}"
                    }
                }
            }
            textarea {
                class: "cal-desc",
                rows: "2",
                placeholder: "{t.description_ph}",
                value: "{description}",
                oninput: move |e| {
                    let v = e.value();
                    let mut data = app.data;
                    let mut w = data.write();
                    if let Some(c) = w.calendar_mut(id) { c.description = v; }
                },
                onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
            }
            div { class: "cal-detail-row",
                span { class: "cal-detail-label", Icon { i: I::Bell, size: 14.0 } "{t.cal_reminder}" }
                div { class: "select-wrap",
                    select {
                        onchange: move |e| {
                            let v = e.value();
                            let r = match v.as_str() {
                                "inherit" => crate::model::CalReminder::Inherit,
                                "off" => crate::model::CalReminder::Off,
                                m => m.parse().map(crate::model::CalReminder::Before).unwrap_or_default(),
                            };
                            app.commit(|d| {
                                if let Some(c) = d.calendar_mut(id) { c.reminder = r; }
                                // A subscribed calendar's events take its reminder at once.
                                crate::subscribe::apply_reminders(d, id);
                            });
                        },
                        option { value: "inherit", selected: rem_value == "inherit", "{t.use_general}" }
                        for r in REMINDERS.iter() {
                            {
                                let v = r.map(|m| m.to_string()).unwrap_or_else(|| "off".to_string());
                                let sel = v == rem_value;
                                rsx! { option { value: "{v}", selected: sel, "{reminder_label(lang, *r)}" } }
                            }
                        }
                    }
                    Icon { i: I::ChevronDown, size: 12.0 }
                }
            }
            div { class: "cal-detail-label", Icon { i: I::Palette, size: 14.0 } "{t.colour_and_icon}" }
            div { class: "cal-colors",
                for slot in 0..crate::model::CAL_COLORS {
                    button {
                        class: if slot == color { "cal-color on cc-{slot}" } else { "cal-color cc-{slot}" },
                        title: "{t.color}",
                        onclick: move |_| app.commit(|d| if let Some(c) = d.calendar_mut(id) { c.color = slot; }),
                    }
                }
            }
            div { class: "cal-icons",
                for ic in crate::model::CalIcon::ALL {
                    button {
                        class: if ic == icon { "cal-icon on cc-{color}" } else { "cal-icon" },
                        title: "{t.icon}",
                        onclick: move |_| app.commit(|d| if let Some(c) = d.calendar_mut(id) { c.icon = ic; }),
                        Icon { i: cal_icon(ic), size: 15.0 }
                    }
                }
            }
            div { class: "cal-detail-btns",
            button {
                class: "primary-btn",
                onclick: move |_| app.with_ui(|u| u.share_cal = Some(id)),
                Icon { i: I::Upload, size: 15.0 }
                "{t.share}…"
            }
            button {
                class: "ghost-btn",
                onclick: move |_| { app.with_ui(|u| u.settings = false); app.set_focus(Some(id)); },
                Icon { i: I::Target, size: 15.0 }
                "{t.focus_on}"
            }
            if !holidays {
            button {
                class: "ghost-btn",
                onclick: move |_| {
                    // Export just this calendar.
                    let (ics, name) = {
                        let d = app.data.peek();
                        let mut only = (*d).clone();
                        only.events.retain(|e| e.calendar == id);
                        let name = crate::i18n::cal_name(d.settings.lang, &d, id);
                        // Name the calendar inside the file, so importing it elsewhere keeps the name.
                        let ics = crate::ics::export_ics(&only).replacen(
                            "METHOD:PUBLISH\r\n",
                            &format!("METHOD:PUBLISH\r\nX-WR-CALNAME:{}\r\n", name.replace(['\r', '\n'], " ")),
                            1,
                        );
                        (ics, name)
                    };
                    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
                    let file = format!("{}.ics", if safe.trim().is_empty() { "calendar".to_string() } else { safe.trim().to_string() });
                    app.save_file(&file, "text/calendar", &ics);
                },
                Icon { i: I::Download, size: 15.0 }
                "{t.export_ics}"
            }
            }
            if !only_one {
                button {
                    class: if armed() { "ghost-btn danger armed" } else { "ghost-btn danger" },
                    onclick: move |_| {
                        if armed() {
                            let name = crate::i18n::cal_name(app.lang(), &app.data.peek(), id);
                            // Round 17 — the calendar's row drops into a small trash can.
                            crate::ui::delete_fx::trash_row(".cal-row", Some(".cal-row-main"));
                            app.delete_calendar(id);
                            let msg = if subscribed { app.t().sub_unsubscribed.replace("{name}", &name) } else { app.t().deleted.to_string() };
                            // Removing the holidays switches them off — not an undo step.
                            app.notify(msg, !holidays);
                        } else {
                            armed.set(true);
                        }
                    },
                    Icon { i: I::Trash, size: 15.0 }
                    if armed() { "{confirm}" } else if subscribed { "{t.sub_unsubscribe}" } else { "{t.delete_cal}" }
                }
            }
            }
        }
    }
}

/// A subscribed calendar's link, how its last refresh went, and "Refresh now".
#[component]
fn FeedBox(id: crate::model::Id, feed: crate::model::Subscription) -> Element {
    let app = use_app();
    let t = app.t();
    let busy = app.ui.read().feeds_busy.contains(&id);
    // Re-read with the clock, so "5 min ago" moves on while the sheet is open.
    let _ = app.now.read();
    let (updated, error) = crate::subscribe::status(app.lang(), &feed, crate::subscribe::utc_now());
    let url = feed.url.clone();
    rsx! {
        div { class: "cal-feed",
            div { class: "cal-detail-label", Icon { i: I::Link, size: 14.0 } "{t.sub_link}" }
            div { class: "share-link",
                input {
                    r#type: "text",
                    readonly: true,
                    value: "{feed.url}",
                    onfocus: move |_| { document::eval("document.activeElement && document.activeElement.select && document.activeElement.select();"); },
                }
                button {
                    class: "ghost-btn",
                    title: "{t.copy_link}",
                    onclick: move |_| {
                        crate::ui::share_sheet::copy_text(&url);
                        let msg = app.t().link_copied;
                        app.notify(msg, false);
                    },
                    Icon { i: I::Copy, size: 15.0 }
                }
            }
            div { class: "cal-feed-status",
                div { class: "cal-feed-text",
                    span { class: "cal-feed-updated", "{updated}" }
                    if let Some(e) = error { span { class: "cal-feed-error", Icon { i: I::Info, size: 13.0 } "{e}" } }
                    span { class: "cal-feed-note", "{t.sub_ro_hint}" }
                }
                button {
                    class: if busy { "ghost-btn small busy" } else { "ghost-btn small" },
                    disabled: busy,
                    onclick: move |_| crate::subscribe::refresh(app, id, crate::subscribe::Report::All),
                    span { class: if busy { "spin-ic on" } else { "spin-ic" }, Icon { i: I::Refresh, size: 14.0 } }
                    if busy { "{t.sub_refreshing}" } else { "{t.sub_refresh}" }
                }
            }
        }
    }
}

#[component]
fn DataTab() -> Element {
    let app = use_app();
    let t = app.t();
    let mut confirm_reset = use_signal(|| false);
    let (n_cals, n_events, n_tasks, tasks_on, synced) = {
        let d = app.data.read();
        (d.calendars.len(), d.events.len(), d.tasks.len(), d.settings.tasks_enabled, d.settings.sync.is_some())
    };
    let mut stats = t.stats_line.replace("{c}", &n_cals.to_string()).replace("{e}", &n_events.to_string());
    if tasks_on {
        stats.push_str(&t.stats_tasks.replace("{t}", &n_tasks.to_string()));
    }
    rsx! {
        div { class: "data-stats",
            span { class: "srow-ic t-green", Icon { i: I::Check, size: 14.0 } }
            div {
                div { class: "data-stats-main", "{stats}" }
                div { class: "data-stats-sub", if synced { "{t.sync_stored}" } else { "{t.stored_locally}" } }
            }
        }

        crate::ui::sync_sheet::SyncSection {}

        // Round 17 — AI assistants (MCP), desktop apps only.
        crate::ui::assistants::AssistantsSection {}

        div { class: "set-section-title", "{t.import_title}" }
        div { class: "import-tiles",
            button {
                class: "import-tile act-card",
                "data-sid": "import_cal",
                onclick: move |_| {
                    leave_for_sheet(app, Tab::Data, "import_cal");
                    app.open_import_as(Some(ImportMode::Calendar), vec![]);
                },
                span { class: "srow-ic big t-red", Icon { i: I::Calendar, size: 18.0 } }
                span { class: "tile-title", "{t.import_cal}" }
                span { class: "tile-desc", "{t.import_cal_hint}" }
                span { class: "tile-cta", Icon { i: I::Upload, size: 12.0 } "{t.choose_files}" }
            }
            button {
                class: if tasks_on { "import-tile act-card" } else { "import-tile act-card off" },
                "data-sid": "import_tasks",
                onclick: move |_| {
                    leave_for_sheet(app, Tab::Data, "import_tasks");
                    app.open_import_as(Some(ImportMode::Tasks), vec![]);
                },
                span { class: "srow-ic big t-orange", Icon { i: I::Note, size: 18.0 } }
                span { class: "tile-title", "{t.import_tasks}" }
                span { class: "tile-desc", if tasks_on { "{t.import_tasks_hint}" } else { "{t.tasks_off}" } }
                span { class: "tile-cta", Icon { i: I::Upload, size: 12.0 } "{t.choose_files}" }
            }
            button {
                class: "import-tile wide act-card",
                "data-sid": "subscribe",
                onclick: move |_| {
                    leave_for_sheet(app, Tab::Data, "subscribe");
                    crate::ui::subscribe_sheet::open(app, "");
                },
                span { class: "srow-ic big t-blue", Icon { i: I::Link, size: 18.0 } }
                span { class: "tile-text",
                    span { class: "tile-title", "{t.subscribe_link}" }
                    span { class: "tile-desc", "{t.sub_tile_hint}" }
                }
                span { class: "tile-cta", Icon { i: I::Plus, size: 12.0 } "{t.add_link}" }
            }
        }

        TrashCard {}

        div { class: "set-section-title", "{t.export}" }
        div { class: "set-card",
            SRow { sid: "export_ics", icon: I::Calendar, tint: "t-blue", title: t.export_ics.to_string(), desc: Some(t.export_ics_desc.to_string()),
                button {
                    class: "ghost-btn",
                    onclick: move |_| {
                        let ics = crate::ics::export_ics(&app.data.peek());
                        app.save_file("mono.ics", "text/calendar", &ics);
                    },
                    Icon { i: I::Download, size: 15.0 }
                    "{t.export}"
                }
            }
            SRow { sid: "backup", icon: I::Copy, tint: "t-indigo", title: t.backup.to_string(), desc: Some(t.backup_desc.to_string()),
                button {
                    class: "ghost-btn",
                    onclick: move |_| {
                        // Never the sync secret: whoever had the file could read the calendar.
                        let mut backup = app.data.peek().clone();
                        backup.settings.sync = None;
                        backup.settings.starter.clear();
                        if let Ok(json) = serde_json::to_string_pretty(&backup) {
                            app.save_file("mono-backup.json", "application/json", &json);
                        }
                    },
                    Icon { i: I::Download, size: 15.0 }
                    "{t.export}"
                }
            }
            // Round 40 — the browser may clear what it holds (web, storage not persistent).
            if let Some(note) = crate::ui::keep_data::note(t) {
                div { class: "keep-note", Icon { i: I::Info, size: 12.0 } span { "{note}" } }
            }
            SRow { sid: "restore", icon: I::Repeat, tint: "t-grey", title: t.restore.to_string(), desc: Some(t.restore_desc.to_string()),
                label { class: "ghost-btn",
                    Icon { i: I::Upload, size: 15.0 }
                    "{t.choose_files}"
                    input {
                        id: "restore-file",
                        r#type: "file",
                        accept: ".json,application/json",
                        class: "hidden-file",
                        onchange: move |e| {
                            let files = e.files();
                            spawn(async move {
                                for f in files {
                                    let parsed = f.read_string().await.ok().and_then(|text| {
                                        // Only accept something that looks like a Mono backup.
                                        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
                                        let obj = v.as_object()?;
                                        if !(obj.contains_key("events") || obj.contains_key("tasks")) {
                                            return None;
                                        }
                                        // Goes through migration (older backups have categories, not calendars).
                                        Data::from_value(v)
                                    });
                                    match parsed {
                                        Some(d) => {
                                            // This device keeps syncing as it did. A group it
                                            // left before is joined afresh (see Erase below).
                                            crate::sync::forget_kept();
                                            app.commit_keeping(crate::subscribe::KeepFeeds::All, |cur| {
                                                let sync = (cur.settings.sync.take(), std::mem::take(&mut cur.settings.sync_relay));
                                                // Ids never go backwards: synced items still use the higher ones.
                                                let top = cur.next_id;
                                                *cur = d;
                                                (cur.settings.sync, cur.settings.sync_relay) = sync;
                                                cur.next_id = cur.next_id.max(top);
                                            });
                                            app.with_ui(|u| u.sel = None);
                                            let msg = app.t().restored_backup;
                                            app.notify(msg, true);
                                        }
                                        None => {
                                            let msg = app.t().import_failed;
                                            app.notify(msg, false);
                                        }
                                    }
                                }
                                document::eval("const f=document.getElementById('restore-file'); if(f) f.value='';");
                            });
                        },
                    }
                }
            }
        }

        div { class: "set-section-title danger", "{t.danger_zone}" }
        div { class: "set-card danger",
            SRow { sid: "reset", icon: I::Trash, tint: "t-red", title: t.reset.to_string(), desc: Some(t.reset_desc.to_string()),
                button {
                    class: if confirm_reset() { "ghost-btn danger armed" } else { "ghost-btn danger" },
                    onclick: move |_| {
                        if *confirm_reset.peek() {
                            // "On this device" only: leave the sync group first, or the empty
                            // calendar would be synced to every paired device (they keep theirs).
                            if app.data.peek().settings.sync.is_some() {
                                crate::sync::turn_off(app);
                            }
                            // Joining that group again later is a first join (nothing to merge
                            // from): the empty calendar must not read as "everything deleted".
                            crate::sync::forget_kept();
                            let fresh = crate::sync::erased(&app.data.peek());
                            // Round 17 — a small trash can at the button (nothing to see leave).
                            crate::ui::delete_fx::trash_paper();
                            app.commit_keeping(crate::subscribe::KeepFeeds::All, |d| *d = fresh);
                            app.with_ui(|u| u.sel = None);
                            confirm_reset.set(false);
                            let msg = app.t().deleted;
                            app.notify(msg, true);
                        } else {
                            confirm_reset.set(true);
                        }
                    },
                    if confirm_reset() { "{t.tap(t.reset_confirm, t.reset_confirm_tap)}" } else { "{t.delete}" }
                }
            }
        }
    }
}

/// Round 19 — Settings search (`settings_search::reveal`) asks the folded "Recently
/// deleted" card to open on its way there; the card takes the request when it next appears.
static TRASH_UNFOLD: GlobalSignal<bool> = Signal::global(|| false);

/// Called by `settings_search::reveal`: the "Recently deleted" card is about to be shown.
pub fn unfold_trash_for(sid: &str) {
    if sid == "trash" {
        *TRASH_UNFOLD.write() = true;
    }
}

/// "Recently deleted": events deleted in the last 30 days, each can be put back.
/// Round 19 — folded by default to its header (the count, Empty, a chevron): a long list of
/// deleted events no longer runs down the whole Data tab. The header row unfolds it.
#[component]
fn TrashCard() -> Element {
    let app = use_app();
    let mut open = use_signal(|| std::mem::take(&mut *TRASH_UNFOLD.write()));
    // Search asked again while the card was already on screen.
    use_effect(move || {
        if TRASH_UNFOLD() {
            *TRASH_UNFOLD.write() = false;
            open.set(true);
        }
    });
    let t = app.t();
    let lang = app.lang();
    let h24 = app.h24();
    let today = app.today();
    let items: Vec<(usize, String, String, String, String)> = {
        let d = app.data.read();
        let mut v: Vec<(usize, &crate::model::Trashed)> = d.trash.iter().enumerate().collect();
        v.sort_by(|a, b| b.1.deleted.cmp(&a.1.deleted));
        v.into_iter()
            .take(30)
            .map(|(i, tr)| {
                let e = &tr.event;
                let when = if e.all_day {
                    crate::i18n::fmt_day_month(lang, e.start.date())
                } else {
                    format!("{} · {}", crate::i18n::fmt_day_month(lang, e.start.date()), crate::i18n::fmt_dt_time(e.start, h24))
                };
                // "Deleted today" / "Deleted yesterday" read in lower case; a date keeps its own
                // ("Gelöscht 12. November", not "12. november").
                let rel = crate::i18n::fmt_relative_day(lang, tr.deleted.date(), today);
                let rel = if (tr.deleted.date() - today).num_days() >= -1 { rel.to_lowercase() } else { rel };
                let ago = t.deleted_ago.replace("{d}", &rel);
                (i, e.title.clone(), when, ago, d.cal_class(e.calendar))
            })
            .collect()
    };
    let n = app.data.read().trash.len();
    let is_open = open() && n > 0;
    let card = match (n > 0, is_open) {
        (false, _) => "set-card trash-card",
        (true, false) => "set-card trash-card has",
        (true, true) => "set-card trash-card has open",
    };
    rsx! {
        div { class: "set-section-title", "{t.trash}" }
        div { class: card, "data-sid": "trash",
            div {
                class: "srow trash-head",
                onclick: move |_| if n > 0 { open.toggle(); },
                span { class: "srow-ic t-grey", Icon { i: I::Trash, size: 14.0 } }
                div { class: "srow-text",
                    div { class: "srow-title", "{t.trash}" if n > 0 { span { class: "count-pill", "{n}" } } }
                    div { class: "srow-desc", "{t.trash_desc}" }
                }
                if n > 0 {
                    div { class: "srow-ctl",
                        button {
                            class: "ghost-btn small",
                            // Undo brings them back (the toast says what happened).
                            onclick: move |e: MouseEvent| {
                                e.stop_propagation();
                                // Round 17 — the rows drop into a small trash can, one by one.
                                crate::ui::delete_fx::trash_all(".trash-row");
                                app.commit(|d| d.trash.clear());
                                let msg = app.t().trash_emptied;
                                app.notify(msg, true);
                            },
                            "{t.empty_trash}"
                        }
                        // Keyboard: Enter / Space on the chevron clicks the row.
                        button {
                            class: "trash-chev",
                            aria_expanded: "{is_open}",
                            aria_label: "{t.trash}",
                            Icon { i: I::ChevronDown, size: 15.0 }
                        }
                    }
                }
            }
            if items.is_empty() {
                div { class: "srow inset trash-empty", "{t.trash_none}" }
            }
            div { class: "trash-fold", inert: (!is_open).then_some("true"),
                div { class: "trash-fold-in",
                    for (i, title, when, ago, cls) in items {
                        div { key: "{i}-{title}", class: "srow trash-row {cls}",
                            span { class: "un-dot" }
                            div { class: "srow-text",
                                div { class: "srow-title", "{title}" }
                                div { class: "srow-desc", "{when} · {ago}" }
                            }
                            div { class: "srow-ctl",
                                button {
                                    class: "ghost-btn small",
                                    onclick: move |_| {
                                        let mut back = None;
                                        app.commit(|d| back = d.restore_trashed(i));
                                        if let Some(id) = back {
                                            let cal = app.data.peek().event(id).map(|e| e.calendar);
                                            if let Some(c) = cal { app.reveal_calendar(c); }
                                            let msg = app.t().restored;
                                            app.notify(msg, true);
                                        }
                                    },
                                    "{t.restore_one}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn AboutTab() -> Element {
    let app = use_app();
    let t = app.t();
    let legal: [(&str, &str); 4] = [(t.terms, "terms"), (t.privacy, "privacy"), (t.aup, "aup"), (t.license, "license")];
    rsx! {
        div { class: "about", "data-sid": "version",
            crate::ui::brand::BrandMark { size: "big" }
            div { class: "about-name", "Mono" }
            div { class: "about-ver", "{crate::update::VERSION} · {t.license_line}" }
            p { class: "about-text", "{t.about_text}" }
            // Round 18 — who made Mono, and how to reach them (Telegram, in the system browser).
            button {
                class: "about-author",
                "data-sid": "author",
                title: "{t.about_write}",
                onclick: move |_| crate::links::open(&crate::links::author_telegram_url()),
                span { class: "srow-ic t-blue aa-ic", Icon { i: I::Send, size: 15.0 } }
                span { class: "aa-text",
                    span { class: "aa-label", "{t.about_author}" }
                    span { class: "aa-handle", {t.about_tg.replace("{h}", &format!("@{}", crate::links::AUTHOR_TELEGRAM))} }
                }
                span { class: "aa-go", Icon { i: I::ChevronRight, size: 13.0 } }
            }
        }
        // Round 16 — updates (desktop apps).
        crate::ui::updates::UpdatesCard {}
        div { class: "set-card trust",
            SRow { sid: "source", icon: I::Code, tint: "t-indigo", title: t.trust_code.to_string(), desc: None,
                button { class: "ghost-btn", onclick: move |_| crate::links::open(crate::links::REPO), "{t.source_code}" }
            }
            SRow { icon: I::Check, tint: "t-green", title: t.privacy_note.to_string(), desc: None, span {} }
            SRow { icon: I::Eye, tint: "t-blue", title: t.trust_noads.to_string(), desc: None, span {} }
            SRow { icon: I::Heart, tint: "t-pink", title: t.trust_free.to_string(), desc: None, span {} }
        }
        div { class: "about-links", "data-sid": "legal",
            for (label, page) in legal {
                button {
                    class: "link-btn",
                    onclick: move |_| {
                        let url = if page == "license" { format!("{}/blob/main/LICENSE", crate::links::REPO) } else { crate::links::site_page(page) };
                        crate::links::open(&url);
                    },
                    "{label}"
                }
            }
            button { class: "link-btn", onclick: move |_| crate::links::open(&crate::links::site_page("")), "{t.website}" }
        }
        p { class: "about-credits", "{t.about_sounds}" }
        div { class: "about-actions",
            // Round 19 — this version's notes again, when it has some.
            if crate::ui::whats_new::available() {
                button {
                    class: "ghost-btn",
                    "data-sid": "whats_new",
                    onclick: move |_| crate::ui::whats_new::open(app),
                    Icon { i: I::Star, size: 15.0 }
                    "{t.upd_notes}"
                }
            }
            button {
                class: "ghost-btn",
                "data-sid": "tour",
                onclick: move |_| app.with_ui(|u| { u.settings = false; u.sidebar = true; u.tour = Some(0); }),
                Icon { i: I::Sparkle, size: 15.0 }
                "{t.show_tour}"
            }
            // Round 37 — not on a touch screen alone: a sheet of keys it has none of.
            if !crate::platform::touch_only() {
                button {
                    class: "ghost-btn",
                    "data-sid": "key_list",
                    onclick: move |_| app.with_ui(|u| { u.settings = false; u.help = true; }),
                    Icon { i: I::Keyboard, size: 15.0 }
                    "{t.shortcuts}"
                }
            }
        }
    }
}

/// A sort key that puts accented and Ukrainian letters where readers expect them
/// (Österreich among the O's, Іспанія after Ирландия-like И words, États-Unis among the E's).
fn collate(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            'ґ' => 'г',
            'є' => 'е',
            'і' | 'ї' => 'и',
            c => c,
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use super::TABS_JS;

    /// Round 39 — under a finger the tab row has no arrows: the next tab peeks in by about a
    /// third (the tabs' padding tuned within 6-18 px, else a longer fade at the row's start).
    #[test]
    fn tab_row_peeks_under_a_finger() {
        assert!(TABS_JS.contains("const touch = matchMedia('(hover: none) and (pointer: coarse)').matches;"));
        assert!(TABS_JS.contains("for (let p = 6; p <= 18; p += 0.5)"));
        assert!(TABS_JS.contains("if (!c || c[0] < 0.24 || c[0] > 0.56) continue;"));
        assert!(TABS_JS.contains("const fb = touch && !c && o && at < 4 ? fadeB : 0;"), "the longer fade only at the row's start");
    }

    /// Round 39 (verifier) — Settings closed while it is still coming in fades from where it is,
    /// never on to the end of its entrance and then gone in one frame.
    #[test]
    fn a_quick_close_fades_from_where_the_entrance_is() {
        use super::LEAVE_JS;
        assert!(LEAVE_JS.contains("s.style.transition = 'none'; s.style.opacity = cs.opacity; s.style.transform = cs.transform;"));
        assert!(LEAVE_JS.contains("for (const x of a) x.cancel();"));
        assert!(LEAVE_JS.contains("s.style.removeProperty('opacity'); s.style.removeProperty('transform');"), "the closing fade runs from there");
    }

    /// Round 38 — the tab row's wheel turns it sideways on a mouse's notches only: a notch that
    /// comes within a trackpad's glide (any other delta just before it) turns nothing.
    #[test]
    fn tab_row_wheel_skips_trackpad_glides() {
        let w = TABS_JS.split("addEventListener('wheel'").nth(1).expect("the wheel listener");
        let guard = w.find("inGlide").expect("the glide guard");
        let turn = w.find("preventDefault").expect("the turn");
        assert!(guard < turn, "the glide is looked at before the row turns");
        assert!(w.contains("if (!notch) glide = now;"), "every other delta marks a glide");
        assert!(w.contains("if (!notch || inGlide || max <= 2) return;"));
    }
}
