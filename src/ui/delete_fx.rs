//! Round 17 — delete animations.
//!
//! * In the calendar, a deleted event (every piece of it on screen: each day of a multi-day
//!   event, or only the one occurrence of a series) or a deleted task crumbles into fine dust
//!   that drifts up and to the side and fades, the way Telegram deletes a message.
//! * In Settings, something deleted for good (a calendar, a template, an own palette, a world
//!   clock, a background, an own sound, Recently deleted) drops into a small trash can that
//!   opens at the button you pressed, swallows it and shuts with a little bounce.
//!
//! The data changes at once, exactly as before (Undo is untouched): call these *before* the
//! change, while the item is still on screen. The page side (delete_fx.js) copies what it
//! needs right away and plays on that copy in a layer above the page, so it doesn't matter
//! that Dioxus removes the real node. One short burst; Battery saver and "Reduce motion" get a
//! quick fade instead.
//!
//! Views mark what can crumble: `data-ev` (event id) with `data-occ` (occurrence date) on each
//! drawn piece of an event, `data-task` on a to-do row.
//!
//! Round 18: the dust runs at full frame rate in WebKit (the Mac app) and starts at once; what
//! was around a deleted event glides to its new place (events side by side in a day column get
//! wider, rows below close up) instead of jumping, and Undo / Redo settle the day columns the
//! same way (`settle`).
//!
//! Round 19: in Settings the can stands in the pressed button's own place, clipped to the
//! sheet, and nothing moves under it: whatever went with the button keeps its room until the
//! can has gone, then everything glides to where it ends up (delete_fx.js `keep`, `drop`).
//!
//! Round 37: after the dust nothing of the item shows again. The copy's look was frozen onto
//! every node of it, `visibility: visible` included, so hiding the copy once the front had
//! crossed it hid only its box: Chrome (the web app on a PC, WebView2 on Windows) painted the
//! words again, unmasked, until the copy went half a second later, and WebKit left the last
//! sliver of the mask (an icon at the right end) standing. Now a copy's nodes inherit their
//! visibility (only one that differs from its parent's is written) and the copy goes as soon as
//! the front has crossed it. The same fix makes the Settings copies held back (a background's
//! rows below, the button inside a row's copy) really hidden: a "Glass" row stood doubled while
//! the real one glided up. And a copy keeps the item's own paint where a page rule reaches only
//! the copy in the layer: a phone's month bar came out transparent and just went, now it crumbles.

use chrono::NaiveDate;
use dioxus::prelude::*;

use crate::model::Id;

const JS: &str = include_str!("delete_fx.js");

/// Put the page side in place (once, from `Root`).
pub fn install() {
    document::eval(JS);
}

fn call(f: &str, arg: &str) {
    document::eval(&format!("if (window.__monoDust) window.__monoDust.{f}({arg});"));
}

/// The pieces of event `id` on screen: all of them, or the occurrence on `date` only.
pub fn event_selector(id: Id, date: Option<NaiveDate>) -> String {
    match date {
        Some(d) => format!("[data-ev=\"{id}\"][data-occ=\"{d}\"]"),
        None => format!("[data-ev=\"{id}\"]"),
    }
}

/// The to-do row of task `id`.
pub fn task_selector(id: Id) -> String {
    format!("[data-task=\"{id}\"]")
}

/// Undo / Redo is about to change the calendar: the events that stay in the day columns on
/// screen glide to their new places (e.g. narrower again beside an event that came back)
/// instead of jumping there. Call it before the change.
pub fn settle() {
    call("settle", "");
}

/// Everything matching the CSS selector `sel` crumbles into dust.
pub fn crumble(sel: &str) {
    call("crumble", &serde_json::Value::from(sel).to_string());
}

/// Event `id` is being deleted (only its occurrence on `date`, when given).
pub fn crumble_event(id: Id, date: Option<NaiveDate>) {
    crumble(&event_selector(id, date));
}

/// Task `id` is being deleted.
pub fn crumble_task(id: Id) {
    crumble(&task_selector(id));
}

/// What a Settings deletion throws away, for the page side (see `trash`).
pub fn trash_spec(row: Option<&str>, part: Option<&str>, all: Option<&str>, keep: bool) -> serde_json::Value {
    serde_json::json!({ "row": row, "part": part, "all": all, "keep": keep })
}

fn trash(spec: serde_json::Value) {
    call("trash", &spec.to_string());
}

/// A row leaves a Settings list for good: the row around the pressed button that matches
/// `row` (else the first on the page) — or just its `part` — drops into the can and the list
/// closes up behind it.
pub fn trash_row(row: &str, part: Option<&str>) {
    trash(trash_spec(Some(row), part, None, false));
}

/// Every row matching `all` drops into the can, one after another (Recently deleted → Empty).
pub fn trash_all(all: &str) {
    trash(trash_spec(None, None, Some(all), false));
}

