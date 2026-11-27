//! Round 19 — more trackpad ticks in the Mac app (Settings → General → Haptic feedback; the
//! sliders' ticks are in magnet.rs, and this uses the same performer).
//!
//! Only where the hand on the trackpad is moving something and can't easily see the step it
//! just took, the way iPhone Calendar and Keynote's guides do it:
//! - dragging an event, a new one or a task in the time grid, or its bottom edge: a light
//!   alignment tick each time it lands on another 15-minute slot;
//! - the same drag crossing into another day: one firmer "level change" step instead;
//! - in the month view and the all-day row, each new day under the event: a light tick;
//! - a two-finger swipe that turns the page (previous / next week…): one firm step, once a
//!   swipe (the swipe logic turns one page a swipe, src/ui/mod.rs `POINTER_JS`).
//!
//! Left out on purpose: switches, buttons, checkboxes and the drop itself — those are clicks,
//! and the trackpad's own click is already felt there (a tick on top would be a double click
//! under the finger, which no Apple app does); the grid's auto-scroll at the edges (it would
//! tick on its own, with no hand movement). Ticks are at most one per 45 ms, like the sliders'.
//! Nothing here runs unless something is being dragged or swiped.

// Only the Mac app ticks: elsewhere the decisions below are only compiled for their tests.
#![cfg_attr(not(all(feature = "desktop", target_os = "macos")), allow(dead_code))]
#[allow(unused_imports)]
use dioxus::prelude::*;

use crate::state::{App, Preview};

/// Which tick (NSHapticFeedbackPattern).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tick {
    /// Alignment: a light snap.
    Align,
    /// Level change: a firmer step.
    Level,
}

/// The shortest gap between two ticks (ms), as for the sliders' magnets.
const MIN_GAP_MS: f64 = 45.0;

/// What a drag's new preview should feel like after the last one (None: nothing changed, or it
/// is off any target). The first preview of a drag is only remembered.
pub fn drag_tick(prev: Option<&Preview>, next: &Preview) -> Option<Tick> {
    match (prev?, next) {
        (_, Preview::Free) | (Preview::Free, _) => None,
        (Preview::Block { day: d0, start: s0, end: e0 }, Preview::Block { day: d1, start: s1, end: e1 }) => {
            if d0 != d1 {
                Some(Tick::Level)
            } else if (s0, e0) != (s1, e1) {
                Some(Tick::Align)
            } else {
                None
            }
        }
        (a, b) if a == b => None,
        // Another day in the month view or the all-day row, or between the grid and that row.
        _ => Some(Tick::Align),
    }
}

/// At most one tick per `MIN_GAP_MS`; a step skipped is not made up for later.
#[derive(Default, Debug)]
pub struct Throttle {
    last: Option<f64>,
}

impl Throttle {
    pub fn allow(&mut self, now_ms: f64) -> bool {
        if self.last.is_some_and(|l| now_ms - l < MIN_GAP_MS) {
            return false;
        }
        self.last = Some(now_ms);
        true
    }
}

#[cfg(all(feature = "desktop", target_os = "macos"))]
mod live {
    use std::cell::RefCell;
    use std::time::Instant;

    use super::{Throttle, Tick};
    use crate::state::Preview;

    thread_local! {
        /// The last preview of the drag going on (not `Free`), to compare the next one with.
        pub static LAST: RefCell<Option<Preview>> = const { RefCell::new(None) };
        static GATE: RefCell<(Option<Instant>, Throttle)> = RefCell::new((None, Throttle::default()));
    }

    /// Tick now unless the last tick was too recent.
    pub fn tick(t: Tick, what: &str) {
        let ok = GATE.with(|g| {
            let mut g = g.borrow_mut();
            let start = *g.0.get_or_insert_with(Instant::now);
            g.1.allow(start.elapsed().as_secs_f64() * 1000.0)
        });
        #[cfg(feature = "update-test")]
        crate::update::service::note(&format!("haptic: {t:?} {what}{}", if ok { "" } else { " (too soon, skipped)" }));
        let _ = what;
        if ok {
            use crate::ui::magnet::haptic;
            haptic::perform(match t {
                Tick::Align => haptic::ALIGNMENT,
                Tick::Level => haptic::LEVEL_CHANGE,
            });
        }
    }
}

