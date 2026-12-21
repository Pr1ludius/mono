//! Two moments when Mono moves as a whole, made so the liquid glass stays blurred throughout:
//!
//! * **Launch** (off unless chosen in Settings → Appearance): the app comes out of a blur
//!   (`#launch`, a veil set up before the first paint by index.html or the desktop head).
//!   Round 48: two layers of a fixed blur that fade one after the other; only opacity moves,
//!   which the compositor animates on its own (style.css).
//! * **Theme / palette switch** ([`THEME_JS`]): the panels' colours glide over while the new
//!   background sweeps in as a circle from the click.
//!
//! WebKit (the Mac app's web view) blurs only what lies behind a glass panel up to its nearest
//! "backdrop root": any ancestor with opacity < 1, a filter, a mask or a clip-path. It also
//! paints view-transition snapshots with no backdrop-filter at all: the old circular reveal
//! showed every panel clear for 0.8 s. So nothing here fades, filters or masks an ancestor of
//! the glass, and no view transition is used. The launch veil is a layer *above* the app, the
//! theme's veil a layer *below* the panels, and only `transform` touches the app itself.

use dioxus::prelude::*;

use crate::state::App;

/// Defines `window.__monoTheme(set, animate, x, y)`: applies a theme / palette (`set`), with
/// the switch's animation when `animate` (a click at x, y).
///
/// The old background is copied onto a veil at the top of `.backdrop` (still under every
/// panel), the new colours are set, and a widening soft-edged circle opens the veil from the
/// click. A photo or a playing animation covers the background and does not change: then only
/// the colours glide.
///
/// Round 24 — the colours glide on Web Animations, one per element whose colours change, from
/// the colours read before the switch to those after: every element on the same curve and
/// clock. The old way, a `transition` on every element for the switch (`html.theme-fading *`),
/// had two faults. Text colour is inherited, and a transition of it on each level of the page
/// chases the one above it: a number twelve levels down (the week's dates, the toolbar's
/// title) had barely moved when the switch ended and then jumped, and all of it cost ~20 ms a
/// frame. And it replaced each element's own transitions: a switch during the sidebar's slide
/// cancelled the sidebar's, which jumped. Now no `transition` is touched, except on what the
/// slide's keyframes move (and what holds it), where a colour Web Animation threw the slide a
/// frame off in WebKit: those get colour transitions added to their own for the switch.
/// Battery saver: no animation; reduced motion: the colours still glide, without the circle.
///
/// Round 25 — what still jumped glides too: ::before / ::after (an event's colour bar, a busy
/// day's dot), gradients (the hour lines, the glass's own, the widgets'; WebKit doesn't blend
/// them: stepped keyframes), the glass's sheen (its blend mode differs by theme: it fades out
/// and back in), a colour set `!important` (a transition), the copies the sidebar's slide and
/// the editor's glide draw panels with, and the system turning light or dark under Auto. The
/// glide starts a frame later, after the switch's own slow frame, so it doesn't jump by it.
/// Every animation has the id `mono-theme`.
///
/// Round 26 — the living effects (effects.js) glide with it: `window.__monoThemeFade` tells them
/// whether the circle sweeps the background in, the glide's timing and when it starts (`at`).
pub(crate) const THEME_JS: &str = r#"if (!window.__monoTheme) {
// (slow: Day and night changing over by itself, at sunrise and sunset: Round 48.)
window.__monoTheme = function (set, animate, x, y, slow) {
  const root = document.documentElement;
  const low = root.classList.contains('low-power');
  const reduce = !!(window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches);
  const bd = document.querySelector('.app > .backdrop');
  const kind = root.dataset.backdrop || 'glow';
  const reveal = !!animate && !low && !reduce && !!bd && kind !== 'photo' && !(kind === 'anim' && root.dataset.anim === 'ready');
  // Round 32 — a touch screen (iPhone, iPad; no mouse or trackpad): the colours glide as a wave
  // that the circle carries (`wave`, below). Mobile Safari paints all that changes colour again
  // in each frame: the whole page at once took 50-280 ms a frame (Round 31 had the colours change
  // at once instead, a snap, with only the circle sweeping). In the wave each thing glides over
  // as the circle's edge passes it, so a frame paints only what is under the edge. With reduced
  // motion on a touch screen, at once (as with battery saver).
  const wave = !!(window.matchMedia && matchMedia('(hover: none) and (pointer: coarse)').matches);
  const prev = window.__monoThemeFade;
  window.__monoThemeFade = null;
  clearTimeout(window.__monoThemeT);
  // (A veil still sweeping, a quick second switch: kept, still, inside the new one (see the
  // circle, below). Removed, it showed the first switch's new colours everywhere at once.)
  const veils = bd ? [...bd.querySelectorAll(':scope > .theme-veil')] : [];
  document.querySelectorAll('.theme-veil').forEach((v) => { v.__still = true; if (!reveal) v.remove(); });
  if (low || (wave && reduce)) { if (prev) prev.end(); root.classList.remove('theme-fading'); set(); return; }
  // Round 46 — the first run (its look step): the app shows only in a small window there, and
  // the glide below (every element's colours read, then animated) restyled the whole app in
  // every frame: WebKit fell to ~30 fps for half a second, Chrome held the click ~50 ms. There
  // the page crossfades as a picture instead (a View Transition: one copy of the page, then the
  // compositor; style.css, Round 46: still usable meanwhile), or switches at once where there
  // is none, or with reduced motion.
  if (document.querySelector('.onboard.duet')) {
    if (prev) prev.end();
    root.classList.remove('theme-fading');
    document.querySelectorAll('.theme-veil').forEach((v) => v.remove());
    if (!reduce && document.startViewTransition) {
      try {
        root.classList.add('ob-vt');
        const vt = document.startViewTransition(set);
        const done = () => { if (window.__monoObVt === vt) root.classList.remove('ob-vt'); };
        window.__monoObVt = vt;
        vt.finished.then(done, done);
        return;
      } catch (e) { root.classList.remove('ob-vt'); }
    }
    set();
    return;
  }
  const COL = /color|shadow|^fill$|^stroke$/;
  const K = ['color', 'fill', 'stroke', 'backgroundColor', 'borderColor', 'boxShadow'];
  const CSSP = ['color', 'fill', 'stroke', 'background-color', 'border-color', 'box-shadow'];
  const SVG = 'http://www.w3.org/2000/svg';
  const split = (s) => s === 'none' ? [] : s.split(/,(?![^(]*\))/).map((v) => v.trim());
  const clear = (l) => l.replace(/^(rgba?|color)\([^)]*\)|^[a-z]+/, 'rgba(0, 0, 0, 0)');
  // The sidebar's slide (its sb-* keyframes, style.css / sbGlide): a colour Web Animation on
  // what slides, or on anything holding it, threw the column a frame off in WebKit. Those fade
  // as CSS transitions instead, added to their own.
  const hold = new Set(), busy = new Map();
  for (const a of document.getAnimations()) {
    const tg = a.effect && a.effect.target;
    if (a.playState === 'running' && /^sb-/.test(a.animationName || '') && tg && !a.effect.pseudoElement) for (let e = tg; e && !hold.has(e); e = e.parentElement) hold.add(e);
    // (A ::before / ::after with an animation of its own keeps its opacity to it.)
    if (tg && a.effect.pseudoElement && a.id !== 'mono-theme' && a.playState !== 'finished') busy.set(tg, (busy.get(tg) || '') + a.effect.pseudoElement);
  }
  // Every shown element's colours as they are now (part-way, if a switch is still running),
  // its ::before's and ::after's too (an event's colour bar, a busy day's dot, the glass's
  // sheen), and gradients (background-image): [colour, fill, stroke, background, border,
  // shadow, gradient, opacity, blend mode] (the last two: of a ::before / ::after, or of the
  // backdrop's layers, where they differ by theme).
  const PS = ['::before', '::after'];
  const take = (el, ps) => {
    const c = getComputedStyle(el, ps), b = c.borderStyle === 'none' ? '' : c.borderColor, g = c.backgroundImage;
    const svg = !ps && el.namespaceURI === SVG, own = ps ? !(busy.get(el) || '').includes(ps) : el.parentElement === bd;
    return [c.color, svg ? c.fill : '', svg ? c.stroke : '', c.backgroundColor, b, c.boxShadow, g.indexOf('gradient') < 0 ? '' : g, own ? c.opacity : '', own ? c.mixBlendMode : ''];
  };
  const shows = (el, ps) => { const c = getComputedStyle(el, ps), t = c.content; return t !== 'none' && t !== 'normal' && t !== '' && c.display !== 'none'; };
  // (Asked only of the elements that a rule giving a ::before / ::after its content can match:
  // those rules are read from the style sheets once.)
  let pc = window.__monoThemePs;
  if (!pc || pc.n !== document.styleSheets.length) {
    pc = window.__monoThemePs = { n: document.styleSheets.length, '::before': [], '::after': [], imp: [] };
    const IMP = ['color', 'background-color', 'border-top-color', 'box-shadow', 'fill', 'stroke'];
    const scan = (rules) => {
      for (const r of rules) {
        if (!r.selectorText) { if (r.cssRules) scan(r.cssRules); continue; }
        const t = r.style.getPropertyValue('content');
        if (t && t !== 'none' && t !== 'normal') for (const q of split(r.selectorText)) {
          const m = /::?(before|after)$/.exec(q);
          if (m) pc['::' + m[1]].push(q.slice(0, m.index).replace(/[\s>+~]*$/, (x) => x ? x + '*' : '') || '*');
        }
        // (And the elements a colour set !important can be on: see `imp`, below.)
        if (IMP.some((q) => r.style.getPropertyPriority(q) === 'important')) for (const q of split(r.selectorText)) if (!/::?(before|after)/.test(q)) pc.imp.push(q);
        if (r.cssRules) scan(r.cssRules);
      }
    };
    for (const ss of document.styleSheets) { try { scan(ss.cssRules); } catch (e) {} }
    for (const ps of PS.concat('imp')) pc[ps] = pc[ps].filter((q) => { try { document.querySelector(q); return true; } catch (e) { return false; } }).join(', ');
  }
  const cand = {};
  for (const ps of PS) cand[ps] = new Set(pc[ps] ? document.querySelectorAll(pc[ps]) : []);
  // Round 25 — the panels that the sidebar's slide and the editor's glide draw with copies
  // (sbGhost / igGhost, ui/mod.rs): the toolbar and the schedule's sheet. A copy is painted
  // (inline) with its panel's own look as it was when it was made, and the panel's own look is
  // off meanwhile (.sb-ghost): a switch during the slide left the copies in the old colours and
  // the panel's own came back in the new ones at the slide's end, at once; a slide started during
  // a switch froze them part-way. Each panel's own look before and after is read on a bare copy
  // of it (its classes, none of the slide's), and the copies, and the panel's own look as it comes
  // back, glide with the rest (`follow`, below).
  const OWN = ['backgroundColor', 'backgroundImage', 'boxShadow', 'borderTopColor', 'borderRightColor', 'borderBottomColor', 'borderLeftColor'];
  const own = new Map();
  const bare = (f) => {
    for (const p of document.querySelectorAll('.app > .main > .toolbar, .app > .main > .stage')) {
      const k = p.cloneNode(false);
      k.classList.remove('sb-ghost');
      k.removeAttribute('id');
      k.setAttribute('aria-hidden', 'true');
      k.style.cssText += ';position:fixed;left:-100000px;top:0;visibility:hidden;pointer-events:none;transition:none!important;animation:none!important';
      p.parentElement.appendChild(k);
      const c = getComputedStyle(k), b = getComputedStyle(k, '::before');
      f(p, OWN.map((q) => c[q]), ['', '', '', '', '', '', b.backgroundImage.indexOf('gradient') < 0 ? '' : b.backgroundImage, b.opacity, b.mixBlendMode], p.classList.contains('sb-ghost'));
      k.remove();
    }
  };
  bare((p, v, sh, gh) => own.set(p, { O: v, Os: sh, gh }));
  const els = [], pse = [], par = [], olds = [], hi = new Map(), idx = new Map();
  const add = (el, pi) => {
    const i = els.length;
    els.push(el); pse.push(null); par.push(pi); olds.push(take(el, null)); idx.set(el, i);
    if (hold.has(el)) hi.set(el, i);
    for (const ps of PS) if (cand[ps].has(el) && shows(el, ps)) { els.push(el); pse.push(ps); par.push(i); olds.push(take(el, ps)); }
    return i;
  };
  // (The wave: what is off the screen, or hidden, changes at once, so its colours are not read:
  // half the switch's first frame, with Settings or the sidebar open, went on reading them.)
  const VW = innerWidth, VH = innerHeight;
  const walk = (el, pi) => {
    for (let c = el.firstElementChild; c; c = c.nextElementSibling) {
      if ((reveal && c === bd) || c.tagName === 'SCRIPT' || c.tagName === 'STYLE' || c.tagName === 'LINK') continue;
      const cs = getComputedStyle(c);
      if (cs.display === 'none') continue;
      if (wave) {
        const r = c.getBoundingClientRect();
        if (cs.visibility === 'hidden' || !(r.bottom > 0 && r.right > 0 && r.top < VH && r.left < VW)) { walk(c, -1); continue; }
      }
      walk(c, add(c, pi));
    }
  };
  walk(root, reveal ? -1 : add(root, -1));
  if (prev) prev.end();
  // (id: sidebar / editor code tells these colour animations from its own glides by it.)
  const opt = { id: 'mono-theme', duration: slow ? 1600 : 650, easing: getComputedStyle(root).getPropertyValue('--ease').trim() || 'ease' };
  // Round 32 — the wave (touch): when each thing glides. The circle (see `reveal`, below: its
  // soft edge SOFT wide, DUR long; on a touch screen at an even pace) reaches a box's nearest
  // point at one moment and has passed its farthest at another; the box's colours glide between
  // the two (MIN to MAXW long, the longest around their middle; with no circle, a photo or a
  // video behind, the same wave all the same; with no tap, the system turning light or dark, it
  // comes from the top). A box off the screen changes at once (nothing shows it). `span`: when
  // the last one ends. Measured in the iOS 27 simulator (iPhone 18 Pro, the sidebar open), the
  // frames after the switch's first: 16-33 ms, against 50-160 ms for the glide everywhere at once.
  const SOFT = 140, DUR = 920, MIN = 200, MAXW = 320, BIG = 20000;
  let span = opt.duration;
  const when = wave ? (() => {
    const vw = innerWidth, vh = innerHeight, cx = animate ? x : vw / 2, cy = animate ? y : 0;
    const far = Math.hypot(Math.max(cx, vw - cx), Math.max(cy, vh - cy)) + SOFT;
    const at = (d) => DUR * Math.min(1, d / far);
    const seen = new Map();
    // (What lies under an open sheet, the editor or a phone's sidebar is seen through their
    // glass, blurred: it glides in coarser steps, half the work. See `tim`.)
    const covers = [...document.querySelectorAll('.app > .modal-wrap.open > .glass, .app > .inspector.open, .app:not(.no-sidebar) > .sidebar')]
      .filter((c) => getComputedStyle(c).position === 'fixed').map((c) => [c, c.getBoundingClientRect()]);
    return (el) => {
      let w = seen.get(el);
      if (w !== undefined) return w;
      const r = el.getBoundingClientRect();
      w = null;
      if (r.bottom > 0 && r.right > 0 && r.top < vh && r.left < vw && (r.width || r.height)) {
        const nx = Math.max(r.left, Math.min(cx, r.right)), ny = Math.max(r.top, Math.min(cy, r.bottom));
        const fx = Math.max(Math.abs(cx - r.left), Math.abs(cx - r.right)), fy = Math.max(Math.abs(cy - r.top), Math.abs(cy - r.bottom));
        let a = at(Math.hypot(cx - nx, cy - ny)), b = Math.max(a + MIN, at(Math.hypot(fx, fy) + SOFT));
        if (b - a > MAXW) { a = (a + b - MAXW) / 2; b = a + MAXW; }
        w = { delay: Math.round(a), duration: Math.round(b - a), big: r.width * r.height >= BIG, under: covers.some(([c, q]) => !c.contains(el) && !el.contains(c) && r.left >= q.left && r.right <= q.right && r.top >= q.top && r.bottom <= q.bottom) };
        if (b > span) span = Math.round(b);
      }
      seen.set(el, w);
      return w;
    };
  })() : null;
  // (A box's timing on the wave: its own window, held at the old colours before it and at the
  // new after, until the whole wave has ended; null: off the screen, no glide.)
  let nth = 0;
  const tim = (el, ps) => {
    if (!wave) return ps ? { ...opt, pseudoElement: ps } : opt;
    const w = when(el);
    if (!w) return null;
    // (A colour needs no 60 steps a second to look smooth, a moving thing does: text and small
    // things take a step each 50 ms, half of them a frame after the other half, so a frame paints
    // half the band; a big box's own background (a card, a sheet) each 100 ms; what is only seen
    // blurred through glass, in one step half-way. Round 34: in three sets a frame apart instead
    // of two, so a frame paints a third of the band, never half and then nothing: with Settings
    // open on an iPhone 17, 3-8 frames of the wave still took 40-50 ms.)
    // (Round 34, under the glass: its one step falls on a moment shared with the rest under it,
    // one each 120 ms, instead of each at its own: whatever changes behind a frosted sheet has
    // the whole blur drawn again, and with a step in nearly every frame, the middle of the wave
    // took 35-45 ms a frame. Seen blurred, the coarser moments do not show.)
    if (w.under) {
      const Q = 120, half = w.duration / 2, at = Math.max(half, Math.round((w.delay + half) / Q) * Q);
      return { ...opt, delay: Math.round(at - half), duration: w.duration, easing: 'steps(2, jump-none)', fill: 'both', ...(ps ? { pseudoElement: ps } : null) };
    }
    const STEP = w.big && !ps && !talks(el) ? 100 : 50, ph = (nth++ % 3) * 17, n = Math.max(2, Math.round(w.duration / STEP) + 1);
    return { ...opt, delay: w.delay + ph, duration: w.duration, easing: STEP > 17 ? 'steps(' + n + ', jump-none)' : 'linear', fill: 'both', ...(ps ? { pseudoElement: ps } : null) };
  };
  // Held elements: a colour transition added to their own (no text colour one where it is the
  // parent's: inherited, it follows the parent's fade, and two nested transitions of it lag one
  // behind the other; none for a background, border or shadow that is not there: a panel's own,
  // off while copies of it slide, comes back with `back`, below). Round 25 — `pin`: until the
  // glide starts (see the end) their old colours stay, inline; then the transition takes them
  // from there, on the same clock as the rest (it started with the switch, and jumped by its
  // slow frame).
  const NONE = /^(|none|(rgba\(0, 0, 0, 0\) ?)+)$/;
  const pinned = [], waved = new Map();
  const pin = (el, ks, vals) => {
    pinned.push([el, ks, ks.map((k) => [el.style.getPropertyValue(CSSP[k]), el.style.getPropertyPriority(CSSP[k])]), el.style.getPropertyValue('transition'), el.style.getPropertyPriority('transition')]);
    for (const k of ks) el.style.setProperty(CSSP[k], vals[k], 'important');
  };
  const unpin = (tr) => {
    for (const [el, ks, pv, was, pri] of pinned) {
      if (tr) { if (was) el.style.setProperty('transition', was, pri); else el.style.removeProperty('transition'); }
      else ks.forEach((k, j) => { if (pv[j][0]) el.style.setProperty(CSSP[k], pv[j][0], pv[j][1]); else el.style.removeProperty(CSSP[k]); });
    }
  };
  for (const [el, i] of hi) {
    const p = par[i], ks = [];
    for (let k = 0; k < 6; k++) {
      if (k < 3 ? p >= 0 && olds[p][k] === olds[i][k] : (reveal && el === document.body) || NONE.test(olds[i][k])) continue;
      ks.push(k);
    }
    if (ks.length) pin(el, ks, olds[i]);
  }
  root.classList.add('theme-fading');
  // When the glide and the circle start (the second frame from now; see the end).
  let t0 = 0;
  if (reveal) {
    const box = bd.getBoundingClientRect();
    const veil = document.createElement('div');
    veil.className = 'theme-veil';
    veil.style.backgroundColor = getComputedStyle(document.body).backgroundColor;
    const props = ['background-color', 'background-image', 'background-size', 'background-position', 'background-repeat', 'opacity', 'border-radius', 'mix-blend-mode'];
    const copy = (el) => {
      const c = getComputedStyle(el), r = el.getBoundingClientRect();
      if (c.display === 'none' || c.visibility === 'hidden' || +c.opacity === 0 || !r.width) return;
      let d;
      if (el.tagName === 'CANVAS') {
        d = document.createElement('canvas');
        d.width = el.width; d.height = el.height;
        try { d.getContext('2d').drawImage(el, 0, 0); } catch (e) { return; }
      } else d = document.createElement('div');
      d.style.cssText = 'position:absolute;left:' + (r.left - box.left) + 'px;top:' + (r.top - box.top) + 'px;width:' + r.width + 'px;height:' + r.height + 'px';
      for (const p of props) d.style.setProperty(p, c.getPropertyValue(p));
      veil.appendChild(d);
    };
    copy(bd);
    for (const el of bd.children) if (!el.matches('.bg-photo, .bg-anim, .theme-veil')) copy(el);
    // (What shows of the switch before: its old colours outside its circle, the new inside.)
    for (const v of veils) veil.appendChild(v);
    const cx = x - box.left, cy = y - box.top, soft = 140;
    const far = Math.hypot(Math.max(cx, box.width - cx), Math.max(cy, box.height - cy));
    const mask = (r) => {
      const m = 'radial-gradient(circle at ' + cx + 'px ' + cy + 'px, transparent ' + r + 'px, #000 ' + (r + soft) + 'px)';
      veil.style.webkitMaskImage = m; veil.style.maskImage = m;
    };
    mask(-soft);
    bd.appendChild(veil);
    set();
    const dur = 920;
    const step = (now) => {
      if (!veil.isConnected || veil.__still) return;
      const k = t0 ? Math.min(1, Math.max(0, (now - t0) / dur)) : 0;
      mask(-soft + (far + soft) * (wave ? k : 1 - Math.pow(1 - k, 3)));
      if (k < 1) requestAnimationFrame(step); else veil.remove();
    };
    requestAnimationFrame(step);
    setTimeout(() => { if (!veil.__still) veil.remove(); }, dur + 900);
  } else set();
  // The elements' own colour transitions the switch started: one pace for all (ours).
  for (const a of document.getAnimations()) if (a.transitionProperty && COL.test(a.transitionProperty) && !hold.has(a.effect && a.effect.target)) a.cancel();
  const news = els.map((el, i) => el.isConnected ? take(el, pse[i]) : null);
  bare((p, v, sh) => { const o = own.get(p); if (o) { o.N = v; o.Ns = sh; } });
  // Text colour (and an SVG's fill / stroke) is inherited: a child with its parent's colour
  // before and after mostly inherits it and follows the parent's fade on its own (a fade of its
  // own would only add work). The few that set the same colour themselves show once the parents
  // fade: they still show the new colour, and get a fade too.
  const anims = [], later = [];
  const SHAPE = /^(path|circle|rect|line|polyline|polygon|ellipse|text|tspan|use)$/;
  const drawn = (el) => el.namespaceURI === SVG && SHAPE.test(el.localName);
  const talks = (el) => {
    if (el.namespaceURI === SVG) return false;
    if (/^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)) return true;
    for (let c = el.firstChild; c; c = c.nextSibling) if (c.nodeType === 3 && c.data.trim()) return true;
    return false;
  };
  const go = (el, ps, from, to) => {
    // (Shadows whose layers differ in kind, inset or not, do not blend: the old layers fade out
    // while the new ones fade in.)
    if (from.boxShadow) {
      const a = split(from.boxShadow), b = split(to.boxShadow);
      for (let k = 0; k < Math.min(a.length, b.length); k++) if (/inset/.test(a[k]) !== /inset/.test(b[k])) {
        from.boxShadow = a.concat(b.map(clear)).join(', '); to.boxShadow = a.map(clear).concat(b).join(', ');
        break;
      }
    }
    const q = tim(el, ps);
    if (q) anims.push(el.animate([from, to], q));
  };
  // Gradients don't blend in WebKit (a background-image jumps to the new one half-way): the
  // same gradient in the colours between instead, a keyframe every 1/24 of the way (of the
  // eased progress: the steps come as often as frames early on, and are a few colour levels
  // of a faint line or sheen each). A ::before / ::after whose blend mode changes (the glass's
  // sheen: plus-lighter in the dark, normal in the light) fades out half-way and comes back
  // in the new one.
  const NUM = /-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/g;
  const rgba = (s) => s.replace(/color\(srgb ([-\d.e]+) ([-\d.e]+) ([-\d.e]+)(?: \/ ([-\d.e]+))?\)/g, (m, r, g, b, a) => 'rgba(' + r * 255 + ', ' + g * 255 + ', ' + b * 255 + ', ' + (a == null ? 1 : a) + ')').replace(/rgb\(([-\d.e]+), ([-\d.e]+), ([-\d.e]+)\)/g, 'rgba($1, $2, $3, 1)');
  const between = (a, b) => {
    a = rgba(a); b = rgba(b);
    const parts = a.split(NUM);
    if (parts.join('#') !== b.split(NUM).join('#')) return null;
    const na = a.match(NUM).map(Number), nb = b.match(NUM).map(Number), out = [];
    for (let s = 0; s <= 24; s++) {
      let v = parts[0];
      for (let j = 0; j < na.length; j++) v += +(na[j] + (nb[j] - na[j]) * s / 24).toFixed(4) + parts[j + 1];
      out.push({ backgroundImage: v });
    }
    return out;
  };
  const layers = (el, ps, o, n) => {
    const q = tim(el, ps), grad = o[6] !== n[6] && o[6] && n[6];
    if (!q) return;
    if (o[8] !== n[8]) {
      const a = { opacity: o[7], mixBlendMode: o[8] }, b = { opacity: n[7], mixBlendMode: n[8] };
      if (grad) { a.backgroundImage = o[6]; b.backgroundImage = n[6]; }
      anims.push(el.animate([a, { ...a, opacity: 0, offset: 0.5 }, { ...b, opacity: 0, offset: 0.5 }, b], q));
      return;
    }
    if (o[7] !== n[7]) anims.push(el.animate([{ opacity: o[7] }, { opacity: n[7] }], q));
    const g = grad && between(o[6], n[6]);
    if (g) anims.push(el.animate(g, q));
  };
  for (let i = 0; i < els.length; i++) {
    const o = olds[i], n = news[i], el = els[i], ps = pse[i];
    if (!n || hold.has(el)) continue;
    const p = par[i], po = p >= 0 ? olds[p] : null, pn = p >= 0 ? news[p] : null;
    let from = null, to = null, amb = 0;
    // (Under the circle the page's own background is new at once: only its text colour fades.)
    const under = reveal && el === document.body && !ps;
    for (let k = 0, m = under ? 1 : 6; k < m; k++) {
      if (o[k] === n[k]) continue;
      // (The wave: each thing in its own time, so nothing follows its parent; the text colour
      // glides only where there is text, the fill and stroke only on a shape.)
      if (wave) { if (k < 3 && !(k ? ps || drawn(el) : ps ? getComputedStyle(el, ps).content !== '""' : talks(el))) continue; }
      else if (k < 3 && pn && po[k] === o[k] && pn[k] === n[k]) { amb |= 1 << k; continue; }
      // (A fill, stroke, background or border in its own colour, currentColor, follows it.)
      else if (k && k < 5 && o[k] === o[0] && n[k] === n[0]) { amb |= 1 << k; continue; }
      (from || (from = {}))[K[k]] = o[k]; (to || (to = {}))[K[k]] = n[k];
    }
    if (from) go(el, ps, from, to);
    if (!under && (o[6] !== n[6] || o[7] !== n[7] || o[8] !== n[8])) layers(el, ps, o, n);
    if (amb) later.push(i, amb);
  }
  const fix = [];
  for (let j = 0; j < later.length; j += 2) {
    const i = later[j], amb = later[j + 1], now = take(els[i], pse[i]);
    let from = null, to = null;
    for (let k = 0; k < 5; k++) if ((amb & (1 << k)) && now[k] !== olds[i][k]) { (from || (from = {}))[K[k]] = olds[i][k]; (to || (to = {}))[K[k]] = news[i][k]; }
    if (from) fix.push(i, from, to);
  }
  for (let j = 0; j < fix.length; j += 3) go(els[fix[j]], pse[fix[j]], fix[j + 1], fix[j + 2]);
  // The copies of a panel (see `own`): what of theirs is the panel's own look (a colour of the
  // same kind as its, not cleared) glides from the old to the new; one made by now from where
  // it shows (`now`), one made later from the old, on the switch's clock (so from where the
  // panel's own stood as it was copied). `back`: the panel's own look coming back (its copies
  // gone) before the glide's end.
  // (Colours by kind of value, whatever their notation: a copy made during the glide has it as
  // the glide shows it, in oklab.)
  const shape = (v) => v.replace(/(?:rgba?|color|oklab|oklch|lab|lch|hsla?|hwb)\([^)]*\)/g, 'C').split(NUM).join('#');
  let tl = null;
  const start = (n0) => { for (let j = n0; j < anims.length; j++) if (tl === null) anims[j].pause(); else anims[j].startTime = tl; };
  const panelOf = (g) => {
    const h = g.parentElement;
    if (h && h.classList.contains('sb-ghost')) return h;
    for (let q = g.nextElementSibling; q; q = q.nextElementSibling) if (q.classList.contains('main')) return q.querySelector(':scope > .stage');
    return null;
  };
  const follow = (g, now) => {
    const p = panelOf(g), o = p && own.get(p);
    if (!o || !o.N) return;
    // (Held at the end: a copy's own colours are the ones it was made with.)
    const n0 = anims.length, of = { ...opt, fill: 'forwards' };
    for (const x of g.querySelectorAll('*')) {
      const c = getComputedStyle(x);
      let from = null, to = null;
      for (let j = 0; j < OWN.length; j++) {
        const q = OWN[j], v = c[q];
        if (o.O[j] === o.N[j] || !x.style[q] || NONE.test(v) || shape(v) !== shape(o.O[j])) continue;
        if (q === 'backgroundImage') { const st = between(now ? v : o.O[j], o.N[j]); if (st) anims.push(x.animate(st, of)); continue; }
        (from || (from = {}))[q] = now ? v : o.O[j]; (to || (to = {}))[q] = o.N[j];
      }
      if (from) anims.push(x.animate([from, to], of));
      // (A copy made by now has its sheen on the glide already, as any element's.)
      if (!now && x.classList.contains('glass') && o.Os.join() !== o.Ns.join()) layers(x, '::before', o.Os, o.Ns);
    }
    start(n0);
  };
  const back = (p) => {
    const o = own.get(p), n0 = anims.length;
    let from = null, to = null;
    for (let j = 0; j < OWN.length; j++) if (o.O[j] !== o.N[j]) {
      if (OWN[j] === 'backgroundImage') { const st = o.O[j] !== 'none' && o.N[j] !== 'none' && between(o.O[j], o.N[j]); if (st) anims.push(p.animate(st, opt)); continue; }
      (from || (from = {}))[OWN[j]] = o.O[j]; (to || (to = {}))[OWN[j]] = o.N[j];
    }
    if (from) go(p, null, from, to);
    if (o.Os.join() !== o.Ns.join()) layers(p, '::before', o.Os, o.Ns);
    start(n0);
  };
  for (const g of document.querySelectorAll('.app .sb-ghost-layer')) follow(g, true);
  const app = document.querySelector('.app');
  const mo = app && window.MutationObserver ? new MutationObserver((ms) => {
    if (window.__monoThemeFade !== fade) return;
    for (const m of ms) {
      if (m.type === 'childList') { for (const n of m.addedNodes) if (n.nodeType === 1 && n.classList.contains('sb-ghost-layer')) follow(n, false); }
      else if (own.has(m.target) && own.get(m.target).gh && / sb-ghost /.test(' ' + m.oldValue + ' ') && !m.target.classList.contains('sb-ghost')) { own.get(m.target).gh = false; back(m.target); }
    }
  }) : null;
  if (mo) mo.observe(app, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'], attributeOldValue: true });
  // The next frame is a slow one (the whole page's style anew, every colour painted again),
  // and WebKit would start these from the frame before the switch: the glide would jump by
  // both at its steepest. They hold their first frame (the old colours) until the one after.
  for (const a of anims) a.pause();
  // A colour set !important (a selected chip's ring in the month) is above any animation: it
  // glides on a transition instead (transitions are above it), held at the old colour until the
  // glide starts.
  if (pc.imp) for (const el of document.querySelectorAll(pc.imp)) {
    const i = idx.get(el);
    if (i == null || !news[i] || hold.has(el)) continue;
    const c = getComputedStyle(el), ks = [];
    for (let k = 0; k < 6; k++) if (olds[i][k] !== news[i][k] && c[K[k]] === news[i][k]) ks.push(k);
    // (The wave: as the rest, in this one's own time; text colour only where there is text.)
    const w = wave && when(el);
    if (wave) for (let j = ks.length - 1; j >= 0; j--) if (!w || (ks[j] < 3 && !(ks[j] ? drawn(el) : talks(el)))) ks.splice(j, 1);
    if (!ks.length) continue;
    pin(el, ks, olds[i]);
    if (w) waved.set(el, w);
    // (WebKit starts no transition of a property an animation has: ours of these go.)
    for (const a of anims) if (a.effect.target === el && !a.effect.pseudoElement && a.playState !== 'idle') {
      const kf = a.effect.getKeyframes().map((f) => { const g = { offset: f.offset }; for (const q in f) if (q !== 'offset' && q !== 'computedOffset' && q !== 'easing' && q !== 'composite' && !ks.some((k) => K[k] === q)) g[q] = f[q]; return g; });
      if (kf.some((f) => Object.keys(f).length > 1)) a.effect.setKeyframes(kf); else a.cancel();
    }
  }
  // Round 26 — for the living effects (effects.js), which cross-fade their canvases with the
  // glide: whether the circle sweeps the background in, the glide's timing, and `at(cb)`:
  // cb(the timeline time it starts at) then (or now, if it has).
  const waits = [];
  const fade = window.__monoThemeFade = {
    reveal,
    opt,
    at(cb) { if (tl === null) waits.push(cb); else cb(tl); },
    end() {
      if (mo) mo.disconnect();
      if (tl === null) unpin(false);
      unpin(true);
      for (const a of anims) a.cancel();
      pinned.length = anims.length = 0;
    },
  };
  // (A timer too, in case frames don't come: a hidden window.)
  const go2 = (now) => {
    if (window.__monoThemeFade !== fade || tl !== null) return;
    t0 = now || performance.now();
    tl = document.timeline.currentTime;
    for (const a of anims) if (a.playState === 'paused') a.startTime = tl;
    for (const cb of waits.splice(0)) { try { cb(tl); } catch (e) {} }
    for (const [el, ks] of pinned) {
      const c = getComputedStyle(el), tp = split(c.transitionProperty), td = split(c.transitionDuration), tf = split(c.transitionTimingFunction), dl = split(c.transitionDelay), own = [];
      for (let k = 0; k < tp.length; k++) if (tp[k] !== 'none' && (parseFloat(td[k % td.length]) || parseFloat(dl[k % dl.length]))) own.push(tp[k] + ' ' + td[k % td.length] + ' ' + tf[k % tf.length] + ' ' + dl[k % dl.length]);
      const w = waved.get(el);
      el.style.setProperty('transition', own.concat(ks.map((k) => CSSP[k] + ' ' + (w ? w.duration + 'ms cubic-bezier(.4, 0, .6, 1) ' + w.delay + 'ms' : opt.duration + 'ms ' + opt.easing))).join(', '), 'important');
    }
    unpin(false);
    if (pinned.length) setTimeout(() => { if (window.__monoThemeFade === fade || !window.__monoThemeFade) { unpin(true); pinned.length = 0; } }, span + 50);
    if (mo) setTimeout(() => mo.disconnect(), span + 50);
    // (The wave's animations hold their ends until the last one's: then they go, all at once,
    // each showing what it would without them.)
    if (wave) setTimeout(() => { if (window.__monoThemeFade === fade || !window.__monoThemeFade) { for (const a of anims) a.cancel(); anims.length = 0; } }, span + 60);
  };
  requestAnimationFrame(() => requestAnimationFrame(go2));
  setTimeout(go2, 400);
  window.__monoThemeT = setTimeout(() => {
    if (window.__monoThemeFade === fade) window.__monoThemeFade = null;
    root.classList.remove('theme-fading');
  }, Math.max(950, span + 120));
};
// Auto: the system turning light or dark glides the same way. When this hears of it, in the
// middle of a frame, the page has the new look already, not yet shown: the old one (the same
// theme, chosen outright) is put back for that frame, and the switch to "system" runs right
// after it, as a click's does (started inside the frame, it would jump by that frame's time).
if (window.matchMedia) {
  const mq = matchMedia('(prefers-color-scheme: dark)');
  const os = (e) => {
    const root = document.documentElement;
    if (root.dataset.theme !== 'system') return;
    const was = root.dataset.theme = e.matches ? 'light' : 'dark';
    setTimeout(() => {
      let t = 'system';
      try { t = JSON.parse(localStorage.getItem('mono.look')).t || t; } catch (er) {}
      // (Unless another theme was chosen meanwhile.)
      if (root.dataset.theme === was && t === 'system') window.__monoTheme(() => { root.dataset.theme = 'system'; }, false, 0, 0);
    }, 0);
  };
  if (mq.addEventListener) mq.addEventListener('change', os); else if (mq.addListener) mq.addListener(os);
}
}
"#;

