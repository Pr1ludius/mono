//! First run: a short setup (welcome + language, name, uses, time, look, effect) and then a
//! five-slide tour that dims the app and points at the main features one by one.
//!
//! Round 45 — the setup in the Claude Duet manner, in Mono's own colours: always dark, a
//! question in serif type whose words come up one by one, the answer beside it as a live
//! picture (the greeting with your name, your calendars, your clock and week), and for the
//! look and the effect a window that opens onto the app itself. One uneven hand-drawn line
//! runs along the foot with a loop for every step and is drawn on as you go (OB_DUET_JS); at
//! the end, "All yours." and the window opens over the whole app.

use dioxus::prelude::*;
use serde::Deserialize;

use crate::i18n::locale;
use crate::model::Lang;
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

/// Round 45 — the steps, in order (Round 43 added the effect; Round 45 the look).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Welcome,
    Name,
    Uses,
    Time,
    /// Round 45 — the apps only: the app icon (Settings → Appearance → App icon).
    Icon,
    Look,
    Fx,
}

impl Step {
    fn attr(self) -> &'static str {
        match self {
            Step::Welcome => "welcome",
            Step::Name => "name",
            Step::Uses => "uses",
            Step::Time => "time",
            Step::Icon => "icon",
            Step::Look => "look",
            Step::Fx => "fx",
        }
    }
    /// The app itself is the picture: a window onto it (a computer), or the stage thins out
    /// around the card (a phone).
    fn peek(self) -> bool {
        matches!(self, Step::Look | Step::Fx)
    }
    /// Asks for an answer that may be skipped.
    fn skippable(self) -> bool {
        matches!(self, Step::Name | Step::Uses)
    }
}

fn steps() -> Vec<Step> {
    let mut v = vec![Step::Welcome, Step::Name, Step::Uses, Step::Time, Step::Look, Step::Fx];
    // Round 45 — an app's icon shows in the Dock or on the taskbar; a browser tab's hardly matters
    // on day one (Settings has it).
    if cfg!(feature = "desktop") {
        v.insert(4, Step::Icon);
    }
    v
}

/// The setup sheet shown until `settings.onboarded`.
#[component]
pub fn Onboarding() -> Element {
    let app = use_app();
    // Round 48 — the browser's own bars are black with it, and in the theme's colour after.
    let done = use_memo(move || app.data.read().settings.onboarded);
    use_effect(move || {
        let _ = done();
        document::eval("for (const ms of [30, 900, 1800]) setTimeout(() => window.__monoTint && window.__monoTint(), ms);");
    });
    if app.data.read().settings.onboarded {
        return rsx! {};
    }
    rsx! { OnboardingBody {} }
}

#[component]
fn OnboardingBody() -> Element {
    let app = use_app();
    let t = app.t();
    let all = steps();
    let n = all.len();
    let mut step = use_signal(|| 0usize);
    let cur = step().min(n - 1);
    let s = all[cur];
    // Round 19 — Continue needs an answer on the steps that ask for one (a name; at least one
    // use); only Skip goes on without one. Asked without an answer, the question shakes once
    // and a short hint says what is missing (`need`, until the step changes). The other steps
    // start with a valid choice, so Continue always works there.
    let mut need = use_signal(|| false);
    // Round 45 — Start pressed: the last words, then the app (see `start`).
    let mut leaving = use_signal(|| false);
    // Round 46 — a step has been left once: the buttons and (a phone) the sheet stay where they
    // are from then on instead of coming in again with every step (OB_FLOW_JS moves them).
    let mut moved = use_signal(|| false);
    let answered = answered(&app.data.read(), t, s);
    let mut go = move |to: usize| {
        need.set(false);
        if !*moved.peek() {
            moved.set(true);
        }
        step.set(to);
    };
    // Looks at the data as it is now (Enter can come right after the last letter typed).
    let mut next = move || {
        if self::answered(&app.data.peek(), t, s) {
            if s == Step::Name {
                // "  Anna " is greeted as "Anna".
                let name = app.data.peek().settings.name.clone();
                if name.trim() != name {
                    let mut d = app.data;
                    d.write().settings.name = name.trim().to_string();
                }
            }
            go(cur + 1);
        } else {
            need.set(true);
            nudge(if s == Step::Name { ".onboard .ob-field" } else { ".onboard .ob-uses" });
        }
    };
    let show_need = need() && !answered;
    let finish = move || {
        let mut data = app.data;
        let mut d = data.write();
        d.settings.onboarded = true;
        // The first day starts with the tour, not with the summary card.
        d.settings.summary_seen = Some(app.now.peek().date());
        d.settings.summary_sent = Some(app.now.peek().date());
        // The old "Getting started" card is replaced by the tour.
        d.settings.tips_done = true;
        drop(d);
        // Round 40 — the browser may keep the calendar for good now (web; where that's silent).
        crate::ui::keep_data::ask_persist(false);
        app.with_ui(|u| {
            u.sidebar = true;
            u.tour = Some(0);
        });
    };
    // Round 45 — "All yours." in the middle while the line is drawn to its end, then the window
    // opens over the whole app (a computer) or the stage fades (a phone); then the tour. Reduced
    // motion and Battery saver keep the words a moment, with nothing moving.
    let mut start = move || {
        if *leaving.peek() {
            return;
        }
        leaving.set(true);
        spawn(async move {
            let calm = document::eval(
                "return matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power');",
            )
            .join::<bool>()
            .await
            .unwrap_or(false);
            crate::platform::sleep_ms(if calm { 250 } else { 2050 }).await;
            finish();
        });
    };
    let step_of = t.step_of.replace("{n}", &(cur + 1).to_string()).replace("{m}", &n.to_string());
    // Round 46 — the app behind is drawn from the step before the window onto it first opens
    // (`wake`; OB_DUET_JS, html.ob-rest).
    let wake = s.peek() || all.get(cur + 1).is_some_and(|x| x.peek());
    let cls = format!(
        "onboard duet step-{}{}{}{}{}",
        s.attr(),
        if s.peek() { " peek" } else { "" },
        if wake { " wake" } else { "" },
        if leaving() { " leaving" } else { "" },
        if moved() { " moved" } else { "" }
    );
    rsx! {
        div { class: "{cls}", "data-step": "{cur}", "data-steps": "{n}",
            onmounted: move |_| {
                document::eval(OB_GLIDE_JS);
                document::eval(OB_DUET_JS);
                document::eval(OB_FLOW_JS);
            },
            // The dark around a window onto the app (a computer; OB_DUET_JS places it).
            div { class: "ob-window", aria_hidden: "true" }
            div { class: "ob-top", aria_hidden: "true",
                // (The icon picked on the icon step, at once.)
                crate::ui::app_icon::AppIconPic { icon: app.data.read().settings.app_icon, size: "ob-logo" }
                span { class: "ob-brand", "Mono" }
                span { class: "spacer" }
                span { class: "ob-count", "{step_of}" }
            }
            // The line, with a loop for every step (its path is drawn by OB_DUET_JS).
            svg { class: "ob-thread", "aria-hidden": "true",
                path { class: "road" }
                path { class: "ink" }
                path { class: "probe" }
            }
            div { class: "onboard-card glass", key: "{cur}",
                // Round 29 — the question in a box of its own: on a short screen (a phone, a
                // phone on its side) it scrolls above the buttons (style.css, "Round 29");
                // elsewhere the box is not drawn (display: contents).
                div { class: "ob-body",
                    match s {
                        Step::Welcome => rsx! { Welcome {} },
                        Step::Name => rsx! { NameStep { need: show_need, on_next: move |_| next() } },
                        Step::Uses => rsx! { UseStep { need: show_need } },
                        Step::Time => rsx! { TimeStep {} },
                        Step::Icon => rsx! { IconStep {} },
                        Step::Look => rsx! { LookStep {} },
                        Step::Fx => rsx! { FxStep {} },
                    }
                }
                div { class: "ob-foot",
                    if cur > 0 {
                        button { class: "ghost-btn ob-back", onclick: move |_| go(cur - 1), "{t.back}" }
                    }
                    span { class: "spacer" }
                    if s.skippable() {
                        button { class: "link-btn", onclick: move |_| go(cur + 1), "{t.skip}" }
                    }
                    if cur + 1 < n {
                        button { class: "primary-btn big", onclick: move |_| next(), "{t.continue_btn}" }
                    } else {
                        button { class: "primary-btn big", onclick: move |_| start(), "{t.start_btn}" }
                    }
                }
            }
            div { class: "ob-visual", key: "v{cur}", aria_hidden: "true",
                match s {
                    Step::Welcome => rsx! { MarkArt {} },
                    Step::Name => rsx! { NoteArt {} },
                    Step::Uses => rsx! { CalsArt {} },
                    Step::Time => rsx! { ClockArt {} },
                    Step::Icon => rsx! { IconArt {} },
                    Step::Look | Step::Fx => rsx! {},
                }
            }
            if leaving() {
                div { class: "ob-final", aria_live: "polite",
                    h1 { Words { text: t.ob_all_yours.to_string() } }
                }
            }
        }
    }
}