/// After each pointer move of a drag (src/ui/mod.rs): tick when the event lands somewhere new.
pub fn drag_moved(app: App) {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    {
        let Some(d) = app.drag.peek().clone() else { return };
        if !d.active {
            // Not a drag yet (or a new one): nothing to compare with.
            live::LAST.with(|l| l.borrow_mut().take());
            return;
        }
        let Some(p) = app.preview(&d) else { return };
        if p == Preview::Free {
            return;
        }
        let t = live::LAST.with(|l| {
            let mut l = l.borrow_mut();
            let t = drag_tick(l.as_ref(), &p);
            *l = Some(p);
            t
        });
        if let Some(t) = t {
            if app.data.peek().settings.haptics {
                live::tick(t, "drag");
            }
        }
    }
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let _ = app;
}

/// The drag ended or was cancelled.
pub fn drag_over() {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    live::LAST.with(|l| l.borrow_mut().take());
}

/// A two-finger swipe turned the page.
pub fn page_turned(app: App) {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    if app.data.peek().settings.haptics {
        live::tick(Tick::Level, "page turned");
    }
    #[cfg(not(all(feature = "desktop", target_os = "macos")))]
    let _ = app;
}

/// Called once from `Root`. Only a test copy does anything here: with MONO_HAPTIC_AUTOTEST=1
/// ("update-test" builds) it drags through the week view and swipes, through the same page
/// events a hand makes, and the log (`update-test.log`) shows each tick.
pub fn use_haptics(app: App) {
    #[cfg(all(feature = "update-test", target_os = "macos"))]
    autotest::use_autotest(app);
    #[cfg(not(all(feature = "update-test", target_os = "macos")))]
    let _ = app;
}

#[cfg(all(feature = "update-test", target_os = "macos"))]
mod autotest {
    use dioxus::prelude::*;

    use crate::model::View;
    use crate::platform;
    use crate::state::{App, DragKind};
    use crate::update::service::note;

    pub fn use_autotest(app: App) {
        use_hook(move || {
            if !std::env::var("MONO_HAPTIC_AUTOTEST").is_ok_and(|v| v == "1") {
                return;
            }
            spawn(async move {
                platform::sleep_ms(3000).await;
                app.with_ui(|u| u.view = View::Week);
                platform::sleep_ms(1500).await;
                let geom = app.geom.peek().clone();
                let (Some(g), Some(sc)) = (geom.grid, geom.scroller) else {
                    note("haptic test: FAIL no grid");
                    return;
                };
                let (Ok(gr), Ok(vr)) = (g.get_client_rect().await, sc.get_client_rect().await) else {
                    note("haptic test: FAIL no rects");
                    return;
                };
                let col = gr.size.width / 7.0;
                let x0 = gr.origin.x + col * 1.5;
                let ym = vr.origin.y + vr.size.height / 2.0;
                note(&format!("haptic test: grid {:.0}×{:.0}, view {:.0}×{:.0}, hour {} px", gr.size.width, gr.size.height, vr.size.width, vr.size.height, crate::state::hour_h()));
                // 1. A new event dragged out downwards: slots only (a 15-minute step each few px).
                let step = crate::state::hour_h() / 4.0;
                let day = app.today();
                note("haptic test: 1. drag to create, 4 slots down");
                app.begin_drag_by(DragKind::Create { day }, (x0, ym - step * 2.0), false);
                platform::sleep_ms(200).await;
                let moves: Vec<(f64, f64)> = (0..=8).map(|i| (x0, ym - step * 2.0 + i as f64 * step / 2.0 + 0.5)).collect();
                move_pointer(&moves).await;
                let _ = document::eval("dispatchEvent(new PointerEvent('pointercancel', { bubbles: true }));");
                platform::sleep_ms(300).await;
                // 2. A task dragged across three days, then a slot: Level ×3, then Align.
                note("haptic test: 2. drag a task across 3 days, then a slot down");
                app.begin_drag_by(DragKind::Task { task: 0, title: "test".into(), minutes: 30 }, (x0, ym), false);
                platform::sleep_ms(200).await;
                let mut moves = vec![(x0 + 6.0, ym)];
                moves.extend((1..=3).map(|i| (x0 + col * i as f64, ym)));
                moves.push((x0 + col * 3.0, ym + step + 1.0));
                move_pointer(&moves).await;
                let _ = document::eval("dispatchEvent(new PointerEvent('pointercancel', { bubbles: true }));");
                platform::sleep_ms(300).await;
                // 3. A two-finger swipe over the calendar: one page, one tick.
                note("haptic test: 3. swipe");
                let anchor = app.ui.peek().anchor;
                let _ = document::eval(&format!(
                    "const el = document.querySelector('.stage');
                     for (let i = 0; i < 8; i++) {{
                       el.dispatchEvent(new WheelEvent('wheel', {{ deltaX: 30, deltaY: 0, bubbles: true }}));
                       await new Promise(r => setTimeout(r, 16));
                     }}"
                ));
                platform::sleep_ms(800).await;
                note(&format!("haptic test: page {anchor} → {}", app.ui.peek().anchor));
                // 4. Off in Settings: nothing.
                let mut data = app.data;
                data.write().settings.haptics = false;
                note("haptic test: 4. setting off, swipe again (no tick expected)");
                let _ = document::eval(&format!(
                    "await new Promise(r => setTimeout(r, 300));
                     const el = document.querySelector('.stage');
                     for (let i = 0; i < 8; i++) {{
                       el.dispatchEvent(new WheelEvent('wheel', {{ deltaX: -30, deltaY: 0, bubbles: true }}));
                       await new Promise(r => setTimeout(r, 16));
                     }}"
                ));
                platform::sleep_ms(1200).await;
                data.write().settings.haptics = true;
                note("haptic test: done");
            });
        });
    }

