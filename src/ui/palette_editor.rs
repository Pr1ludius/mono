//! Settings → Appearance → Palette: the built-in palettes and the user's own. A palette of
//! one's own is a few colours (`CustomPalette`); `palette_gen` makes its light and dark sets.
//! While it is being edited the whole app wears the draft live (`palette_gen::live_js`);
//! every finished change (a swatch, a closed colour picker, a switch) is saved at once.

use dioxus::prelude::*;

use crate::model::{parse_colour, Contrast, CustomPalette, Palette, CUSTOM_ATTRS, MAX_CUSTOM_PALETTES};
use crate::palette_gen;
use crate::sound::Sound;
use crate::state::{use_app, App};
use crate::ui::icons::{Icon, I};

/// Colours offered for each role (the rainbow swatch after them opens the system picker).
const BASES: [&str; 8] = ["#6E6E73", "#46546E", "#2F3D5E", "#3E5A4A", "#6B4F3A", "#5A4363", "#7A5A5E", "#5E603F"];
const ACCENTS: [&str; 8] = ["#5B8DEF", "#22A699", "#5DAF5F", "#E0A33A", "#EB6A4F", "#E0628F", "#8F73F0", "#9A9AA0"];
const GLOWS: [&str; 8] = ["#6366F1", "#14B8A6", "#EC4899", "#F59E0B", "#B49A3C", "#38BDF8", "#A855F7", "#F2EDE4"];

/// Where a new palette starts (base, accent, glow 1, glow 2), by how many there are already.
const SEEDS: [(&str, &str, &str, &str); 3] = [
    ("#46546E", "#5B8DEF", "#6366F1", "#14B8A6"),
    ("#3E5A4A", "#E0A33A", "#B49A3C", "#14B8A6"),
    ("#5A4363", "#E0628F", "#A855F7", "#EC4899"),
];

/// The main palette, shown large.
const MAIN: Palette = Palette::Night;

/// "#rrggbb" from a colour input → "#RRGGBB".
fn norm(v: &str) -> Option<String> {
    parse_colour(v).map(|(r, g, b)| format!("#{r:02X}{g:02X}{b:02X}"))
}

/// A palette's name as shown (Wood is translated; the user's own carry theirs).
pub fn display_name(app: &App, pal: Palette) -> String {
    let t = app.t();
    match pal {
        Palette::Wood => t.palette_wood.to_string(),
        Palette::Custom(id) => app
            .data
            .read()
            .settings
            .custom_palettes
            .iter()
            .find(|p| p.id == id)
            .map(|p| if p.name.trim().is_empty() { t.palette_new_name.to_string() } else { p.name.clone() })
            .unwrap_or_default(),
        p => p.name().to_string(),
    }
}

/// A free id for a new palette, unless there are enough already.
fn free_id(app: App) -> Option<u8> {
    let d = app.data.peek();
    let own = &d.settings.custom_palettes;
    if own.len() >= MAX_CUSTOM_PALETTES {
        return None;
    }
    (0..CUSTOM_ATTRS.len() as u8).find(|i| !own.iter().any(|p| p.id == *i))
}

/// `base`, or "base 2", "base 3" … — whichever no palette is called yet.
fn fresh_name(app: App, base: &str) -> String {
    let d = app.data.peek();
    let taken = |n: &str| d.settings.custom_palettes.iter().any(|p| p.name == n);
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !taken(n)).unwrap_or_default()
}

/// Save the draft into the settings (when it differs).
fn commit(app: App, p: &CustomPalette) {
    let same = app.data.peek().settings.custom_palettes.iter().any(|x| x == p);
    if same {
        return;
    }
    crate::state::user_changed();
    let mut data = app.data;
    let mut d = data.write();
    if let Some(x) = d.settings.custom_palettes.iter_mut().find(|x| x.id == p.id) {
        *x = p.clone();
    }
}

/// Change the draft; `done` also saves it (a picker still being dragged only re-colours).
fn edit(app: App, mut draft: Signal<CustomPalette>, done: bool, f: impl FnOnce(&mut CustomPalette)) {
    f(&mut draft.write());
    if done {
        commit(app, &draft.peek());
    }
}