/// Round 45 — a heading whose words come up one after another, out of a soft blur (style.css,
/// "Round 45 — first run"); `--i` orders them.
#[component]
fn Words(text: String) -> Element {
    let words: Vec<String> = text.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
    let last = words.len().saturating_sub(1);
    rsx! {
        for (i, w) in words.into_iter().enumerate() {
            span { class: "w", style: "--i: {i}", "{w}" }
            if i < last { " " }
        }
    }
}

/// Round 45 — the welcome's picture: Mono's icon, large. Round 46 — it puts itself together
/// (style.css, "the welcome"): the tile comes up, the blue top comes down onto it, the page
/// rises into place, its corner turns over, and a light runs across it once. Whole and sharp
/// all the way, never seen through. (Before, an uneven line drew the icon's outline first and
/// faded away, and the icon came up inside it out of a blur: hard to read, and the straight
/// icon stood past the line's wobbles.)
#[component]
fn MarkArt() -> Element {
    rsx! {
        div { class: "ob-mark",
            div { class: "ob-mark-glow" }
            crate::ui::brand::BrandMark { size: "ob-mark-fill" }
            div { class: "ob-mark-sheen" }
        }
    }
}

/// Round 45 — beside the icon step: the picked icon, large, and in its place among other apps
/// (a Mac's Dock, or Windows' taskbar).
#[component]
fn IconArt() -> Element {
    let app = use_app();
    let icon = app.data.read().settings.app_icon;
    let shelf = if cfg!(windows) { "ob-shelf win" } else { "ob-shelf" };
    rsx! {
        div { class: "ob-icon-art",
            div { class: "ob-icon-big", key: "{icon.key()}",
                div { class: "ob-mark-glow" }
                crate::ui::app_icon::AppIconPic { icon, size: "ob-icon-pic" }
            }
            div { class: "{shelf}",
                span { class: "ob-app a" }
                span { class: "ob-app b" }
                span { class: "ob-app me",
                    crate::ui::app_icon::AppIconPic { icon, size: "ob-shelf-pic" }
                }
                span { class: "ob-app c" }
                span { class: "ob-app d" }
            }
        }
    }
}

/// Round 45 — the apps' icon step: the six icons (Settings → Appearance → App icon); a pick
/// shows at once, large beside it and in the header.
#[component]
fn IconStep() -> Element {
    let app = use_app();
    let t = app.t();
    let hint = if cfg!(windows) { t.ob_icon_win } else { t.ob_icon_mac };
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_icon_q.to_string() } }
            p { class: "ob-lead", "{hint}" }
        }
        crate::ui::app_icon::AppIconPicker {}
    }
}

/// Round 45 — beside the name: how Mono will greet you, as a notification (it follows what is
/// typed).
#[component]
fn NoteArt() -> Element {
    use chrono::Timelike;
    let app = use_app();
    let t = app.t();
    let now = *app.now.read();
    let s = app.data.read().settings.clone();
    let greet = match now.hour() {
        5..=11 => t.greet_morning,
        12..=17 => t.greet_afternoon,
        18..=22 => t.greet_evening,
        _ => t.greet_night,
    };
    let name = s.name.trim().to_string();
    let title = if name.is_empty() { format!("{greet}.") } else { format!("{greet}, {name}.") };
    let ten = now.date().and_hms_opt(10, 0, 0).unwrap_or(now);
    let text = t.ob_note.replace("{time}", &crate::i18n::fmt_dt_time(ten, s.use_24h));
    rsx! {
        div { class: "ob-notes",
            div { class: "ob-note ghost g2" }
            div { class: "ob-note ghost g1" }
            div { class: "ob-note main",
                div { class: "ob-note-head",
                    crate::ui::brand::BrandMark { size: "ob-note-ic" }
                    span { class: "ob-note-app", "Mono" }
                    span { class: "ob-note-now", "{t.now}" }
                }
                div { class: "ob-note-title", "{title}" }
                div { class: "ob-note-text", "{text}" }
            }
        }
    }
}

/// Round 45 — beside the uses: the calendars, as the sidebar will list them (a pick slides in).
#[component]
fn CalsArt() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    let cals: Vec<(crate::model::Id, String, String, crate::model::CalIcon)> = app
        .data
        .read()
        .calendars
        .iter()
        .filter(|c| !c.other && !c.is_subscribed())
        .take(9)
        .map(|c| (c.id, crate::i18n::calendar_name(lang, c), c.class(), c.icon))
        .collect();
    rsx! {
        div { class: "ob-cals",
            div { class: "ob-cals-title", "{t.my_calendars}" }
            for (id, name, cc, icon) in cals {
                div { class: "ob-cal {cc}", key: "{id}",
                    span { class: "ob-cal-dot" }
                    Icon { i: crate::ui::icons::cal_icon(icon), size: 15.0 }
                    span { class: "ob-cal-name", "{name}" }
                }
            }
        }
    }
}

/// Round 45 — beside the time: the clock in the zone picked, and this week from the day it
/// starts on.
#[component]
fn ClockArt() -> Element {
    use chrono::{Datelike, Duration};
    let app = use_app();
    let lang = app.lang();
    let now = *app.now.read();
    let s = app.data.read().settings.clone();
    let time = crate::i18n::fmt_dt_time(now, s.use_24h);
    let zone = s.time_zone.clone().or_else(crate::platform::system_time_zone).unwrap_or_default();
    let place = if zone.is_empty() { String::new() } else { format!("{} · {}", crate::ui::settings::city_of(&zone), crate::platform::utc_offset(&zone)) };
    let today = now.date();
    let back = if s.week_starts_monday { today.weekday().num_days_from_monday() } else { today.weekday().num_days_from_sunday() };
    let first = today - Duration::days(back as i64);
    let days: Vec<chrono::NaiveDate> = (0..7).map(|i| first + Duration::days(i)).collect();
    rsx! {
        div { class: "ob-clock",
            div { class: "ob-clock-time", "{time}" }
            div { class: "ob-clock-zone", "{place}" }
            div { class: "ob-week",
                for d in days {
                    div { class: if d == today { "ob-day on" } else { "ob-day" }, key: "{d}",
                        span { class: "ob-wd", "{crate::i18n::wd_short(lang, d.weekday())}" }
                        span { class: "ob-dn", "{d.day()}" }
                    }
                }
            }
        }
    }
}

