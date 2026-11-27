// Round 17 — magnetic sliders (installed once by src/ui/magnet.rs).
//
// Dragging a slider gently pulls its value onto round numbers — 50, 55, 60 … for a
// percentage, 0 for a brightness, 100 % harder than the rest — so they are easy to land on.
// Magnetic, not stepped: the values between the magnets stay reachable, and the arrow keys
// keep their exact steps (only a pointer drag or a click on the track is pulled).
//
// A capture-phase 'input' listener on the window moves the knob before Dioxus reads the value
// (its listener sits on the root, in the bubble phase), so the knob, the number beside it and
// the saved setting always agree.
//
// Each slider says where its magnets are, in its own units (every slider today shows its raw
// value, so these are the numbers it shows):
//   data-snap="5"        a magnet on every multiple of 5;
//   data-snap-at="100"   stronger magnets (a neutral or "as designed" value), comma-separated;
//   data-snap="off"      no magnets (e.g. a slider that already steps by 5).
// Without data-snap a round spacing is picked from the slider's range.
//
// How far a magnet reaches is measured on the screen (a few pixels, so it feels the same on a
// short slider and a long one), but never so far that the values between are swallowed: at
// least two of them stay free between two regular magnets.
//
// Round 18 — the number settles only once the value is chosen: when the slider is let go (the
// end of a drag, or a click on the track) on a magnet, its wrapper gets snap-a / snap-b in turn
// (style.css lets the number settle). While it is dragged nothing pulses. The Mac app also sets
// `__monoMagnet.onTick` (magnet.rs): it is called as the knob lands on a magnet mid-drag, for
// the trackpad's light "alignment" tick — once per magnet, and never faster than TICK_MS.
//
// Nothing runs while idle: the listeners only wake on a press and while a slider is dragged.
(() => {
  const G = typeof window !== 'undefined' ? window : globalThis;
  if (G.__monoMagnet) return;

  // How far a magnet reaches on the screen: a regular one, a strong one (px).
  const SOFT_PX = 5, STRONG_PX = 8;
  // A native knob is about this wide: the track it travels is the slider less one knob.
  const KNOB_PX = 16;
  // Round 18 — ticks (ms): at most one this often, however fast the drag crosses magnets; and
  // the magnet just ticked ticks again only once the knob was away from it this long (a hand
  // resting on its edge doesn't buzz).
  const TICK_MS = 45, RETICK_MS = 150;

  const near = (a, b, step) => Math.abs(a - b) <= step * 1e-6;
  const isMultiple = (x, of) => of > 0 && Math.abs(x / of - Math.round(x / of)) < 1e-6;

  // Steps a magnet may reach: as far as its pixels go (`pxPerStep`: screen pixels per step),
  // but less than half the way to the nearest other magnet (`gap` steps away), a regular one
  // a step less again — so values between two magnets stay free.
  function reach(pxPerStep, gap, strong) {
    if (!(pxPerStep > 0)) return 0;
    const want = Math.floor((strong ? STRONG_PX : SOFT_PX) / pxPerStep + 0.5);
    const cap = Math.max(0, Math.ceil(gap / 2) - (strong ? 1 : 2));
    return Math.min(want, cap);
  }

  // Is `x` a value the slider can take?
  function onTrack(x, o) {
    return x >= o.min - o.step * 1e-6 && x <= o.max + o.step * 1e-6 && isMultiple(x - o.min, o.step);
  }

  // Steps from magnet `c` to the nearest other one.
  function gapOf(c, o) {
    let g = Infinity;
    if (o.every > 0) {
      const lo = Math.floor(c / o.every + 1e-9) * o.every;
      for (const x of [lo - o.every, lo, lo + o.every, lo + 2 * o.every]) {
        if (!near(x, c, o.step)) g = Math.min(g, Math.abs(x - c));
      }
    }
    for (const a of o.at) if (!near(a, c, o.step)) g = Math.min(g, Math.abs(a - c));
    return Math.round(g / o.step);
  }

  // Where a drag at `v` lands: { v, at } — `at` is the magnet it sits on (null between them).
  // o: { min, max, step, every, at: [strong magnets], px: screen pixels per unit }.
  function snap(v, o) {
    if (!(o.step > 0) || !(o.px > 0)) return { v, at: null };
    const cands = [];
    for (const a of o.at) if (onTrack(a, o)) cands.push([a, true]);
    if (o.every > 0) {
      const m = Math.round(v / o.every) * o.every;
      for (const c of [m - o.every, m, m + o.every]) {
        if (onTrack(c, o) && !o.at.some((a) => near(a, c, o.step))) cands.push([c, false]);
      }
    }
    let best = null;
    for (const [c, strong] of cands) {
      const r = reach(o.px * o.step, gapOf(c, o), strong) * o.step;
      if (r <= 0 || Math.abs(v - c) > r + o.step * 1e-6) continue;
      // A strong magnet wins; otherwise the nearer one.
      if (!best || (strong && !best[1]) || (strong === best[1] && Math.abs(v - c) < Math.abs(v - best[0]))) best = [c, strong];
    }
    return best ? { v: best[0], at: best[0] } : { v, at: null };
  }

  // A round spacing for a slider that doesn't name one: about 40 magnets or fewer, on its steps,
  // at least two steps apart (1, 2.5, 5 × a power of ten).
  function autoEvery(span, step) {
    for (let d = 1e-3; d < 1e7; d *= 10) {
      for (const f of [1, 2.5, 5]) {
        const e = f * d;
        if (e >= span / 40 && e >= 2 * step && isMultiple(e, step)) return e;
      }
    }
    return 0;
  }

  const num = (s, dflt) => {
    const x = parseFloat(s);
    return Number.isFinite(x) ? x : dflt;
  };

  // A slider's magnets, read when it is pressed (null: none).
  function config(el) {
    const s = el.dataset.snap;
    if (s === 'off' || el.step === 'any') return null;
    const min = num(el.min, 0), max = num(el.max, 100), step = num(el.step, 1);
    const span = max - min;
    if (!(span > 0) || !(step > 0)) return null;
    const every = s ? num(s, 0) : autoEvery(span, step);
    const at = (el.dataset.snapAt || '').split(',').map((x) => parseFloat(x)).filter(Number.isFinite);
    const w = el.getBoundingClientRect().width - KNOB_PX;
    if (!(w > 0) || (!(every > 0) && !at.length)) return null;
    return { min, max, step, every, at, px: w / span };
  }

  // The number a value is written as: as many decimals as the step has.
  function fmt(v, step) {
    const s = String(step), i = s.indexOf('.');
    return i < 0 ? String(Math.round(v)) : v.toFixed(s.length - i - 1);
  }

  // Round 18 — does landing on magnet `at` (null: between magnets) at time `t` (ms) tick?
  // `h` remembers the magnet last landed on (`on`), since when the knob is off it (`away`,
  // null while on it) and when the last tick was (`last`).
  function ticks(h, at, t) {
    if (at === null) {
      if (h.on !== null && h.away === null) h.away = t;
      return false;
    }
    if (at === h.on) {
      // Still on it, or back after only a twitch: no second tick.
      const back = h.away !== null && t - h.away >= RETICK_MS;
      h.away = null;
      if (!back) return false;
    }
    // A new magnet counts as passed even when it is too soon to tick (no late tick for it).
    h.on = at;
    h.away = null;
    if (t - h.last < TICK_MS) return false;
    h.last = t;
    return true;
  }
  const ticker = (at) => ({ on: at, away: null, last: -Infinity });

  // Is `v` a value a magnet holds (so letting go there settles the number)?
  const onMagnet = (v, o) => {
    const r = snap(v, o);
    return r.at !== null && near(r.v, v, o.step);
  };

  G.__monoMagnet = { snap, reach, autoEvery, fmt, ticks, ticker, onMagnet, onTick: null };
  if (typeof document === 'undefined') return;

  let drag = null;
  const isRange = (el) => el && el.tagName === 'INPUT' && el.type === 'range' && !el.disabled;
  // The number settles: snap-a / snap-b in turn, so each landing starts it again.
  const land = (el) => {
    const p = el.isConnected && el.parentElement;
    if (!p) return;
    const a = p.classList.contains('snap-a');
    p.classList.toggle('snap-a', !a);
    p.classList.toggle('snap-b', a);
  };

  addEventListener('pointerdown', (e) => {
    drag = null;
    const el = e.target;
    if (!isRange(el) || e.button !== 0) return;
    const o = config(el);
    // `last`: what the app has now (the slider shows its setting). `moved`: a value came while
    // pressed. `h`: the ticks (a knob that starts on a magnet doesn't tick for it).
    if (o) {
      const r = snap(parseFloat(el.value), o);
      drag = { el, o, start: el.value, last: el.value, set: false, moved: false, h: ticker(r.at) };
    }
  }, { capture: true, passive: true });
  // A knob moved from here may be taken for the page's own move, and the release then not
  // reported as a change (the settings that save on release would be lost): if no 'change'
  // came for a value that did change, send one.
  let changed = null;
  addEventListener('change', (e) => { changed = e.target; }, { capture: true, passive: true });
  // `chosen`: let go (pointerup), not taken away (pointercancel).
  const release = (chosen) => {
    const d = drag;
    drag = null;
    if (!d) return;
    // Round 18 — let go on a round value: now that it is chosen, its number settles.
    if (chosen && d.moved && onMagnet(parseFloat(d.el.value), d.o)) land(d.el);
    if (!d.set) return;
    changed = null;
    setTimeout(() => {
      if (changed !== d.el && d.el.isConnected && d.el.value !== d.start) d.el.dispatchEvent(new Event('change', { bubbles: true }));
    }, 0);
  };
  addEventListener('pointerup', () => release(true), { capture: true, passive: true });
  addEventListener('pointercancel', () => release(false), { capture: true, passive: true });
  // Arrow keys after a press (and a release the page never saw) move by their own steps.
  addEventListener('keydown', () => { drag = null; }, { capture: true, passive: true });
  addEventListener('blur', () => { drag = null; });

  addEventListener('input', (e) => {
    const d = drag;
    if (!d || e.target !== d.el) return;
    const el = d.el, raw = parseFloat(el.value);
    if (!Number.isFinite(raw)) return;
    const r = snap(raw, d.o);
    if (r.at !== null && !near(r.v, raw, d.o.step)) {
      el.value = fmt(r.v, d.o.step);
      d.set = true;
    }
    d.moved = true;
    const tick = G.__monoMagnet.onTick;
    if (tick && ticks(d.h, r.at, e.timeStamp || performance.now())) tick();
    const now = el.value;
    // Pulled back onto the value the app already has: nothing new to tell it.
    if (now === d.last) { e.stopImmediatePropagation(); return; }
    d.last = now;
  }, true);
})();