    /// Pointer moves with the button held, 70 ms apart (each one reaches Rust, see POINTER_JS).
    async fn move_pointer(points: &[(f64, f64)]) {
        for &(x, y) in points {
            let _ = document::eval(&format!("dispatchEvent(new PointerEvent('pointermove', {{ clientX: {x}, clientY: {y}, buttons: 1, bubbles: true }}));"));
            platform::sleep_ms(70).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn block(d: u32, h: u32, m: u32, len: i64) -> Preview {
        let day = NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
        let start = day.and_hms_opt(h, m, 0).unwrap();
        Preview::Block { day, start, end: start + chrono::Duration::minutes(len) }
    }

    #[test]
    fn a_tick_for_each_new_slot_a_firmer_one_for_another_day() {
        let a = block(24, 9, 0, 60);
        assert_eq!(drag_tick(None, &a), None, "the first preview is only remembered");
        assert_eq!(drag_tick(Some(&a), &a), None, "same place: nothing");
        assert_eq!(drag_tick(Some(&a), &block(24, 9, 15, 60)), Some(Tick::Align), "moved a slot");
        assert_eq!(drag_tick(Some(&a), &block(24, 9, 0, 75)), Some(Tick::Align), "resized a slot");
        assert_eq!(drag_tick(Some(&a), &block(25, 9, 0, 60)), Some(Tick::Level), "another day");
        assert_eq!(drag_tick(Some(&a), &Preview::Free), None, "off the grid");
        assert_eq!(drag_tick(Some(&Preview::Free), &a), None, "back on it");
        let d = |n| Preview::Day { date: NaiveDate::from_ymd_opt(2026, 11, n).unwrap() };
        assert_eq!(drag_tick(Some(&d(3)), &d(3)), None);
        assert_eq!(drag_tick(Some(&d(3)), &d(4)), Some(Tick::Align), "month view: a light tick a day");
        assert_eq!(drag_tick(Some(&a), &d(24)), Some(Tick::Align), "into the all-day row");
    }

    #[test]
    fn never_faster_than_45_ms() {
        let mut t = Throttle::default();
        let got: String = [0.0, 10.0, 44.0, 45.0, 50.0, 100.0, 200.0].iter().map(|&ms| if t.allow(ms) { '1' } else { '0' }).collect();
        assert_eq!(got, "1001011");
    }
}