/// Round 34 — under a finger (a phone, a tablet), within a step: the card's height eases to its new
/// one instead of changing in one frame (a language picked on the first step: 620 → 554 px on an
/// iPhone Air, Continue jumping 33 px; a hint that takes two lines), its buttons staying at its
/// foot (style.css, Round 34) while the question's box (.ob-body) gives or takes the room. A new
/// step keeps its own entrance. And a hint that comes up below what the question's box shows (a
/// small phone with the keyboard up) is scrolled into it. Reduced motion / battery saver: at once.
const OB_GLIDE_JS: &str = r#"(() => {
  const ob = document.querySelector('.onboard');
  if (!ob || ob.__obGlide || !matchMedia('(hover: none) and (pointer: coarse)').matches) return;
  ob.__obGlide = true;
  const root = document.documentElement;
  const still = () => root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  let card = null, h = 0, a = null, hint = null, ro = null;
  // (Round 35 — h is the card's height as last drawn, kept by a ResizeObserver: it changes with
  // no mutation too, as the keyboard goes or the phone turns, and a height kept from the last
  // mutation was stale then: the "uses" step's hint started the ease from it, 602 → 375 px in
  // one frame and back.)
  const watch = (c) => {
    if (ro) ro.disconnect();
    ro = window.ResizeObserver ? new ResizeObserver(() => { if (card === c && !a) h = c.offsetHeight; }) : null;
    if (ro) ro.observe(c);
  };
  const glide = (c, from, to, cont) => {
    const me = c.animate([{ height: from + 'px' }, { height: to + 'px' }], { id: 'm31', duration: 340, easing: 'cubic-bezier(.2, .8, .2, 1)', fill: 'forwards' });
    a = me;
    // (Its clock starts with the first frame drawn after it: a language picked lays the whole
    // app out again, a long frame or two, and the ease counted from before them went 38-50 of
    // 66 px in one frame. A long frame among the next few holds it where it was (Round 35:
    // starting it again there played it backwards, the card growing back 20-40 px). An ease
    // that carries on one already moving (cont) moves in its first frame too.)
    let last = 0, n = 0;
    if (cont) { try { last = document.timeline.currentTime; me.startTime = last - 17; } catch (_) {} }
    const f = () => {
      const now = document.timeline.currentTime;
      try { if (me.playState !== 'running') return; if (!last) me.startTime = now; else if (now - last > 34) me.startTime += now - last - 17; } catch (_) { return; }
      last = now;
      if (++n < 4) requestAnimationFrame(f);
    };
    requestAnimationFrame(f);
    // (Round 35 — at its end, the height it held against the one the card has by then: the room
    // for it can change meanwhile (the keyboard going down as the next step comes), and the card
    // jumped the rest, 213 px, in one frame. That rest eases too.)
    me.finished.then(() => {
      if (a !== me) return;
      a = null;
      try { me.cancel(); } catch (_) {}
      if (card !== c || !c.isConnected) return;
      const now = c.offsetHeight;
      h = now;
      if (Math.abs(now - to) >= 1 && !still()) glide(c, to, now, true);
    }, () => {});
  };
  const check = () => {
    const c = ob.querySelector(':scope > .onboard-card');
    if (!c) return;
    if (c !== card) { card = c; a = null; h = c.offsetHeight; hint = c.querySelector('.ob-need-hint.on'); watch(c); return; }
    // (What shows now: mid-ease, the eased height, which is the one laid out; else the last drawn.)
    const shown = a ? c.offsetHeight : h;
    if (a) { try { a.cancel(); } catch (_) {} a = null; }
    const to = c.offsetHeight;
    h = to;
    if (Math.abs(to - shown) >= 1 && !still()) glide(c, shown, to);
    const hn = c.querySelector('.ob-need-hint.on');
    if (hn && hn !== hint) {
      const body = c.querySelector(':scope > .ob-body');
      if (body && body.scrollHeight > body.clientHeight + 1) {
        // (Never so far that the field being typed in goes out of the top: a phone on its side
        // with the keyboard up has room for one of them only.)
        const bb = body.getBoundingClientRect(), f = document.activeElement;
        let d = hn.getBoundingClientRect().bottom + 12 - bb.bottom;
        if (f && f !== document.body && body.contains(f)) d = Math.min(d, f.getBoundingClientRect().top - bb.top - 6);
        if (d > 0) body.scrollTo({ top: body.scrollTop + d, behavior: still() ? 'auto' : 'smooth' });
      }
    }
    hint = hn;
  };
  const mo = new MutationObserver(() => { if (!ob.isConnected) { mo.disconnect(); if (box) box.disconnect(); return; } check(); });
  mo.observe(ob, { childList: true, subtree: true, characterData: true });
  // (Round 35 — the room around the card changing while it eases (the keyboard going down as the
  // next step comes: its padding eases for 0.35 s) moves the ease's end with it, from where the
  // card is: eased to the height it had room for when it started, the card grew in two goes,
  // up, down and up again.)
  const box = window.ResizeObserver ? new ResizeObserver(() => {
    const c = card;
    if (!a || !c || !c.isConnected) return;
    const cur = c.offsetHeight;
    try { a.cancel(); } catch (_) {}
    a = null;
    const nat = c.offsetHeight;
    h = nat;
    if (Math.abs(nat - cur) >= 1 && !still()) glide(c, cur, nat, true);
  }) : null;
  if (box) box.observe(ob);
  check();
})();"#;

/// Round 45 — the first run's line and window (style.css, "Round 45 — first run").
/// - The line along the foot: a loop for every step, at an uneven hand's pace, drawn on up to
///   the step's loop (its dash eases there); built again for a new size. To its end at Start.
/// - On a computer the stage is the dark around `.ob-window`, and the app behind it is a small
///   live copy of itself where the picture goes (`--obs`, `--obx`, `--oby`; style.css). The
///   window is shut to a point on the steps that show a picture of their own (html.ob-cover: the
///   effects rest under it, see effects.js), open onto that copy on the look and the effect
///   (html.ob-peek: the effects' top layer is clipped to the window, `--obw`), and at Start it
///   opens over the whole window while the app grows back to its size.
/// Reduced motion and Battery saver: everything where it ends, at once.
const OB_DUET_JS: &str = r#"(() => {
  const ob = document.querySelector('.onboard.duet');
  if (!ob || ob.__duet) return;
  ob.__duet = true;
  const root = document.documentElement;
  const still = () => root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const wideQ = matchMedia('(min-width: 900px) and (min-height: 560px)');
  const svg = ob.querySelector('.ob-thread'), road = svg.querySelector('.road'), ink = svg.querySelector('.ink'), probe = svg.querySelector('.probe');
  const win = ob.querySelector('.ob-window');
  const hash = (i) => { const x = Math.sin(i * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
  const noise = (x, k) => { const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f); return (hash(i + k * 57) * (1 - u) + hash(i + 1 + k * 57) * u) * 2 - 1; };
  // Through the points as cubic Béziers (Catmull-Rom): the segments after the first point.
  const segs = (p) => { const o = []; for (let i = 0; i < p.length - 1; i++) { const a = p[i - 1] || p[i], b = p[i], c = p[i + 1], d = p[i + 2] || c; o.push('C' + [b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, c[0], c[1]].map((v) => v.toFixed(1)).join(' ')); } return o; };
  const path = (p, s, k) => 'M' + p[0][0].toFixed(1) + ' ' + p[0][1].toFixed(1) + s.slice(0, k).join('');
  let L = 0, ends = [], built = '';
  const build = () => {
    const r = svg.getBoundingClientRect(), W = Math.round(r.width), H = Math.round(r.height), n = +ob.dataset.steps || 1;
    const key = W + 'x' + H + 'x' + n;
    if (!W || !H || key === built) return false;
    built = key;
    svg.setAttribute('viewBox', '0 0 ' + W + ' ' + H);
    const y0 = H * 0.68, rr = Math.min(H * 0.3, 12.5);
    const wave = (x) => y0 + 2.6 * noise(x / 95, 1) + 1.1 * noise(x / 33, 2);
    const kx = [...Array(n)].map((_, i) => W * (n < 2 ? 0.5 : 0.07 + 0.86 * i / (n - 1)));
    const p = [], at = [];
    let x = -14;
    p.push([x, wave(x)]);
    for (let k = 0; k < n; k++) {
      for (x += 24; x < kx[k] - 8; x += 24) p.push([x, wave(x)]);
      const r0 = rr * (0.72 + 0.5 * hash(k + 3)), dr = r0 * (0.8 + 0.45 * hash(k + 11)), yb = wave(kx[k]);
      for (let j = 1; j <= 12; j++) { const f = j / 12, a = f * Math.PI * 2; p.push([kx[k] + r0 * 0.92 * Math.sin(a) + dr * f, yb - r0 + r0 * Math.cos(a) + 0.7 * noise(j + k * 13, 3)]); }
      at.push(p.length - 1);
      x = kx[k] + dr;
    }
    for (x += 24; x < W + 14; x += 24) p.push([x, wave(x)]);
    p.push([W + 14, wave(W + 14)]);
    const s = segs(p), d = path(p, s, s.length);
    road.setAttribute('d', d);
    ink.setAttribute('d', d);
    L = ink.getTotalLength();
    ends = at.map((i) => { probe.setAttribute('d', path(p, s, i)); return probe.getTotalLength(); });
    probe.removeAttribute('d');
    ink.style.strokeDasharray = L + ' ' + (L + 4);
    return true;
  };
  const drawTo = (len, now) => {
    if (now || still()) { ink.style.transition = 'none'; ink.style.strokeDashoffset = String(L - len); void ink.getBoundingClientRect(); ink.style.transition = ''; }
    else ink.style.strokeDashoffset = String(L - len);
  };
  let opened = false, gone = false, restT = 0;
  const place = (now) => {
    const wide = wideQ.matches;
    // (At Start the window shuts first, so the last words stand on the dark; then it opens.)
    const peek = wide && (opened || (ob.classList.contains('peek') && !ob.classList.contains('leaving')));
    root.classList.toggle('ob-wide', wide);
    root.classList.toggle('ob-peek', peek);
    root.classList.toggle('ob-cover', wide && !peek);
    // Round 46 — on the steps before the window first opens the app is not drawn at all
    // (html.ob-rest: content-visibility). Drawn unseen under the cover, it was all changed by
    // each pick there (a language, a use, a name typed): ~100 ms a pick in WebKit. It is drawn
    // again on the step before (`wake`), once that step has come in and nothing moves, so the
    // window opens onto it at once.
    const rest = wide && !peek && !opened && !ob.classList.contains('wake');
    const resting = root.classList.contains('ob-rest');
    if (rest) { clearTimeout(restT); restT = 0; root.classList.add('ob-rest'); }
    else if (resting && (!wide || peek || now)) { clearTimeout(restT); restT = 0; root.classList.remove('ob-rest'); }
    else if (resting && !restT) restT = setTimeout(() => { restT = 0; root.classList.remove('ob-rest'); }, still() ? 0 : 1500);
    if (!wide) { ['--obw', '--obs', '--obx', '--oby'].forEach((p) => root.style.removeProperty(p)); return; }
    // The app, a small live copy of itself fitted in the picture's place (style.css,
    // html.ob-wide .app); the window is its size there, or shut to its middle.
    const vw = innerWidth, vh = innerHeight, v = ob.querySelector('.ob-visual');
    const r = v ? v.getBoundingClientRect() : { left: vw * 0.45, top: vh * 0.15, width: vw * 0.5, height: vh * 0.7 };
    const k = Math.min(r.width / vw, r.height / vh), mw = vw * k, mh = vh * k, mx = r.left + (r.width - mw) / 2, my = r.top + (r.height - mh) / 2;
    let x = mx + mw / 2, y = my + mh / 2, w = 0, h = 0, rr = 20;
    if (opened) { x = 0; y = 0; w = vw; h = vh; rr = 0; }
    else if (peek) { x = mx; y = my; w = mw; h = mh; }
    if (now) root.classList.add('ob-now');
    root.style.setProperty('--obs', opened ? 1 : k);
    root.style.setProperty('--obx', (opened ? 0 : mx) + 'px');
    root.style.setProperty('--oby', (opened ? 0 : my) + 'px');
    win.style.left = x + 'px'; win.style.top = y + 'px'; win.style.width = w + 'px'; win.style.height = h + 'px'; win.style.borderRadius = rr + 'px';
    root.style.setProperty('--obw', 'inset(' + y + 'px ' + (vw - x - w) + 'px ' + (vh - y - h) + 'px ' + x + 'px round ' + rr + 'px)');
    if (now) { void win.offsetWidth; requestAnimationFrame(() => root.classList.remove('ob-now')); }
  };
  let shown = -1, leaving = false;
  const sync = () => {
    if (gone) return;
    const st = +ob.dataset.step || 0;
    if (ob.classList.contains('leaving')) {
      if (!leaving) {
        leaving = true;
        drawTo(L);
        setTimeout(() => { opened = true; place(); }, still() ? 0 : 1100);
      }
    } else if (st !== shown) {
      const first = shown < 0;
      shown = st;
      if (first) { drawTo(0, true); setTimeout(() => drawTo(ends[+ob.dataset.step || 0] || 0), still() ? 0 : 1100); }
      else drawTo(ends[st] || 0);
    }
    place();
  };
  let raf = 0;
  const onResize = () => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => {
      if (gone) return;
      if (build()) drawTo(leaving ? L : (ends[shown] || 0), true);
      place(true);
    });
  };
  const mo = new MutationObserver(sync);
  const bye = new MutationObserver(() => {
    if (ob.isConnected) return;
    gone = true;
    mo.disconnect(); bye.disconnect();
    removeEventListener('resize', onResize);
    clearTimeout(restT);
    root.classList.remove('ob-wide', 'ob-peek', 'ob-cover', 'ob-now', 'ob-rest');
    ['--obw', '--obs', '--obx', '--oby'].forEach((p) => root.style.removeProperty(p));
  });
  build();
  place(true);
  sync();
  mo.observe(ob, { attributes: true, attributeFilter: ['class', 'data-step'], childList: true });
  if (ob.parentNode) bye.observe(ob.parentNode, { childList: true });
  addEventListener('resize', onResize);
})();"#;

