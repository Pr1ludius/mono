//! First run: a short setup (welcome + language, name, time) and then a five-slide tour that
//! dims the app and points at the main features one by one.

use dioxus::prelude::*;
use serde::Deserialize;

use crate::i18n::locale;
use crate::model::Lang;
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

// Round 43 — a fifth step: a living effect, or none (the default).
const STEPS: usize = 5;

/// The setup sheet shown until `settings.onboarded`.
#[component]
pub fn Onboarding() -> Element {
    let app = use_app();
    if app.data.read().settings.onboarded {
        return rsx! {};
    }
    rsx! { OnboardingBody {} }
}

#[component]
fn OnboardingBody() -> Element {
    let app = use_app();
    let t = app.t();
    let mut step = use_signal(|| 0usize);
    let cur = step();
    // Round 19 — Continue needs an answer on the steps that ask for one (a name; at least one
    // use); only Skip goes on without one. Asked without an answer, the question shakes once
    // and a short hint says what is missing (`need`, until the step changes). The language and
    // the time step start with a valid choice, so Continue always works there.
    let mut need = use_signal(|| false);
    let answered = answered(&app.data.read(), t, cur);
    let mut go = move |to: usize| {
        need.set(false);
        step.set(to);
    };
    // Looks at the data as it is now (Enter can come right after the last letter typed).
    let mut next = move || {
        if self::answered(&app.data.peek(), t, cur) {
            if cur == 1 {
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
            nudge(if cur == 1 { ".onboard .ob-input" } else { ".onboard .ob-uses" });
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
    rsx! {
        div { class: "onboard",
            onmounted: move |_| { document::eval(OB_GLIDE_JS); },
            div { class: "onboard-card glass", key: "{cur}",
                div { class: "ob-dots",
                    for i in 0..STEPS { span { class: if i == cur { "on" } else if i < cur { "done" } else { "" } } }
                }
                // Round 29 — the question in a box of its own: on a short screen (a phone, a
                // phone on its side) it scrolls between the dots and the buttons (style.css,
                // "Round 29"); elsewhere the box is not drawn (display: contents).
                div { class: "ob-body",
                    match cur {
                        0 => rsx! { Welcome {} },
                        1 => rsx! { NameStep { need: show_need, on_next: move |_| next() } },
                        2 => rsx! { UseStep { need: show_need } },
                        3 => rsx! { TimeStep {} },
                        _ => rsx! { FxStep {} },
                    }
                }
                div { class: "ob-foot",
                    if cur > 0 {
                        button { class: "ghost-btn", onclick: move |_| go(cur - 1), "{t.back}" }
                    }
                    span { class: "spacer" }
                    if cur == 1 || cur == 2 {
                        button { class: "link-btn", onclick: move |_| go(cur + 1), "{t.skip}" }
                    }
                    if cur + 1 < STEPS {
                        button { class: "primary-btn big", onclick: move |_| next(), "{t.continue_btn}" }
                    } else {
                        button { class: "primary-btn big", onclick: move |_| finish(), "{t.start_btn}" }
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

/// Round 19 — a question asked without an answer shakes once (short, sideways; reduced
/// motion and battery saver keep only the red outline and the hint) and the name field gets
/// the focus back. The Web Animations API rather than a class: the re-render that adds the
/// outline sets the element's classes and would wipe a class added here.
fn nudge(sel: &str) {
    document::eval(&format!(
        "requestAnimationFrame(() => {{ const e = document.querySelector('{sel}'); if (!e) return; \
           if (e.tagName === 'INPUT' && !matchMedia('(hover: none) and (pointer: coarse)').matches) e.focus({{ preventScroll: true }}); \
           const h = document.documentElement; \
           if (matchMedia('(prefers-reduced-motion: reduce)').matches || h.classList.contains('low-power') || h.classList.contains('idle') || !e.animate) return; \
           e.animate([{{ transform: 'translateX(0)' }}, {{ transform: 'translateX(-7px)', offset: .18 }}, {{ transform: 'translateX(6px)', offset: .38 }}, \
             {{ transform: 'translateX(-4px)', offset: .58 }}, {{ transform: 'translateX(2px)', offset: .78 }}, {{ transform: 'translateX(0)' }}], \
             {{ duration: 360, easing: 'cubic-bezier(.36, .07, .19, .97)' }}); }});"
    ));
}

/// Round 19 — has the step's question an answer (Continue may go on)?
fn answered(d: &crate::model::Data, t: &'static crate::i18n::Tr, step: usize) -> bool {
    match step {
        1 => !d.settings.name.trim().is_empty(),
        2 => use_options(t).iter().any(|(n, _)| d.calendars.iter().any(|c| c.name == *n)),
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
            crate::ui::brand::BrandMark { size: "big" }
            h1 { "{t.ob_welcome}" }
            p { "{t.ob_tagline}" }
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
            span { class: "ob-q-ic t-blue", Icon { i: I::People, size: 20.0 } }
            h2 { "{t.ob_name_q}" }
            p { "{t.ob_name_hint}" }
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
            span { class: "ob-q-ic t-orange", Icon { i: I::Calendar, size: 20.0 } }
            h2 { "{t.ob_use_q}" }
            p { "{t.ob_use_hint}" }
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
        })
    });
    rsx! {
        div { class: "ob-q",
            span { class: "ob-q-ic t-purple", Icon { i: I::Wand, size: 20.0 } }
            h2 { "{t.ob_fx_q}" }
            p { "{t.ob_fx_hint}" }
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
            span { class: "ob-q-ic t-red", Icon { i: I::Clock, size: 20.0 } }
            h2 { "{t.ob_time_q}" }
            p { "{t.ob_time_hint}" }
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
            assert!(super::answered(&d, t, 0) && super::answered(&d, t, 3));
            d.settings.name = "   ".into();
            assert!(!super::answered(&d, t, 1));
            d.settings.name = " Anna ".into();
            assert!(super::answered(&d, t, 1));
            assert!(!super::answered(&d, t, 2));
            d.calendars.push(Calendar { id: 999, name: t.use_sport.to_string(), ..Default::default() });
            assert!(super::answered(&d, t, 2));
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
