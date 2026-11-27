//! Settings → Effects: living effects across the app — water on the glass, black ink smoke,
//! a violet-black storm — each with its own tuning, kept per look. The page side (effects.js)
//! draws them: a soft field under the glass, what lives along the panels' edges (a film of
//! water and drops, pooled ink) and small bursts where you press a button.
//!
//! How finely they are drawn (Quality) is one setting for every effect; "Auto" follows the
//! power source, which the page learns as `html.on-battery` (desktop: asked from the system
//! about once a minute, see `use_power_state`; web: the browser's battery API).

use dioxus::prelude::*;

use crate::model::{parse_hex, Effects, FxKind, FxQuality, FxTune};
use crate::state::{use_app, App};
use crate::ui::customize::edit_look;
use crate::ui::icons::{Icon, I};

const FX_JS: &str = include_str!("effects.js");

/// Each effect's colours to pick from (the first is its own). Water's are soft, clear
/// tints (it is mostly light and refraction, never neon); the smoke's first is a dusky violet.
pub fn colours(k: FxKind) -> &'static [&'static str] {
    match k {
        FxKind::Magic => &["#8b83a6", "#8a8f99", "#4f8a83", "#a35d5d", "#5a6fa8"],
        FxKind::Storm => &["#8b5cf6", "#c084fc", "#e05cf0", "#6366f1", "#38bdf8"],
        _ => &["#7fc8dc", "#5fb8b0", "#6d9fd6", "#cfe4ec", "#86c4a0"],
    }
}

/// The colour effect `k` shows with this tuning ("#rrggbb").
fn colour_of(k: FxKind, t: &FxTune) -> String {
    match parse_hex(&t.colour) {
        Some((r, g, b)) => format!("#{r:02x}{g:02x}{b:02x}"),
        None => colours(k)[0].to_string(),
    }
}

/// What the page needs to know, as JSON.
pub fn config_json(fx: &Effects, quality: FxQuality) -> String {
    let k = fx.kind;
    let t = fx.tune(k);
    serde_json::json!({
        "kind": k.attr(),
        "strength": t.strength,
        "speed": t.speed,
        "size": t.size,
        "density": t.density,
        "colour": colour_of(k, t),
        "edges": t.edges,
        "back": t.back,
        "clicks": t.clicks,
        "flash": t.flash,
        "click_size": t.click_size,
        "click_any": t.click_any,
        "back_strength": t.back_strength,
        "edge_width": t.edge_width,
        "rain": t.rain,
        "smoke": t.smoke,
        "tendrils": t.tendrils,
        "flash_rate": t.flash_rate,
        "quality": quality.attr(),
    })
    .to_string()
}

/// Run the active look's effect (called once from `Root`).
pub fn use_effects(app: App) {
    use_hook(|| {
        document::eval(FX_JS);
    });
    let cfg = use_memo(move || {
        let s = &app.data.read().settings;
        config_json(&s.active_look().fx, s.fx_quality)
    });
    use_effect(move || {
        let c = cfg();
        document::eval(&format!("if (window.__monoFx) window.__monoFx.set({c}); else window.__monoFxPending = {c};"));
    });
    #[cfg(not(target_arch = "wasm32"))]
    use_power_state();
}

/// Desktop: plugged in or on battery, asked from the system now and then about once a minute
/// (one quick call), told to the page only when it changes. Unknown: the page's own guess
/// (plugged in) stands.
#[cfg(not(target_arch = "wasm32"))]
fn use_power_state() {
    use_future(|| async {
        let mut told: Option<bool> = None;
        loop {
            if let Some(b) = crate::platform::on_battery() {
                if told != Some(b) {
                    told = Some(b);
                    document::eval(&format!("if (window.__monoFx) window.__monoFx.power({b}); else window.__monoFxPower = {b};"));
                }
            }
            crate::platform::sleep_ms(60_000).await;
        }
    });
}

fn edit_fx(app: App, f: impl FnOnce(&mut Effects)) {
    edit_look(app, |l| f(&mut l.fx));
}