/// Round 46 — one step flows into the next. Before, a new step took the old one's place in one
/// frame: the question and the picture beside it were gone at once, the stage stood empty for a
/// few frames, the buttons jumped to where the new card put them (its height is another) and
/// then the new words came up. Now:
/// - Where everything is drawn is read just before a press or a key can change the step (a
///   capture listener on the window, ahead of the app's own).
/// - When the step has changed, the old card's words and answers and the old picture are put
///   back where they were, as still copies (`.ob-ghost`: inert, no animation of their own), and
///   go out upwards (down, going back) out of focus, while the new step comes up under them.
/// - The buttons don't come in again (`.moved`): each glides from where it was to its new place;
///   one that is new (Back on the second step, Skip) fades in, one that is gone fades out.
/// - A phone, where the card is a sheet: the sheet stays (no new entrance) and eases to its new
///   height; only what is on it changes.
/// Reduced motion and Battery saver: the new step at once, as before.
const OB_FLOW_JS: &str = r#"(() => {
  const ob = document.querySelector('.onboard.duet');
  if (!ob || ob.__flow) return;
  ob.__flow = true;
  const root = document.documentElement;
  const still = () => root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const wideQ = matchMedia('(min-width: 900px) and (min-height: 560px)');
  const EO = 'cubic-bezier(.23, 1, .32, 1)';
  const kindOf = (b) => b.classList.contains('ob-back') ? 'back' : b.classList.contains('link-btn') ? 'skip' : 'next';
  // (The card and the picture's box stay the same elements from step to step, only what is in
  // them changes: so they are copied here, before the change, not after it.)
  let seen = null;
  const look = () => {
    if (!ob.isConnected) return;
    const card = ob.querySelector(':scope > .onboard-card');
    if (!card) return;
    const body = card.querySelector(':scope > .ob-body'), vis = ob.querySelector(':scope > .ob-visual');
    const foot = new Map();
    for (const b of card.querySelectorAll(':scope > .ob-foot > button')) foot.set(kindOf(b), [b.cloneNode(true), b.getBoundingClientRect()]);
    const shown = vis && vis.childElementCount && getComputedStyle(vis).display !== 'none';
    // (A copy has a field's text only as typed into its attribute.)
    const copy = card.cloneNode(true), fs = card.querySelectorAll('input'), cs = copy.querySelectorAll('input');
    fs.forEach((f, i) => { if (cs[i]) cs[i].setAttribute('value', f.value); });
    seen = { step: ob.dataset.step, card: copy, cr: card.getBoundingClientRect(), bs: body ? body.scrollTop : 0, vis: shown ? vis.cloneNode(true) : null, vr: shown ? vis.getBoundingClientRect() : null, foot };
  };
  // A still copy (`g`, from `look`) where it was (`r`), going out; `wrap`: inside a box of that
  // class (a button keeps the looks it has in the foot).
  // (`soft`: a little blur as it goes, for words. Not for the large pictures: a blur over that
  // much held WebKit's frames to ~30 ms while a step came in.)
  const out = (g, r, up, scroll, ms, wrap, soft) => {
    g.classList.remove('glass');
    if (wrap) { const w = document.createElement('div'); w.className = wrap; w.appendChild(g); g = w; }
    g.classList.add('ob-ghost');
    g.setAttribute('aria-hidden', 'true');
    g.inert = true;
    Object.assign(g.style, { position: 'fixed', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', margin: '0', maxHeight: 'none', pointerEvents: 'none' });
    ob.appendChild(g);
    if (scroll) { const b = g.querySelector(':scope > .ob-body'); if (b) b.scrollTop = scroll; }
    // (Most of it gone in the first third, so the new words never stand on the old.)
    const to = { opacity: 0, transform: 'translateY(' + (up ? -18 : 18) + 'px)' };
    if (soft) to.filter = 'blur(4px)';
    const a = g.animate([soft ? { opacity: 1, transform: 'none', filter: 'blur(0px)' } : { opacity: 1, transform: 'none' }, to], { duration: ms, easing: 'cubic-bezier(.15, .6, .3, 1)', fill: 'forwards' });
    const bye = () => g.remove();
    a.finished.then(bye, bye);
    return g;
  };
  const flow = () => {
    const s = seen;
    seen = null;
    if (!s || s.step === ob.dataset.step || ob.classList.contains('leaving') || still()) return;
    const card = ob.querySelector(':scope > .onboard-card');
    if (!card) return;
    const up = +ob.dataset.step > +s.step, wide = wideQ.matches;
    for (const g of ob.querySelectorAll(':scope > .ob-ghost')) g.remove();
    // The words and answers (on a phone without the sheet: the new one is in its place).
    if (s.cr.width) out(s.card, s.cr, up, s.bs, 420, null, true);
    if (s.vis && s.vr.width) out(s.vis, s.vr, up, 0, 520);
    // The buttons stay where they were and the card glides on from there: a phone's sheet from
    // its old height to its new one (its foot follows), a computer's card (no sheet, centred by
    // its height) from where its Continue was. (Moved on its own, a button was cut off by the
    // card's edge.)
    const nb = card.querySelector(':scope > .ob-foot > .primary-btn'), ob0 = s.foot.get('next');
    if (!wide && s.cr.height) {
      const to = card.offsetHeight;
      if (Math.abs(to - s.cr.height) >= 1) card.animate([{ height: s.cr.height + 'px' }, { height: to + 'px' }], { duration: 460, easing: EO });
    } else if (nb && ob0) {
      const dy = ob0[1].top - nb.getBoundingClientRect().top;
      if (Math.abs(dy) >= 0.5) card.animate([{ transform: 'translateY(' + dy + 'px)' }, { transform: 'none' }], { duration: 620, easing: EO });
    }
    // A button that is new (Back on the second step, Skip) fades in; one that is gone, out.
    for (const b of card.querySelectorAll(':scope > .ob-foot > button')) {
      const k = kindOf(b);
      if (s.foot.has(k)) { s.foot.delete(k); continue; }
      b.animate([{ opacity: 0, transform: 'scale(.94)' }, { opacity: 1, transform: 'none' }], { duration: 420, delay: 140, easing: EO, fill: 'backwards' });
    }
    for (const [, [b, r]] of s.foot) out(b, r, up, 0, 220, 'ob-foot');
  };
  const take = (e) => {
    if (e.type === 'keydown' && e.key !== 'Enter') return;
    if (ob.contains(e.target) || e.target === document.body) look();
  };
  for (const t of ['click', 'keydown']) addEventListener(t, take, true);
  const mo = new MutationObserver(flow);
  mo.observe(ob, { attributes: true, attributeFilter: ['data-step'] });
  const bye = new MutationObserver(() => {
    if (ob.isConnected) return;
    mo.disconnect(); bye.disconnect();
    for (const t of ['click', 'keydown']) removeEventListener(t, take, true);
  });
  if (ob.parentNode) bye.observe(ob.parentNode, { childList: true });
})();"#;

