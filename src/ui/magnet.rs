//! Round 17 — magnetic sliders: dragging any slider gently pulls it onto round values
//! (50, 55, 60 … %, 0 for a brightness, 100 % a little harder), so they are easy to hit; the
//! values between stay reachable and the arrow keys keep their exact steps.
//!
//! It all happens in the page (`magnet.js`), before Dioxus reads the value, so the knob, the
//! number beside it and the saved setting agree. A slider says where its magnets are with data
//! attributes (see `magnet.js`): the components here give them in one place —
//! customize.rs `Slider` / `VolumeRow`, effects.rs `FxSlider`, the focus sound's volume in
//! widgets.rs.
//!
//! Round 18 — the number beside a slider settles only once the value is chosen (let go on a
//! round value), not each time a drag passes one; and in the Mac app the trackpad gives a light
//! tick as the knob lands on a magnet mid-drag, like Keynote's alignment guides (Settings →
//! General → Haptic feedback).

use dioxus::prelude::*;

const MAGNET_JS: &str = include_str!("magnet.js");

/// Magnets on every multiple of 5 (`data-snap`): the round numbers a percentage, a brightness
/// or a blur in px is usually set to.
pub const EVERY_5: &str = "5";

/// Installs `magnet.js` (called once from `Root`). It only listens: nothing runs until a
/// slider is pressed.
pub fn use_magnets() {
    use_hook(|| {
        document::eval(MAGNET_JS);
    });
    // Round 18 — the Mac app: magnet.js calls `onTick` as a dragged knob lands on a magnet (at
    // most once per magnet, never faster than every 45 ms), and the trackpad ticks. Nothing is
    // sent while no slider is dragged.
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    {
        let app = crate::state::use_app();
        use_hook(move || {
            spawn(async move {
                let mut ev = document::eval(
                    "window.__monoMagnet.onTick = () => dioxus.send(1);
                     await new Promise(() => {});",
                );
                while ev.recv::<u8>().await.is_ok() {
                    if app.data.peek().settings.haptics {
                        #[cfg(feature = "update-test")]
                        crate::update::service::note("magnet: haptic tick");
                        haptic::alignment();
                    }
                }
            });
        });
    }
}

/// Round 18 — the trackpad's light "alignment" tick, the one Keynote gives as a shape meets a
/// guide (NSHapticFeedbackManager). A mouse, or a Mac without a Force Touch trackpad, simply
/// feels nothing.
///
/// Round 19 — also the drags and swipes of src/ui/haptics.rs (`perform`, `LEVEL_CHANGE`).
#[cfg(all(feature = "desktop", target_os = "macos"))]
pub(crate) mod haptic {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    /// NSHapticFeedbackPatternAlignment (an NSInteger) and NSHapticFeedbackPerformanceTimeNow
    /// (an NSUInteger).
    pub const ALIGNMENT: isize = 1;
    /// Round 19 — NSHapticFeedbackPatternLevelChange: a firmer step (a page turned, another day).
    pub const LEVEL_CHANGE: isize = 2;
    pub const NOW: usize = 1;

    /// The system's performer (id<NSHapticFeedbackPerformer>).
    pub fn performer() -> Option<Retained<AnyObject>> {
        // SAFETY: a class method that takes nothing and returns an object (or nil).
        unsafe { msg_send![class!(NSHapticFeedbackManager), defaultPerformer] }
    }

    /// One tick, now.
    pub fn alignment() {
        perform(ALIGNMENT);
    }

