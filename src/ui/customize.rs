//! Settings → Customization: three saved "looks" — background (glow, plain, colour gradient,
//! photo, GIF or video), style (font, texture) and layout. Everything edits the active look and
//! applies live (see `ui::backdrop`). Below them, the interface sounds (the same in every look,
//! see `sound`). Settings → Sidebar (`SidebarTab`, round 17) arranges the active look's sidebar.

use dioxus::prelude::*;

use crate::model::{Backdrop, BlockSize, Corners, Density, Depth, EventStyle, Focus, FontStyle, GridLines, Look, Motion, NowLine, Palette, SoundChoice, SoundPack, SoundSource, Texture, TodayMark, ACCENTS, CUSTOM_GRADIENT, GRADIENTS, SPEEDS};
use crate::sound::Sound;
use crate::state::{use_app, App};
use crate::ui::backdrop;
use crate::ui::icons::{Icon, I};

/// Does the "Rounded" font look rounded here? It is the system's rounded face (`ui-rounded`:
/// Safari and the Mac app). Chrome, Edge, Firefox and the Windows app have none and would
/// show System instead, so there the choice isn't offered. Found out once at start.
pub static ROUNDED_FONT: GlobalSignal<bool> = Signal::global(|| true);

/// Text measured in the rounded faces against a plain fallback: the same width everywhere
/// means the browser knows none of them.
pub fn detect_rounded_font() {
    spawn(async move {
        let mut ev = document::eval(
            "const c = document.createElement('canvas').getContext('2d');
             const w = (f) => { c.font = '40px ' + f; return c.measureText('Mono 0123456789 abcdefghijklmnop ЖжЯяШш').width; };
             const base = w('monospace');
             dioxus.send(!c || w('ui-rounded, monospace') !== base || w('\"SF Pro Rounded\", monospace') !== base);",
        );
        if let Ok(false) = ev.recv::<bool>().await {
            *ROUNDED_FONT.write() = false;
        }
    });
}

/// Change the active look.
pub fn edit_look(app: App, f: impl FnOnce(&mut Look)) {
    crate::state::user_changed();
    let mut data = app.data;
    let mut d = data.write();
    let i = d.settings.look.min(2);
    while d.settings.looks.len() < 3 {
        d.settings.looks.push(Look::default());
    }
    f(&mut d.settings.looks[i]);
}

fn lower(s: impl std::fmt::Debug) -> String {
    format!("{s:?}").to_lowercase()
}

/// "Reset this look": back to the defaults at once, with Undo in the toast. Its background
/// file stays until Undo is no longer possible (see `restore_look`).
fn reset_look(app: App, i: usize) {
    let was = app.data.peek().settings.looks.get(i).cloned().unwrap_or_default();
    edit_look(app, |l| *l = Look::default());
    let seq = app.notify_look_reset(i, was);
    app.with_ui(|u| {
        u.look_reset = Some((seq, i));
        u.photo_rev += 1;
    });
    dioxus::core::spawn_forever(async move {
        // The toast (and its Undo) lasts 4.2 s.
        crate::platform::sleep_ms(4500).await;
        if app.ui.peek().look_reset == Some((seq, i)) {
            backdrop::remove(i);
            app.with_ui(|u| {
                u.look_reset = None;
                u.photo_rev += 1;
            });
        }
    });
}

/// The toast's Undo after "Reset this look": look `i` as it `was`. Its file comes back with
/// it unless a new one has taken its place meanwhile (then the new one stays).
pub fn restore_look(app: App, i: usize, mut was: Look) {
    let i = i.min(2);
    crate::state::user_changed();
    let file_kept = app.ui.peek().look_reset.is_some_and(|(_, j)| j == i);
    let mut data = app.data;
    {
        let mut d = data.write();
        while d.settings.looks.len() < 3 {
            d.settings.looks.push(Look::default());
        }
        let now = &d.settings.looks[i];
        // (A photo or video of the look's: the one on screen now stays — the file of the one
        // before may be gone. Round 44: other backgrounds come back as they were, so Undo after
        // the Christmas look brings back the glow or the colour.)
        if !file_kept && (was.backdrop == Backdrop::Photo || now.backdrop == Backdrop::Photo) {
            was.backdrop = now.backdrop;
            was.media = now.media.clone();
        }
        d.settings.looks[i] = was;
    }
    app.with_ui(|u| {
        // Round 18 — only a file coming back reloads the background (and the look's card):
        // otherwise it is the one on screen, and Undo after "Restore default sidebar" must
        // not flash it.
        if file_kept {
            u.look_reset = None;
            u.photo_rev += 1;
        }
    });
    let mut toast = app.toast;
    toast.set(None);
}