/// Lets the app out of the launch veil once its first frame is on screen and frames come
/// smoothly while the window shows.
///
/// Round 39 — it played only sometimes. It was released two frames after the app's first
/// render, or after 1.6 s whatever happened. So it ran unseen whenever the window was not on
/// screen then (Mono started at login or by an assistant without a window, `open -g`, a window
/// opening hidden behind others or on another desktop: no frames, the timer let it go) and the
/// window later appeared finished, in one frame; and when the frames right after the release
/// were slow (the first frames of a large calendar, the effects starting), the reveal's first
/// shown frame was already most of the way through: a blink. Now it waits while the page is
/// hidden (`document.hidden`, which the Mac's web view keeps for a window that is hidden,
/// minimised or covered, and the Windows app mirrors, `__monoShown`) and plays the first time the
/// window shows; and it starts only once a few frames in a row came smoothly (Round 48: six within
/// 28 ms of each other; at most 1 s after the window showed, then anyway). The veil holds still meanwhile: nothing
/// is drawn or animated under it beyond what the app draws anyway.
const LAUNCH_JS: &str = r#"(() => {
  const r = document.documentElement, l = document.getElementById('launch');
  if (!r.classList.contains('launching')) { if (l) l.remove(); return; }
  if (r.classList.contains('launch-out') || window.__monoLaunch) return;
  window.__monoLaunch = 1;
  let done = false, raf = 0, timer = 0, last = 0, calm = 0, first = 0;
  const go = () => {
    if (done) return;
    done = true;
    cancelAnimationFrame(raf); clearTimeout(timer);
    document.removeEventListener('visibilitychange', vis);
    r.classList.add('launch-out');
    setTimeout(() => { r.classList.remove('launching', 'launch-out'); if (l) l.remove(); }, 1150);
  };
  const tick = (now) => {
    raf = 0;
    if (done || document.hidden) return;
    if (!first) first = now;
    calm = last && now - last < 28 ? calm + 1 : 0;
    last = now;
    if (calm >= 6 || now - first > 1000) { go(); return; }
    raf = requestAnimationFrame(tick);
  };
  const start = () => {
    if (done || document.hidden) return;
    last = 0; calm = 0; first = 0;
    if (!raf) raf = requestAnimationFrame(tick);
    clearTimeout(timer);
    // (Frames that never come while the page says it shows: let it go after 2.5 s.)
    timer = setTimeout(() => { if (!document.hidden) go(); }, 2500);
  };
  const vis = () => {
    if (!document.hidden) { start(); return; }
    cancelAnimationFrame(raf); raf = 0; clearTimeout(timer);
  };
  document.addEventListener('visibilitychange', vis);
  start();
})();"#;

