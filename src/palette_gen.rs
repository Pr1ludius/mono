//! The user's own palettes (Settings → Appearance): from a handful of colours to the full set
//! of palette variables, light and dark. The same maths as `assets/palettes.py` (OKLCH, the
//! calm calendar hues, the contrast check), done at run time and applied as a small style sheet
//! for `html[data-palette="custom-<id>"]`.

use crate::model::{parse_colour, Contrast, CustomPalette, Palette, Settings};

/// sRGB, 0–1 per channel.
pub type Rgb = [f64; 3];

const WHITE: Rgb = [1.0, 1.0, 1.0];

fn lin(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn enc(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn to_lab(c: Rgb) -> [f64; 3] {
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// Oklab → linear sRGB (may fall outside 0–1).
fn lab_to_lin(lab: [f64; 3]) -> [f64; 3] {
    let [l_, a, b] = lab;
    let l = (l_ + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (l_ - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (l_ - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

fn from_lab(lab: [f64; 3]) -> Rgb {
    lab_to_lin(lab).map(|c| enc(c.max(0.0)).clamp(0.0, 1.0))
}

/// OKLCH → sRGB, lowering chroma until the colour fits (like `_oklch` in palettes.py).
pub fn oklch(l: f64, c: f64, h: f64) -> Rgb {
    let (sin, cos) = h.to_radians().sin_cos();
    let mut c = c.max(0.0);
    loop {
        let lin = lab_to_lin([l, c * cos, c * sin]);
        if lin.iter().all(|v| (-1e-4..=1.0 + 1e-4).contains(v)) || c <= 0.001 {
            return lin.map(|v| enc(v.max(0.0)).clamp(0.0, 1.0));
        }
        c -= 0.002;
    }
}

/// sRGB → (L, C, h°).
pub fn to_lch(c: Rgb) -> (f64, f64, f64) {
    let [l, a, b] = to_lab(c);
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    (l, a.hypot(b), h)
}

/// Like CSS `color-mix(in oklab, c a, bg)`.
pub fn mix(c: Rgb, bg: Rgb, a: f64) -> Rgb {
    let (x, y) = (to_lab(c), to_lab(bg));
    from_lab([0, 1, 2].map(|i| x[i] * a + y[i] * (1.0 - a)))
}

fn luminance(c: Rgb) -> f64 {
    let [r, g, b] = c.map(lin);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG contrast ratio.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", byte(c[0]), byte(c[1]), byte(c[2]))
}

fn triplet(c: Rgb) -> String {
    format!("{}, {}, {}", byte(c[0]), byte(c[1]), byte(c[2]))
}

fn rgba(c: Rgb, a: f64) -> String {
    format!("rgba({}, {}, {}, {:.2})", byte(c[0]), byte(c[1]), byte(c[2]), a)
}

pub fn rgb_of(s: &str) -> Option<Rgb> {
    parse_colour(s).map(|(r, g, b)| [r, g, b].map(|v| f64::from(v) / 255.0))
}

/// The shortest turn from hue `a` to hue `b`, in degrees (−180…180).
fn hue_delta(a: f64, b: f64) -> f64 {
    (b - a + 540.0).rem_euclid(360.0) - 180.0
}

/// The twelve calendar hues of palettes.py (OKLCH hue°, relative chroma): blue, green,
/// indigo, orange, pink, grey, sky, yellow, brown, mint, red, purple.
const HUES: [(f64, f64); 12] = [
    (255.0, 1.0),
    (150.0, 0.9),
    (282.0, 0.95),
    (58.0, 1.0),
    (8.0, 0.95),
    (260.0, 0.06),
    (228.0, 0.9),
    (92.0, 0.9),
    (62.0, 0.45),
    (182.0, 0.8),
    (27.0, 1.0),
    (318.0, 0.9),
];

/// One appearance (light or dark) of a generated palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    /// The frame (sidebar, toolbar), the calendar sheet a notch lighter, the base events mix into.
    pub bg: Rgb,
    pub grid: Rgb,
    pub base: Rgb,
    pub fg: Rgb,
    pub ink: Rgb,
    /// Glass tint and its opacity.
    pub glass: (Rgb, f64),
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub now: Rgb,
    /// How much of a calendar's colour an event's fill takes (percent).
    pub ev_a: u8,
    /// The three glow lights (colour, alpha).
    pub blobs: [(Rgb, f64); 3],
    /// Calendar colour slots: (bar, text on the event fill).
    pub slots: [(Rgb, Rgb); 12],
}

fn level(c: Contrast) -> usize {
    match c {
        Contrast::Soft => 0,
        Contrast::Standard => 1,
        Contrast::High => 2,
    }
}

/// A glow light that shows on a dark frame (a near-black glow would be invisible).
fn glow(c: Rgb) -> Rgb {
    let (l, ch, h) = to_lch(c);
    oklch(l.max(0.58), ch, h)
}

/// Build one appearance of `p`.
pub fn generate(p: &CustomPalette, dark: bool) -> Set {
    let d = CustomPalette::default();
    let col = |s: &str, fallback: &str| rgb_of(s).or_else(|| rgb_of(fallback)).unwrap_or([0.5; 3]);
    let (_, bc, bh) = to_lch(col(&p.base, &d.base));
    let (al, ac, ah) = to_lch(col(&p.accent, &d.accent));
    let (g1, g2) = (col(&p.glow1, &d.glow1), col(&p.glow2, &d.glow2));
    let k = level(p.contrast);

    // Surfaces: the base colour's hue, its chroma tamed (a tint, not a paint job).
    let sc = if dark { (bc * 0.34).min(0.036) } else { (bc * 0.3).min(0.032) };
    let (bg, grid, base, glass, fg, ink) = if dark {
        let l = [0.235, 0.21, 0.185][k];
        let grid = oklch(l + [0.02, 0.024, 0.03][k], sc, bh);
        (
            oklch(l, sc, bh),
            grid,
            oklch(l + 0.062, sc * 1.1, bh),
            (oklch(l + 0.05, sc * 1.15, bh), if p.matte { 0.97 } else { 0.58 }),
            oklch([0.865, 0.915, 0.965][k], (sc * 0.5).min(0.018), bh),
            oklch(0.985, (sc * 0.4).min(0.014), bh),
        )
    } else {
        let grid = oklch([0.948, 0.955, 0.965][k], sc * 0.7, bh);
        (
            oklch([0.905, 0.912, 0.92][k], sc, bh),
            grid,
            grid,
            (oklch(0.945, sc * 0.8, bh), if p.matte { 0.97 } else { 0.68 }),
            oklch([0.36, 0.27, 0.18][k], (sc * 0.8).min(0.03), bh),
            oklch([0.24, 0.16, 0.08][k], (sc * 0.9).min(0.034), bh),
        )
    };

    // Accent: its hue and chroma, at a lightness that reads on this appearance.
    let accent = oklch(if dark { al.clamp(0.68, 0.82) } else { al.clamp(0.46, 0.6) }, ac, ah);
    let dark_ink = if dark { bg } else { oklch(0.2, sc, bh) };
    let on_accent = if contrast(accent, WHITE) >= contrast(accent, dark_ink) { WHITE } else { dark_ink };
    // A grey accent keeps a muted red "now" line (as Graphite does).
    let now = if ac < 0.04 { oklch(if dark { 0.66 } else { 0.57 }, 0.15, 27.0) } else { accent };
    let ev_a = if dark { [18, 22, 28][k] } else { [13, 16, 21][k] };

    // Calendar colours: the twelve calm hues, nudged a little towards the base colour so they
    // sit in harmony with it, each with text that passes the contrast check on its fill.
    let pull = if bc > 0.02 { 0.14 * (bc / 0.08).min(1.0) } else { 0.0 };
    let cs = [0.82, 1.0, 1.1][k];
    let target = if p.contrast == Contrast::High { 6.0 } else { 4.5 };
    let slots = HUES.map(|(h, kk)| {
        let h = (h + hue_delta(h, bh) * pull).rem_euclid(360.0);
        let (bar_l, bar_c, mut txt_l, txt_c) = if dark { (0.72, 0.125, 0.87, 0.06) } else { (0.61, 0.15, 0.42, 0.10) };
        let txt_c = if kk > 0.1 { txt_c * kk.max(0.3) } else { 0.012 };
        let bar = oklch(bar_l, bar_c * kk * cs, h);
        let fill = mix(bar, base, f64::from(ev_a) / 100.0);
        let mut text = oklch(txt_l, txt_c, h);
        for _ in 0..80 {
            if contrast(text, fill) >= target {
                break;
            }
            txt_l = if dark { (txt_l + 0.01).min(1.0) } else { (txt_l - 0.01).max(0.0) };
            text = oklch(txt_l, txt_c, h);
        }
        (bar, text)
    });

    let m = if p.matte { 0.6 } else { 1.0 };
    let blobs = if dark {
        let (a, b) = (glow(g1), glow(g2));
        [(a, 0.22 * m), (b, 0.15 * m), (mix(a, b, 0.5), 0.1 * m)]
    } else {
        [(mix(g1, WHITE, 0.3), 0.75 * m), (g2, 0.14 * m), (g1, 0.12 * m)]
    };

    Set { bg, grid, base, fg, ink, glass, accent, on_accent, now, ev_a, blobs, slots }
}

/// The style sheet of one palette: the same `--p-*` variables as the built-in palettes in
/// style.css (which then pick the light or dark set), plus the matte panels if asked for.
pub fn css(p: &CustomPalette) -> String {
    let attr = Palette::Custom(p.id).attr();
    let mut out = format!("[data-palette=\"{attr}\"] {{\n");
    for (m, s) in [("d", generate(p, true)), ("l", generate(p, false))] {
        let mut v = |k: &str, val: String| out.push_str(&format!("  --p-{k}-{m}: {val};\n"));
        v("bg", hex(s.bg));
        v("fg", triplet(s.fg));
        v("ink", triplet(s.ink));
        v("glass", rgba(s.glass.0, s.glass.1));
        v("accent", hex(s.accent));
        v("on-accent", hex(s.on_accent));
        v("now", hex(s.now));
        v("primary", hex(s.accent));
        v("on-primary", hex(s.on_accent));
        v("ev-a", format!("{}%", s.ev_a));
        v("ev-base", hex(s.base));
        v("grid", hex(s.grid));
        for (i, (c, a)) in s.blobs.iter().enumerate() {
            v(&format!("blob{}", i + 1), rgba(*c, *a));
        }
        for (i, (c, t)) in s.slots.iter().enumerate() {
            v(&i.to_string(), hex(*c));
            v(&format!("{i}-t"), hex(*t));
        }
    }
    out.push_str("}\n");
    if p.matte {
        // Opaque panels, no blur (like Paper, without its grain and serif).
        out.push_str(&format!(
            "html[data-palette=\"{attr}\"] .glass {{ background: var(--bg); -webkit-backdrop-filter: none; backdrop-filter: none; border-color: rgba(var(--ink), .1); }}\n\
             html[data-palette=\"{attr}\"] .glass::before {{ display: none; }}\n\
             html[data-palette=\"{attr}\"][data-palette][data-theme] .stage {{ background: var(--grid-bg); }}\n"
        ));
    }
    out
}

/// All of the user's palettes, one style sheet.
pub fn all_css(list: &[CustomPalette]) -> String {
    list.iter().map(css).collect()
}

/// The palette `settings.palette` points to, if it is one of the user's.
pub fn active(settings: &Settings) -> Option<&CustomPalette> {
    match settings.palette {
        Palette::Custom(id) => settings.custom_palettes.iter().find(|p| p.id == id),
        _ => None,
    }
}

/// The window's background before the page paints.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn frame_bg(settings: &Settings, dark: bool) -> (u8, u8, u8) {
    match active(settings) {
        Some(p) => {
            let c = generate(p, dark).bg;
            (byte(c[0]), byte(c[1]), byte(c[2]))
        }
        None => settings.palette.bg(dark),
    }
}

/// The menu bar's calendar dots for the user's own palette (None: a built-in one).
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn dots(settings: &Settings, dark: bool) -> Option<[u32; 12]> {
    let s = generate(active(settings)?, dark);
    Some(s.slots.map(|(c, _)| (u32::from(byte(c[0])) << 16) | (u32::from(byte(c[1])) << 8) | u32::from(byte(c[2]))))
}

/// JS that puts the palettes' style sheet in place (`<style id="mono-pal">`, after style.css)
/// and keeps a copy with the frame colours in localStorage ("mono.pal") for index.html's
/// start-up script, so the first frame already wears the palette.
pub fn style_js(list: &[CustomPalette]) -> String {
    let css = all_css(list);
    let bg: serde_json::Map<String, serde_json::Value> = list
        .iter()
        .map(|p| {
            let attr = Palette::Custom(p.id).attr().to_string();
            (attr, serde_json::json!([hex(generate(p, true).bg), hex(generate(p, false).bg)]))
        })
        .collect();
    let saved = serde_json::json!({ "css": css, "bg": bg }).to_string();
    let css_js = serde_json::Value::String(css).to_string();
    let saved_js = serde_json::Value::String(saved).to_string();
    format!(
        "(function(){{let s=document.getElementById('mono-pal');if(!s){{s=document.createElement('style');s.id='mono-pal';document.head.appendChild(s);}}\
         if(s.textContent!=={css_js})s.textContent={css_js};try{{localStorage.setItem('mono.pal',{saved_js});}}catch(e){{}}}})();"
    )
}

/// JS for the editor's live preview: `p` as it is being edited, over the saved style sheet
/// (None: the preview ends).
pub fn live_js(p: Option<&CustomPalette>) -> String {
    match p {
        Some(p) => {
            let css_js = serde_json::Value::String(css(p)).to_string();
            format!(
                "(function(){{let s=document.getElementById('mono-pal-live');if(!s){{s=document.createElement('style');s.id='mono-pal-live';document.head.appendChild(s);}}s.textContent={css_js};}})();"
            )
        }
        None => "document.getElementById('mono-pal-live')?.remove();".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(base: &str, accent: &str, contrast: Contrast) -> CustomPalette {
        CustomPalette { base: base.into(), accent: accent.into(), contrast, ..Default::default() }
    }

    #[test]
    fn oklch_round_trips() {
        for c in [[0.2, 0.4, 0.8], [0.9, 0.85, 0.7], [0.1, 0.1, 0.1], [1.0, 1.0, 1.0]] {
            let (l, ch, h) = to_lch(c);
            let back = oklch(l, ch, h);
            for i in 0..3 {
                assert!((back[i] - c[i]).abs() < 0.01, "{c:?} → {back:?}");
            }
        }
        // Out of gamut: chroma goes down until it fits.
        let c = oklch(0.7, 0.4, 150.0);
        assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn matches_the_python_generator() {
        // _oklch(.66,.17,27) in palettes.py (Glass's dark accent).
        assert_eq!(hex(oklch(0.66, 0.17, 27.0)), "#E86156");
        assert!((contrast(WHITE, [0.0; 3]) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn text_passes_the_contrast_check_everywhere() {
        let bases = ["#6E6E73", "#46546E", "#6B4F3A", "#FFD400", "#00FF66", "#000000", "#FFFFFF"];
        let accents = ["#5B8DEF", "#FFFFFF", "#000000", "#E0A33A"];
        for b in bases {
            for a in accents {
                for c in [Contrast::Soft, Contrast::Standard, Contrast::High] {
                    let p = pal(b, a, c);
                    for dark in [true, false] {
                        let s = generate(&p, dark);
                        let need = if c == Contrast::High { 6.0 } else { 4.5 };
                        for (i, (bar, text)) in s.slots.iter().enumerate() {
                            let fill = mix(*bar, s.base, f64::from(s.ev_a) / 100.0);
                            assert!(contrast(*text, fill) >= need - 0.05, "{b} {a} {c:?} dark={dark} slot {i}");
                        }
                        // Body text on the frame and the sheet, the accent's label on the accent.
                        assert!(contrast(s.fg, s.bg) >= 7.0, "{b} {c:?} dark={dark}");
                        assert!(contrast(s.fg, s.grid) >= 7.0, "{b} {c:?} dark={dark}");
                        assert!(contrast(s.on_accent, s.accent) >= 3.0, "{a} dark={dark}");
                    }
                }
            }
        }
    }

    #[test]
    fn surfaces_step_and_follow_the_base_hue() {
        let p = pal("#2F3D5E", "#5B8DEF", Contrast::Standard);
        let d = generate(&p, true);
        let l = generate(&p, false);
        assert!(to_lch(d.grid).0 > to_lch(d.bg).0 && to_lch(d.base).0 > to_lch(d.grid).0);
        assert!(to_lch(l.grid).0 > to_lch(l.bg).0);
        // A blue base gives bluish surfaces.
        let (_, c, h) = to_lch(d.bg);
        assert!(c > 0.01 && hue_delta(h, 265.0).abs() < 30.0, "{c} {h}");
        // A grey base stays neutral.
        let g = generate(&pal("#808080", "#5B8DEF", Contrast::Standard), true);
        assert!(to_lch(g.bg).1 < 0.005);
    }

    #[test]
    fn css_has_every_variable_for_both_appearances() {
        let mut p = pal("#6B4F3A", "#E0A33A", Contrast::Standard);
        p.id = 2;
        let css = css(&p);
        assert!(css.starts_with("[data-palette=\"custom-2\"] {"));
        for m in ["d", "l"] {
            for k in ["bg", "fg", "ink", "glass", "accent", "on-accent", "now", "primary", "on-primary", "ev-a", "ev-base", "grid", "blob1", "blob2", "blob3", "0", "11", "11-t"] {
                assert!(css.contains(&format!("--p-{k}-{m}: ")), "{k}-{m}");
            }
        }
        assert!(!css.contains(".glass"));
        p.matte = true;
        assert!(super::css(&p).contains("backdrop-filter: none"));
    }

    #[test]
    fn odd_values_fall_back() {
        let p = CustomPalette { base: "teal".into(), accent: "".into(), glow1: "#12".into(), ..Default::default() };
        let s = generate(&p, true);
        assert_eq!(s, generate(&CustomPalette::default(), true));
        let mut st = Settings::default();
        st.palette = Palette::Custom(5);
        assert_eq!(frame_bg(&st, true), Palette::Glass.bg(true));
        assert!(dots(&st, true).is_none());
    }

    #[test]
    fn saved_palettes_load_leniently() {
        let v = serde_json::json!({
            "palette": { "Custom": 1 },
            "custom_palettes": [
                { "id": 1, "name": "Mine", "base": "#abc", "accent": 7, "glow1": "#112233", "glow2": "nope", "matte": true, "contrast": "High" },
                { "id": 1, "name": "Same id" },
                { "name": "No id" },
                "junk",
                { "id": 99 },
                { "id": 2, "contrast": "Extreme" },
                { "id": 3 },
                { "id": 4 }
            ]
        });
        let s = Settings::from_value(v);
        assert_eq!(s.palette, Palette::Custom(1));
        assert_eq!(s.custom_palettes.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2, 3]);
        let p = &s.custom_palettes[0];
        assert_eq!((p.base.as_str(), p.accent.as_str(), p.glow1.as_str()), ("#AABBCC", CustomPalette::default().accent.as_str(), "#112233"));
        assert!(p.matte && p.contrast == Contrast::High);
        assert_eq!(s.custom_palettes[1].contrast, Contrast::Standard);
        assert_eq!(active(&s).map(|p| p.name.as_str()), Some("Mine"));
        // A palette this version doesn't know: the default, the rest of the settings stay.
        let s = Settings::from_value(serde_json::json!({ "palette": { "Gradient": [1, 2] }, "use_24h": false }));
        assert_eq!(s.palette, Palette::default());
        assert!(!s.use_24h);
        // Round trip.
        let mut s = Settings::default();
        s.custom_palettes.push(CustomPalette { id: 2, name: "Wood-ish".into(), ..Default::default() });
        s.palette = Palette::Custom(2);
        let back = Settings::from_value(serde_json::to_value(&s).unwrap());
        assert_eq!(back, s);
    }
}