/// Round 19 — a question asked without an answer shakes once (short, sideways; reduced
/// motion and battery saver keep only the red outline and the hint) and the name field gets
/// the focus back. The Web Animations API rather than a class: the re-render that adds the
/// outline sets the element's classes and would wipe a class added here.
fn nudge(sel: &str) {
    document::eval(&format!(
        "requestAnimationFrame(() => {{ const e = document.querySelector('{sel}'); if (!e) return; \
           const f = e.querySelector(':scope > input'); \
           if (f && !matchMedia('(hover: none) and (pointer: coarse)').matches) f.focus({{ preventScroll: true }}); \
           const h = document.documentElement; \
           if (matchMedia('(prefers-reduced-motion: reduce)').matches || h.classList.contains('low-power') || h.classList.contains('idle') || !e.animate) return; \
           e.animate([{{ transform: 'translateX(0)' }}, {{ transform: 'translateX(-7px)', offset: .18 }}, {{ transform: 'translateX(6px)', offset: .38 }}, \
             {{ transform: 'translateX(-4px)', offset: .58 }}, {{ transform: 'translateX(2px)', offset: .78 }}, {{ transform: 'translateX(0)' }}], \
             {{ duration: 360, easing: 'cubic-bezier(.36, .07, .19, .97)' }}); }});"
    ));
}

/// Round 19 — has the step's question an answer (Continue may go on)?
fn answered(d: &crate::model::Data, t: &'static crate::i18n::Tr, step: Step) -> bool {
    match step {
        Step::Name => !d.settings.name.trim().is_empty(),
        Step::Uses => use_options(t).iter().any(|(n, _)| d.calendars.iter().any(|c| c.name == *n)),
        _ => true,
    }
}

/// The uses offered on the second question (each pick becomes a calendar of that name).
fn use_options(t: &'static crate::i18n::Tr) -> [(&'static str, crate::model::CalIcon); 6] {
    [
        (t.use_study, crate::model::CalIcon::Cap),
        (t.use_family, crate::model::CalIcon::Home),
        (t.use_sport, crate::model::CalIcon::Ball),
        (t.use_travel, crate::model::CalIcon::Plane),
        (t.use_projects, crate::model::CalIcon::Target),
        (t.use_birthdays, crate::model::CalIcon::Star),
    ]
}

#[component]
fn Welcome() -> Element {
    let app = use_app();
    let t = app.t();
    let lang = app.lang();
    rsx! {
        div { class: "ob-hero",
            // (A phone has no room beside the question: the icon stands above it there.)
            crate::ui::brand::BrandMark { size: "big ob-phone-mark" }
            h1 { Words { text: t.ob_welcome.to_string() } }
            p { class: "ob-lead", "{t.ob_tagline}" }
            div { class: "ob-chips",
                span { class: "ob-chip", Icon { i: I::Code, size: 13.0 } "{t.ob_open}" }
                span { class: "ob-chip", Icon { i: I::Eye, size: 13.0 } "{t.ob_private}" }
                span { class: "ob-chip", Icon { i: I::Heart, size: 13.0 } "{t.ob_free}" }
            }
        }
        div { class: "lang-grid ob-langs",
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
}

/// `on_next`: Enter in the name field goes on, like Continue. `need`: Continue was pressed
/// with no name (Round 19).
#[component]
fn NameStep(need: bool, on_next: EventHandler<()>) -> Element {
    let app = use_app();
    let t = app.t();
    let name = app.data.read().settings.name.clone();
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_name_q.to_string() } }
            p { class: "ob-lead", "{t.ob_name_hint}" }
            // Round 45 — the shake (`nudge`) moves this box, not the field: WebKit drew a
            // focused field's placeholder lower and lower while the field itself was shaken.
            div { class: "ob-field",
            input {
                class: if need { "ob-input need" } else { "ob-input" },
                r#type: "text",
                aria_invalid: if need { "true" } else { "false" },
                maxlength: "40",
                placeholder: "{t.your_name}",
                value: "{name}",
                // Round 34 — not under a finger: iOS takes a field focused after the tap that
                // showed it (outside that touch) as focused without its keyboard, and the next
                // tap, on Continue, Skip or Back, only brought the keyboard up (its QuickType
                // word could land in the name). There the field waits for its own tap.
                onmounted: move |e| { if !crate::platform::touch_only() { spawn(async move { let _ = e.data().set_focus(true).await; }); } },
                oninput: move |e| { let v = e.value(); let mut d = app.data; d.write().settings.name = v; },
                onkeydown: move |e: KeyboardEvent| {
                    e.stop_propagation();
                    // (Not while an input method is still composing the name.)
                    if e.key() == Key::Enter && !e.is_composing() {
                        e.prevent_default();
                        on_next.call(());
                    }
                },
            }
            }
            NeedHint { on: need, text: t.ob_name_need }
        }
    }
}

/// Round 19 — what a question still needs, under it (read out by screen readers too). The
/// line keeps its height while hidden, so nothing below it jumps.
#[component]
fn NeedHint(on: bool, text: &'static str) -> Element {
    rsx! {
        div { class: if on { "ob-need-hint on" } else { "ob-need-hint" }, role: "status", aria_live: "polite",
            if on { Icon { i: I::Info, size: 13.0 } span { "{text}" } }
        }
    }
}

/// "What will you use Mono for?" — each pick becomes its own calendar. `need`: Continue was
/// pressed with nothing picked (Round 19).
#[component]
fn UseStep(need: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let options = use_options(t);
    let have: Vec<(crate::model::Id, String)> = app.data.read().calendars.iter().map(|c| (c.id, c.name.clone())).collect();
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_use_q.to_string() } }
            p { class: "ob-lead", "{t.ob_use_hint}" }
        }
        div { class: if need { "ob-uses need" } else { "ob-uses" },
            for (name, icon) in options {
                {
                    let found = have.iter().find(|(_, n)| n == name).map(|(id, _)| *id);
                    rsx! {
                        button {
                            key: "{name}",
                            class: if found.is_some() { "ob-use on" } else { "ob-use" },
                            aria_pressed: "{found.is_some()}",
                            onclick: move |_| match found {
                                Some(id) => app.delete_calendar(id),
                                None => { app.add_calendar(name.to_string(), icon); }
                            },
                            span { class: "ob-use-ic", Icon { i: crate::ui::icons::cal_icon(icon), size: 18.0 } }
                            span { "{name}" }
                            span { class: "ob-use-check", Icon { i: I::Check, size: 12.0 } }
                        }
                    }
                }
            }
        }
        NeedHint { on: need, text: t.ob_use_need }
    }
}