/// What drops into the can when the row stays (`trash_keep`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chip<'a> {
    /// A small picture of what was removed (a `data:image/…;base64,` URL; else `Label`'s
    /// place is taken by a glyph of a photo).
    Picture(&'a str),
    /// A word: the file's kind (GIF, MP4, …).
    Label(&'a str),
    /// A glyph: "photo" or "note".
    Glyph(&'static str),
}

impl Chip<'_> {
    fn json(self) -> serde_json::Value {
        match self {
            Chip::Picture(p) => serde_json::json!({ "img": p, "glyph": "photo" }),
            Chip::Label(t) => serde_json::json!({ "text": t }),
            Chip::Glyph(g) => serde_json::json!({ "glyph": g }),
        }
    }
}

/// Round 19 — the row stays and only what it held goes (a background, an own sound): the
/// pressed button turns into the can in its own place (kept until the can is gone, so the
/// row's text never flows under it), `chip` rises out of that place and drops in, and the
/// row's `fade` (e.g. the kind tag in its title) fades where it is.
pub fn trash_keep(row: &str, fade: Option<&str>, chip: Chip) {
    let mut spec = trash_spec(Some(row), fade, None, true);
    spec["chip"] = chip.json();
    trash(spec);
}

/// Like `trash_keep`, but the row goes too, with the rows right under it that match `along`
/// (an own sound: its file row and notes): copies of them fade where they were and their
/// room is kept while the can plays, then closes smoothly.
pub fn trash_leave(row: &str, along: Option<&str>, chip: Chip) {
    trash(leave_spec(row, along, chip));
}

/// Round 19 — an editor that closes as what it edits goes (an own palette): like
/// `trash_leave` for the editor `row` (around the pressed button), and `card` — what was
/// edited, elsewhere on the page (the palette's card in its grid) — fades where it is while
/// the cards after it glide into its place.
pub fn trash_leave_card(row: &str, card: &str, chip: Chip) {
    let mut spec = leave_spec(row, None, chip);
    spec["also"] = card.into();
    trash(spec);
}

fn leave_spec(row: &str, along: Option<&str>, chip: Chip) -> serde_json::Value {
    let mut spec = trash_spec(Some(row), None, None, true);
    spec["chip"] = chip.json();
    spec["gone"] = true.into();
    spec["along"] = along.into();
    spec
}

/// Nothing on screen leaves (Reset everything): a sheet of paper drops into the can that
/// opens at the pressed button.
pub fn trash_paper() {
    trash(trash_spec(None, None, None, true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_name_the_pieces() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
        assert_eq!(event_selector(42, None), "[data-ev=\"42\"]");
        // The date reads as the views write it (`{date}` in rsx is the same Display).
        assert_eq!(event_selector(42, Some(d)), "[data-ev=\"42\"][data-occ=\"2026-11-21\"]");
        assert_eq!(task_selector(7), "[data-task=\"7\"]");
        // Passed to the page as a JS string, quotes escaped.
        assert_eq!(serde_json::Value::from(event_selector(1, None).as_str()).to_string(), r#""[data-ev=\"1\"]""#);
    }

    #[test]
    fn trash_spec_shape() {
        let v = trash_spec(Some(".cal-row"), Some(".cal-row-main"), None, false);
        assert_eq!(v["row"], ".cal-row");
        assert_eq!(v["part"], ".cal-row-main");
        assert!(v["all"].is_null());
        assert_eq!(v["keep"], false);
        assert_eq!(trash_spec(None, None, Some(".trash-row"), false)["all"], ".trash-row");
    }

    /// Round 19: a background / own sound removed — the chip the page drops into the can.
    #[test]
    fn keep_chip_shape() {
        let p = Chip::Picture("data:image/jpeg;base64,AAAA").json();
        assert_eq!(p["img"], "data:image/jpeg;base64,AAAA");
        // A picture the page won't take still shows as a photo glyph.
        assert_eq!(p["glyph"], "photo");
        assert_eq!(Chip::Label("GIF").json()["text"], "GIF");
        assert_eq!(Chip::Glyph("note").json()["glyph"], "note");
        let l = leave_spec(".snd-sub", Some(".snd-note"), Chip::Glyph("note"));
        assert_eq!((l["row"].as_str(), l["gone"].as_bool(), l["along"].as_str(), l["keep"].as_bool()), (Some(".snd-sub"), Some(true), Some(".snd-note"), Some(true)));
        assert!(JS.contains("const leave = row && o.gone ? planLeave(row, o.along) : null;"));
        // The page side plays it in the button's own place, inside the sheet, never over text.
        assert!(JS.contains("if (o.keep && o.chip && btn && keep(o, btn)) return;"));
        // The kept room lets go only after the can has gone (never while it stands on the text
        // that flows back in).
        assert!(JS.contains("holdRoom(btn, row, KEEP_T + 40)") && JS.contains("leave.hold(KEEP_T + 40)") && JS.contains("sheetBox(btn)"));
        // Only a real base64 picture becomes a CSS url().
        assert!(JS.contains(r"const PIC = /^data:image\/[a-z0-9.+-]+;base64,[A-Za-z0-9+/=]+$/;"));
    }

    /// Round 19: the old paths (a calendar, a template, a world clock, Empty, Reset) play the
    /// same way — in the button's own place, nothing flowing under the can, clipped to the
    /// sheet — and an own palette goes like an own sound, its card fading in the grid.
    #[test]
    fn old_paths_keep_their_room() {
        assert!(JS.contains("if (btn && !o.chip && drop(o, btn)) return;"));
        // Whatever went with the button keeps its room until the can has gone; a card that
        // empties keeps its height; a button that stays keeps its width.
        assert!(JS.contains("holdSize(btn, T + 40)") && JS.contains("holdGone(btn, top, T + 40)") && JS.contains("lockH(card, T + 40)"));
        // A background's rows that go fade where they were; the card under them holds still.
        assert!(JS.contains("lockH(row.parentElement, KEEP_T + 40, { fade: false, clip: true })"));
        let mut v = leave_spec(".pe", None, Chip::Glyph("palette"));
        v["also"] = ".pal-card.own.editing".into();
        assert_eq!((v["row"].as_str(), v["also"].as_str(), v["chip"]["glyph"].as_str()), (Some(".pe"), Some(".pal-card.own.editing"), Some("palette")));
        assert!(JS.contains("o.also ? document.querySelector(o.also) : null") && JS.contains("palette: '<path"));
    }

    /// The page side stays light: one burst per deletion, nothing that keeps running.
    #[test]
    fn page_side_is_a_single_burst() {
        assert!(JS.contains("window.__monoDust = { crumble, trash, settle }"));
        assert!(!JS.contains("setInterval"), "nothing may tick while idle");
        assert!(!JS.contains("infinite"));
        // The loop ends with the effect, and a timer clears up if frames stop.
        assert!(JS.contains("cancelAnimationFrame(raf)"));
        assert!(JS.contains("setTimeout(finish"));
        // Battery saver and Reduce motion fade instead.
        assert!(JS.contains("low-power") && JS.contains("prefers-reduced-motion"));
        // Copies and canvases go away afterwards.
        assert!(JS.contains("run.cv.remove()") && JS.contains("b.remove()"));
    }

    /// Round 37: once the front has crossed it, nothing of the deleted item shows again.
    #[test]
    fn nothing_shows_after_the_dust() {
        // The copy goes, not just hidden (Chrome painted its words again, unmasked).
        assert!(JS.contains("run.g.remove();\n        run.gone = true;"));
        assert!(!JS.contains("run.g.style.visibility = 'hidden'"));
        // Frozen copies inherit their visibility: hiding a copy (or a part of it) hides it all.
        assert_eq!(JS.matches("if (v === '' || (p === 'visibility' && !ownVis(el, v))) continue;").count(), 2);
        assert!(JS.contains("const ownVis = (el, v) => { const p = el.parentElement; return !p || getComputedStyle(p).visibility !== v; };"));
        // The real node stays hidden until Dioxus takes it away; the copy shows meanwhile.
        assert!(JS.contains("hideFor(el, 450)") && JS.contains("st.visibility = 'visible';"));
        // A copy keeps the item's own paint over a page rule that only reaches it in the layer
        // (a phone's month bar came out transparent: no grains, it just went).
        assert!(JS.contains("const SKIN = ['background-color', 'background-image', 'color', 'box-shadow'];"));
        assert!(JS.contains("if (cs.getPropertyValue(p) !== want[k]) c.style.setProperty(p, want[k], 'important');"));
    }

    /// Round 18: what kept WebKit at a few frames a second must not come back.
    #[test]
    fn dust_is_cheap_in_webkit() {
        // Grains are drawn from an ordinary canvas: the one read back (kept in main memory)
        // is copied over once, never drawn from per grain.
        assert!(JS.contains("octx.drawImage(cv, 0, 0)"));
        assert!(JS.contains("c.drawImage(src, P[j + 2], P[j + 3], sw, sw, X[i], Y[i], s, s)"));
        assert_eq!(JS.matches("{ willReadFrequently: true }").count(), 1, "only the painting that is read back");
        // Grouped by alpha (one state change per group), scratch made once per piece.
        assert!(JS.contains("c.globalAlpha = (l + 0.5) / LEVELS"));
        // No CSS filter or canvas shadow per frame; a window you aren't looking at fades.
        assert!(!JS.contains("shadowBlur") && !JS.contains("ctx.filter") && !JS.contains("c.filter"));
        assert!(JS.contains("root.classList.contains('idle')"));
        // Neighbours glide for that one change only, and the watcher always lets go.
        assert!(JS.contains("mo.disconnect()") && JS.contains("setTimeout(() => { if (!done) stop(); }"));
    }
}