fn edit_tune(app: App, k: FxKind, f: impl FnOnce(&mut FxTune)) {
    edit_fx(app, move |e| f(e.tune_mut(k)));
}

/// Quality is the device's, for every look.
fn set_quality(app: App, q: FxQuality) {
    crate::state::user_changed();
    let mut data = app.data;
    data.write().settings.fx_quality = q;
}

/// A sample burst in the live preview (after the new tuning has reached the page).
fn sample_burst() {
    document::eval("window.__monoFx && window.__monoFx.sample()");
}

#[component]
pub fn EffectsTab() -> Element {
    let app = use_app();
    let t = app.t();
    let (fx, saver, quality) = {
        let s = &app.data.read().settings;
        (s.active_look().fx, s.battery_saver, s.fx_quality)
    };
    let k = fx.kind;
    let tune = fx.tune(k).clone();
    let colour = colour_of(k, &tune);
    let cards = FxKind::ALL.map(|x| {
        (x, match x {
            FxKind::Off => t.fx_off,
            FxKind::Water => t.fx_water,
            FxKind::Magic => t.fx_magic,
            FxKind::Storm => t.fx_storm,
        })
    });
    let about = match k {
        FxKind::Water => t.fx_water_desc,
        FxKind::Magic => t.fx_magic_desc,
        FxKind::Storm => t.tap(t.fx_storm_desc, t.fx_storm_desc_tap),
        FxKind::Off => "",
    };
    let pct = |v: u8| t.pct.replace("{n}", &v.to_string());
    let levels: Vec<(u8, String)> = FxQuality::ALL
        .iter()
        .enumerate()
        .map(|(i, q)| {
            (i as u8, match q {
                FxQuality::Auto => t.fx_q_auto,
                FxQuality::Best => t.fx_q_best,
                FxQuality::Balanced => t.fx_q_balanced,
                FxQuality::Saver => t.fx_q_saver,
            }
            .to_string())
        })
        .collect();
    let level = FxQuality::ALL.iter().position(|q| *q == quality).unwrap_or(0) as u8;
    let level_desc = match quality {
        FxQuality::Auto => t.fx_q_auto_desc,
        FxQuality::Best => t.fx_q_best_desc,
        FxQuality::Balanced => t.fx_q_balanced_desc,
        FxQuality::Saver => t.fx_q_saver_desc,
    };
    rsx! {
        div { class: "set-desc", "{t.tap(t.fx_desc, t.fx_desc_tap)}" }
        div { class: "fx-cards", "data-sid": "fx", role: "radiogroup", aria_label: "{t.fx_tab}",
            for (x, name) in cards {
                button {
                    key: "{x.attr()}",
                    class: if x == k { "fx-card on fx-{x.attr()}" } else { "fx-card fx-{x.attr()}" },
                    role: "radio",
                    aria_checked: "{x == k}",
                    onclick: move |_| edit_fx(app, move |e| e.kind = x),
                    span { class: "fx-art",
                        span { class: "fx-art-p side" }
                        span { class: "fx-art-p main" }
                        span { class: "fx-art-glint" }
                    }
                    span { class: "fx-name", "{name}" }
                }
            }
        }
        if k != FxKind::Off {
            // A small stage that shows the effect live (the app behind follows too).
            div { class: "fx-preview fx-k-{k.attr()}", class: if !tune.clicks { "quiet" }, style: "--fx-c: {colour};",
                canvas { class: "fx-prev-bg", aria_hidden: "true" }
                div { class: "fx-mini side", "data-fx-panel": "1",
                    span { class: "fx-mini-line w70" }
                    span { class: "fx-mini-line w45" }
                    span { class: "fx-mini-line w60" }
                    span { class: "fx-mini-line w35" }
                }
                div { class: "fx-mini main", "data-fx-panel": "1",
                    span { class: "fx-mini-ev a" }
                    span { class: "fx-mini-ev b" }
                    span { class: "fx-mini-ev c" }
                    button { class: "fx-mini-btn", r#type: "button", aria_label: "{t.tap(t.fx_try, t.fx_try_tap)}",
                        // (Nothing to try while presses make no burst: out of the Tab order then.)
                        tabindex: if !tune.clicks { "-1" }, aria_hidden: if !tune.clicks { "true" },
                        Icon { i: I::Wand, size: 15.0 }
                    }
                }
                // (Round 39: only while presses make bursts; they are off unless chosen.)
                if tune.clicks {
                    div { class: "fx-try", "{t.tap(t.fx_try, t.fx_try_tap)}" }
                }
            }
            div { class: "fx-about", "{about}" }

            div { class: "set-section-title", "{t.fx_where}" }
            div { class: "set-card",
                FxSwitch { sid: "fx_edges", icon: I::Sidebar, tint: "t-blue", label: t.fx_edges.to_string(), desc: t.fx_edges_desc.to_string(), on: tune.edges,
                    onflip: move |v: bool| edit_tune(app, k, move |x| x.edges = v) }
                FxSwitch { sid: "fx_back", icon: I::Sun, tint: "t-indigo", label: t.fx_back.to_string(), desc: t.fx_back_desc.to_string(), on: tune.back,
                    onflip: move |v: bool| edit_tune(app, k, move |x| x.back = v) }
                FxSwitch { sid: "fx_clicks", icon: I::Target, tint: "t-pink", label: t.tap(t.fx_clicks, t.fx_clicks_tap).to_string(), desc: t.fx_clicks_desc.to_string(), on: tune.clicks,
                    onflip: move |v: bool| edit_tune(app, k, move |x| x.clicks = v) }
                // What a press does, right under the switch that turns it on.
                if tune.clicks {
                    FxSlider { sid: "fx_click_size", icon: I::Ripple, tint: "t-pink", label: t.tap(t.fx_click_size, t.fx_click_size_tap).to_string(), desc: t.fx_click_size_desc.to_string(),
                        min: 25, max: 200, value: tune.click_size, shown: pct(tune.click_size), sample: true,
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.click_size = v) }
                    FxChoice { sid: "fx_click_where", icon: I::Cursor, tint: "t-pink", label: t.fx_click_where.to_string(),
                        options: vec![(0u8, t.fx_click_buttons.to_string()), (1, t.tap(t.fx_click_any, t.fx_click_any_tap).to_string())], value: tune.click_any as u8,
                        onpick: move |v: u8| edit_tune(app, k, move |x| x.click_any = v == 1) }
                }
                if k == FxKind::Storm {
                    FxSwitch { sid: "fx_flash", icon: I::Bolt, tint: "t-purple", label: t.fx_flash.to_string(), desc: t.fx_flash_desc.to_string(), on: tune.flash,
                        onflip: move |v: bool| edit_tune(app, k, move |x| x.flash = v) }
                    if tune.flash {
                        FxSlider { sid: "fx_flash_rate", icon: I::Bolt, tint: "t-purple", label: t.fx_flash_rate.to_string(), desc: t.fx_flash_rate_desc.to_string(),
                            min: 25, max: 250, value: tune.flash_rate, shown: pct(tune.flash_rate),
                            onchange: move |v: u8| edit_tune(app, k, move |x| x.flash_rate = v) }
                    }
                }
            }

            div { class: "set-section-title", "{t.fx_tune}" }
            div { class: "set-card",
                FxSlider { sid: "fx_strength", icon: I::Sparkle, tint: "t-orange", label: t.fx_strength.to_string(), min: 10, max: 200, value: tune.strength, shown: pct(tune.strength),
                    onchange: move |v: u8| edit_tune(app, k, move |x| x.strength = v) }
                if tune.back {
                    FxSlider { sid: "fx_back_str", icon: I::Sun, tint: "t-indigo", label: t.fx_back_str.to_string(), desc: t.fx_back_str_desc.to_string(),
                        min: 10, max: 200, value: tune.back_strength, shown: pct(tune.back_strength),
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.back_strength = v) }
                }
                FxSlider { sid: "fx_speed", home: "50,100,150", icon: I::Bolt, tint: "t-red", label: t.speed.to_string(), min: 25, max: 200, value: tune.speed, shown: pct(tune.speed),
                    onchange: move |v: u8| edit_tune(app, k, move |x| x.speed = v) }
                FxSlider { sid: "fx_size", icon: I::Widget, tint: "t-teal", label: t.fx_size.to_string(), min: 50, max: 200, value: tune.size, shown: pct(tune.size),
                    onchange: move |v: u8| edit_tune(app, k, move |x| x.size = v) }
                if tune.edges {
                    FxSlider { sid: "fx_edge_w", icon: I::Sidebar, tint: "t-blue", label: t.fx_edge_w.to_string(), desc: t.fx_edge_w_desc.to_string(),
                        min: 50, max: 200, value: tune.edge_width, shown: pct(tune.edge_width),
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.edge_width = v) }
                }
                FxSlider { sid: "fx_density", icon: I::Star, tint: "t-yellow", label: t.fx_density.to_string(), min: 0, max: 200, value: tune.density, shown: pct(tune.density),
                    onchange: move |v: u8| edit_tune(app, k, move |x| x.density = v) }
                if k == FxKind::Water && tune.edges {
                    FxSlider { sid: "fx_rain", icon: I::Drop, tint: "t-teal", label: t.fx_rain.to_string(), desc: t.fx_rain_desc.to_string(),
                        min: 0, max: 200, value: tune.rain, shown: pct(tune.rain),
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.rain = v) }
                }
                if k == FxKind::Magic && tune.back {
                    FxSlider { sid: "fx_smoke", icon: I::Moon, tint: "t-grey", label: t.fx_smoke.to_string(), desc: t.fx_smoke_desc.to_string(),
                        min: 25, max: 200, value: tune.smoke, shown: pct(tune.smoke),
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.smoke = v) }
                }
                if k == FxKind::Magic && tune.edges {
                    FxSlider { sid: "fx_tendrils", icon: I::Wand, tint: "t-purple", label: t.fx_tendrils.to_string(), desc: t.fx_tendrils_desc.to_string(),
                        min: 25, max: 200, value: tune.tendrils, shown: pct(tune.tendrils),
                        onchange: move |v: u8| edit_tune(app, k, move |x| x.tendrils = v) }
                }
                FxColours { kind: k, colour: colour.clone(), own: !tune.colour.is_empty() && !colours(k).iter().any(|c| c.eq_ignore_ascii_case(&colour)) }
            }
            div { class: "fx-foot",
                button { class: "ghost-btn small", onclick: move |_| edit_tune(app, k, |x| *x = FxTune::default()),
                    Icon { i: I::Refresh, size: 13.0 }
                    "{t.fx_reset}"
                }
            }

            // How finely every effect is drawn (this device; not part of "Reset effect").
            div { class: "set-section-title", "{t.fx_quality_sec}" }
            div { class: "set-card",
                div { class: "srow fx-quality", "data-sid": "fx_quality",
                    span { class: "srow-ic t-green", Icon { i: I::Gauge, size: 14.0 } }
                    div { class: "srow-text",
                        div { class: "srow-title", "{t.fx_quality}" }
                        div { class: "srow-desc", "{level_desc}" }
                    }
                    div { class: "srow-ctl",
                        FxSegs { options: levels, value: level, wide: true,
                            onpick: move |v: u8| set_quality(app, FxQuality::ALL[(v as usize).min(3)]) }
                    }
                }
            }
        }
        div { class: "fx-notes",
            if saver {
                div { class: "fx-note", Icon { i: I::Bolt, size: 12.0 } span { "{t.fx_saver_note}" } }
            }
            div { class: "fx-note fx-reduced", Icon { i: I::Info, size: 12.0 } span { "{t.fx_reduced_note}" } }
            if k != FxKind::Off {
                div { class: "fx-note", Icon { i: I::Moon, size: 12.0 } span { "{t.fx_energy_note}" } }
            }
        }
    }
}