/// Round 43 — "Add a living effect?": none (chosen until another is picked), water, smoke,
/// a storm or snow (Round 44), as the cards of Settings → Effects. A pick shows at once around the card.
#[component]
fn FxStep() -> Element {
    use crate::model::FxKind;
    let app = use_app();
    let t = app.t();
    let k = app.data.read().settings.active_look().fx.kind;
    let cards = FxKind::ALL.map(|x| {
        (x, match x {
            FxKind::Off => t.fx_off,
            FxKind::Water => t.fx_water,
            FxKind::Magic => t.fx_magic,
            FxKind::Storm => t.fx_storm,
            FxKind::Snow => t.fx_snow,
            FxKind::Stars => t.fx_stars,
            FxKind::Noir => t.fx_noir,
        })
    });
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_fx_q.to_string() } }
            p { class: "ob-lead", "{t.ob_fx_hint}" }
        }
        div { class: "fx-cards ob-fx", role: "radiogroup", aria_label: "{t.fx_tab}",
            for (x, name) in cards {
                button {
                    key: "{x.attr()}",
                    class: if x == k { "fx-card on fx-{x.attr()}" } else { "fx-card fx-{x.attr()}" },
                    role: "radio",
                    aria_checked: "{x == k}",
                    onclick: move |_| crate::ui::customize::edit_look(app, move |l| l.fx.kind = x),
                    span { class: "fx-art",
                        span { class: "fx-art-p side" }
                        span { class: "fx-art-p main" }
                        span { class: "fx-art-glint" }
                    }
                    span { class: "fx-name", "{name}" }
                }
            }
        }
    }
}

/// Round 45 — "Make it yours": light, dark or with the system, and what is behind the glass
/// (the glow, a colour, your own photo or video). The app shows it at once, through the window.
#[component]
fn LookStep() -> Element {
    use crate::model::{Backdrop, Theme};
    let app = use_app();
    let t = app.t();
    let theme = app.data.read().settings.theme;
    let active = app.data.read().settings.look.min(2);
    let look = app.data.read().settings.active_look();
    let bd = look.backdrop;
    let themes = [(Theme::System, t.theme_system, "system"), (Theme::Light, t.theme_light, "light"), (Theme::Dark, t.theme_dark, "dark")];
    let bds = [(Backdrop::Glow, t.bd_glow, "glow"), (Backdrop::Colour, t.color, "colour"), (Backdrop::Photo, t.bd_photo, "photo")];
    // (Plain counts as the glow here: both are "nothing of your own yet".)
    let shown = if bd == Backdrop::Plain { Backdrop::Glow } else { bd };
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_look_q.to_string() } }
            p { class: "ob-lead", "{t.ob_look_hint}" }
        }
        div { class: "theme-cards ob-themes", role: "radiogroup", aria_label: "{t.theme}",
            for (th, label, cls) in themes {
                button {
                    key: "{cls}",
                    class: if th == theme { "theme-card on" } else { "theme-card" },
                    role: "radio",
                    aria_checked: "{th == theme}",
                    onclick: move |e: MouseEvent| {
                        let p = e.client_coordinates();
                        app.set_theme(th, Some((p.x, p.y)));
                    },
                    div { class: "theme-prev {cls}",
                        if cls == "system" {
                            crate::ui::settings::ThemeMini { cls: "light" }
                            crate::ui::settings::ThemeMini { cls: "dark" }
                            span { class: "tp-seam" }
                        } else {
                            crate::ui::settings::ThemeMini { cls }
                        }
                    }
                    span { class: "theme-name", "{label}" }
                }
            }
        }
        div { class: "ob-bds", role: "radiogroup", aria_label: "{t.backdrop}",
            for (b, label, cls) in bds {
                button {
                    key: "{cls}",
                    class: if b == shown { "ob-bd on" } else { "ob-bd" },
                    role: "radio",
                    aria_checked: "{b == shown}",
                    onclick: move |_| crate::ui::customize::edit_look(app, move |l| l.backdrop = b),
                    span { class: "ob-bd-sw {cls}" }
                    span { "{label}" }
                }
            }
        }
        if bd == Backdrop::Colour {
            div { class: "set-card",
                crate::ui::customize::ColourRow { gradient: look.gradient, custom: look.custom.clone() }
            }
        }
        if bd == Backdrop::Photo {
            div { class: "set-card",
                crate::ui::customize::PhotoRow { look: active, media: look.media.clone() }
            }
        }
    }
}