/// The launch animation: released after the first frame, and its setting mirrored for
/// index.html's start-up script ("mono.launch": "1" only when on and not in Battery saver).
pub(crate) fn use_launch(app: App) {
    use_effect(|| {
        document::eval(LAUNCH_JS);
    });
    let on = use_memo(move || {
        let s = &app.data.read().settings;
        s.launch_anim && !s.battery_saver
    });
    use_effect(move || {
        let v = if on() { "1" } else { "0" };
        document::eval(&format!("try{{localStorage.setItem('mono.launch','{v}')}}catch(e){{}}"));
    });
}

#[cfg(test)]
mod tests {
    use super::LAUNCH_JS;

    /// Round 39 — the launch reveal never runs unseen: no release while the page is hidden (a
    /// window opened in the background, or not yet shown), it starts when the window first shows,
    /// and only on frames that come smoothly (or after a cap), never on a bare timer.
    #[test]
    fn launch_reveal_waits_for_a_shown_window_and_smooth_frames() {
        assert!(LAUNCH_JS.contains("document.addEventListener('visibilitychange', vis)"));
        assert!(LAUNCH_JS.contains("if (done || document.hidden) return;"), "no frames counted while hidden");
        assert!(LAUNCH_JS.contains("timer = setTimeout(() => { if (!document.hidden) go(); }, 2500);"), "the fallback only while shown");
        assert!(LAUNCH_JS.contains("now - last < 28") && LAUNCH_JS.contains("calm >= 6"), "a few smooth frames in a row");
        assert!(!LAUNCH_JS.contains("setTimeout(go,"), "no bare timer lets it go");
    }
}