#[component]
pub fn CustomizeTab() -> Element {
    let app = use_app();
    let t = app.t();
    let (looks, active, palette, saver) = {
        let s = &app.data.read().settings;
        let mut l = s.looks.clone();
        l.resize(3, Look::default());
        (l, s.look.min(2), s.palette, s.battery_saver)
    };
    // Paper is matte: no glow, no glass, its own paper texture.
    let paper = palette == Palette::Paper;
    // Each look's still photo (is there one?) and card picture, re-read when a file changes.
    let rev = use_memo(move || app.ui.read().photo_rev);
    let files = use_memo(move || {
        let _ = rev();
        (0..3)
            .map(|i| (crate::platform::load_asset(&format!("bg-{i}")).is_some(), crate::platform::load_asset(&backdrop::thumb_key(i))))
            .collect::<Vec<_>>()
    });
    // Photos kept before card pictures existed get one.
    let mut thumbs_tried = use_signal(|| false);
    use_effect(move || {
        let f = files();
        if thumbs_tried() || !f.iter().any(|(photo, thumb)| *photo && thumb.is_none()) {
            return;
        }
        thumbs_tried.set(true);
        spawn(async move {
            let mut made = false;
            for (i, (photo, thumb)) in f.iter().enumerate() {
                if *photo && thumb.is_none() {
                    made |= backdrop::make_thumb(i).await;
                }
            }
            if made {
                app.with_ui(|u| u.photo_rev += 1);
            }
        });
    });
    let look = looks[active].clone();
    let n_label = |i: usize, l: &Look| if l.name.trim().is_empty() { t.look_n.replace("{n}", &(i + 1).to_string()) } else { l.name.clone() };
    let bd = look.backdrop;
    let moving = bd == Backdrop::Photo && !look.media.is_empty();
    // "Photo" with a file to show (until then the glow shows, and its sliders would do nothing).
    let has_file = moving || files.read().get(active).is_some_and(|f| f.0);
    // How see-through the panels are: they are solid in Battery saver, and Paper's sheets are
    // matte (only the calendar over a photo or video lets it through).
    let glass_row = !saver && (!paper || (bd == Backdrop::Photo && has_file));
    let backdrop_opts = {
        let mut v = vec![(1u8, t.bd_plain.to_string()), (3, t.color.to_string()), (2, t.bd_photo.to_string())];
        if !paper {
            v.insert(0, (0, t.bd_glow.to_string()));
        }
        v
    };
    // Paper wears its own paper texture: the same option twice would look like a dead one.
    let texture_shown = if paper && look.texture == Texture::Paper { Texture::Off } else { look.texture };
    // "Rounded" only where it differs from System (see ROUNDED_FONT).
    let rounded = ROUNDED_FONT();
    let font_opts = {
        let mut v = vec![(0u8, t.font_system.to_string()), (2, t.font_serif.to_string()), (3, t.font_mono.to_string())];
        if rounded {
            v.insert(1, (1, t.font_rounded.to_string()));
        }
        v
    };
    let settings_tab = try_use_context::<Signal<crate::ui::settings::Tab>>();
    // Fractions read the same in every language and stay short on a phone.
    let speed_label = |s: u16| match s {
        25 => "¼×".to_string(),
        50 => "½×".to_string(),
        150 => "1½×".to_string(),
        s => format!("{}×", s / 100),
    };
    rsx! {
        div { class: "set-desc", "{t.tap(t.looks_desc, t.looks_desc_tap)}" }
        div { class: "look-cards", "data-sid": "looks",
            for (i, l) in looks.iter().enumerate() {
                {
                    let label = n_label(i, l);
                    let anim = l.backdrop == Backdrop::Photo && !l.media.is_empty();
                    let (still, thumb) = files.read().get(i).cloned().unwrap_or_default();
                    let photo = l.backdrop == Backdrop::Photo;
                    // The card shows the file itself (its first frame), or the glow while
                    // there is none (like the window).
                    let thumb = thumb.filter(|_| photo && (anim || still));
                    let cls = format!(
                        "look-card bd-{} ev-{} lf-{} lt-{}{}{}{}",
                        lower(l.backdrop), lower(l.events), lower(l.font), lower(l.texture),
                        if anim { " anim" } else { "" },
                        if photo && !anim && !still { " no-file" } else if thumb.is_some() { " has-thumb" } else { "" },
                        if i == active { " on" } else { "" },
                    );
                    let (ga, gb) = l.gradient_colours();
                    let glow = l.glow_strength();
                    let pic = thumb.map(|t| format!(" --lp-photo: url(\"{t}\");")).unwrap_or_default();
                    rsx! {
                        button {
                            key: "{i}",
                            class: "{cls}",
                            style: "--lg-a: {ga}; --lg-b: {gb}; --lp-glow: {glow:.3};{pic}",
                            onclick: move |_| { crate::state::user_changed(); let mut d = app.data; d.write().settings.look = i; },
                            div { class: "look-prev",
                                div { class: "lp-side" }
                                div { class: "lp-main", span { class: "lp-ev a" } span { class: "lp-ev b" } span { class: "lp-ev c" } }
                                if anim {
                                    span { class: "lp-badge", PlayGlyph { playing: false } }
                                }
                            }
                            span { class: "look-name", "{label}" }
                        }
                    }
                }
            }
        }
        div { class: "set-card",
            div { class: "srow",
                span { class: "srow-ic t-pink", Icon { i: I::Pencil, size: 14.0 } }
                input {
                    class: "set-input grow",
                    r#type: "text",
                    maxlength: "30",
                    placeholder: "{n_label(active, &look)}",
                    value: "{look.name}",
                    oninput: move |e| { let v = e.value(); edit_look(app, move |l| l.name = v); },
                    onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                }
                button { class: "ghost-btn small", onclick: move |_| reset_look(app, active),
                    "{t.reset_look}"
                }
            }
        }

        // ---- Background ----
        div { class: "set-section-title", "{t.backdrop}" }
        div { class: "set-card",
            div { class: "srow",
                span { class: "srow-ic t-indigo", Icon { i: I::Sun, size: 14.0 } }
                div { "data-sid": "backdrop", class: "srow-text", div { class: "srow-title", "{t.backdrop}" } }
                div { class: "srow-ctl",
                    Segs { options: backdrop_opts,
                        // Paper shows the glow as what it is there: plain.
                        value: match bd { Backdrop::Glow if paper => 1, Backdrop::Glow => 0, Backdrop::Plain => 1, Backdrop::Photo => 2, Backdrop::Colour => 3 },
                        wide: true,
                        onpick: move |v: u8| edit_look(app, |l| l.backdrop = match v { 0 => Backdrop::Glow, 1 => Backdrop::Plain, 3 => Backdrop::Colour, _ => Backdrop::Photo }),
                    }
                }
            }
            if paper {
                div { class: "srow-note",
                    Icon { i: I::Info, size: 12.0 }
                    span { "{t.paper_matte_note}" }
                }
            }
            // The glow (Paper has none: its sheets are matte).
            if bd == Backdrop::Glow && !paper {
                Slider { sid: "glow", home: "100", icon: I::Sparkle, tint: "t-orange", label: t.glow_strength.to_string(), min: 20, max: 150, value: look.glow as i32, unit: "%",
                    onchange: move |v: i32| edit_look(app, |l| l.glow = v as u8) }
            }
            // Battery saver holds everything still.
            if bd == Backdrop::Glow && !paper && !saver {
                div { class: "srow",
                    span { class: "srow-ic t-teal", Icon { i: I::Repeat, size: 14.0 } }
                    div { "data-sid": "bg_motion", class: "srow-text", div { class: "srow-title", "{t.motion}" } }
                    div { class: "srow-ctl",
                        Segs { options: vec![(0u8, t.motion_still.to_string()), (1, t.motion_slow.to_string()), (2, t.motion_normal.to_string())],
                            value: match look.motion { Motion::Still => 0, Motion::Slow => 1, Motion::Normal => 2 },
                            onpick: move |v: u8| edit_look(app, |l| l.motion = match v { 0 => Motion::Still, 1 => Motion::Slow, _ => Motion::Normal }),
                        }
                    }
                }
            }
            if bd == Backdrop::Colour {
                ColourRow { gradient: look.gradient, custom: look.custom.clone() }
                // Battery saver holds everything still.
                if !saver {
                    SwitchRow { sid: "drift", icon: I::Repeat, tint: "t-teal", label: t.drift.to_string(), desc: t.drift_desc.to_string(), on: look.drift,
                        onflip: move |v: bool| edit_look(app, move |l| l.drift = v) }
                }
            }
            if bd == Backdrop::Photo {
                PhotoRow { look: active, media: look.media.clone() }
                if !has_file {
                    div { class: "srow-note",
                        Icon { i: I::Info, size: 12.0 }
                        span { "{t.photo_no_file}" }
                    }
                }
                if moving {
                    div { class: "srow",
                        span { class: "srow-ic t-red", Icon { i: I::Bolt, size: 14.0 } }
                        div { class: "srow-text", div { class: "srow-title", "{t.speed}" } }
                        div { class: "srow-ctl",
                            Segs { options: SPEEDS.iter().enumerate().map(|(i, s)| (i as u8, speed_label(*s))).collect::<Vec<_>>(),
                                value: SPEEDS.iter().position(|s| *s == look.speed).unwrap_or(2) as u8,
                                wide: true,
                                onpick: move |v: u8| edit_look(app, move |l| l.speed = SPEEDS[(v as usize).min(SPEEDS.len() - 1)]),
                            }
                            button {
                                class: if look.paused { "round-btn" } else { "round-btn on" },
                                title: if look.paused { "{t.play}" } else { "{t.pause}" },
                                aria_label: if look.paused { "{t.play}" } else { "{t.pause}" },
                                onclick: move |_| edit_look(app, |l| l.paused = !l.paused),
                                PlayGlyph { playing: !look.paused }
                            }
                        }
                    }
                    // A video's own sound, off unless turned on (it fades in and out).
                    if look.media.starts_with("video/") {
                        SwitchRow { sid: "video_sound", icon: I::Speaker, tint: "t-pink", label: t.video_sound.to_string(), desc: t.video_sound_desc.to_string(), on: look.video_sound,
                            onflip: move |v: bool| edit_look(app, move |l| l.video_sound = v) }
                        if look.video_sound {
                            Slider { sid: "video_volume", icon: I::Speaker, tint: "t-blue", label: t.snd_volume.to_string(), min: 0, max: 100, value: look.video_vol as i32, unit: "%",
                                onchange: move |v: i32| edit_look(app, move |l| l.video_vol = v as u8) }
                        }
                        VideoNote { look: active }
                    }
                    div { class: "srow-note",
                        Icon { i: I::Bolt, size: 12.0 }
                        span { "{t.anim_energy}" }
                    }
                }
            }
            // How the file is shown (only once there is one).
            if bd == Backdrop::Photo && has_file {
                Slider { sid: "brightness", home: "0", icon: I::Sun, tint: "t-yellow", label: t.brightness.to_string(), min: -50, max: 50, value: look.bright as i32, unit: "",
                    shown: signed(look.bright as i32),
                    onchange: move |v: i32| edit_look(app, |l| l.bright = v as i8) }
                Slider { sid: "saturation", home: "100", icon: I::Palette, tint: "t-pink", label: t.saturation.to_string(), min: 0, max: 200, value: look.sat as i32, unit: "%",
                    onchange: move |v: i32| edit_look(app, |l| l.sat = v as u8) }
                Slider { sid: "blur", icon: I::Eye, tint: "t-blue", label: t.blur.to_string(), min: 0, max: 40, value: look.blur as i32, unit: "px",
                    onchange: move |v: i32| edit_look(app, |l| l.blur = v as u8) }
                div { class: "srow",
                    span { class: "srow-ic t-grey", Icon { i: I::Target, size: 14.0 } }
                    div { "data-sid": "position", class: "srow-text", div { class: "srow-title", "{t.position}" } }
                    div { class: "srow-ctl",
                        Segs { options: vec![(0u8, t.pos_top.to_string()), (1, t.pos_center.to_string()), (2, t.pos_bottom.to_string())],
                            value: match look.focus { Focus::Top => 0, Focus::Center => 1, Focus::Bottom => 2 },
                            onpick: move |v: u8| edit_look(app, |l| l.focus = match v { 0 => Focus::Top, 1 => Focus::Center, _ => Focus::Bottom }),
                        }
                    }
                }
            }
            if glass_row {
                Slider { sid: "glass", icon: I::Sidebar, tint: "t-green", label: t.glass_strength.to_string(), min: 20, max: 95, value: look.glass as i32, unit: "%",
                    onchange: move |v: i32| edit_look(app, |l| l.glass = v as u8) }
            }
            if saver {
                div { class: "srow-note",
                    Icon { i: I::Bolt, size: 12.0 }
                    span {
                        "{t.saver_on_note} "
                        if let Some(tab) = settings_tab {
                            button { class: "link-btn note-link", onclick: move |_| crate::ui::settings::open_row(tab, crate::ui::settings::Tab::Appearance, "battery"),
                                "{t.appearance}"
                                Icon { i: I::ChevronRight, size: 11.0 }
                            }
                        }
                    }
                }
            }
        }

        // ---- Style ----
        div { class: "set-section-title", "{t.style_section}" }
        div { class: "set-card",
            div { class: "srow",
                span { class: "srow-ic t-indigo", Icon { i: I::Pencil, size: 14.0 } }
                div { "data-sid": "font", class: "srow-text", div { class: "srow-title", "{t.font}" } }
                div { class: "srow-ctl",
                    Segs { options: font_opts,
                        // Where Rounded isn't offered, a look that has it (e.g. made on a Mac) shows System.
                        value: match look.font { FontStyle::System => 0, FontStyle::Rounded => if rounded { 1 } else { 0 }, FontStyle::Serif => 2, FontStyle::Mono => 3 },
                        wide: true,
                        fonts: true,
                        onpick: move |v: u8| edit_look(app, |l| l.font = match v { 1 => FontStyle::Rounded, 2 => FontStyle::Serif, 3 => FontStyle::Mono, _ => FontStyle::System }),
                    }
                }
            }
            div { class: "srow tex-head", "data-sid": "texture",
                span { class: "srow-ic t-brown", Icon { i: I::Note, size: 14.0 } }
                div { class: "srow-text", div { class: "srow-title", "{t.texture}" } }
            }
            TexturePick { value: texture_shown, paper }
            if texture_shown != Texture::Off {
                Slider { sid: "tex_strength", home: "100", icon: I::Sparkle, tint: "t-brown", label: t.tex_strength.to_string(), min: 0, max: 200, value: look.tex_k as i32, unit: "%",
                    onchange: move |v: i32| edit_look(app, |l| l.tex_k = v.clamp(0, 200) as u8) }
            }
            AccentRow { accent: look.accent.clone() }
            div { class: "srow",
                span { class: "srow-ic t-grey", Icon { i: I::Widget, size: 14.0 } }
                div { "data-sid": "depth", class: "srow-text", div { class: "srow-title", "{t.depth}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.depth_flat.to_string()), (1, t.depth_soft.to_string()), (2, t.depth_deep.to_string())],
                        value: match look.depth { Depth::Flat => 0, Depth::Soft => 1, Depth::Deep => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.depth = match v { 0 => Depth::Flat, 2 => Depth::Deep, _ => Depth::Soft }),
                    }
                }
            }
        }

        // ---- Calendar look ----
        div { class: "set-section-title", "{t.calendar_look}" }
        div { class: "set-card",
            div { class: "srow",
                span { class: "srow-ic t-orange", Icon { i: I::Calendar, size: 14.0 } }
                div { "data-sid": "density", class: "srow-text", div { class: "srow-title", "{t.density}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.compact.to_string()), (1, t.normal.to_string()), (2, t.roomy.to_string())],
                        value: match look.density { Density::Compact => 0, Density::Normal => 1, Density::Roomy => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.density = match v { 0 => Density::Compact, 1 => Density::Normal, _ => Density::Roomy }),
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-blue", Icon { i: I::Widget, size: 14.0 } }
                div { "data-sid": "corners", class: "srow-text", div { class: "srow-title", "{t.corners}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.c_square.to_string()), (1, t.c_round.to_string()), (2, t.c_soft.to_string())],
                        value: match look.corners { Corners::Square => 0, Corners::Round => 1, Corners::Soft => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.corners = match v { 0 => Corners::Square, 1 => Corners::Round, _ => Corners::Soft }),
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-red", Icon { i: I::Palette, size: 14.0 } }
                div { "data-sid": "event_style", class: "srow-text", div { class: "srow-title", "{t.event_style}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.ev_tinted.to_string()), (1, t.ev_solid.to_string()), (2, t.ev_outline.to_string())],
                        value: match look.events { EventStyle::Tinted => 0, EventStyle::Solid => 1, EventStyle::Outline => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.events = match v { 0 => EventStyle::Tinted, 1 => EventStyle::Solid, _ => EventStyle::Outline }),
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-grey", Icon { i: I::Calendar, size: 14.0 } }
                div { "data-sid": "grid_lines", class: "srow-text", div { class: "srow-title", "{t.grid_lines}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.grid_hidden.to_string()), (1, t.grid_soft.to_string()), (2, t.grid_strong.to_string())],
                        value: match look.grid { GridLines::Hidden => 0, GridLines::Soft => 1, GridLines::Strong => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.grid = match v { 0 => GridLines::Hidden, 2 => GridLines::Strong, _ => GridLines::Soft }),
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-indigo", Icon { i: I::Target, size: 14.0 } }
                div { "data-sid": "today_mark", class: "srow-text", div { class: "srow-title", "{t.today_mark}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.tm_circle.to_string()), (1, t.tm_square.to_string()), (2, t.tm_underline.to_string())],
                        value: match look.today { TodayMark::Circle => 0, TodayMark::Square => 1, TodayMark::Underline => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.today = match v { 1 => TodayMark::Square, 2 => TodayMark::Underline, _ => TodayMark::Circle }),
                    }
                }
            }
            div { class: "srow",
                span { class: "srow-ic t-red", Icon { i: I::Clock, size: 14.0 } }
                div { "data-sid": "now_line", class: "srow-text", div { class: "srow-title", "{t.now_line}" } }
                div { class: "srow-ctl",
                    Segs { options: vec![(0u8, t.nl_line.to_string()), (1, t.nl_dot.to_string()), (2, t.nl_glow.to_string())],
                        value: match look.now_line { NowLine::Line => 0, NowLine::Dot => 1, NowLine::Glow => 2 },
                        onpick: move |v: u8| edit_look(app, |l| l.now_line = match v { 0 => NowLine::Line, 2 => NowLine::Glow, _ => NowLine::Dot }),
                    }
                }
            }
            SwitchRow { sid: "now_accent", icon: I::Palette, tint: "t-pink", label: t.now_accent.to_string(), on: look.now_accent,
                onflip: move |v: bool| edit_look(app, move |l| l.now_accent = v) }
        }

        // Round 17 — the sidebar has its own tab now (Settings → Sidebar): a card that leads there.
        if let Some(tab) = settings_tab {
            div { class: "set-section-title", "{t.sidebar_blocks}" }
            button {
                class: "act-card jump-card",
                onclick: move |_| crate::ui::settings::open_row(tab, crate::ui::settings::Tab::Sidebar, "sidebar"),
                span { class: "srow-ic big t-yellow", Icon { i: I::Sidebar, size: 18.0 } }
                span { class: "tile-text",
                    span { class: "tile-title", "{t.sb_pick}" }
                    span { class: "tile-desc", "{t.sb_moved}" }
                }
                span { class: "tile-go", Icon { i: I::ChevronRight, size: 14.0 } }
            }
        }

        // The sounds have their own tab now (Reminders & sounds): a card that leads there.
        if let Some(tab) = settings_tab {
            div { class: "set-section-title", "{t.sounds}" }
            button {
                class: "act-card jump-card",
                onclick: move |_| crate::ui::settings::open_row(tab, crate::ui::settings::Tab::Notify, "sound_pack"),
                span { class: "srow-ic big t-pink", Icon { i: I::Speaker, size: 18.0 } }
                span { class: "tile-text",
                    span { class: "tile-title", "{t.snd_pick}" }
                    span { class: "tile-desc", "{t.snd_moved}" }
                }
                span { class: "tile-go", Icon { i: I::ChevronRight, size: 14.0 } }
            }
        }
    }
}

/// "+12", "0", "−20" (a real minus sign).
fn signed(v: i32) -> String {
    match v {
        0 => "0".into(),
        v if v > 0 => format!("+{v}"),
        v => format!("−{}", -v),
    }
}

/// A small segmented control (u8 values). `wide`: room for four or more options;
/// `fonts`: each option is written in the typeface it names.
#[component]
fn Segs(options: Vec<(u8, String)>, value: u8, onpick: EventHandler<u8>, #[props(default)] wide: bool, #[props(default)] fonts: bool) -> Element {
    let n = options.len();
    let i = options.iter().position(|(v, _)| *v == value).unwrap_or(0);
    rsx! {
        div { class: if wide { "segmented small wide" } else { "segmented small" }, style: "--n: {n}; --i: {i};",
            div { class: "seg-pill" }
            for (v, label) in options {
                button {
                    class: format!("seg{}{}", if v == value { " active" } else { "" }, if fonts { format!(" ff-{v}") } else { String::new() }),
                    onclick: move |_| onpick.call(v),
                    "{label}"
                }
            }
        }
    }
}

/// "55%" / "55 %" as the language writes percentages.
fn pct(t: &crate::i18n::Tr, v: impl std::fmt::Display) -> String {
    t.pct.replace("{n}", &v.to_string())
}

/// A slider row. Dragging it is pulled onto multiples of 5 (src/ui/magnet.js), and harder onto
/// `home` (the neutral value: 100 %, a brightness of 0) when it has one.
#[component]
fn Slider(icon: I, tint: &'static str, label: String, min: i32, max: i32, value: i32, unit: &'static str, onchange: EventHandler<i32>, #[props(default)] shown: Option<String>, #[props(default)] sid: Option<&'static str>, #[props(default)] home: Option<&'static str>) -> Element {
    let t = use_app().t();
    let text = shown.unwrap_or_else(|| if unit == "%" { pct(t, value) } else { format!("{value}{unit}") });
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text", div { class: "srow-title", "{label}" } }
            div { class: "srow-ctl slider-ctl",
                input {
                    r#type: "range",
                    min: "{min}",
                    max: "{max}",
                    value: "{value}",
                    "data-snap": super::magnet::EVERY_5,
                    "data-snap-at": home,
                    aria_label: "{label}",
                    aria_valuetext: "{text}",
                    oninput: move |e| { if let Ok(v) = e.value().parse::<i32>() { onchange.call(v); } },
                }
                span { class: "slider-val", "{text}" }
            }
        }
    }
}

/// ▶ / ❚❚ (the play state of a moving background).
#[component]
fn PlayGlyph(playing: bool) -> Element {
    rsx! {
        svg { class: "icon", width: "12", height: "12", view_box: "0 0 24 24", fill: "currentColor",
            if playing {
                rect { x: "6", y: "4.5", width: "4", height: "15", rx: "1.2" }
                rect { x: "14", y: "4.5", width: "4", height: "15", rx: "1.2" }
            } else {
                path { d: "M8 4.8v14.4a1 1 0 0 0 1.5.86l11.2-7.2a1 1 0 0 0 0-1.72L9.5 3.94A1 1 0 0 0 8 4.8z" }
            }
        }
    }
}

/// A row with a switch.
#[component]
fn SwitchRow(icon: I, tint: &'static str, label: String, #[props(default)] desc: Option<String>, on: bool, onflip: EventHandler<bool>, #[props(default)] sid: Option<&'static str>) -> Element {
    rsx! {
        div { class: "srow", "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title", "{label}" }
                if let Some(d) = desc {
                    div { class: "srow-desc", "{d}" }
                }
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

/// Texture: small tiles, each showing its texture.
#[component]
fn TexturePick(value: Texture, paper: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let mut opts = vec![(Texture::Off, t.tex_off), (Texture::Grain, t.tex_grain)];
    if !paper {
        opts.push((Texture::Paper, t.tex_paper));
    }
    opts.extend([(Texture::Wood, t.tex_wood), (Texture::Stone, t.tex_stone)]);
    rsx! {
        div { class: "tex-pick", role: "radiogroup", aria_label: "{t.texture}",
            for (x, name) in opts {
                button {
                    key: "{lower(x)}",
                    class: if x == value { "tex-opt on" } else { "tex-opt" },
                    role: "radio",
                    aria_checked: "{x == value}",
                    onclick: move |_| edit_look(app, move |l| l.texture = x),
                    span { class: "tex-sw tx-{lower(x)}" }
                    span { class: "tex-name", "{name}" }
                }
            }
        }
    }
}

/// Accent: the palette's own, eight colours, or one of your own.
#[component]
fn AccentRow(accent: String) -> Element {
    let app = use_app();
    let t = app.t();
    let own = crate::model::parse_hex(&accent).map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"));
    let preset = ACCENTS.iter().position(|a| a.eq_ignore_ascii_case(&accent));
    let custom = own.is_some() && preset.is_none();
    let pick = own.clone().unwrap_or_else(|| "#5b7cfa".into());
    rsx! {
        div { class: "srow acc-row", "data-sid": "accent",
            span { class: "srow-ic t-blue", Icon { i: I::Palette, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title", "{t.accent}" }
                div { class: "srow-desc", "{t.accent_desc}" }
            }
            div { class: "srow-ctl swatches",
                button {
                    class: if own.is_none() { "swatch acc-pal on" } else { "swatch acc-pal" },
                    title: "{t.accent_palette}",
                    aria_label: "{t.accent_palette}",
                    aria_pressed: "{own.is_none()}",
                    onclick: move |_| edit_look(app, |l| l.accent.clear()),
                }
                for (i, c) in ACCENTS.iter().enumerate() {
                    button {
                        key: "{i}",
                        class: if preset == Some(i) { "swatch on" } else { "swatch" },
                        style: "--sw-a: {c}; --sw-b: {c};",
                        aria_label: "{t.accent} {i + 1}",
                        aria_pressed: "{preset == Some(i)}",
                        onclick: move |_| edit_look(app, move |l| l.accent = c.to_string()),
                    }
                }
                label {
                    class: if custom { "swatch own on" } else { "swatch own" },
                    style: "--sw-a: {pick}; --sw-b: {pick};",
                    title: "{t.custom_colour}",
                    input {
                        r#type: "color",
                        class: "hidden-file",
                        aria_label: "{t.custom_colour}",
                        value: "{pick}",
                        oninput: move |e| { let v = e.value(); edit_look(app, move |l| l.accent = v); },
                    }
                }
            }
        }
    }
}

/// The Colour backdrop: preset gradients and one of your own.
#[component]
pub(crate) fn ColourRow(gradient: u8, custom: String) -> Element {
    let app = use_app();
    let t = app.t();
    let own = crate::model::parse_hex(&custom).map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}")).unwrap_or_else(|| "#6e8bd8".into());
    let own_pair = {
        let mut l = Look::default();
        l.gradient = CUSTOM_GRADIENT;
        l.custom = own.clone();
        l.gradient_colours()
    };
    rsx! {
        div { "data-sid": "bg_colour", class: "srow",
            span { class: "srow-ic t-purple", Icon { i: I::Palette, size: 14.0 } }
            div { class: "srow-text", div { class: "srow-title", "{t.color}" } }
            div { class: "srow-ctl swatches",
                for (i, (a, b)) in GRADIENTS.iter().enumerate() {
                    button {
                        key: "{i}",
                        class: if gradient as usize == i { "swatch on" } else { "swatch" },
                        style: "--sw-a: {a}; --sw-b: {b};",
                        aria_label: "{t.color} {i + 1}",
                        onclick: move |_| edit_look(app, move |l| l.gradient = i as u8),
                    }
                }
                label {
                    class: if gradient == CUSTOM_GRADIENT { "swatch own on" } else { "swatch own" },
                    style: "--sw-a: {own_pair.0}; --sw-b: {own_pair.1};",
                    title: "{t.custom_colour}",
                    input {
                        r#type: "color",
                        class: "hidden-file",
                        aria_label: "{t.custom_colour}",
                        value: "{own}",
                        oninput: move |e| { let v = e.value(); edit_look(app, move |l| { l.custom = v; l.gradient = CUSTOM_GRADIENT; }); },
                        onclick: move |_| edit_look(app, |l| l.gradient = CUSTOM_GRADIENT),
                    }
                }
            }
        }
    }
}

/// Choose / replace / remove the background file of the active look.
#[component]
pub(crate) fn PhotoRow(look: usize, media: String) -> Element {
    let app = use_app();
    let t = app.t();
    // Re-checked on every photo change (reading photo_rev subscribes to it).
    let _rev = app.ui.read().photo_rev;
    let has = !media.is_empty() || crate::platform::load_asset(&format!("bg-{look}")).is_some();
    let kind = backdrop::kind_label(&media);
    let formats = t.media_formats.replace("{max}", &backdrop::video_limit_text(t));
    let mut busy = use_signal(|| false);
    rsx! {
        div { "data-sid": "photo", class: "srow",
            span { class: "srow-ic t-pink", Icon { i: I::Upload, size: 14.0 } }
            div { class: "srow-text",
                div { class: "srow-title",
                    "{t.bd_photo}"
                    if !kind.is_empty() {
                        span { class: "kind-tag", "{kind}" }
                    }
                }
                div { class: "srow-desc", "{formats}" }
            }
            div { class: "srow-ctl",
                if has {
                    button { class: "ghost-btn small", onclick: move |_| {
                            // Round 17 — a small trash can at the button (src/ui/delete_fx.rs).
                            // Round 19 — it stands in the button's own place; a small picture of
                            // the background (else its kind) drops in, the tag fades in place.
                            let thumb = crate::platform::load_asset(&backdrop::thumb_key(look));
                            let chip = match thumb.as_deref() {
                                Some(p) if p.starts_with("data:image/") => crate::ui::delete_fx::Chip::Picture(p),
                                _ if !kind.is_empty() => crate::ui::delete_fx::Chip::Label(kind),
                                _ => crate::ui::delete_fx::Chip::Glyph("photo"),
                            };
                            crate::ui::delete_fx::trash_keep(".srow", Some(".kind-tag"), chip);
                            backdrop::forget_reset(app, look);
                            backdrop::remove(look);
                            edit_look(app, |l| l.media.clear());
                            app.with_ui(|u| u.photo_rev += 1);
                        },
                        "{t.remove_photo}"
                    }
                }
                label { class: if busy() { "ghost-btn small busy" } else { "ghost-btn small" },
                    aria_busy: "{busy()}",
                    if busy() {
                        span { class: "saving",
                            "{t.media_saving}"
                            if let Some(p) = backdrop::SAVING() {
                                span { class: "saving-pct", " {pct(t, p)}" }
                            }
                        }
                    } else {
                        "{t.choose_photo}"
                    }
                    input {
                        id: "bg-file",
                        r#type: "file",
                        accept: ".jpg,.jpeg,.png,.heic,.heif,.avif,.webp,.gif,.mp4,.m4v,.mov,.webm,image/*,video/*",
                        class: "hidden-file",
                        onchange: move |e| {
                            let files = e.files();
                            let Some(f) = files.into_iter().next() else { return };
                            busy.set(true);
                            spawn(async move {
                                let res = backdrop::choose(app, look, f, "bg-file").await;
                                busy.set(false);
                                match res {
                                    Ok(()) => app.with_ui(|u| u.photo_rev += 1),
                                    Err(msg) => app.notify(msg, false),
                                }
                                document::eval("const f=document.getElementById('bg-file'); if(f) f.value='';");
                            });
                        },
                    }
                }
            }
        }
    }
}

/// Under a video background's controls: what it is, and what really costs — an amber line
/// when it is heavier than a background needs (4K, over 30 fps, a codec often decoded in
/// software, a file over 300 MB), else a calm one.
#[component]
fn VideoNote(look: usize) -> Element {
    let t = use_app().t();
    let key = format!("bg-{look}");
    let info = backdrop::VIDEO_INFO.read().clone().filter(|i| i.key == key);
    let Some(info) = info else { return rsx! {} };
    let facts = info.facts(t);
    let warn = info.warning(t);
    rsx! {
        div { class: "srow-note vid-note",
            Icon { i: I::Info, size: 12.0 }
            span {
                if !facts.is_empty() {
                    span { class: "vid-facts", "{facts}" }
                    " "
                }
                "{t.vid_why}"
            }
        }
        if let Some(w) = warn {
            div { class: "srow-note vid-warn", role: "status",
                Icon { i: I::Bolt, size: 12.0 }
                span { "{w}" }
            }
        }
    }
}

/// Round 17 — Settings → Sidebar: the blocks and widgets of the sidebar, their order and size
/// (a section of Customization until now). They belong to the active look, as before: the note
/// says which one is being arranged.
#[component]
pub fn SidebarTab() -> Element {
    let app = use_app();
    let t = app.t();
    let (look, active, tasks_on) = {
        let s = &app.data.read().settings;
        let i = s.look.min(2);
        (s.looks.get(i).cloned().unwrap_or_default(), i, s.tasks_enabled)
    };
    let look_name = if look.name.trim().is_empty() { t.look_n.replace("{n}", &(active + 1).to_string()) } else { look.name.trim().to_string() };
    let per_look = t.sb_per_look.replace("{look}", &look_name);
    let is_default = has_default_sidebar(&look);
    rsx! {
        div { class: "set-desc", "{t.sb_desc}" }
        div { class: "set-section-title", "{t.sb_blocks}" }
        div { class: "set-desc small", "{t.sidebar_blocks_desc}" }
        BlockList { look, tasks_on }
        div { class: "set-desc small sz-desc", "{t.sidebar_sizes_desc}" }
        div { class: "set-desc small sb-look-note",
            Icon { i: I::Sparkle, size: 12.0 }
            span { "{per_look}" }
        }
        // Round 18 — back to the sidebar a new look starts with, with Undo in the toast.
        div { class: "sb-reset", "data-sid": "sb_reset",
            button {
                class: "ghost-btn small",
                disabled: is_default,
                onclick: move |_| restore_default_sidebar(app),
                Icon { i: I::Repeat, size: 13.0 }
                "{t.sb_reset}"
            }
        }
    }
}

/// Round 18 — the look's sidebar as a new look has it: the same blocks in the same order,
/// switched on and off alike, every one at its usual size.
fn has_default_sidebar(l: &Look) -> bool {
    let d = Look::default();
    l.blocks() == d.blocks() && l.sizes.is_empty() && d.blocks().iter().all(|b| l.shows(b) == d.shows(b))
}

/// Round 18 — "Restore default sidebar": the active look's blocks back to their first order,
/// switches and sizes at once; Undo in the toast puts the look back as it was.
fn restore_default_sidebar(app: App) {
    let i = app.data.peek().settings.look.min(2);
    let was = app.data.peek().settings.looks.get(i).cloned().unwrap_or_default();
    edit_look(app, |l| {
        l.use_default_sidebar();
        l.sizes.clear();
    });
    app.notify_look_undo(i, was, app.t().sb_restored);
}

/// Sidebar blocks: drag the handle to reorder, switch to show / hide.
#[component]
fn BlockList(look: Look, tasks_on: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let mut dragging = use_signal(|| None::<usize>);
    let blocks = look.blocks();
    let name = |b: &str| -> &'static str {
        match b {
            "today" => t.today,
            "month" => t.month,
            "next" => t.w_next,
            "upnext" => t.up_next,
            "tasks" => t.tasks,
            "clock" => t.w_clock,
            "focus" => t.w_focus,
            "countdown" => t.w_countdown,
            "progress" => t.w_progress,
            "moon" => t.w_moon,
            "note" => t.w_note,
            "week" => t.w_week,
            // Round 17 — more widgets.
            "free" => t.w_free,
            "templates" => t.tpl_section,
            "sounds" => t.w_sounds,
            "holiday" => t.w_holiday,
            _ => t.categories,
        }
    };
    let icon = |b: &str| match b {
        "today" => I::Sun,
        "month" => I::Calendar,
        "next" => I::Bell,
        "upnext" => I::Clock,
        "tasks" => I::Check,
        "clock" => I::Clock,
        "focus" => I::Target,
        "countdown" => I::Flag,
        "progress" => I::Circle,
        "moon" => I::Moon,
        "note" => I::Note,
        "week" => I::Widget,
        "free" => I::FreeTime,
        "templates" => I::Stack,
        "sounds" => I::Headphones,
        "holiday" => I::Star,
        _ => I::Tag,
    };
    let tint = |b: &str| match b {
        "clock" | "progress" => "t-blue",
        "focus" | "countdown" => "t-red",
        "moon" | "week" => "t-purple",
        "note" | "next" => "t-orange",
        "free" => "t-green",
        "templates" => "t-indigo",
        "sounds" => "t-teal",
        "holiday" => "t-yellow",
        _ => "t-grey",
    };
    rsx! {
        div {
            "data-sid": "sidebar",
            class: if dragging().is_some() { "set-card blocks dragging" } else { "set-card blocks" },
            onpointerup: move |_| dragging.set(None),
            onpointerleave: move |_| dragging.set(None),
            // Without the to-do list there is no Tasks block to show or hide (indices stay
            // those of the whole order, which dragging rearranges).
            for (i, b) in blocks.iter().enumerate().filter(|(_, b)| tasks_on || **b != "tasks") {
                {
                    let b: &'static str = b;
                    let on = look.shows(b);
                    let size = look.size(b);
                    rsx! {
                        div {
                            key: "{b}",
                            class: if dragging() == Some(i) { "srow block lifted" } else { "srow block" },
                            class: if !on { "is-off" },
                            // Moving over another row while dragging swaps them.
                            onpointerenter: move |_| {
                                if let Some(from) = dragging() {
                                    if from != i {
                                        edit_look(app, |l| {
                                            let mut order: Vec<String> = l.blocks().into_iter().map(String::from).collect();
                                            let item = order.remove(from);
                                            order.insert(i, item);
                                            l.order = order;
                                        });
                                        dragging.set(Some(i));
                                    }
                                }
                            },
                            span {
                                class: "drag-handle",
                                onpointerdown: move |e: PointerEvent| { e.prevent_default(); dragging.set(Some(i)); },
                                svg { class: "icon", width: "14", height: "14", view_box: "0 0 24 24", fill: "currentColor",
                                    circle { cx: "9", cy: "6", r: "1.5" } circle { cx: "15", cy: "6", r: "1.5" }
                                    circle { cx: "9", cy: "12", r: "1.5" } circle { cx: "15", cy: "12", r: "1.5" }
                                    circle { cx: "9", cy: "18", r: "1.5" } circle { cx: "15", cy: "18", r: "1.5" }
                                }
                            }
                            span { class: "srow-ic {tint(b)}", Icon { i: icon(b), size: 14.0 } }
                            div { class: "srow-text", div { class: "srow-title", "{name(b)}" } }
                            div { class: "srow-ctl",
                                if on {
                                    div { class: "sz-segs", title: "{t.size}",
                                        Segs { options: vec![(0u8, "S".to_string()), (1, "M".to_string()), (2, "L".to_string())],
                                            value: match size { BlockSize::S => 0, BlockSize::M => 1, BlockSize::L => 2 },
                                            onpick: move |v: u8| edit_look(app, move |l| l.set_size(b, match v { 0 => BlockSize::S, 2 => BlockSize::L, _ => BlockSize::M })),
                                        }
                                    }
                                }
                                button {
                                    class: if on { "switch on" } else { "switch" },
                                    role: "switch",
                                    onclick: move |_| edit_look(app, move |l| {
                                        let show = !l.shows(b);
                                        l.set_shown(b, show);
                                    }),
                                    span { class: "knob" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sounds
// ---------------------------------------------------------------------------

fn pack_name(t: &'static crate::i18n::Tr, p: SoundPack) -> &'static str {
    match p {
        SoundPack::Soft => t.pack_soft,
        SoundPack::Crystal => t.pack_crystal,
        SoundPack::Wood => t.pack_wood,
    }
}

fn sound_name(t: &'static crate::i18n::Tr, s: Sound) -> &'static str {
    match s {
        Sound::Complete => t.snd_complete,
        Sound::Uncheck => t.snd_uncheck,
        Sound::Create => t.snd_create,
        Sound::Delete => t.snd_delete,
        Sound::Drop => t.snd_drop,
        Sound::Theme => t.snd_theme,
        Sound::Reminder => t.snd_reminder,
        Sound::Update => t.snd_update,
        Sound::Summary => t.snd_summary,
    }
}

fn sound_icon(s: Sound) -> (I, &'static str) {
    match s {
        Sound::Complete => (I::Check, "t-green"),
        Sound::Uncheck => (I::Circle, "t-grey"),
        Sound::Create => (I::Plus, "t-blue"),
        Sound::Delete => (I::Trash, "t-red"),
        Sound::Drop => (I::Pin, "t-purple"),
        Sound::Theme => (I::Moon, "t-indigo"),
        Sound::Reminder => (I::Bell, "t-orange"),
        Sound::Update => (I::Devices, "t-teal"),
        Sound::Summary => (I::Sun, "t-yellow"),
    }
}

/// Change the sound settings.
fn edit_sounds(app: App, f: impl FnOnce(&mut crate::model::SoundPrefs)) {
    crate::state::user_changed();
    let mut data = app.data;
    f(&mut data.write().settings.sounds);
}

/// Play `s` as set now (or `from` another source), and say so if a file of your own can't play.
fn preview(app: App, s: Sound, from: Option<SoundSource>) {
    let prefs = app.data.peek().settings.sounds.clone();
    spawn(async move {
        match crate::sound::preview(&prefs, s, from).await {
            Err(crate::sound::Problem::Missing) => app.notify(app.t().snd_missing, false),
            Err(crate::sound::Problem::Undecodable) => app.notify(app.t().snd_cant_play, false),
            Ok(()) => {}
        }
    });
}

/// Packs on top, the master switch and the volume, then every sound on its own (folded).
#[component]
pub fn SoundSection() -> Element {
    let app = use_app();
    let t = app.t();
    let (on, prefs) = {
        let s = &app.data.read().settings;
        (s.sound, s.sounds.clone())
    };
    let mut list = use_signal(|| false);
    let mut open = use_signal(|| None::<Sound>);
    let changed = prefs.changed();
    let changed_text = t.snd_changed.replace("{n}", &changed.to_string());
    rsx! {
        div { class: "set-section-title", id: "set-sounds", "{t.sounds}" }
        div { class: "set-desc small", "{t.snd_desc}" }
        div { class: "snd-packs", "data-sid": "sound_pack",
            for p in SoundPack::ALL {
                PackCard { key: "{p.key()}", pack: p, on: prefs.pack == p }
            }
        }
        div { class: "set-card",
            div { "data-sid": "sound", class: "srow",
                span { class: "srow-ic t-pink", Icon { i: I::Speaker, size: 14.0 } }
                div { class: "srow-text",
                    div { class: "srow-title", "{t.sounds}" }
                    div { class: "srow-desc", "{t.sounds_desc}" }
                }
                div { class: "srow-ctl",
                    button {
                        class: if on { "switch on" } else { "switch" },
                        role: "switch",
                        aria_checked: "{on}",
                        aria_label: "{t.sounds}",
                        onclick: move |_| {
                            let v = !on;
                            crate::state::user_changed();
                            let mut data = app.data;
                            data.write().settings.sound = v;
                            if v {
                                crate::sound::play(&app.data.peek().settings, Sound::Complete);
                            }
                        },
                        span { class: "knob" }
                    }
                }
            }
            VolumeRow { sid: "volume", icon: I::Speaker, tint: "t-blue", label: t.snd_volume.to_string(), value: prefs.volume, max: 100,
                oninput: move |v: u8| edit_sounds(app, |p| p.volume = v),
                onrelease: move |_| preview(app, Sound::Complete, None),
            }
        }
        button {
            class: if list() { "more-btn open" } else { "more-btn" },
            "data-sid": "each_sound",
            aria_expanded: "{list()}",
            onclick: move |_| list.set(!list()),
            span { "{t.snd_each}" }
            if changed > 0 {
                span { class: "snd-count", "{changed_text}" }
            }
            Icon { i: I::ChevronDown, size: 13.0 }
        }
        div { class: if list() { "fold" } else { "fold shut" },
            div { class: "fold-inner",
                div { class: "set-card snd-list",
                    for s in Sound::ALL {
                        SoundRow { key: "{s.name()}", s, open: open() == Some(s),
                            ontoggle: move |_| open.set(if open() == Some(s) { None } else { Some(s) }),
                        }
                    }
                }
            }
        }
    }
}

/// One pack: tap to choose it (and hear it), ▶ to listen without choosing.
#[component]
fn PackCard(pack: SoundPack, on: bool) -> Element {
    let app = use_app();
    let t = app.t();
    let name = pack_name(t, pack);
    let desc = match pack {
        SoundPack::Soft => t.pack_soft_desc,
        SoundPack::Crystal => t.pack_crystal_desc,
        SoundPack::Wood => t.pack_wood_desc,
    };
    let tint = match pack {
        SoundPack::Soft => "t-pink",
        SoundPack::Crystal => "t-blue",
        SoundPack::Wood => "t-orange",
    };
    rsx! {
        div { class: if on { "snd-pack on" } else { "snd-pack" },
            button {
                class: "snd-pack-main",
                aria_pressed: "{on}",
                onclick: move |_| {
                    edit_sounds(app, |p| p.pack = pack);
                    preview(app, Sound::Complete, Some(SoundSource::Pack(pack)));
                },
                span { class: "srow-ic big {tint}", PackArt { pack } }
                span { class: "snd-pack-name", "{name}" }
                span { class: "snd-pack-desc", "{desc}" }
            }
            button {
                class: "round-btn snd-pack-play",
                title: "{t.snd_listen}",
                aria_label: "{t.snd_listen}: {name}",
                onclick: move |_| {
                    // A little tour: ticking something off, then a reminder.
                    preview(app, Sound::Complete, Some(SoundSource::Pack(pack)));
                    spawn(async move {
                        crate::platform::sleep_ms(650).await;
                        preview(app, Sound::Reminder, Some(SoundSource::Pack(pack)));
                    });
                },
                PlayGlyph { playing: false }
            }
        }
    }
}

/// A small picture of each pack's character: a soft wave, a bell's glints, marimba bars.
#[component]
fn PackArt(pack: SoundPack) -> Element {
    rsx! {
        svg { class: "icon", width: "20", height: "20", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            match pack {
                SoundPack::Soft => rsx! { path { d: "M3 12c1.6-4.2 3.4-4.2 5 0s3.4 4.2 5 0 3.4-4.2 5 0c.9 2.3 1.9 3.2 3 2.6" } },
                SoundPack::Crystal => rsx! {
                    path { d: "M12 3.5l1.6 4.6 4.6 1.6-4.6 1.6L12 15.9l-1.6-4.6-4.6-1.6 4.6-1.6z" }
                    path { d: "M18.5 15.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z" }
                    path { d: "M5.5 16.5l.5 1.3 1.3.5-1.3.5-.5 1.3-.5-1.3-1.3-.5 1.3-.5z" }
                },
                SoundPack::Wood => rsx! {
                    rect { x: "3.5", y: "6", width: "3.4", height: "12", rx: "1.4" }
                    rect { x: "8.9", y: "7.5", width: "3.4", height: "9", rx: "1.4" }
                    rect { x: "14.3", y: "9", width: "3.4", height: "6", rx: "1.4" }
                    path { d: "M20.5 5.5l-3 3" }
                },
            }
        }
    }
}

/// A volume slider in percent; `onrelease` when the knob is let go (to hear the result).
#[component]
fn VolumeRow(icon: I, tint: &'static str, label: String, value: u8, max: u8, oninput: EventHandler<u8>, onrelease: EventHandler<()>, #[props(default)] inset: bool, #[props(default)] sid: Option<&'static str>) -> Element {
    let t = use_app().t();
    let shown = pct(t, value);
    rsx! {
        div { class: if inset { "srow snd-sub" } else { "srow" }, "data-sid": sid,
            span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
            div { class: "srow-text", div { class: "srow-title", "{label}" } }
            div { class: "srow-ctl slider-ctl",
                input {
                    r#type: "range",
                    min: "0",
                    max: "{max}",
                    step: "5",
                    // Already on round values: nothing for the magnets to do.
                    "data-snap": "off",
                    value: "{value}",
                    aria_label: "{label}",
                    aria_valuetext: "{shown}",
                    oninput: move |e| { if let Ok(v) = e.value().parse::<u8>() { oninput.call(v.min(max)); } },
                    onchange: move |_| onrelease.call(()),
                }
                span { class: "slider-val", "{shown}" }
            }
        }
    }
}

/// One sound: what it plays now and ▶; tap it to change it.
#[component]
fn SoundRow(s: Sound, open: bool, ontoggle: EventHandler<()>) -> Element {
    let app = use_app();
    let t = app.t();
    let prefs = app.data.read().settings.sounds.clone();
    let slot = prefs.slot(s.name());
    let source = prefs.source(s.name());
    let (icon, tint) = sound_icon(s);
    let what = match slot.choice {
        SoundChoice::Pack => t.snd_from_pack.replace("{p}", pack_name(t, prefs.pack)),
        SoundChoice::Built(p) => pack_name(t, p).to_string(),
        SoundChoice::Off => t.snd_none.to_string(),
        SoundChoice::File if slot.has_file() => slot.file.clone(),
        SoundChoice::File => format!("{} — {}", t.snd_own, pack_name(t, prefs.pack)),
    };
    // A changed volume is said after the source, never cut off with it.
    let vol = (slot.volume != 100 && source != SoundSource::Off).then(|| format!(" · {}", pct(t, slot.volume)));
    // A long file's preview can be stopped.
    let long = matches!(source, SoundSource::File(_)) && slot.secs > 2.5;
    let mut playing = use_signal(|| 0u64);
    let name = sound_name(t, s);
    rsx! {
        div { class: if open { "snd-item open" } else { "snd-item" },
            div { class: "snd-row",
                button {
                    class: "snd-head",
                    aria_expanded: "{open}",
                    onclick: move |_| ontoggle.call(()),
                    span { class: "srow-ic {tint}", Icon { i: icon, size: 14.0 } }
                    span { class: "srow-text",
                        span { class: "srow-title", "{name}" }
                        span { class: "srow-desc snd-what",
                            span { class: "snd-src", "{what}" }
                            if let Some(v) = vol {
                                span { class: "snd-vol", "{v}" }
                            }
                        }
                    }
                    span { class: "snd-chev", Icon { i: I::ChevronDown, size: 13.0 } }
                }
                button {
                    class: if playing() != 0 { "round-btn snd-play on" } else { "round-btn snd-play" },
                    disabled: source == SoundSource::Off,
                    title: if playing() != 0 { "{t.snd_stop}" } else { "{t.play}" },
                    aria_label: if playing() != 0 { "{t.snd_stop}: {name}" } else { "{t.play}: {name}" },
                    onclick: move |_| {
                        if playing() != 0 {
                            crate::sound::stop(s);
                            playing.set(0);
                            return;
                        }
                        preview(app, s, None);
                        if long {
                            let id = crate::platform::random_u64() | 1;
                            playing.set(id);
                            let ms = (slot.secs.min(crate::sound::MAX_SECS) * 1000.0) as u32 + 100;
                            spawn(async move {
                                crate::platform::sleep_ms(ms).await;
                                if playing() == id {
                                    playing.set(0);
                                }
                            });
                        }
                    },
                    PlayGlyph { playing: playing() != 0 }
                }
            }
            if open {
                SoundEditor { s }
            }
        }
    }
}

/// What a sound plays (a pack's version, nothing, or your file) and how loud.
#[component]
fn SoundEditor(s: Sound) -> Element {
    let app = use_app();
    let t = app.t();
    let prefs = app.data.read().settings.sounds.clone();
    let slot = prefs.slot(s.name());
    let mut busy = use_signal(|| false);
    let input_id = format!("snd-file-{}", s.name());
    let value = match slot.choice {
        SoundChoice::Pack => "pack",
        SoundChoice::Built(p) => p.key(),
        SoundChoice::Off => "off",
        SoundChoice::File => "file",
    };
    let from_pack = t.snd_from_pack.replace("{p}", pack_name(t, prefs.pack));
    let file_desc = if slot.has_file() {
        let long = slot.secs > crate::sound::MAX_SECS + 0.05;
        let mut d = crate::sound::fmt_secs(slot.secs);
        if long {
            d = format!("{d} · {}", t.snd_plays_30);
        }
        d
    } else {
        t.snd_no_file.to_string()
    };
    let kind = slot.file.rsplit_once('.').map(|(_, e)| e.to_uppercase()).filter(|e| e.len() <= 4).unwrap_or_default();
    let id_for_pick = input_id.clone();
    // macOS shows reminders while Mono is closed too: then your file plays there as well.
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    let mac_note = (s == Sound::Reminder && slot.choice == SoundChoice::File && slot.has_file()).then(|| match crate::mac_notify::yours_state() {
        crate::mac_notify::Yours::Failed => t.snd_mac_failed,
        _ => t.snd_mac_closed,
    });
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let mac_note: Option<&'static str> = None;
    rsx! {
        div { class: "snd-edit",
            // Always here (hidden), so choosing "Your file" can open the chooser at once.
            input {
                id: "{input_id}",
                r#type: "file",
                accept: ".mp3,.m4a,.m4b,.aac,.mp4,.wav,.wave,.aif,.aiff,.aifc,.caf,.ogg,.oga,.opus,.flac,.webm,audio/*",
                class: "snd-file-input",
                tabindex: "-1",
                onchange: move |e| {
                    let files = e.files();
                    let Some(f) = files.into_iter().next() else { return };
                    busy.set(true);
                    let id = format!("snd-file-{}", s.name());
                    spawn(async move {
                        let res = crate::sound::choose(app, s, f, &id).await;
                        busy.set(false);
                        match res {
                            Ok(_) => preview(app, s, None),
                            Err(msg) => app.notify(msg, false),
                        }
                        document::eval(&format!("const f=document.getElementById('{id}'); if(f) f.value='';"));
                    });
                },
            }
            div { class: "srow snd-sub",
                span { class: "srow-ic t-grey", Icon { i: I::Music, size: 14.0 } }
                div { class: "srow-text", div { class: "srow-title", "{t.snd_sound}" } }
                div { class: "srow-ctl",
                    div { class: "select-wrap",
                        select {
                            aria_label: "{t.snd_sound}",
                            onchange: move |e| {
                                let v = e.value();
                                let choice = match v.as_str() {
                                    "off" => SoundChoice::Off,
                                    "file" => SoundChoice::File,
                                    "pack" => SoundChoice::Pack,
                                    k => SoundPack::ALL.iter().copied().find(|p| p.key() == k).map(SoundChoice::Built).unwrap_or(SoundChoice::Pack),
                                };
                                edit_sounds(app, |p| p.edit(s.name(), |x| x.choice = choice));
                                if choice == SoundChoice::File && !app.data.peek().settings.sounds.slot(s.name()).has_file() {
                                    // Straight to the file chooser (where the browser allows it).
                                    document::eval(&format!("const f=document.getElementById('{id_for_pick}'); if(f) f.click();"));
                                } else if choice != SoundChoice::Off {
                                    preview(app, s, None);
                                }
                            },
                            option { value: "pack", selected: value == "pack", "{from_pack}" }
                            for p in SoundPack::ALL {
                                option { value: "{p.key()}", selected: value == p.key(), "{pack_name(t, p)}" }
                            }
                            option { value: "file", selected: value == "file", "{t.snd_own}" }
                            option { value: "off", selected: value == "off", "{t.snd_none}" }
                        }
                        Icon { i: I::ChevronDown, size: 12.0 }
                    }
                }
            }
            if slot.choice != SoundChoice::Off {
                VolumeRow { icon: I::Speaker, tint: "t-blue", label: t.snd_volume.to_string(), value: slot.volume, max: 150, inset: true,
                    oninput: move |v: u8| edit_sounds(app, |p| p.edit(s.name(), |x| x.volume = v)),
                    onrelease: move |_| preview(app, s, None),
                }
            }
            if slot.choice == SoundChoice::File || slot.has_file() {
                div { class: "srow snd-sub",
                    span { class: "srow-ic t-pink", Icon { i: I::Upload, size: 14.0 } }
                    div { class: "srow-text",
                        div { class: "srow-title snd-file",
                            span { class: "snd-file-name", if slot.has_file() { "{slot.file}" } else { "{t.snd_own}" } }
                            if !kind.is_empty() {
                                span { class: "kind-tag", "{kind}" }
                            }
                        }
                        div { class: "srow-desc", "{file_desc}" }
                    }
                    div { class: "srow-ctl",
                        if slot.has_file() {
                            button { class: "ghost-btn small", onclick: move |_| {
                                    // Round 17 — a small trash can at the button. Round 19 — in the
                                    // button's own place; a note drops in. This row and its notes go
                                    // (the sound is back on its pack): they fade, their room closes after.
                                    crate::ui::delete_fx::trash_leave(".snd-sub", Some(".snd-note"), crate::ui::delete_fx::Chip::Glyph("note"));
                                    crate::sound::remove_file(app, s);
                                }, "{t.remove_photo}" }
                        }
                        label { class: if busy() { "ghost-btn small busy" } else { "ghost-btn small" }, r#for: "{input_id}",
                            "{t.choose_photo}"
                        }
                    }
                }
                div { class: "srow-note snd-note",
                    Icon { i: I::Info, size: 12.0 }
                    span { "{t.snd_formats}" }
                }
                if let Some(note) = mac_note {
                    div { class: "srow-note snd-note",
                        Icon { i: I::Bell, size: 12.0 }
                        span { "{note}" }
                    }
                }
            }
        }
    }
}