#[component]
fn TimeStep() -> Element {
    let app = use_app();
    let t = app.t();
    let s = app.data.read().settings.clone();
    let wi = if s.week_starts_monday { 0 } else { 1 };
    let ti = if s.use_24h { 0 } else { 1 };
    let mut tz_open = use_signal(|| false);
    // Stays mounted after the first open, so closing can animate too.
    let mut tz_mounted = use_signal(|| false);
    let tz_text = tz_label(app, false, false);
    rsx! {
        div { class: "ob-q",
            h2 { Words { text: t.ob_time_q.to_string() } }
            p { class: "ob-lead", "{t.ob_time_hint}" }
        }
        div { class: "set-card",
            div { class: "srow",
                span { class: "srow-ic t-indigo", Icon { i: I::Globe, size: 14.0 } }
                div { class: "srow-text", div { class: "srow-title", "{t.time_zone}" } }
                div { class: "srow-ctl",
                    button {
                        class: if tz_open() { "tz-btn open" } else { "tz-btn" },
                        onclick: move |_| {
                            tz_mounted.set(true);
                            tz_open.set(!tz_open());
                        },
                        span { "{tz_text}" }
                        Icon { i: I::ChevronDown, size: 12.0 }
                    }
                }
            }
            // During setup the list opens right in the card (no floating menu to fall off it).
            div { class: if tz_open() { "fold tz-fold" } else { "fold tz-fold shut" },
                div { class: "fold-inner",
                    if tz_mounted() {
                        div { class: "tz-inline", TzList { second: false, add_city: false, on_done: move |_| tz_open.set(false) } }
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-red", Icon { i: I::Calendar, size: 14.0 } }
                div { class: "srow-text", div { class: "srow-title", "{t.week_starts}" } }
                div { class: "srow-ctl",
                    div { class: "segmented small", style: "--n: 2; --i: {wi};",
                        div { class: "seg-pill" }
                        button { class: if s.week_starts_monday { "seg active" } else { "seg" }, onclick: move |_| { let mut d = app.data; d.write().settings.week_starts_monday = true; }, "{t.monday}" }
                        button { class: if !s.week_starts_monday { "seg active" } else { "seg" }, onclick: move |_| { let mut d = app.data; d.write().settings.week_starts_monday = false; }, "{t.sunday}" }
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-blue", Icon { i: I::Clock, size: 14.0 } }
                div { class: "srow-text", div { class: "srow-title", "{t.time_format}" } }
                div { class: "srow-ctl",
                    div { class: "segmented small", style: "--n: 2; --i: {ti};",
                        div { class: "seg-pill" }
                        button { class: if s.use_24h { "seg active" } else { "seg" }, onclick: move |_| { let mut d = app.data; d.write().settings.use_24h = true; }, "24h" }
                        button { class: if !s.use_24h { "seg active" } else { "seg" }, onclick: move |_| { let mut d = app.data; d.write().settings.use_24h = false; }, "12h" }
                    }
                }
            }
            // Round 19 — desktop: open Mono at login (off unless switched on here or in Settings).
            if cfg!(feature = "desktop") {
                crate::ui::login_row::OpenAtLoginRow { setup: true }
            }
        }
    }
}

/// A searchable time zone picker. For the clock, "Automatic" follows the system; for the
/// second zone (`second`), the first choice is "None". `add_city` adds to the world clock.
#[component]
pub fn TimeZonePicker(#[props(default)] second: bool, #[props(default)] add_city: bool) -> Element {
    let app = use_app();
    let mut open = use_signal(|| false);
    let label = tz_label(app, second, add_city);
    rsx! {
        div { class: "tz-picker",
            button { class: if open() { "tz-btn open" } else { "tz-btn" }, onclick: move |_| open.set(!open()), span { "{label}" } Icon { i: I::ChevronDown, size: 12.0 } }
            if open() {
                div { class: "menu-scrim", onclick: move |_| open.set(false) }
                div { class: "tz-menu",
                    TzList { second, add_city, on_done: move |_| open.set(false) }
                }
            }
        }
    }
}

/// The button text of a picker: the zone and its offset, "Automatic · …", "None" or "+ Add a city".
fn tz_label(app: App, second: bool, add_city: bool) -> String {
    let t = app.t();
    let s = &app.data.read().settings;
    let current = if second { s.second_tz.clone() } else { s.time_zone.clone() };
    let system = || crate::platform::system_time_zone().unwrap_or_default().replace('_', " ");
    match &current {
        _ if add_city => format!("+ {}", t.add_city),
        Some(z) => format!("{} · {}", z.replace('_', " "), crate::platform::utc_offset(z)),
        None if second => t.none_tz.to_string(),
        None => format!("{} · {}", t.automatic, system()),
    }
}

/// Search field + list of zones (inside a drop-down, or right in the page during setup).
#[component]
fn TzList(second: bool, add_city: bool, on_done: EventHandler<()>) -> Element {
    let app = use_app();
    let t = app.t();
    let mut q = use_signal(String::new);
    let current = if second { app.data.read().settings.second_tz.clone() } else { app.data.read().settings.time_zone.clone() };
    let system = use_hook(crate::platform::system_time_zone);
    let first_label = if second { t.none_tz.to_string() } else { t.automatic.to_string() };
    let first_sub = if second { String::new() } else { system.clone().unwrap_or_default().replace('_', " ") };
    let ql = q().to_lowercase().replace(' ', "_");
    let zones: Vec<&'static str> =
        crate::platform::time_zones().into_iter().filter(|z| ql.is_empty() || z.to_lowercase().contains(&ql)).take(60).collect();
    let mut pick = move |z: Option<String>| {
        let mut d = app.data;
        if add_city {
            if let Some(z) = z {
                let mut w = d.write();
                if !w.settings.world_clock.contains(&z) && w.settings.world_clock.len() < 6 {
                    w.settings.world_clock.push(z);
                }
            }
        } else if second {
            d.write().settings.second_tz = z;
        } else {
            d.write().settings.time_zone = z;
        }
        q.set(String::new());
        on_done.call(());
    };
    rsx! {
        input {
            class: "tz-search",
            r#type: "text",
            placeholder: "{t.tz_search}",
            value: "{q}",
            // Focus without scrolling anything sideways (a scroll container would jump).
            // (Round 34: not under a finger, as the name field above: the list is there to tap.)
            onmounted: move |_| { if !crate::platform::touch_only() { document::eval("requestAnimationFrame(() => { const e = document.querySelector('.tz-search'); if (e) e.focus({ preventScroll: true }); });"); } },
            oninput: move |e| q.set(e.value()),
            onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
        }
        div { class: "tz-list",
            if !add_city {
                button { class: if current.is_none() { "tz-item on" } else { "tz-item" }, onclick: move |_| pick(None),
                    span { "{first_label}" }
                    span { class: "tz-off", "{first_sub}" }
                }
            }
            for z in zones {
                button {
                    key: "{z}",
                    class: if current.as_deref() == Some(z) { "tz-item on" } else { "tz-item" },
                    onclick: move |_| pick(Some(z.to_string())),
                    span { "{z.replace('_', \" \")}" }
                    span { class: "tz-off", "{crate::platform::utc_offset(z)}" }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The tour
// ---------------------------------------------------------------------------

/// (selector of the element to point at, title, text)
fn slides(app: App) -> Vec<(&'static str, &'static str, &'static str)> {
    let t = app.t();
    // Round 19 — on a touch screen the first and the views slide name no keys.
    let touch = crate::platform::touch_only();
    // Round 19 — a phone has no search field in the toolbar (style.css hides it at ≤640 px):
    // the first slide points at "+" instead, and the second speaks of fingers.
    let phone = crate::platform::viewport_width().is_some_and(|w| w <= 640.0);
    vec![
        if phone {
            (".plus-wrap .icon-btn.primary", t.tour_quick_t, t.tour_quick_phone)
        } else {
            (".search-btn", t.tour_quick_t, if touch { t.tour_quick_touch } else { t.tour_quick_d })
        },
        if touch { (".stage", t.tour_drag_touch_t, t.tour_drag_touch) } else { (".stage", t.tour_drag_t, t.tour_drag_d) },
        (".cat-filter", t.tour_cals_t, t.tour_cals_d),
        (".tb-center .segmented", t.tour_views_t, if touch { t.tour_views_touch } else { t.tour_views_d }),
        (".sb-settings", t.tour_custom_t, t.tour_custom_d),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Default)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    vw: f64,
    vh: f64,
    /// Round 29 — the app's own padding (left, right, top): at least the screen's safe area
    /// (an iPhone's notch or Dynamic Island, at its side when the phone is on its side).
    #[serde(default)]
    sl: f64,
    #[serde(default)]
    sr: f64,
    #[serde(default)]
    st: f64,
}

/// Where the tour's card goes for a spotlight on `r`, as inline style (left / top / translate).
/// It keeps 16 px from the window's edges, and clear of the safe area (6 px past the app's own
/// padding: on a computer that is 10 px or less, so nothing changes there).
fn tour_card_place(r: Rect) -> String {
    let lo = 16f64.max(r.sl + 6.0);
    let hi = 16f64.max(r.sr + 6.0);
    let top_min = 16f64.max(r.st + 6.0);
    // Round 19 — never wider than the screen (a 320 px phone): style.css, .tour-card.
    // Round 34 — a phone upright takes its width, up to 400 px (320 left a wide phone's Russian
    // "Skip tour" on two lines); style.css, Round 34.
    let cw = (r.vw - lo - hi).min(if r.vw <= 640.0 { 400.0 } else { 320.0 });
    let left = (r.x + r.w / 2.0 - cw / 2.0).clamp(lo, (r.vw - cw - hi).max(lo));
    if r.h > r.vh * 0.6 {
        // A big area (the grid): the card sits inside it, centred.
        format!("left: {}px; top: {}px; translate: 0 -50%;", (r.x + r.w / 2.0 - cw / 2.0).max(lo), r.y + r.h / 2.0)
    } else if r.y + r.h + 220.0 < r.vh {
        format!("left: {left}px; top: {}px; translate: 0 0;", r.y + r.h + 18.0)
    } else {
        format!("left: {left}px; top: {}px; translate: 0 -100%;", (r.y - 18.0).max(top_min))
    }
}

/// End the tour with its fade-out (buttons, Escape, Enter on the last slide).
pub fn end_tour(app: App) {
    if app.ui.peek().tour.is_none() || app.ui.peek().tour_closing {
        return;
    }
    app.with_ui(|u| u.tour_closing = true);
    spawn(async move {
        crate::platform::sleep_ms(320).await;
        // Round 19 — on narrow screens the tour opened the sidebar drawer for its slides: the
        // calendar comes back uncovered.
        let narrow = crate::platform::viewport_width().is_some_and(|w| w <= 980.0);
        app.with_ui(|u| {
            u.tour = None;
            u.tour_closing = false;
            if narrow {
                u.sidebar = false;
            }
        });
    });
}

#[component]
pub fn Tour() -> Element {
    let app = use_app();
    let tour = app.ui.read().tour;
    match tour {
        Some(i) => rsx! { TourBody { i } },
        None => rsx! {},
    }
}

#[component]
fn TourBody(i: usize) -> Element {
    let app = use_app();
    let t = app.t();
    let all = slides(app);
    let n = all.len();
    let i = i.min(n - 1);
    let (sel, title, text) = all[i];
    // The spotlight keeps the previous slide's place until the new one is measured, so it
    // glides from element to element instead of blinking out and in.
    let mut rect = use_signal(|| None::<Rect>);
    let closing = app.ui.read().tour_closing;
    // Window resized / full screen / phone rotated: measure again.
    let mut resized = use_signal(|| 0u32);
    use_hook(move || {
        spawn(async move {
            let mut ev = document::eval(
                "let t = 0; addEventListener('resize', () => { clearTimeout(t); t = setTimeout(() => dioxus.send(1), 120); });
                 await new Promise(() => {});",
            );
            while ev.recv::<i32>().await.is_ok() {
                *resized.write() += 1;
            }
        });
    });
    // Only the latest measurement may move the light (a quick Next must not let the previous
    // slide's late measurement pull it back).
    let mut job = use_signal(|| None::<dioxus::core::Task>);
    let size = resized();
    use_effect(use_reactive!(|sel, i, size| {
        let _ = size;
        if let Some(old) = job.write().take() {
            old.cancel();
        }
        // On narrow screens the sidebar is a drawer over the calendar: open it only for the
        // slides that point into it.
        if crate::platform::viewport_width().is_some_and(|w| w <= 980.0) {
            let inside = matches!(i, 2 | 4);
            if app.ui.peek().sidebar != inside {
                app.with_ui(|u| u.sidebar = inside);
            }
        }
        let task = spawn(async move {
            // Hidden things (a closed sidebar, off screen) get no spotlight: the card is centred.
            // A list low in the sidebar is scrolled into view first.
            let js = format!(
                "await new Promise(r => requestAnimationFrame(r)); \
                 const e = document.querySelector('{sel}'); if (!e || e.closest('.sidebar.closed')) return null; \
                 e.scrollIntoView({{ block: 'nearest' }}); \
                 await new Promise(r => requestAnimationFrame(r)); \
                 const r = e.getBoundingClientRect(); \
                 if (r.width < 4 || r.height < 4 || r.right < 0 || r.bottom < 0 || r.x > innerWidth || r.y > innerHeight - 24) return null; \
                 const a = getComputedStyle(document.querySelector('.app') || document.body); \
                 return {{x: r.x, y: r.y, w: r.width, h: r.height, vw: innerWidth, vh: innerHeight, \
                   sl: parseFloat(a.paddingLeft) || 0, sr: parseFloat(a.paddingRight) || 0, st: parseFloat(a.paddingTop) || 0}};"
            );
            // Measure right away, and again after a sidebar slide-in may have finished.
            for wait in [0, 450] {
                if wait > 0 {
                    crate::platform::sleep_ms(wait).await;
                }
                if let Ok(v) = document::eval(&js).join::<Option<Rect>>().await {
                    if *rect.peek() != v {
                        rect.set(v);
                    }
                }
            }
        });
        job.set(Some(task));
    }));
    // Fade out, then end the tour.
    let close = move || end_tour(app);
    let step = t.step_of.replace("{n}", &(i + 1).to_string()).replace("{m}", &n.to_string());
    // Spotlight + card. Both always use left/top (+ translate), so every change can glide.
    let (hole, card) = match rect() {
        Some(r) => {
            let pad = 8.0;
            // Keep the spotlight on screen (a tall list may run past the window).
            let bottom = (r.y + r.h).min(r.vh - 12.0);
            let r = Rect { h: (bottom - r.y).max(8.0), ..r };
            let hole = format!("left: {}px; top: {}px; width: {}px; height: {}px;", r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad);
            (hole, tour_card_place(r))
        }
        // Nothing to point at: the light closes to a point in the middle, the card is centred.
        None => ("left: 50%; top: 50%; width: 0px; height: 0px;".to_string(), "left: 50%; top: 50%; translate: -50% -50%;".to_string()),
    };
    let lit = rect().is_some();
    rsx! {
        div { class: if closing { "tour closing" } else { "tour" },
            div { class: if lit { "tour-hole" } else { "tour-hole dark" }, style: "{hole}" }
            div { class: "tour-card glass", style: "{card}",
                // Only the words change from slide to slide; they fade in as the light arrives.
                div { class: "tour-text", key: "{i}",
                    div { class: "tour-step", "{step}" }
                    h3 { "{title}" }
                    p { "{crate::ui::keys::keys(text)}" }
                }
                div { class: "tour-foot",
                    button { class: "link-btn", onclick: move |_| close(), "{t.skip_tour}" }
                    span { class: "spacer" }
                    if i > 0 {
                        button { class: "ghost-btn", onclick: move |_| app.with_ui(|u| u.tour = Some(i - 1)), "{t.back}" }
                    }
                    if i + 1 < n {
                        button { class: "primary-btn", onclick: move |_| app.with_ui(|u| u.tour = Some(i + 1)), "{t.next_btn}" }
                    } else {
                        button { class: "primary-btn", onclick: move |_| close(), "{t.done}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{Calendar, Data, Lang};

    /// Round 19 — Continue goes on only with an answer: a name that is more than spaces, and at
    /// least one use picked; the welcome and time steps always have one.
    #[test]
    fn continue_needs_an_answer() {
        for lang in [Lang::En, Lang::Ru] {
            let t = &crate::i18n::locale(lang).tr;
            let mut d = Data::default();
            d.calendars.retain(|c| super::use_options(t).iter().all(|(n, _)| c.name != *n));
            use super::Step;
            for s in [Step::Welcome, Step::Time, Step::Icon, Step::Look, Step::Fx] {
                assert!(super::answered(&d, t, s), "{s:?}");
            }
            d.settings.name = "   ".into();
            assert!(!super::answered(&d, t, Step::Name));
            d.settings.name = " Anna ".into();
            assert!(super::answered(&d, t, Step::Name));
            assert!(!super::answered(&d, t, Step::Uses));
            d.calendars.push(Calendar { id: 999, name: t.use_sport.to_string(), ..Default::default() });
            assert!(super::answered(&d, t, Step::Uses));
        }
    }

    /// Round 45 — the steps: the welcome first, the look and the effect (the window onto the
    /// app) last, only the name and the uses skippable.
    #[test]
    fn steps_in_order() {
        use super::{steps, Step};
        let all = steps();
        assert_eq!(all.first(), Some(&Step::Welcome));
        assert!(all.iter().rev().take(2).all(|s| s.peek()));
        assert_eq!(all.iter().filter(|s| s.peek()).count(), 2);
        assert_eq!(all.iter().filter(|s| s.skippable()).copied().collect::<Vec<_>>(), vec![Step::Name, Step::Uses]);
        let mut names: Vec<&str> = all.iter().map(|s| s.attr()).collect();
        names.dedup();
        assert_eq!(names.len(), all.len());
        // Round 45 — the icon step in the apps, before the look.
        assert_eq!(all.contains(&Step::Icon), cfg!(feature = "desktop"));
        if let Some(i) = all.iter().position(|s| *s == Step::Icon) {
            assert_eq!(all[i - 1], Step::Time);
            assert_eq!(all[i + 1], Step::Look);
        }
    }

    /// Round 29 — the tour's card keeps clear of a phone's notch / Dynamic Island (the app's
    /// padding, which is at least the safe area); on a computer (padding 10 px) it is placed as
    /// before: 16 px from the window's edges.
    #[test]
    fn tour_card_keeps_clear_of_the_safe_area() {
        use super::{tour_card_place, Rect};
        let left = |s: String| s.split("left: ").nth(1).and_then(|v| v.split("px").next()).and_then(|v| v.parse::<f64>().ok()).unwrap();
        let top = |s: String| s.split("top: ").nth(1).and_then(|v| v.split("px").next()).and_then(|v| v.parse::<f64>().ok()).unwrap();
        // A computer: a target at the left edge, one at the right edge, one at the bottom.
        let desk = Rect { vw: 1440.0, vh: 900.0, sl: 10.0, sr: 10.0, st: 10.0, ..Default::default() };
        assert_eq!(left(tour_card_place(Rect { x: 0.0, y: 100.0, w: 40.0, h: 40.0, ..desk })), 16.0);
        assert_eq!(left(tour_card_place(Rect { x: 1400.0, y: 100.0, w: 40.0, h: 40.0, ..desk })), 1440.0 - 320.0 - 16.0);
        assert_eq!(top(tour_card_place(Rect { x: 100.0, y: 20.0, w: 40.0, h: 870.0 * 0.5, ..desk })), 20.0 + 435.0 + 18.0);
        // An iPhone on its side: 62 px of safe area at each side.
        let phone = Rect { vw: 874.0, vh: 402.0, sl: 62.0, sr: 62.0, st: 10.0, ..Default::default() };
        let l = left(tour_card_place(Rect { x: 62.0, y: 36.0, w: 252.0, h: 300.0, ..phone }));
        assert!(l >= 68.0, "left {l}");
        let r = left(tour_card_place(Rect { x: 800.0, y: 20.0, w: 30.0, h: 30.0, ..phone })) + 320.0;
        assert!(r <= 874.0 - 68.0, "right {r}");
        // Upright: no side insets, the card spans the screen less 16 px each side.
        let up = Rect { vw: 375.0, vh: 812.0, sl: 6.0, sr: 6.0, st: 50.0, ..Default::default() };
        assert_eq!(left(tour_card_place(Rect { x: 300.0, y: 60.0, w: 40.0, h: 40.0, ..up })), 16.0);
        // (Round 34: a wide phone's card is as wide as it, less 16 px each side, up to 400 px.)
        let wide = Rect { vw: 440.0, vh: 956.0, sl: 6.0, sr: 6.0, st: 62.0, ..Default::default() };
        assert_eq!(left(tour_card_place(Rect { x: 400.0, y: 60.0, w: 40.0, h: 40.0, ..wide })), 440.0 - 400.0 - 16.0);
        assert!(top(tour_card_place(Rect { x: 20.0, y: 700.0, w: 100.0, h: 60.0, ..up })) >= 56.0);
    }
}