#[component]
fn FxSwitch(icon: I, tint: &'static str, label: String, desc: String, on: bool, onflip: EventHandler<bool>, #[props(default)] sid: Option<&'static str>) -> Element {
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title", "{label}" }
                div { class: "srow-desc", "{desc}" }
            }
            div { class: "srow-ctl",
                button {
                    class: if on { "switch on" } else { "switch" },
                    role: "switch",
                    aria_checked: "{on}",
                    aria_label: "{label}",
                    onclick: move |_| onflip.call(!on),
                    span { class: "knob" }
                }
            }
        }
    }
}

/// A slider row. `desc`: a short hint under the title. `sample`: letting go of it (or clicking
/// its track) plays a burst in the live preview. Every slider here is a percentage: dragging is
/// pulled onto multiples of 5 and harder onto `home` (100 %, as the effect was made; the speed
/// also ½× and 1½×) — src/ui/magnet.js.
#[component]
fn FxSlider(
    icon: I,
    tint: &'static str,
    label: String,
    min: u8,
    max: u8,
    value: u8,
    shown: String,
    onchange: EventHandler<u8>,
    #[props(default)] sid: Option<&'static str>,
    #[props(default)] desc: Option<String>,
    #[props(default)] sample: bool,
    #[props(default = "100")] home: &'static str,
) -> Element {
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title", "{label}" }
                if let Some(d) = desc {
                    div { class: "srow-desc", "{d}" }
                }
            }
            div { class: "srow-ctl slider-ctl",
                input {
                    r#type: "range",
                    min: "{min}",
                    max: "{max}",
                    value: "{value}",
                    "data-snap": super::magnet::EVERY_5,
                    "data-snap-at": home,
                    aria_label: "{label}",
                    aria_valuetext: "{shown}",
                    oninput: move |e| {
                        if let Ok(v) = e.value().parse::<i32>() {
                            onchange.call(v.clamp(min as i32, max as i32) as u8);
                        }
                    },
                    onchange: move |e| {
                        if let Ok(v) = e.value().parse::<i32>() {
                            onchange.call(v.clamp(min as i32, max as i32) as u8);
                        }
                        if sample {
                            sample_burst();
                        }
                    },
                }
                span { class: "slider-val", "{shown}" }
            }
        }
    }
}