/// Add `p` to the user's palettes and switch to it.
fn add(app: App, p: CustomPalette, origin: Option<(f64, f64)>) {
    crate::state::user_changed();
    let id = p.id;
    let mut data = app.data;
    data.write().settings.custom_palettes.push(p);
    app.set_palette(Palette::Custom(id), origin);
}

#[component]
pub fn PaletteSection() -> Element {
    let app = use_app();
    let t = app.t();
    let (palette, own) = {
        let d = app.data.read();
        (d.settings.palette, d.settings.custom_palettes.clone())
    };
    // Night is the main palette (Round 47); the others sit behind "More palettes" (open by itself when
    // one of them is in use or there are palettes of one's own).
    let has_own = !own.is_empty();
    let mut more = use_signal(move || palette != MAIN || has_own);
    // The palette being edited (its id) and its draft.
    let mut editing = use_signal(|| None::<u8>);
    let mut draft = use_signal(CustomPalette::default);
    // Just deleted, for Undo: (position, palette, was in use, seq).
    let mut deleted = use_signal(|| None::<(usize, CustomPalette, bool, u64)>);
    let mut del_seq = use_signal(|| 0u64);

    // The draft over the saved style sheet, so the whole app re-colours while editing.
    use_effect(move || {
        let on = editing().is_some();
        let p = draft();
        document::eval(&palette_gen::live_js(on.then_some(&p)));
    });
    use_drop(|| {
        document::eval(&palette_gen::live_js(None));
    });

    let others: Vec<Palette> = Palette::ALL.into_iter().filter(|p| *p != MAIN).collect();
    let full = own.len() >= MAX_CUSTOM_PALETTES;
    let editing_id = editing();
    let d = draft();
    let mut open_editor = move |p: CustomPalette, origin: Option<(f64, f64)>| {
        let id = p.id;
        draft.set(p);
        editing.set(Some(id));
        app.set_palette(Palette::Custom(id), origin);
    };

    rsx! {
        div { class: "set-section-title", "{t.palette}" }
        div { class: "set-card pad", "data-sid": "palette",
            // The main palette, large.
            button {
                class: if palette == MAIN { "pal-hero on" } else { "pal-hero" },
                onclick: move |e: MouseEvent| {
                    let p = e.client_coordinates();
                    editing.set(None);
                    app.set_palette(MAIN, Some((p.x, p.y)));
                },
                PalPreview { pal: MAIN }
                div { class: "pal-hero-text",
                    div { class: "pal-name", "{MAIN.name()}" span { class: "pal-tag", "{t.default_tag}" } }
                    div { class: "pal-desc", "{t.palette_desc[MAIN.index()]}" }
                }
                span { class: "pal-check", Icon { i: I::Check, size: 14.0 } }
            }
            button {
                class: if more() { "more-btn open" } else { "more-btn" },
                onclick: move |_| more.set(!more()),
                span { "{t.palette_more}" }
                Icon { i: I::ChevronDown, size: 13.0 }
            }
            div { class: if more() { "fold" } else { "fold shut" }, div { class: "fold-inner",
                div { class: "pal-cards",
                    for pal in others {
                        button {
                            key: "{pal.attr()}",
                            class: if pal == palette { "pal-card on" } else { "pal-card" },
                            onclick: move |e: MouseEvent| {
                                let p = e.client_coordinates();
                                editing.set(None);
                                app.set_palette(pal, Some((p.x, p.y)));
                            },
                            PalPreview { pal }
                            div { class: "pal-text",
                                span { class: "pal-name", "{display_name(&app, pal)}" }
                                span { class: "pal-desc", "{t.palette_desc[pal.index()]}" }
                            }
                        }
                    }
                }
                div { class: "pal-sub", "data-sid": "own_palette",
                    span { "{t.palette_yours}" }
                    if full { span { class: "pal-sub-note", "{t.palette_limit}" } }
                }
                div { class: "pal-cards",
                    for p in own.clone() {
                        // Round 19 — keyed at the item's root: a deleted palette's card is the
                        // one that leaves (the cards after it glide into its place).
                        Fragment { key: "{p.id}",
                        {
                            let pal = Palette::Custom(p.id);
                            let on = pal == palette;
                            let is_edit = editing_id == Some(p.id);
                            let cls = match (on, is_edit) {
                                (_, true) => "pal-card own on editing",
                                (true, false) => "pal-card own on",
                                _ => "pal-card own",
                            };
                            let dots = [p.base.clone(), p.accent.clone(), p.glow1.clone(), p.glow2.clone()];
                            let name = if p.name.trim().is_empty() { t.palette_new_name.to_string() } else { p.name.clone() };
                            let p2 = p.clone();
                            rsx! {
                                div { key: "{p.id}", class: "{cls}",
                                    button {
                                        class: "pal-pick",
                                        onclick: move |e: MouseEvent| {
                                            let o = e.client_coordinates();
                                            if editing.peek().is_some_and(|id| id != p.id) {
                                                editing.set(None);
                                            }
                                            app.set_palette(pal, Some((o.x, o.y)));
                                        },
                                        PalPreview { pal }
                                        div { class: "pal-text",
                                            span { class: "pal-name", "{name}" }
                                            span { class: "pal-dots",
                                                for (i, c) in dots.into_iter().enumerate() {
                                                    i { key: "{i}", style: "--d: {c};" }
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "pal-edit",
                                        title: "{t.edit}",
                                        aria_label: "{t.edit}",
                                        onclick: move |e: MouseEvent| {
                                            if editing.peek().is_some_and(|id| id == p2.id) {
                                                editing.set(None);
                                                return;
                                            }
                                            let o = e.client_coordinates();
                                            open_editor(p2.clone(), Some((o.x, o.y)));
                                        },
                                        Icon { i: I::Pencil, size: 13.0 }
                                    }
                                }
                            }
                        }
                        }
                    }
                    if !full {
                        button {
                            class: "pal-card pal-new",
                            onclick: move |e: MouseEvent| {
                                let Some(id) = free_id(app) else { return };
                                let n = app.data.peek().settings.custom_palettes.len();
                                let (base, accent, glow1, glow2) = SEEDS[n % SEEDS.len()];
                                let p = CustomPalette {
                                    id,
                                    name: fresh_name(app, t.palette_new_name),
                                    base: base.into(),
                                    accent: accent.into(),
                                    glow1: glow1.into(),
                                    glow2: glow2.into(),
                                    ..CustomPalette::default()
                                };
                                draft.set(p.clone());
                                editing.set(Some(id));
                                deleted.set(None);
                                let o = e.client_coordinates();
                                add(app, p, Some((o.x, o.y)));
                            },
                            div { class: "pal-prev pal-new-prev",
                                span { class: "pal-new-plus", Icon { i: I::Plus, size: 18.0 } }
                            }
                            div { class: "pal-text",
                                span { class: "pal-name", "{t.palette_create}" }
                                span { class: "pal-desc", "{t.palette_create_desc}" }
                            }
                        }
                    }
                }
                if let Some(id) = editing_id {
                    div { class: "pe", key: "pe-{id}",
                        div { class: "pe-top",
                            div { class: "pe-stage", PalPreview { pal: Palette::Custom(id) } }
                            div { class: "pe-top-main",
                                input {
                                    class: "pe-name",
                                    r#type: "text",
                                    maxlength: "40",
                                    value: "{d.name}",
                                    placeholder: "{t.palette_new_name}",
                                    aria_label: "{t.palette_name}",
                                    oninput: move |e| { let v = e.value(); edit(app, draft, true, move |p| p.name = v); },
                                }
                                p { class: "pe-note", "{t.palette_auto_note}" }
                                div { class: "pe-actions",
                                    button {
                                        class: "pe-btn",
                                        disabled: full,
                                        onclick: move |_| {
                                            let Some(nid) = free_id(app) else { return };
                                            let src = draft.peek().clone();
                                            let p = CustomPalette { id: nid, name: fresh_name(app, &t.palette_copy_name.replace("{name}", src.name.trim())), ..src };
                                            draft.set(p.clone());
                                            editing.set(Some(nid));
                                            add(app, p, None);
                                        },
                                        Icon { i: I::Copy, size: 13.0 }
                                        span { "{t.duplicate}" }
                                    }
                                    button {
                                        class: "pe-btn danger",
                                        onclick: move |_| {
                                            let id = draft.peek().id;
                                            let found = {
                                                let d = app.data.peek();
                                                d.settings.custom_palettes.iter().position(|p| p.id == id).map(|i| (i, d.settings.custom_palettes[i].clone()))
                                            };
                                            let Some((pos, p)) = found else { return };
                                            let was_on = app.data.peek().settings.palette == Palette::Custom(id);
                                            // Round 17 — a small trash can (src/ui/delete_fx.rs). Round 19 — it stands
                                            // in the Delete button's own place; the editor fades where it was and keeps
                                            // its room while the can plays, the card fades in its grid.
                                            crate::ui::delete_fx::trash_leave_card(".pe", ".pal-card.own.editing", crate::ui::delete_fx::Chip::Glyph("palette"));
                                            editing.set(None);
                                            crate::state::user_changed();
                                            let mut data = app.data;
                                            data.write().settings.custom_palettes.retain(|x| x.id != id);
                                            if was_on {
                                                app.set_palette(Palette::Glass, None);
                                            }
                                            app.sound(Sound::Delete);
                                            let seq = *del_seq.peek() + 1;
                                            del_seq.set(seq);
                                            deleted.set(Some((pos, p, was_on, seq)));
                                            spawn(async move {
                                                crate::platform::sleep_ms(8000).await;
                                                if deleted.peek().as_ref().map(|x| x.3) == Some(seq) {
                                                    deleted.set(None);
                                                }
                                            });
                                        },
                                        Icon { i: I::Trash, size: 13.0 }
                                        span { "{t.delete}" }
                                    }
                                    button {
                                        class: "pe-btn primary",
                                        onclick: move |_| {
                                            commit(app, &draft.peek());
                                            editing.set(None);
                                        },
                                        "{t.done}"
                                    }
                                }
                            }
                        }
                        div { class: "pe-rows",
                            ColourRow {
                                title: t.palette_base.to_string(),
                                desc: Some(t.palette_base_desc.to_string()),
                                presets: &BASES[..],
                                value: d.base.clone(),
                                onpick: move |(v, done): (String, bool)| edit(app, draft, done, move |p| p.base = v),
                            }
                            ColourRow {
                                title: t.palette_accent.to_string(),
                                desc: Some(t.palette_accent_desc.to_string()),
                                presets: &ACCENTS[..],
                                value: d.accent.clone(),
                                onpick: move |(v, done): (String, bool)| edit(app, draft, done, move |p| p.accent = v),
                            }
                            ColourRow {
                                title: format!("{} 1", t.palette_glow),
                                desc: Some(t.palette_glow_desc.to_string()),
                                presets: &GLOWS[..],
                                value: d.glow1.clone(),
                                onpick: move |(v, done): (String, bool)| edit(app, draft, done, move |p| p.glow1 = v),
                            }
                            ColourRow {
                                title: format!("{} 2", t.palette_glow),
                                desc: None,
                                presets: &GLOWS[..],
                                value: d.glow2.clone(),
                                onpick: move |(v, done): (String, bool)| edit(app, draft, done, move |p| p.glow2 = v),
                            }
                            div { class: "pe-row",
                                div { class: "pe-row-text", div { class: "pe-row-title", "{t.palette_surface}" } }
                                PeSeg {
                                    options: vec![(false, t.palette_glass.to_string()), (true, t.palette_matte.to_string())],
                                    value: d.matte,
                                    onpick: move |v: bool| edit(app, draft, true, move |p| p.matte = v),
                                }
                            }
                            div { class: "pe-row",
                                div { class: "pe-row-text", div { class: "pe-row-title", "{t.palette_contrast}" } }
                                PeSeg {
                                    options: vec![
                                        (Contrast::Soft, t.contrast_soft.to_string()),
                                        (Contrast::Standard, t.contrast_standard.to_string()),
                                        (Contrast::High, t.contrast_high.to_string()),
                                    ],
                                    value: d.contrast,
                                    onpick: move |v: Contrast| edit(app, draft, true, move |p| p.contrast = v),
                                }
                            }
                        }
                    }
                }
                if let Some(gone) = deleted().map(|(_, p, _, _)| t.palette_deleted.replace("{name}", p.name.trim())) {
                    div { class: "pal-undo",
                        span { "{gone}" }
                        button {
                            onclick: move |_| {
                                let Some((pos, mut p, was_on, _)) = deleted.take() else { return };
                                // Its id may have been taken meanwhile.
                                if app.data.peek().settings.custom_palettes.iter().any(|x| x.id == p.id) {
                                    let Some(id) = free_id(app) else { return };
                                    p.id = id;
                                }
                                if app.data.peek().settings.custom_palettes.len() >= MAX_CUSTOM_PALETTES {
                                    return;
                                }
                                let id = p.id;
                                crate::state::user_changed();
                                let mut data = app.data;
                                {
                                    let mut d = data.write();
                                    let list = &mut d.settings.custom_palettes;
                                    list.insert(pos.min(list.len()), p);
                                }
                                if was_on {
                                    app.set_palette(Palette::Custom(id), None);
                                }
                            },
                            "{t.undo}"
                        }
                    }
                }
            } }
        }
    }
}

/// A tiny week, painted with the palette's own tokens.
#[component]
pub fn PalPreview(pal: Palette) -> Element {
    rsx! {
        div { class: "pal-prev pal-scope", "data-palette": pal.attr(),
            div { class: "pp-bar",
                span { class: "pp-today" }
                span { class: "pp-plus" }
            }
            div { class: "pp-ev cc-0", style: "left: 6%; top: 34%; height: 24%;" }
            div { class: "pp-ev cc-2", style: "left: 6%; top: 64%; height: 28%;" }
            div { class: "pp-ev cc-3", style: "left: 37%; top: 42%; height: 22%;" }
            div { class: "pp-ev cc-4", style: "left: 37%; top: 70%; height: 20%;" }
            div { class: "pp-ev cc-1", style: "left: 68%; top: 34%; height: 40%;" }
            div { class: "pp-now" }
        }
    }
}

/// One colour of the editor: a title, the offered swatches and the system picker.
/// `onpick` gets (colour, done): `done` is false while the picker is still being dragged.
#[component]
fn ColourRow(title: String, desc: Option<String>, presets: &'static [&'static str], value: String, onpick: EventHandler<(String, bool)>) -> Element {
    let app = use_app();
    let t = app.t();
    let own = !presets.iter().any(|c| c.eq_ignore_ascii_case(&value));
    let lower = value.to_ascii_lowercase();
    rsx! {
        div { class: "pe-row",
            div { class: "pe-row-text",
                div { class: "pe-row-title", "{title}" }
                if let Some(d) = desc { div { class: "pe-row-desc", "{d}" } }
            }
            div { class: "pe-sws",
                for c in presets.iter().copied() {
                    button {
                        key: "{c}",
                        class: if c.eq_ignore_ascii_case(&value) { "pe-sw on" } else { "pe-sw" },
                        style: "--sw: {c};",
                        aria_label: "{c}",
                        onclick: move |_| onpick.call((c.to_string(), true)),
                    }
                }
                label {
                    class: if own { "pe-sw own on" } else { "pe-sw own" },
                    style: "--sw: {value};",
                    title: "{t.custom_colour}",
                    input {
                        r#type: "color",
                        class: "hidden-file",
                        aria_label: "{t.custom_colour}",
                        value: "{lower}",
                        oninput: move |e| if let Some(v) = norm(&e.value()) { onpick.call((v, false)) },
                        onchange: move |e| if let Some(v) = norm(&e.value()) { onpick.call((v, true)) },
                    }
                }
            }
        }
    }
}

#[component]
fn PeSeg<T: Clone + PartialEq + 'static>(options: Vec<(T, String)>, value: T, onpick: EventHandler<T>) -> Element {
    let n = options.len();
    let i = options.iter().position(|(v, _)| *v == value).unwrap_or(0);
    rsx! {
        div { class: "segmented small pe-seg", style: "--n: {n}; --i: {i};",
            div { class: "seg-pill" }
            for (v, label) in options {
                {
                    let active = v == value;
                    rsx! {
                        button {
                            class: if active { "seg active" } else { "seg" },
                            onclick: move |_| onpick.call(v.clone()),
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}