    /// One tick of `pattern` (ALIGNMENT or LEVEL_CHANGE), now.
    pub fn perform(pattern: isize) {
        if let Some(p) = performer() {
            // SAFETY: -performFeedbackPattern:performanceTime: takes an NSInteger and an
            // NSUInteger and returns nothing (the test below checks this against AppKit).
            let _: () = unsafe { msg_send![&*p, performFeedbackPattern: pattern, performanceTime: NOW] };
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::io::Write;
    use std::process::{Command, Stdio};

    /// The magnet math in magnet.js, run by node (skipped where node isn't installed). The
    /// sliders are 196 px wide (180 px of travel), as in Settings.
    #[test]
    fn magnets_pull_to_round_values_and_leave_the_rest_reachable() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let script = format!(
            r#"
const src = {src};
// As Dioxus runs an eval: inside an async function, with no page around it.
(async (dioxus) => {{ eval(src); }})();
const M = globalThis.__monoMagnet;
const cfg = (min, max, step, every, at, width = 196) => ({{ min, max, step, every, at, px: (width - 16) / (max - min) }});
const eq = (a, b, what) => {{ if (a !== b) throw new Error(what + ': got ' + a + ', want ' + b); }};
const lands = (o, v, want) => eq(M.snap(v, o).v, want, 'snap ' + v + ' on ' + JSON.stringify(o));

// A percentage 0…200 (an effect's strength): multiples of 5, 100 stronger.
const fx = cfg(0, 200, 1, 5, [100]);
lands(fx, 74, 75); lands(fx, 76, 75); lands(fx, 73, 73); lands(fx, 72, 72); lands(fx, 75, 75);
lands(fx, 98, 100); lands(fx, 102, 100); lands(fx, 97, 97); lands(fx, 103, 103);
lands(fx, 1, 0); lands(fx, 199, 200);
eq(M.snap(74, fx).at, 75, 'the magnet it sits on'); eq(M.snap(73, fx).at, null, 'between magnets');
// A brightness −50…50: 0 is the strong one.
const br = cfg(-50, 50, 1, 5, [0]);
lands(br, -2, 0); lands(br, 2, 0); lands(br, -3, -3); lands(br, -21, -20); lands(br, -22, -22);
// Blur 0…40 px: 4.5 px a value, the magnet still reaches one value either side.
const blur = cfg(0, 40, 1, 5, []);
lands(blur, 11, 10); lands(blur, 12, 12); lands(blur, 14, 15);
// A slider where every value is easy to hit (50 px apiece) isn't pulled at all.
const wide = cfg(0, 20, 1, 5, [], 1016);
lands(wide, 11, 11); lands(wide, 9, 9);
// A slider that already steps by 5: nothing to pull.
const vol = cfg(0, 150, 5, 5, [100]);
for (let v = 0; v <= 150; v += 5) lands(vol, v, v);

// However the slider is sized, two values stay free between regular magnets, and one at least
// beside a strong magnet; no magnet reaches more than two values.
for (const w of [80, 120, 196, 300, 600]) {{
  for (const [min, max, at] of [[0, 200, [100]], [20, 95, []], [0, 40, []], [-50, 50, [0]], [25, 250, [50, 100, 150]]]) {{
    const o = cfg(min, max, 1, 5, at, w);
    let prev = null, run = 0;
    for (let v = min; v <= max; v++) {{
      const r = M.snap(v, o);
      if (r.at === null) {{ run++; continue; }}
      if (Math.abs(r.v - v) > 2) throw new Error('a magnet reached ' + v + ' from ' + r.v);
      if (prev !== null && r.at !== prev) {{
        const need = at.includes(prev) || at.includes(r.at) ? 1 : 2;
        if (run < need) throw new Error(run + ' free between ' + prev + ' and ' + r.at + ' at ' + w + ' px');
      }}
      prev = r.at;
      run = 0;
    }}
  }}
}}

// A spacing for sliders that don't name one.
eq(M.autoEvery(100, 1), 5, '0…100'); eq(M.autoEvery(40, 1), 5, '0…40');
eq(M.autoEvery(250, 1), 10, '0…250'); eq(M.autoEvery(1, 0.01), 0.05, '0…1');
eq(M.fmt(0.30000000004, 0.01), '0.30', 'decimals'); eq(M.fmt(75, 1), '75', 'whole');

// Round 18 — letting go settles the number only on a value a magnet holds.
eq(M.onMagnet(75, fx), true, 'let go on 75'); eq(M.onMagnet(100, fx), true, 'on 100');
eq(M.onMagnet(73, fx), false, 'let go between'); eq(M.onMagnet(11, wide), false, 'no magnets on a wide slider');

// Round 18 — haptic ticks: one per magnet reached, none while resting on it, none for the
// magnet the knob started on, at most one per 45 ms, and the same magnet again only after
// the knob was away from it for 150 ms.
{{
  const h = M.ticker(50);
  const seq = (steps) => steps.map(([at, t]) => M.ticks(h, at, t) ? 1 : 0).join('');
  eq(seq([[50, 0], [50, 10], [null, 20]]), '000', 'the start magnet');
  eq(seq([[55, 100], [55, 110], [55, 120]]), '100', 'one tick on 55');
  eq(seq([[null, 130], [55, 160]]), '00', 'a twitch off and back');
  eq(seq([[null, 200], [55, 400]]), '01', 'away long enough');
  eq(seq([[60, 460], [65, 480], [null, 490], [70, 520]]), '1001', 'a fast drag: not faster than 45 ms');
  eq(seq([[null, 530], [65, 700]]), '01', 'a skipped magnet ticks when reached again');
}}
console.log('ok');
"#,
            src = serde_json::to_string(super::MAGNET_JS).unwrap()
        );
        let mut node = Command::new("node").arg("-").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        node.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
        let out = node.wait_with_output().unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "ok",
            "magnet.js: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The constants the docs and the Settings rows rely on.
    #[test]
    fn magnet_js_reads_the_attributes_the_sliders_set() {
        let js = super::MAGNET_JS;
        assert!(js.contains("el.dataset.snap") && js.contains("el.dataset.snapAt"), "data-snap / data-snap-at");
        assert!(js.contains("s === 'off'"), "data-snap=\"off\" opts out");
        assert!(js.contains("'input'") && js.contains("}, true);"), "the input listener is in the capture phase");
        assert_eq!(super::EVERY_5, "5");
        // Round 18 — the number settles on release only, and the Mac app's hook is there.
        assert!(!js.contains("SETTLE_MS") && js.contains("release(true)"), "no pulse mid-drag");
        assert!(js.contains("G.__monoMagnet.onTick"), "the tick hook magnet.rs sets");
    }

    /// Round 18 — the haptic call is what AppKit has: -performFeedbackPattern:performanceTime:
    /// on the default performer takes an NSInteger and an NSUInteger and returns nothing (a
    /// wrong type there would be undefined behaviour, so it is checked here, without ticking).
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    #[test]
    fn the_haptic_call_matches_appkit() {
        use objc2::encode::Encode;
        use objc2::sel;
        let p = super::haptic::performer().expect("NSHapticFeedbackManager.defaultPerformer");
        let m = p.class().instance_method(sel!(performFeedbackPattern:performanceTime:)).expect("the method");
        let ty = |i| m.argument_type(i).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        assert!(isize::ENCODING.equivalent_to_str(&ty(2)), "pattern: {}", ty(2));
        assert!(usize::ENCODING.equivalent_to_str(&ty(3)), "time: {}", ty(3));
        assert_eq!(m.return_type().to_string_lossy(), "v");
    }
}