/// A row with a small segmented choice.
#[component]
fn FxChoice(icon: I, tint: &'static str, label: String, options: Vec<(u8, String)>, value: u8, onpick: EventHandler<u8>, #[props(default)] sid: Option<&'static str>) -> Element {
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text", div { class: "srow-title", "{label}" } }
            div { class: "srow-ctl",
                FxSegs { options, value, onpick }
            }
        }
    }
}

/// A small segmented control (the look of Customization's).
#[component]
fn FxSegs(options: Vec<(u8, String)>, value: u8, onpick: EventHandler<u8>, #[props(default)] wide: bool) -> Element {
    let n = options.len();
    let i = options.iter().position(|(v, _)| *v == value).unwrap_or(0);
    rsx! {
        div { class: if wide { "segmented small wide" } else { "segmented small" }, style: "--n: {n}; --i: {i};", role: "radiogroup",
            div { class: "seg-pill" }
            for (v, label) in options {
                button {
                    key: "{v}",
                    class: if v == value { "seg active" } else { "seg" },
                    role: "radio",
                    aria_checked: "{v == value}",
                    onclick: move |_| onpick.call(v),
                    "{label}"
                }
            }
        }
    }
}

/// The effect's own colours and one of yours.
#[component]
fn FxColours(kind: FxKind, colour: String, own: bool) -> Element {
    let app = use_app();
    let t = app.t();
    rsx! {
        div { class: "srow", "data-sid": "fx_colour",
            span { class: "srow-ic t-purple", Icon { i: I::Palette, size: 14.0 } }
            div { class: "srow-text", div { class: "srow-title", "{t.color}" } }
            div { class: "srow-ctl swatches",
                for (i, c) in colours(kind).iter().enumerate() {
                    button {
                        key: "{i}",
                        class: if !own && c.eq_ignore_ascii_case(&colour) { "swatch on" } else { "swatch" },
                        style: "--sw-a: {c}; --sw-b: {c};",
                        aria_label: "{t.color} {i + 1}",
                        aria_pressed: "{!own && c.eq_ignore_ascii_case(&colour)}",
                        onclick: move |_| edit_tune(app, kind, move |x| x.colour = if i == 0 { String::new() } else { c.to_string() }),
                    }
                }
                label {
                    class: if own { "swatch own on" } else { "swatch own" },
                    style: "--sw-a: {colour}; --sw-b: {colour};",
                    title: "{t.custom_colour}",
                    input {
                        r#type: "color",
                        class: "hidden-file",
                        aria_label: "{t.custom_colour}",
                        value: "{colour}",
                        oninput: move |e| { let v = e.value(); edit_tune(app, kind, move |x| x.colour = v); },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Look, Settings};

    #[test]
    fn effects_read_leniently() {
        // Old looks have none: off, every tuning at its defaults.
        let l = Look::from_value(&serde_json::json!({ "name": "A" }));
        assert_eq!(l.fx, Effects::default());
        assert_eq!(l.fx.kind, FxKind::Off);
        // A newer effect, words for numbers, values out of range: never unreadable.
        let l = Look::from_value(&serde_json::json!({ "fx": {
            "kind": "Aurora",
            "water": { "strength": 900, "speed": "fast", "colour": "blue", "edges": false },
            "storm": { "size": 10, "density": 150, "colour": "#AABBCC", "flash": false },
            "magic": 7
        } }));
        assert_eq!(l.fx.kind, FxKind::Off);
        assert_eq!(l.fx.water.strength, 200);
        assert_eq!(l.fx.water.speed, 100);
        assert_eq!(l.fx.water.colour, "");
        assert!(!l.fx.water.edges && l.fx.water.back);
        assert_eq!(l.fx.storm.size, 50);
        assert_eq!(l.fx.storm.density, 150);
        assert!(!l.fx.storm.flash);
        assert_eq!(l.fx.magic, FxTune::default());
        // A round trip keeps it; a look without effects doesn't write any.
        let mut l = Look::default();
        assert!(serde_json::to_value(&l).unwrap().get("fx").is_none());
        l.fx.kind = FxKind::Storm;
        l.fx.storm.colour = "#c084fc".into();
        let back: Look = serde_json::from_value(serde_json::to_value(&l).unwrap()).unwrap();
        assert_eq!(back.fx, l.fx);
    }

    #[test]
    fn round_15_options_default_and_read_leniently() {
        // A tuning saved before them: every new option at its default (clicks a bit smaller).
        let old = FxTune::from_value(&serde_json::json!({ "strength": 120, "edges": true }));
        assert_eq!(old.strength, 120);
        assert_eq!(old.click_size, 70);
        assert!(!old.click_any);
        assert_eq!((old.back_strength, old.edge_width, old.rain, old.smoke, old.tendrils, old.flash_rate), (100, 100, 100, 100, 100, 100));
        // Out of range, wrong types: clamped or left at the default; the rest still reads.
        let t = FxTune::from_value(&serde_json::json!({
            "click_size": 5, "click_any": "yes", "back_strength": 900, "edge_width": 20,
            "rain": -3, "smoke": 210, "tendrils": "long", "flash_rate": 400, "speed": 150
        }));
        assert_eq!(t.click_size, 25);
        assert!(!t.click_any);
        assert_eq!(t.back_strength, 200);
        assert_eq!(t.edge_width, 50);
        assert_eq!(t.rain, 0);
        assert_eq!(t.smoke, 200);
        assert_eq!(t.tendrils, 100);
        assert_eq!(t.flash_rate, 250);
        assert_eq!(t.speed, 150);
        // A round trip keeps them.
        let mut fx = Effects::default();
        fx.kind = FxKind::Magic;
        fx.magic.click_size = 140;
        fx.magic.click_any = true;
        fx.magic.tendrils = 180;
        let back: Effects = serde_json::from_value(serde_json::to_value(&fx).unwrap()).unwrap();
        assert_eq!(back, fx);
    }

    #[test]
    fn quality_is_a_setting_of_its_own() {
        // Old settings: Auto, and Auto isn't written.
        let s = Settings::from_value(serde_json::json!({}));
        assert_eq!(s.fx_quality, FxQuality::Auto);
        assert!(serde_json::to_value(&s).unwrap().get("fx_quality").is_none());
        let mut s = Settings::default();
        s.fx_quality = FxQuality::Balanced;
        let back = Settings::from_value(serde_json::to_value(&s).unwrap());
        assert_eq!(back.fx_quality, FxQuality::Balanced);
        // A level from a newer version: Auto, and the other settings stay.
        let s = Settings::from_value(serde_json::json!({ "fx_quality": "Ultra", "text_size": 110 }));
        assert_eq!(s.fx_quality, FxQuality::Auto);
        assert_eq!(s.text_size, 110);
    }

    #[test]
    fn page_config() {
        let mut fx = Effects::default();
        fx.kind = FxKind::Water;
        let v: serde_json::Value = serde_json::from_str(&config_json(&fx, FxQuality::Auto)).unwrap();
        assert_eq!(v["kind"], "water");
        assert_eq!(v["colour"], colours(FxKind::Water)[0]);
        assert_eq!(v["click_size"], 70);
        // (Round 39: no bursts unless chosen, for every effect.)
        assert_eq!(v["clicks"], false);
        for k in [FxKind::Magic, FxKind::Storm] {
            fx.kind = k;
            assert_eq!(serde_json::from_str::<serde_json::Value>(&config_json(&fx, FxQuality::Auto)).unwrap()["clicks"], false, "{k:?}");
        }
        fx.kind = FxKind::Water;
        assert_eq!(v["quality"], "auto");
        fx.water.colour = "#ABCDEF".into();
        fx.water.rain = 40;
        let v: serde_json::Value = serde_json::from_str(&config_json(&fx, FxQuality::Saver)).unwrap();
        assert_eq!(v["colour"], "#abcdef");
        assert_eq!(v["rain"], 40);
        assert_eq!(v["quality"], "saver");
    }

    /// Round 39 — a sheet, a card or the editor coming or going never changes the effects in one
    /// frame, and the field keeps the page's only WebGL context (the previews are 2D copies).
    #[test]
    fn overlays_ease_the_effects_and_the_field_keeps_one_context() {
        assert!(FX_JS.contains("function overlaysMoved(now)"), "panels read every frame while one comes or goes");
        assert!(FX_JS.contains("if (hidden || !(op > 0.02)) continue;"), "a panel from its first faint frame");
        assert!(FX_JS.contains("p.cut = Math.min(1, p.op);"), "a cut as far as the panel shows");
        assert!(FX_JS.contains("const gone = [], GONE = 320, MS = 0.32;"), "a gone panel's cut fades, the sheet's share eases");
        assert!(FX_JS.contains("under = 1 - (mSet ? 1 : 0.65) * me"), "none under Settings, a third under other sheets");
        assert_eq!(FX_JS.matches("getContext('webgl'").count(), 1, "one WebGL context");
        assert!(FX_JS.contains("field.addEventListener('webglcontextlost', (e) => { e.preventDefault(); gl = null; holdField(); });"));
    }

    /// Round 39, final pass — the editor's edges rest at most a third a frame, but the sidebar's
    /// slide still rests them at once: slower, its ink stood over the calendar as it started.
    #[test]
    fn sidebar_slide_rests_its_edges_at_once() {
        assert!(FX_JS.contains("holdK = held ? Math.max(0, holdK - (ig ? Math.min(rdt, 0.04) : rdt) / 0.12)"));
    }
}
