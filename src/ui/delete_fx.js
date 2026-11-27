// Delete animations (see delete_fx.rs). In the calendar a deleted event or task crumbles into
// fine dust that drifts up and to the side, the way Telegram deletes a message; in Settings,
// something deleted for good drops into a small trash can that opens, swallows it and closes.
//
// The data is gone at once (Undo works as before) and Dioxus removes the real node, so both
// play on a copy in a fixed layer above the page: the copy is laid out once where the item
// was, so every rule that styles it still applies, its computed look is frozen onto it and
// it moves to the layer. The dust is painted from a small raster of that copy (boxes, the
// colour bar, each letter, icons), so each grain carries the item's own colour.
//
// Cost: one short burst. A requestAnimationFrame loop runs only while an effect plays and
// ends with it, taking its canvases and copies along (a timer clears them too if frames stop,
// e.g. in a hidden window). Nothing stays behind and nothing wakes while idle. Battery saver
// (html.low-power), "Reduce motion" and a window you aren't looking at (html.idle): a quick
// fade instead.
//
// Round 18 — WebKit (the Mac app) played the dust at a few frames a second, worse the bigger
// the window: every grain was drawn from a canvas kept in main memory, so WebKit copied it to
// the GPU side thousands of times a frame (see `raster`). Now the grains are drawn from an
// ordinary canvas, grouped by alpha; each copy is its own small compositing layer (the
// sweeping front repaints only it); all copies are made in one layout pass; and the painting
// and grains are made just after the first frame, so neither the click nor that frame waits.
// Events that shared the deleted one's time glide to their new width and place, the hours
// glide up when the all-day row goes, and Undo settles them back (`glide`, `follow`, `settle`).
(() => {
  if (window.__monoDust) return;
  const root = document.documentElement;
  const reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  const calm = () => root.classList.contains('low-power') || !!(reduce && reduce.matches);
  const now = () => performance.now();
  const rnd = (a, b) => a + Math.random() * (b - a);

  // ---------- the layer ----------
  let layer = null;
  let live = 0;
  const hold = () => {
    if (!layer || !layer.isConnected) {
      layer = document.createElement('div');
      layer.className = 'dust-layer';
      layer.setAttribute('aria-hidden', 'true');
      document.body.appendChild(layer);
    }
    live++;
    return layer;
  };
  const release = () => {
    live = Math.max(0, live - 1);
    if (!live && layer) {
      layer.remove();
      layer = null;
    }
  };

  // ---------- the button you pressed (where the trash can stands) ----------
  let pressed = null;
  let pressedT = 0;
  const press = (el) => {
    const b = el && el.closest ? el.closest('button, [role="button"], label') : null;
    if (b) {
      pressed = b;
      pressedT = now();
    }
  };
  document.addEventListener('pointerdown', (e) => press(e.target), true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') press(document.activeElement); }, true);
  const button = () => (pressed && pressed.isConnected && now() - pressedT < 3000 ? pressed : null);

  // ---------- geometry ----------
  // The part of `el` you can see: inside the window and every scrolling / clipping parent.
  const visible = (el, r) => {
    let l = Math.max(r.left, 0);
    let t = Math.max(r.top, 0);
    let rr = Math.min(r.right, innerWidth);
    let b = Math.min(r.bottom, innerHeight);
    for (let a = el.parentElement; a && a !== document.body && a !== root; a = a.parentElement) {
      const cs = getComputedStyle(a);
      const ox = cs.overflowX !== 'visible';
      const oy = cs.overflowY !== 'visible';
      if (!ox && !oy) continue;
      const q = a.getBoundingClientRect();
      if (ox) { l = Math.max(l, q.left); rr = Math.min(rr, q.right); }
      if (oy) { t = Math.max(t, q.top); b = Math.min(b, q.bottom); }
    }
    return rr - l >= 2 && b - t >= 2 ? { left: l, top: t, right: rr, bottom: b, width: rr - l, height: b - t } : null;
  };

  // ---------- the copy ----------
  // Not copied: what doesn't show on a still copy (motion, scrolling, interaction, anchoring,
  // containers, ruby / math, …) and logical sides that only repeat the physical ones: about a
  // quarter of the list less to read, and for WebKit to parse back, on every node.
  const SKIP = new RegExp('^(?:animation|transition|will-change|view-|content-visibility|scroll|overscroll|contain-|container'
    + '|offset|anchor|position-|break-|page-break|counter|marker|math|ruby|cursor|caret|field-sizing|hyphenate|interactivity'
    + '|-webkit-(?:hyphenate|user|line-(?:grid|snap|align|box-contain)|cursor|column-|nbsp|rtl|locale|tap|touch)|-apple-'
    + '|touch-action|user-select|pointer-events|buffered-rendering|dynamic-range-limit|glyph-orientation'
    + '|(?:border|margin|padding|inset)-(?:block|inline)|(?:min-|max-)?(?:block|inline)-size|overflow-(?:block|inline)'
    + '|border-(?:start|end)-(?:start|end)-radius)');
  const STATE = ['selected', 'lifting', 'born', 'leaving', 'completing'];
  // Round 37 — `visibility` is written only where a node's differs from its parent's: written
  // out on every node ("visible"), a copy hidden as a whole (`visibility: hidden` on it, as the
  // dust's copy once the front has crossed it, or a row's copy held back in Settings) still
  // showed each descendant that said "visible" — Chrome painted those words again, unmasked,
  // for half a second after the dust. Inherited, the whole copy hides with it.
  const ownVis = (el, v) => { const p = el.parentElement; return !p || getComputedStyle(p).visibility !== v; };
  // What a copy is painted with, kept as the item had it (see `ghosts`).
  const SKIN = ['background-color', 'background-image', 'color', 'box-shadow'];
  const frozen = (el) => {
    const cs = getComputedStyle(el);
    // Its own custom properties (`--d: …` on a dot) first, the computed look after them.
    let s = el.getAttribute('style') || '';
    if (s && !/;\s*$/.test(s)) s += ';';
    for (let i = 0; i < cs.length; i++) {
      const p = cs[i];
      if ((p.charCodeAt(0) === 45 && p.charCodeAt(1) === 45) || SKIP.test(p)) continue;
      const v = cs.getPropertyValue(p);
      if (v === '' || (p === 'visibility' && !ownVis(el, v))) continue;
      s += p + ':' + v + ';';
    }
    return s;
  };
  // Round 19 — a copy that only fades where it was (the rest of a calendar's open row, a
  // background's brightness / blur rows) needs only what shapes and paints it: a quarter of
  // the properties, so a big row is copied in a fraction of the time (the click's first frame
  // waited ~50 ms for the whole list).
  const LITE = ('display position top right bottom left float z-index box-sizing width height min-width min-height max-width max-height '
    + 'margin-top margin-right margin-bottom margin-left padding-top padding-right padding-bottom padding-left '
    + 'border-top-width border-right-width border-bottom-width border-left-width border-top-style border-right-style border-bottom-style border-left-style '
    + 'border-top-color border-right-color border-bottom-color border-left-color '
    + 'border-top-left-radius border-top-right-radius border-bottom-right-radius border-bottom-left-radius '
    + 'flex-direction flex-wrap flex-grow flex-shrink flex-basis justify-content align-items align-content align-self justify-items justify-self order row-gap column-gap '
    + 'grid-template-columns grid-template-rows grid-auto-flow grid-auto-columns grid-auto-rows grid-column-start grid-column-end grid-row-start grid-row-end '
    + 'overflow-x overflow-y font-family font-size font-weight font-style font-stretch font-variant-numeric font-feature-settings line-height letter-spacing word-spacing '
    + 'text-align text-transform text-decoration-line text-decoration-color text-overflow text-indent text-shadow white-space word-break overflow-wrap vertical-align '
    + '-webkit-line-clamp -webkit-box-orient -webkit-text-fill-color color background-color background-image background-size background-position background-repeat '
    + 'background-clip background-origin box-shadow opacity visibility transform transform-origin outline-style outline-width outline-color outline-offset '
    + 'fill stroke stroke-width stroke-linecap stroke-linejoin fill-opacity stroke-opacity object-fit object-position filter mix-blend-mode isolation '
    + 'list-style-type appearance -webkit-appearance aspect-ratio clip-path mask-image -webkit-mask-image accent-color').split(' ');
  const frozenLite = (el) => {
    const cs = getComputedStyle(el);
    let s = el.getAttribute('style') || '';
    if (s && !/;\s*$/.test(s)) s += ';';
    for (const p of LITE) {
      const v = cs.getPropertyValue(p);
      if (v === '' || (p === 'visibility' && !ownVis(el, v))) continue;
      s += p + ':' + v + ';';
    }
    return s;
  };
  // Copies of items (each `{ el, r }`, `r` its border box) in the layer, looking just like
  // them. Each is laid out once beside its item (so it is styled as the item is, without its
  // selection ring), its look read and frozen, then moved to the layer — never painted there.
  // All copies go through each step together: one style and layout pass for any number of
  // them (a whole series of a week; one pass each made that a long first frame).
  const ghosts = (items, into) => {
    const copies = items.map(({ el, r }) => {
      const c = el.cloneNode(true);
      c.classList.remove(...STATE);
      // Nothing may take the copy for the item (or for the node Dioxus knows by that id).
      for (const n of [c, ...c.querySelectorAll('*')]) {
        for (const a of ['id', 'data-dioxus-id', 'data-ev', 'data-occ', 'data-task', 'data-sid', 'title', 'tabindex', 'for', 'name']) n.removeAttribute(a);
      }
      // What a field holds isn't copied with the node.
      const fs = el.querySelectorAll('input, textarea, select');
      const fc = c.querySelectorAll('input, textarea, select');
      fs.forEach((f, i) => { if (fc[i]) { try { fc[i].value = f.value; fc[i].setAttribute('value', f.value); } catch (_) {} } });
      c.setAttribute('inert', '');
      c.setAttribute('aria-hidden', 'true');
      // (A fresh node would start its entrance animation from the first frame — read at rest.)
      c.classList.add('dust-freeze');
      c.style.position = 'absolute';
      c.style.boxSizing = 'border-box';
      c.style.width = r.width + 'px';
      c.style.height = r.height + 'px';
      c.style.margin = '0';
      try { el.before(c); } catch (_) {}
      return c;
    });
    const looks = copies.map((c, i) => {
      try {
        if (!c.isConnected) return null;
        const nodes = [c, ...c.querySelectorAll('*')];
        const cs = getComputedStyle(c);
        return [nodes, nodes.map(items[i].lite ? frozenLite : frozen), SKIN.map((p) => cs.getPropertyValue(p))];
      } catch (_) { return null; }
    });
    const out = copies.map((c, i) => {
      const r = items[i].r;
      const look = looks[i];
      if (look) look[0].forEach((n, k) => n.setAttribute('style', look[1][k]));
      into.appendChild(c);
      c.classList.remove('dust-freeze');
      const st = c.style;
      st.position = 'fixed';
      st.left = r.left + 'px';
      st.top = r.top + 'px';
      st.right = 'auto';
      st.bottom = 'auto';
      st.width = r.width + 'px';
      st.height = r.height + 'px';
      st.minWidth = st.minHeight = '0';
      st.maxWidth = st.maxHeight = 'none';
      st.margin = '0';
      st.boxSizing = 'border-box';
      st.transform = 'none';
      st.translate = st.rotate = st.scale = 'none';
      st.zIndex = 'auto';
      st.visibility = 'visible';
      st.transformOrigin = '50% 50%';
      return c;
    });
    // Round 37 — a rule of the page's own that wins with `!important` reaches the copy in the
    // layer too, while the one that styled the item in its place (by where it stood) no longer
    // does: a phone's month bar (`.mv-grid.compact .mv-chip.timed`, its colour) came out as
    // `.mv-chip.timed` (transparent): an empty copy, no grains, the bar just went. Where the
    // copy's own paint came out different, the item's is kept, over such a rule. (One style
    // pass for all copies; nothing else changes.)
    out.forEach((c, i) => {
      const want = looks[i] && looks[i][2];
      if (!want || !c.isConnected) return;
      const cs = getComputedStyle(c);
      SKIN.forEach((p, k) => { if (cs.getPropertyValue(p) !== want[k]) c.style.setProperty(p, want[k], 'important'); });
    });
    return out;
  };
  const ghost = (el, r, into) => ghosts([{ el, r }], into)[0];
  // The real node is about to go; until it does, the copy alone shows (no double image).
  const hideFor = (el, ms) => {
    const was = el.style.visibility;
    el.style.visibility = 'hidden';
    setTimeout(() => { if (el.isConnected) el.style.visibility = was; }, ms);
  };
  // The list closes up behind a row that left: a spacer takes its room the moment the row is
  // gone and shrinks away (rows below glide up). Rows in a grid, or placed absolutely, don't.
  // (Measured first, put in place by the function it returns: several rows are all measured
  // before any of them changes the page.)
  const planCollapse = (el, delay, dur) => {
    const p = el.parentElement;
    if (!p) return null;
    const cs = getComputedStyle(el);
    if (cs.position === 'absolute' || cs.position === 'fixed') return null;
    const pcs = getComputedStyle(p);
    const d = pcs.display;
    const flex = d === 'flex' || d === 'inline-flex';
    const x = flex && pcs.flexDirection.startsWith('row');
    if (!flex && d !== 'block' && d !== 'flow-root' && d !== 'list-item') return null;
    const r = el.getBoundingClientRect();
    const gap = flex ? parseFloat(x ? pcs.columnGap : pcs.rowGap) || 0 : 0;
    const prop = x ? 'width' : 'height';
    const m = x ? 'marginLeft' : 'marginTop';
    const size = x
      ? r.width + (parseFloat(cs.marginLeft) || 0) + (parseFloat(cs.marginRight) || 0)
      : r.height + (parseFloat(cs.marginTop) || 0) + (parseFloat(cs.marginBottom) || 0);
    return () => spacer(el, p, x, prop, m, size, gap, r, delay, dur);
  };
  const collapse = (el, delay, dur) => {
    const go = planCollapse(el, delay, dur);
    if (go) go();
  };
  const spacer = (el, p, x, prop, m, size, gap, r, delay, dur) => {
    const sp = document.createElement('div');
    sp.className = 'dust-gap';
    sp.setAttribute('aria-hidden', 'true');
    // Until the row is gone the spacer takes no room (its negative margin eats the flex gap).
    sp.style.flex = 'none';
    sp.style[prop] = '0px';
    sp.style[m] = -gap + 'px';
    if (x) sp.style.height = r.height + 'px';
    el.before(sp);
    let started = false;
    const start = () => {
      if (started) return;
      started = true;
      mo.disconnect();
      if (calm() || !sp.animate) { sp.remove(); return; }
      sp.style[m] = '0px';
      sp.style[prop] = size + 'px';
      const a = sp.animate(
        [{ [prop]: size + 'px', [m]: '0px' }, { [prop]: '0px', [m]: -gap + 'px' }],
        { duration: dur, delay, easing: GLIDE, fill: 'forwards' },
      );
      a.onfinish = () => sp.remove();
      setTimeout(() => sp.remove(), delay + dur + 400);
    };
    const mo = new MutationObserver(() => { if (!el.isConnected) start(); });
    mo.observe(p, { childList: true });
    setTimeout(() => { if (!started) { mo.disconnect(); sp.remove(); } }, 900);
  };
  // Battery saver / Reduce motion: the copies just fade.
  const fadeOut = (els, ms) => {
    let done = false;
    const fin = () => {
      if (done) return;
      done = true;
      for (const e of els) e.remove();
      release();
    };
    for (const e of els) {
      try { e.animate([{ opacity: getComputedStyle(e).opacity }, { opacity: 0 }], { duration: ms, easing: 'ease-out', fill: 'forwards' }); } catch (_) {}
    }
    setTimeout(fin, ms + 40);
  };

  // ---------- painting a copy (for the dust's colours) ----------
  const alphaOf = (c) => {
    if (!c || c === 'transparent') return 0;
    let m = c.match(/\/\s*([\d.]+)(%?)\s*\)\s*$/);
    if (!m) m = c.match(/^rgba\([^)]*,\s*([\d.]+)(%?)\s*\)$/);
    if (!m) return 1;
    return m[2] ? parseFloat(m[1]) / 100 : parseFloat(m[1]);
  };
  const radii = (cs, b) => ['borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomRightRadius', 'borderBottomLeftRadius'].map((k) => {
    const v = cs[k] || '0';
    const n = parseFloat(v) || 0;
    return Math.min(v.endsWith('%') ? (n / 100) * Math.min(b.width, b.height) : n, b.width / 2, b.height / 2);
  });
  const box = (ctx, x, y, w, h, rr) => {
    ctx.beginPath();
    if (ctx.roundRect && rr.some((v) => v > 0)) ctx.roundRect(x, y, w, h, rr);
    else ctx.rect(x, y, w, h);
  };
  const splitTop = (s) => {
    const out = [];
    let depth = 0;
    let from = 0;
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      if (ch === '(') depth++;
      else if (ch === ')') depth--;
      else if (ch === ',' && !depth) { out.push(s.slice(from, i).trim()); from = i + 1; }
    }
    out.push(s.slice(from).trim());
    return out;
  };
  // Inset shadows drawn as what they are here: the calendar's colour bar, an inner ring.
  const insetShadows = (ctx, sh, b, rr) => {
    for (const part of splitTop(sh)) {
      if (!/\binset\b/.test(part)) continue;
      const col = (part.match(/^(?:[a-z-]+\([^)]*\)|#[0-9a-f]{3,8}|[a-z]+)/i) || [])[0];
      if (!col || alphaOf(col) <= 0) continue;
      const [x = 0, y = 0, , spread = 0] = (part.slice(col.length).match(/-?[\d.]+px/g) || []).map(parseFloat);
      ctx.fillStyle = col;
      if (x > 0) ctx.fillRect(b.left, b.top, x, b.height);
      else if (x < 0) ctx.fillRect(b.right + x, b.top, -x, b.height);
      if (y > 0) ctx.fillRect(b.left, b.top, b.width, y);
      else if (y < 0) ctx.fillRect(b.left, b.bottom + y, b.width, -y);
      if (!x && !y && spread > 0) {
        ctx.lineWidth = spread;
        ctx.strokeStyle = col;
        box(ctx, b.left + spread / 2, b.top + spread / 2, b.width - spread, b.height - spread, rr);
        ctx.stroke();
      }
    }
  };
  const borders = (ctx, cs, b, rr) => {
    const w = ['Top', 'Right', 'Bottom', 'Left'].map((s) => parseFloat(cs['border' + s + 'Width']) || 0);
    if (!w.some((v) => v > 0)) return;
    const c = ['Top', 'Right', 'Bottom', 'Left'].map((s) => cs['border' + s + 'Color']);
    if (w.every((v) => v === w[0]) && c.every((v) => v === c[0])) {
      if (alphaOf(c[0]) <= 0) return;
      ctx.lineWidth = w[0];
      ctx.strokeStyle = c[0];
      box(ctx, b.left + w[0] / 2, b.top + w[0] / 2, b.width - w[0], b.height - w[0], rr.map((v) => Math.max(0, v - w[0] / 2)));
      ctx.stroke();
      return;
    }
    const sides = [[b.left, b.top, b.width, w[0]], [b.right - w[1], b.top, w[1], b.height], [b.left, b.bottom - w[2], b.width, w[2]], [b.left, b.top, w[3], b.height]];
    sides.forEach((s, i) => { if (w[i] > 0 && alphaOf(c[i]) > 0) { ctx.fillStyle = c[i]; ctx.fillRect(...s); } });
  };
  // A box drawn by a pseudo-element (the calendar's colour bar is a `::before`), when it is a
  // plain filled box placed absolutely in its element.
  const pseudo = (ctx, el, cs, b, which, alpha) => {
    const p = getComputedStyle(el, which);
    if (!p || p.display === 'none' || p.content === 'none' || p.content === 'normal' || p.position !== 'absolute') return;
    const bg = p.backgroundColor;
    const op = parseFloat(p.opacity);
    if (alphaOf(bg) <= 0 || op < 0.05) return;
    const bl = parseFloat(cs.borderLeftWidth) || 0;
    const bt = parseFloat(cs.borderTopWidth) || 0;
    const pw = b.width - bl - (parseFloat(cs.borderRightWidth) || 0);
    const ph = b.height - bt - (parseFloat(cs.borderBottomWidth) || 0);
    const L = parseFloat(p.left);
    const R = parseFloat(p.right);
    const T = parseFloat(p.top);
    const B = parseFloat(p.bottom);
    let w = parseFloat(p.width);
    let h = parseFloat(p.height);
    if (!(w > 0)) w = pw - (L || 0) - (R || 0);
    if (!(h > 0)) h = ph - (T || 0) - (B || 0);
    if (!(w > 0 && h > 0)) return;
    const x = b.left + bl + (Number.isFinite(L) ? L : pw - (R || 0) - w);
    const y = b.top + bt + (Number.isFinite(T) ? T : ph - (B || 0) - h);
    ctx.globalAlpha = alpha * (Number.isFinite(op) ? op : 1);
    ctx.fillStyle = bg;
    box(ctx, x, y, w, h, radii(p, { width: w, height: h }));
    ctx.fill();
    ctx.globalAlpha = alpha;
  };
  const range = document.createRange();
  const letters = (ctx, node, cs, budget) => {
    const s = node.data;
    if (!s.trim()) return budget;
    ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    ctx.fillStyle = cs.color;
    ctx.textBaseline = 'middle';
    for (let i = 0; i < s.length && budget > 0;) {
      const n = s.codePointAt(i) > 0xffff ? 2 : 1;
      const ch = s.substr(i, n);
      if (ch.trim()) {
        range.setStart(node, i);
        range.setEnd(node, i + n);
        const q = range.getBoundingClientRect();
        if (q.width > 0) ctx.fillText(ch, q.left, q.top + q.height / 2);
        budget--;
      }
      i += n;
    }
    return budget;
  };
  const PAINT = ['fill', 'stroke', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'fill-opacity', 'stroke-opacity', 'opacity'];
  // An icon, drawn in a moment (images decode on their own): grains that leave later carry it.
  const icon = (ctx, svg, alpha) => {
    const b = svg.getBoundingClientRect();
    if (b.width < 1 || b.height < 1) return;
    try {
      const c = svg.cloneNode(true);
      const src = [svg, ...svg.querySelectorAll('*')];
      const dst = [c, ...c.querySelectorAll('*')];
      src.forEach((n, i) => {
        const cs = getComputedStyle(n);
        dst[i].setAttribute('style', PAINT.map((p) => p + ':' + cs.getPropertyValue(p)).join(';'));
      });
      c.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
      c.setAttribute('width', b.width);
      c.setAttribute('height', b.height);
      const img = new Image();
      img.onload = () => {
        try {
          ctx.globalAlpha = alpha;
          ctx.drawImage(img, b.left, b.top, b.width, b.height);
        } catch (_) {}
      };
      img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(c));
    } catch (_) {}
  };
  // The copy painted onto a canvas: backgrounds, borders, the colour bar, letters, icons.
  //
  // WebKit: it is painted, and read back once (where grains go), on a canvas kept in main
  // memory (`willReadFrequently`), then handed once to an ordinary canvas, and the grains are
  // drawn from that one. (Drawn straight from the first, WebKit copied it over to the GPU side
  // for each of the thousands of grains a frame: the dust played at a few frames a second.)
  const raster = (g, r, scale) => {
    const cw = Math.max(1, Math.ceil(r.width * scale));
    const ch = Math.max(1, Math.ceil(r.height * scale));
    const cv = document.createElement('canvas');
    cv.width = cw;
    cv.height = ch;
    const ctx = cv.getContext('2d', { willReadFrequently: true });
    ctx.setTransform(scale, 0, 0, scale, -r.left * scale, -r.top * scale);
    const icons = [];
    let budget = 260;
    const walk = (el, alpha, depth) => {
      const cs = getComputedStyle(el);
      if (cs.display === 'none' || cs.visibility === 'hidden') return;
      const a = alpha * (parseFloat(cs.opacity) || 0);
      if (a < 0.02) return;
      if (el instanceof SVGElement) {
        if (icons.length < 8) icons.push([el, a]);
        return;
      }
      const b = el.getBoundingClientRect();
      const rr = radii(cs, b);
      ctx.globalAlpha = a;
      const clip = cs.overflowX !== 'visible' || cs.overflowY !== 'visible';
      ctx.save();
      if (alphaOf(cs.backgroundColor) > 0) {
        ctx.fillStyle = cs.backgroundColor;
        box(ctx, b.left, b.top, b.width, b.height, rr);
        ctx.fill();
      }
      if (clip) {
        box(ctx, b.left, b.top, b.width, b.height, rr);
        ctx.clip();
      }
      const sh = cs.boxShadow;
      if (sh && sh !== 'none' && sh.includes('inset')) insetShadows(ctx, sh, b, rr);
      borders(ctx, cs, b, rr);
      if (el.classList.length) {
        pseudo(ctx, el, cs, b, '::before', a);
        pseudo(ctx, el, cs, b, '::after', a);
      }
      if (depth < 8) {
        for (const n of el.childNodes) {
          if (n.nodeType === 3) {
            if (budget > 0) { ctx.globalAlpha = a; budget = letters(ctx, n, cs, budget); }
          } else if (n.nodeType === 1) walk(n, a, depth + 1);
        }
      }
      ctx.restore();
    };
    // Clipped to the item's own rounded box.
    const rcs = getComputedStyle(g);
    ctx.save();
    box(ctx, r.left, r.top, r.width, r.height, radii(rcs, r));
    ctx.clip();
    walk(g, 1, 0);
    ctx.restore();
    let data = null;
    try { data = ctx.getImageData(0, 0, cw, ch).data; } catch (_) {}
    const out = document.createElement('canvas');
    out.width = cw;
    out.height = ch;
    const octx = out.getContext('2d');
    octx.drawImage(cv, 0, 0);
    octx.setTransform(scale, 0, 0, scale, -r.left * scale, -r.top * scale);
    const iconRects = icons.map(([el]) => el.getBoundingClientRect());
    for (const [el, a] of icons) icon(octx, el, a);
    return { cv: out, data, w: cw, h: ch, iconRects };
  };

  // ---------- what was around it ----------
  // Events that shared a deleted one's time in a day column take its room (the overlap layout
  // makes them wider or moves them): they glide there instead of jumping. Their boxes are
  // noted now; when the change lands (the first batch of DOM changes in that column after the
  // deleted piece is gone — or any change, for `settle`), each one that moved plays from its
  // old box to the new one: left/top/width/height of a few absolutely placed blocks for
  // ~0.4 s, then the page's own style takes over (the end values are the same). Only for that
  // one change: resizing the window, switching views or dragging never animate this way.
  const GLIDE = 'cubic-bezier(.45, .05, .25, 1)';
  const BOX = ['left', 'top', 'width', 'height'];
  const boxOf = (n) => { const cs = getComputedStyle(n); return BOX.map((k) => parseFloat(cs[k]) || 0); };
  const keyOf = (n) => n.getAttribute('data-ev') + '/' + n.getAttribute('data-occ');
  const glide = (cols, gone, delay, dur) => {
    if (!cols.size || calm()) return;
    const before = new Map();
    for (const col of cols) {
      for (const n of col.children) {
        if (gone.includes(n) || !n.hasAttribute('data-ev') || n.classList.contains('ghost')) continue;
        // A whole week of events moving at once is a different change: let it be.
        if (before.size >= 40) return;
        before.set(keyOf(n), boxOf(n));
      }
    }
    if (!before.size) return;
    let done = false;
    const stop = () => { done = true; mo.disconnect(); };
    const mo = new MutationObserver(() => {
      if (done || (gone.length && !gone.some((el) => !el.isConnected))) return;
      stop();
      const moves = [];
      for (const col of cols) {
        if (!col.isConnected) continue;
        for (const n of col.children) {
          const a = n.hasAttribute('data-ev') && before.get(keyOf(n));
          if (!a || n.classList.contains('lifting') || n.classList.contains('ghost')) continue;
          const b = boxOf(n);
          if (BOX.every((_, i) => Math.abs(a[i] - b[i]) < 0.5)) continue;
          moves.push([n, a, b]);
        }
      }
      const frame = (v) => ({ left: v[0] + 'px', top: v[1] + 'px', width: v[2] + 'px', height: v[3] + 'px' });
      for (const [n, a, b] of moves) {
        try { n.animate([frame(a), frame(b)], { duration: dur, delay, easing: GLIDE, fill: 'backwards' }); } catch (_) {}
      }
    });
    for (const col of cols) mo.observe(col, { childList: true, subtree: true, attributes: true, attributeFilter: ['style'] });
    setTimeout(() => { if (!done) stop(); }, 1500);
  };
  // What sits below a row that goes away (the week's all-day row, when its last chip is
  // deleted, or one that comes back on Undo) moves into the new room: it glides there too —
  // a transform from where it was, so only compositing.
  const follow = (el, gone, delay, dur) => {
    const p = el && el.parentElement;
    if (!p || calm()) return;
    const top = el.getBoundingClientRect().top;
    let done = false;
    const stop = () => { done = true; mo.disconnect(); };
    const mo = new MutationObserver(() => {
      if (done || (gone.length && !gone.some((g) => !g.isConnected))) return;
      stop();
      if (!el.isConnected) return;
      const dy = top - el.getBoundingClientRect().top;
      if (Math.abs(dy) < 0.5) return;
      try { el.animate([{ transform: `translateY(${dy}px)` }, { transform: 'none' }], { duration: dur, delay, easing: GLIDE, fill: 'backwards' }); } catch (_) {}
    });
    mo.observe(p, { childList: true, subtree: true });
    setTimeout(() => { if (!done) stop(); }, 1500);
  };
  // The day columns that hold these (absolutely placed) pieces.
  const columnsOf = (els) => {
    const cols = new Set();
    for (const el of els) {
      const p = el.parentElement;
      if (p && el.classList.contains('ev') && getComputedStyle(el).position === 'absolute') cols.add(p);
    }
    return cols;
  };
  // Undo / Redo: whatever the change brings back or takes away, the blocks that stay in the
  // day columns on screen settle into their new places the same way.
  const settle = () => {
    if (document.hidden) return;
    glide(new Set(document.querySelectorAll('.tg-col')), [], 0, 360);
    follow(document.querySelector('.tg-scroll'), [], 0, 360);
  };

  // ---------- dust ----------
  const crumble = (sel) => {
    let els;
    try { els = document.querySelectorAll(sel); } catch (_) { return; }
    const found = [];
    for (const el of els) {
      if (found.length >= 12) break;
      if (el.closest('.dust-layer')) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) continue;
      const vis = visible(el, r);
      if (vis) found.push({ el, r, vis });
    }
    if (!found.length) return;
    const sweep = sweepFor(found);
    // Before anything changes: where the neighbours in the day columns are now (and the hours
    // below the all-day row, which goes away with its last chip).
    const gone = found.map((f) => f.el);
    glide(columnsOf(gone), gone, Math.round(sweep * 300), 400);
    const chip = gone.find((el) => el.classList.contains('ad-chip'));
    const tg = chip && chip.closest('.tg');
    if (tg) follow(tg.querySelector('.tg-scroll'), gone, Math.round(sweep * 600), 360);
    // A row in a list: the rows below close up once it is mostly dust (sooner, they would
    // slide under what is still crumbling).
    const closers = gone.map((el) => planCollapse(el, Math.round(sweep * 600), 360));
    // (Everything above only read the page; from here on it is only changed.)
    const into = hold();
    const copies = ghosts(found, into);
    const parts = found.map(({ el, r, vis }, i) => {
      const g = copies[i];
      g.classList.add('dust-copy');
      if (vis.left > r.left || vis.top > r.top || vis.right < r.right || vis.bottom < r.bottom) {
        g.style.clipPath = `inset(${vis.top - r.top}px ${r.right - vis.right}px ${r.bottom - vis.bottom}px ${vis.left - r.left}px)`;
      }
      hideFor(el, 450);
      if (closers[i]) closers[i]();
      return { g, r, vis };
    });
    if (document.hidden) { fadeOut(parts.map((p) => p.g), 0); return; }
    if (calm() || root.classList.contains('idle')) { fadeOut(parts.map((p) => p.g), 170); return; }
    try { dust(parts, sweep, into); } catch (_) { fadeOut(parts.map((p) => p.g), 170); }
  };
  // How long the front takes to cross (a touch longer for wide items).
  const sweepFor = (parts) => Math.min(0.66, 0.48 + Math.max(...parts.map((p) => p.r.width)) / 1600);

  // Each grain: where it starts (x, y), where its colour is in the painting (sx, sy), when it
  // leaves, how long it lives, its drift (sideways, up, each gathering speed) and sway.
  const STRIDE = 11;
  // Grains are drawn grouped by how faded they are: a few alpha changes a frame, not one per
  // grain (each is a state change WebKit has to replay).
  const LEVELS = 16;
  // At most this many grains for one deletion, however big (a few thousand on screen at once).
  const BUDGET = 6000;
  // One piece, made ready to crumble: its painting, its grains, a canvas around it.
  const prepare = (part, cell, share, sweep, dpr, into) => {
    const { g, r, vis } = part;
    // (A big block is painted at 1×: its grains are coarse anyway.)
    const scale = r.width * r.height > 60000 ? 1 : dpr;
    const src = raster(g, r, scale);
    const sw = Math.max(1, Math.min(cell * scale, src.w, src.h));
    const cols = Math.ceil(vis.width / cell);
    const rows = Math.ceil(vis.height / cell);
    const max = Math.min(cols * rows, Math.ceil(cols * rows * share) + 64);
    const P = new Float32Array(max * STRIDE);
    let n = 0;
    let end = 0;
    const inIcon = (x, y) => src.iconRects.some((q) => x >= q.left && x <= q.right && y >= q.top && y <= q.bottom);
    for (let yi = 0; yi < rows && n < max; yi++) {
      const y = vis.top + yi * cell;
      for (let xi = 0; xi < cols && n < max; xi++) {
        const x = vis.left + xi * cell;
        if (share < 1 && Math.random() > share) continue;
        // (Kept inside the painting: WebKit draws nothing for a source rect past its edge.)
        const sx = Math.max(0, Math.min((x - r.left) * scale, src.w - sw));
        const sy = Math.max(0, Math.min((y - r.top) * scale, src.h - sw));
        if (src.data) {
          const px = Math.min(src.w - 1, (sx + sw / 2) | 0);
          const py = Math.min(src.h - 1, (sy + sw / 2) | 0);
          if (src.data[(py * src.w + px) * 4 + 3] < 12 && !inIcon(x + cell / 2, y + cell / 2)) continue;
        }
        const u = (x - r.left) / r.width;
        const v = (y - r.top) / r.height;
        const j = n * STRIDE;
        P[j] = x;
        P[j + 1] = y;
        P[j + 2] = sx;
        P[j + 3] = sy;
        // Leaves when the front passes it (a little early or late: a ragged, sandy edge).
        P[j + 4] = sweep * (0.03 + 0.9 * u) + v * 0.04 + rnd(-0.025, 0.05);
        P[j + 5] = rnd(0.3, 0.56); // life
        P[j + 6] = rnd(10, 58); // drift sideways (px/s)
        P[j + 7] = rnd(10, 36); // … gathering speed (px/s², halved)
        P[j + 8] = rnd(-14, -60); // and up
        P[j + 9] = rnd(-16, -52); // … gathering speed
        P[j + 10] = rnd(0, 6.283); // a little sway
        end = Math.max(end, P[j + 4] + P[j + 5]);
        n++;
      }
    }
    // One canvas for this piece: the piece and room above and to the right for the drift.
    const left = Math.max(0, Math.floor(vis.left - 10));
    const top = Math.max(0, Math.floor(vis.top - 70));
    const right = Math.min(innerWidth, Math.ceil(vis.right + 70));
    const bottom = Math.min(innerHeight, Math.ceil(vis.bottom + 10));
    const cv = document.createElement('canvas');
    cv.className = 'dust-canvas';
    cv.width = Math.max(1, Math.ceil((right - left) * dpr));
    cv.height = Math.max(1, Math.ceil((bottom - top) * dpr));
    cv.style.left = left + 'px';
    cv.style.top = top + 'px';
    cv.style.width = right - left + 'px';
    cv.style.height = bottom - top + 'px';
    into.appendChild(cv);
    const ctx = cv.getContext('2d');
    ctx.setTransform(dpr, 0, 0, dpr, -left * dpr, -top * dpr);
    // The soft front that wipes the copy away, as wide as a few grains.
    const F = Math.max(10, Math.min(26, r.width * 0.12));
    return {
      g, r, src: src.cv, P, n, sw, cell, cv, ctx, left, top, w: right - left, h: bottom - top, F, end,
      t0: 0, gone: false, over: false,
      // Scratch for each frame (made once): where each grain is, how big, its alpha group.
      X: new Float32Array(n), Y: new Float32Array(n), S: new Float32Array(n), lv: new Uint8Array(n),
      order: new Uint32Array(n), cnt: new Uint32Array(LEVELS),
    };
  };
  // One frame of one piece, `t` seconds in.
  const paint = (run, t) => {
    if (!run.gone) {
      const k = Math.min(1, t / run.sweep);
      if (k >= 1) {
        // (Round 37: the copy goes, not just hidden — nothing of it can show again, and its
        // layer is let go while the grains still drift.)
        run.g.remove();
        run.gone = true;
      } else {
        const X = -run.F + (run.r.width + 2 * run.F) * k;
        const m = `linear-gradient(90deg, transparent ${(X - run.F).toFixed(1)}px, #000 ${(X + run.F).toFixed(1)}px)`;
        run.g.style.webkitMaskImage = m;
        run.g.style.maskImage = m;
      }
    }
    const { P, n, X, Y, S, lv, order, cnt, ctx: c, src, sw, cell } = run;
    c.clearRect(run.left, run.top, run.w, run.h);
    cnt.fill(0);
    let live = 0;
    for (let i = 0, j = 0; i < n; i++, j += STRIDE) {
      const a = t - P[j + 4];
      const life = P[j + 5];
      if (a < 0 || a >= life) { lv[i] = 255; continue; }
      const q = a / life;
      const f = 1 - q;
      const l = Math.min(LEVELS - 1, (f * Math.sqrt(f) * LEVELS) | 0);
      lv[i] = l;
      cnt[l]++;
      X[i] = P[j] + P[j + 6] * a + P[j + 7] * a * a + Math.sin(P[j + 10] + a * 10) * 1.4 * q;
      Y[i] = P[j + 1] + P[j + 8] * a + P[j + 9] * a * a;
      S[i] = cell * (1 - 0.4 * q);
      live++;
    }
    if (!live) return;
    // Grouped by alpha (a counting sort into `order`), faintest first.
    let at = 0;
    for (let l = 0; l < LEVELS; l++) { const v = cnt[l]; cnt[l] = at; at += v; }
    for (let i = 0; i < n; i++) { const l = lv[i]; if (l !== 255) order[cnt[l]++] = i; }
    let from = 0;
    for (let l = 0; l < LEVELS; l++) {
      const to = cnt[l];
      if (to === from) continue;
      c.globalAlpha = (l + 0.5) / LEVELS;
      for (let o = from; o < to; o++) {
        const i = order[o];
        const j = i * STRIDE;
        const s = S[i];
        c.drawImage(src, P[j + 2], P[j + 3], sw, sw, X[i], Y[i], s, s);
      }
      from = to;
    }
  };
  const dust = (parts, sweep, into) => {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const area = parts.reduce((s, p) => s + p.vis.width * p.vis.height, 0);
    // Fine grains (about 2 px), a little coarser on big blocks; a very big block (a whole day
    // in Day view) keeps a share of them.
    const cell = Math.max(1.6, Math.min(3.6, Math.sqrt(area / 2600)));
    const share = Math.min(1, BUDGET / (area / (cell * cell)));
    const todo = parts.slice();
    const runs = [];
    let raf = 0;
    let over = false;
    let guard = 0;
    const finish = () => {
      if (over) return;
      over = true;
      cancelAnimationFrame(raf);
      clearTimeout(guard);
      for (const run of runs) run.cv.remove();
      for (const p of parts) p.g.remove();
      release();
    };
    // Pieces are made ready a few at a time (a few ms a frame): each starts as soon as it is.
    const ready = () => {
      const t1 = now();
      while (todo.length && (!runs.length || now() - t1 < 6)) {
        const p = todo.shift();
        try {
          const run = prepare(p, cell, share, sweep, dpr, into);
          run.sweep = sweep;
          run.t0 = 0;
          runs.push(run);
        } catch (_) {
          p.g.remove();
        }
      }
    };
    const frame = () => {
      raf = 0;
      if (over) return;
      ready();
      const t1 = now();
      let busy = todo.length > 0;
      for (const run of runs) {
        if (run.over) continue;
        // (Its clock starts with its first frame.)
        if (!run.t0) run.t0 = t1;
        const t = (t1 - run.t0) / 1000;
        if (t > run.end + 0.02) {
          run.over = true;
          run.cv.remove();
          run.g.remove();
          continue;
        }
        paint(run, t);
        busy = true;
      }
      if (busy) raf = requestAnimationFrame(frame);
      else finish();
    };
    // The first frame shows the copy just as the item was (and the page's own change); the
    // painting and grains are made right after it and the dust starts with the next one, so
    // neither the click nor that first frame waits for them.
    raf = requestAnimationFrame(() => {
      raf = 0;
      if (!over) setTimeout(() => { if (!over) { ready(); raf = requestAnimationFrame(frame); } }, 0);
    });
    // If frames stop (a hidden window), it all goes anyway.
    guard = setTimeout(finish, (sweep + 0.56 + 0.1) * 1000 + 1200);
  };

  // ---------- the trash can ----------
  const BIN = '<svg viewBox="0 0 24 24" width="30" height="30">'
    + '<path class="bin-body" d="M5.9 8.7h12.2l-1.04 10.95a1.75 1.75 0 0 1-1.74 1.6H8.68a1.75 1.75 0 0 1-1.74-1.6z"/>'
    + '<path d="M10.25 11.8v6M13.75 11.8v6"/>'
    + '<g class="bin-lid"><path d="M4.4 6.7h15.2"/><path d="M9.7 6.7V5.3a1.2 1.2 0 0 1 1.2-1.2h2.2a1.2 1.2 0 0 1 1.2 1.2v1.4"/></g>'
    + '</svg>';
  const SIZE = 30;
  // A sheet of paper, for a deletion with nothing on screen to throw away.
  const paper = (into, x, y) => {
    const p = document.createElement('div');
    p.className = 'dust-paper';
    p.style.left = x - 7 + 'px';
    p.style.top = y - 9 + 'px';
    into.appendChild(p);
    return { g: p, r: { left: x - 7, top: y - 9, width: 14, height: 18 } };
  };
  const trash = (o) => {
    const btn = button();
    // Round 19: the row stays and only what it held goes (a background, an own sound).
    if (o.keep && o.chip && btn && keep(o, btn)) return;
    // Round 19: a row that goes, Empty, Reset — the same: in the button's place, nothing
    // flowing under the can, clipped to the sheet.
    if (btn && !o.chip && drop(o, btn)) return;
    let rows = [];
    try {
      if (o.all) rows = [...document.querySelectorAll(o.all)];
      else if (o.row) {
        const r = (btn && btn.closest(o.row)) || document.querySelector(o.row);
        if (r) rows = [r];
      }
    } catch (_) {}
    rows = rows.filter((r) => !r.closest('.dust-layer'));
    // The can stands on the button's own icon (else on the button, else at the row's end).
    let at = null;
    if (btn) {
      const q = (btn.querySelector('svg') || btn).getBoundingClientRect();
      if (q.width > 0 && q.height > 0) at = q;
    }
    if (!at && rows[0]) {
      const q = rows[0].getBoundingClientRect();
      if (q.width > 0) at = { left: q.right - 44, top: q.top, width: 30, height: q.height };
    }
    if (!at) return;
    const cx = Math.min(innerWidth - SIZE / 2 - 4, Math.max(SIZE / 2 + 4, at.left + at.width / 2));
    const cy = Math.min(innerHeight - SIZE / 2 - 4, Math.max(SIZE / 2 + 30, at.top + at.height / 2));
    const into = hold();
    const fly = [];
    for (const row of rows.slice(0, 12)) {
      let part = row;
      if (o.part) part = row.matches(o.part) ? row : row.querySelector(o.part);
      if (!o.keep) collapse(row, 70, 300);
      if (!part) continue;
      const r = part.getBoundingClientRect();
      if (r.width < 1 || r.height < 1 || !visible(part, r) || fly.length >= 8) continue;
      fly.push({ g: ghost(part, r, into), r });
      if (!o.keep) hideFor(part, 450);
    }
    if (calm()) { fadeOut(fly.map((f) => f.g), 150); return; }
    if (!fly.length) fly.push(paper(into, cx, cy - 40));
    bin(into, cx, cy, fly);
  };
  const bin = (into, cx, cy, fly) => {
    const b = document.createElement('div');
    b.className = 'dust-bin';
    b.style.left = cx - SIZE / 2 + 'px';
    b.style.top = cy - SIZE / 2 + 'px';
    b.innerHTML = BIN;
    into.appendChild(b);
    const lid = b.querySelector('.bin-lid');
    const stagger = 45;
    const extra = (fly.length - 1) * stagger;
    const T = 780 + extra;
    const at = (ms) => Math.min(1, ms / T);
    const mouthY = cy - SIZE / 2 + SIZE * 0.38;
    let over = false;
    const finish = () => {
      if (over) return;
      over = true;
      b.remove();
      for (const f of fly) f.g.remove();
      release();
    };
    try {
      // The can: pops up, gives a little when the lid shuts, then goes.
      const close = 520 + extra;
      b.animate([
        { offset: 0, opacity: 0, transform: 'translateY(6px) scale(.5)' },
        { offset: at(140), opacity: 1, transform: 'translateY(0) scale(1.06)' },
        { offset: at(200), opacity: 1, transform: 'scale(1)' },
        { offset: at(close), opacity: 1, transform: 'scale(1)' },
        { offset: at(close + 50), opacity: 1, transform: 'scale(1.06, .9)' },
        { offset: at(close + 110), opacity: 1, transform: 'scale(.98, 1.03)' },
        { offset: at(close + 150), opacity: 1, transform: 'scale(1)' },
        { offset: 1, opacity: 0, transform: 'translateY(3px) scale(.86)' },
      ], { duration: T, easing: 'linear', fill: 'both' });
      // The lid: opens before the first thing arrives, shuts with a small bounce after the last.
      lid.animate([
        { offset: 0, transform: 'rotate(0deg)' },
        { offset: at(90), transform: 'rotate(0deg)', easing: 'cubic-bezier(.2, .8, .3, 1)' },
        { offset: at(250), transform: 'translateY(-1.2px) rotate(34deg)' },
        { offset: at(close - 30), transform: 'translateY(-1.2px) rotate(34deg)', easing: 'cubic-bezier(.5, 0, .9, .5)' },
        { offset: at(close + 30), transform: 'rotate(-5deg)', easing: 'ease-out' },
        { offset: at(close + 95), transform: 'rotate(2deg)', easing: 'ease-in-out' },
        { offset: at(close + 150), transform: 'rotate(0deg)' },
        { offset: 1, transform: 'rotate(0deg)' },
      ], { duration: T, fill: 'both' });
      // What was deleted: lifts a touch, shrinks towards the can and drops in behind its front.
      fly.forEach((f, i) => {
        const { r } = f;
        const dx = cx - (r.left + r.width / 2);
        const dy = mouthY - (r.top + r.height / 2);
        const sx = Math.min(1, (SIZE * 0.5) / r.width);
        const sy = Math.min(1, Math.max(sx, (SIZE * 0.34) / r.height));
        const mid = (a, b2, k) => a + (b2 - a) * k;
        f.g.animate([
          { offset: 0, opacity: 1, transform: 'none' },
          { offset: 0.38, opacity: 1, transform: `translate(${dx * 0.32}px, ${dy * 0.32 - 10}px) scale(${mid(1, sx, 0.55)}, ${mid(1, sy, 0.4)})` },
          { offset: 0.82, opacity: 0.95, transform: `translate(${dx}px, ${dy - 3}px) scale(${sx}, ${sy})` },
          { offset: 1, opacity: 0, transform: `translate(${dx}px, ${dy + 7}px) scale(${sx * 0.7}, ${sy * 0.7})` },
        ], { duration: 430, delay: 90 + i * stagger, easing: 'cubic-bezier(.45, 0, .6, 1)', fill: 'both' });
      });
    } catch (_) {
      finish();
      return;
    }
    setTimeout(finish, T + 60);
  };

  // ---------- Round 19: the row stays, what it held goes ----------
  // (Settings → Customization → your own photo / GIF / video, an own sound.) The can used to
  // stand where the Remove button had been, but the button goes at once and the row's text
  // flowed into its room, under the can; what dropped in was the kind tag (squashed, flying
  // across the title and description) or a sheet of paper falling from the row above.
  // Now the pressed button turns into the can in its own place, and that place is kept
  // until the can has gone; a small chip of what was removed (its picture, else its kind,
  // else a glyph) rises out of the button's place and drops in; the tag in the title fades
  // where it is; the rows below glide to their new places; then the kept room lets go and
  // what moved glides too. It all plays in the button's own corner of the row, clipped to
  // the sheet that scrolls.
  const KEEP_T = 820;
  const GLYPHS = {
    note: '<path d="M9.5 17.5V6.2l9-1.9v11.2"/><circle cx="7" cy="17.5" r="2.5"/><circle cx="16" cy="15.5" r="2.5"/>',
    photo: '<rect x="3.5" y="5" width="17" height="14" rx="2.6"/><circle cx="9" cy="10" r="1.6"/><path d="m4.2 17.2 5-4.6 4 3.4 2.6-2.2 4 3.4"/>',
    paper: '<path d="M7 3.8h7.2l3.8 3.8v12.6H7z"/><path d="M14 3.8v4h4"/><path d="M9.6 12.2h5.6M9.6 15.6h5.6"/>',
    palette: '<path d="M12 4a8 8 0 1 0 0 16c1.3 0 1.9-.9 1.6-1.9-.4-1.2.4-2.3 1.7-2.3h1.6A3.1 3.1 0 0 0 20 12.7 8 8 0 0 0 12 4z"/><circle cx="8.3" cy="11.6" r="1.1"/><circle cx="10.6" cy="8" r="1.1"/><circle cx="14.6" cy="8.1" r="1.1"/>',
  };
  const PIC = /^data:image\/[a-z0-9.+-]+;base64,[A-Za-z0-9+/=]+$/;
  // The scrolling sheet around `el`: what can be seen of it.
  const sheetBox = (el) => {
    for (let a = el.parentElement; a && a !== document.body && a !== root; a = a.parentElement) {
      const cs = getComputedStyle(a);
      if (/(auto|scroll)/.test(cs.overflowY + ' ' + cs.overflowX)) {
        const v = visible(a, a.getBoundingClientRect());
        if (v) return v;
      }
    }
    return { left: 0, top: 0, right: innerWidth, bottom: innerHeight, width: innerWidth, height: innerHeight };
  };
  // What follows `row` in its list: where each one is now.
  const tops = (row) => {
    const out = [];
    for (let n = row && row.nextElementSibling; n && out.length < 16; n = n.nextElementSibling) out.push([n, n.getBoundingClientRect().top]);
    return out;
  };
  const slide = (n, dx, dy, delay, dur) => {
    if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) return;
    try { n.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration: dur, delay, easing: GLIDE, fill: 'backwards' }); } catch (_) {}
  };
  // The pressed button's room stays while the can plays (nothing flows under it), then lets
  // go: the buttons beside it and the rows below glide to where they end up.
  const holdRoom = (btn, row, ms) => {
    const p = btn.parentElement;
    if (!p) return;
    const pcs = getComputedStyle(p);
    const gap = /flex|grid/.test(pcs.display) ? parseFloat(pcs.columnGap) || 0 : 0;
    const cs = getComputedStyle(btn);
    const r = btn.getBoundingClientRect();
    const w = r.width + (parseFloat(cs.marginLeft) || 0) + (parseFloat(cs.marginRight) || 0);
    const sp = document.createElement('div');
    sp.className = 'dust-gap';
    sp.setAttribute('aria-hidden', 'true');
    // No room until the button is gone (its negative margin eats the gap).
    sp.style.cssText = `flex:none;display:inline-block;vertical-align:middle;width:0;height:${r.height}px;margin:0 0 0 ${-gap}px;padding:0;`;
    btn.before(sp);
    let on = false;
    const mo = new MutationObserver(() => {
      if (on || btn.isConnected) return;
      on = true;
      mo.disconnect();
      sp.style.width = w + 'px';
      sp.style.marginLeft = '0px';
    });
    mo.observe(p, { childList: true });
    setTimeout(() => {
      mo.disconnect();
      if (!on || !sp.isConnected || calm()) { sp.remove(); return; }
      const near = [...sp.parentElement.children].filter((n) => n !== sp);
      const a = near.map((n) => n.getBoundingClientRect());
      const below = tops(row);
      sp.remove();
      near.forEach((n, i) => { const q = n.getBoundingClientRect(); slide(n, a[i].left - q.left, a[i].top - q.top, 0, 300); });
      for (const [n, t] of below) if (n.isConnected) slide(n, 0, t - n.getBoundingClientRect().top, 0, 300);
    }, ms);
  };
  // The rows below the row move into their new places (a note comes, a row goes) instead of
  // jumping there; a row that comes fades in. (Set up after `holdRoom`: its watcher runs first.)
  const flow = (row, delay, dur) => {
    const p = row && row.parentElement;
    if (!p) return;
    const before = tops(row);
    const known = new Set(before.map(([n]) => n));
    let done = false;
    const stop = () => { done = true; mo.disconnect(); };
    const mo = new MutationObserver(() => {
      if (done) return;
      stop();
      if (!row.isConnected) return;
      // Rows went (their copies fade where they were): the rest moves once they've faded.
      const d = before.some(([n]) => !n.isConnected) ? Math.max(delay, 150) : delay;
      for (const [n, t] of before) if (n.isConnected) slide(n, 0, t - n.getBoundingClientRect().top, d, dur);
      for (let n = row.nextElementSibling, k = 0; n && k < 16; n = n.nextElementSibling, k++) {
        if (known.has(n) || n.classList.contains('dust-gap')) continue;
        try { n.animate([{ opacity: 0, transform: 'translateY(-4px)' }, { opacity: 1, transform: 'none' }], { duration: 260, delay: delay + 90, easing: 'ease-out', fill: 'backwards' }); } catch (_) {}
      }
    });
    mo.observe(p, { childList: true });
    setTimeout(() => { if (!done) stop(); }, 1500);
  };
  const chipOf = (c) => {
    const el = document.createElement('div');
    if (c.img && PIC.test(c.img)) {
      el.className = 'dust-chip pic';
      el.style.backgroundImage = `url("${c.img}")`;
      return [el, 26, 19];
    }
    if (c.text) {
      el.className = 'dust-chip label';
      el.textContent = String(c.text).slice(0, 8);
      return [el, 0, 17];
    }
    el.className = 'dust-chip glyph';
    el.innerHTML = '<svg viewBox="0 0 24 24">' + (GLYPHS[c.glyph] || GLYPHS.photo) + '</svg>';
    return [el, 22, 22];
  };
  // An own sound: its file row (and the notes under it) goes too. Copies of them fade where
  // they were, their room is kept while the can plays and then closes (what's below glides).
  const planLeave = (row, along) => {
    const block = [row];
    try {
      for (let n = row.nextElementSibling; n && along && n.matches(along) && block.length < 6; n = n.nextElementSibling) block.push(n);
    } catch (_) {}
    const p = row.parentElement;
    const top = row.getBoundingClientRect().top;
    const bottom = block[block.length - 1].getBoundingClientRect().bottom;
    const after = block[block.length - 1].nextElementSibling;
    const t0 = after ? after.getBoundingClientRect().top : 0;
    const h0 = p ? p.getBoundingClientRect().height : 0;
    const hold = (ms) => {
      if (!p) return;
      const sp = document.createElement('div');
      sp.className = 'dust-gap';
      sp.setAttribute('aria-hidden', 'true');
      sp.style.cssText = 'height:0;margin:0;padding:0;flex:none;';
      row.before(sp);
      let on = false;
      const mo = new MutationObserver(() => {
        if (on || row.isConnected) return;
        on = true;
        mo.disconnect();
        let h = bottom - top;
        if (after && after.isConnected) h = Math.max(0, t0 - after.getBoundingClientRect().top);
        // The last in its list: the list keeps its height (what comes after it in the list
        // meanwhile, e.g. "Palette deleted · Undo", takes from the room).
        else if (!after) h = Math.max(0, h0 - p.getBoundingClientRect().height);
        sp.style.height = h + 'px';
      });
      mo.observe(p, { childList: true });
      setTimeout(() => {
        mo.disconnect();
        if (!on || !sp.isConnected || calm()) { sp.remove(); return; }
        const h = sp.getBoundingClientRect().height;
        try {
          // (A tall room — a phone's palette editor — closes a little slower: never a blur.)
          const a = sp.animate([{ height: h + 'px' }, { height: '0px' }], { duration: Math.min(560, 280 + h * 0.25), easing: GLIDE, fill: 'forwards' });
          a.onfinish = () => sp.remove();
        } catch (_) { sp.remove(); }
        setTimeout(() => sp.remove(), 900);
      }, ms);
    };
    return { block, hold };
  };
  const keep = (o, btn) => {
    const br = btn.getBoundingClientRect();
    // Out of sight (scrolled away inside the sheet): nothing to show.
    if (br.width < 1 || br.height < 1 || !visible(btn, br)) return true;
    let row = null;
    let part = null;
    try {
      row = o.row ? btn.closest(o.row) : null;
      part = row && o.part ? row.querySelector(o.part) : null;
    } catch (_) {}
    let pr = part && part.getBoundingClientRect();
    if (part && (pr.width < 1 || !visible(part, pr))) part = pr = null;
    // (Not `html.idle`: the button was just pressed, so the window is in use — and the old can
    // played there too. A hidden page gets the fade.)
    const still = calm() || document.hidden;
    const leave = row && o.gone ? planLeave(row, o.along) : null;
    // The room lets go only once the can has gone (its last frame can come a frame late): let
    // go while it still showed, the text flowed in under it for a few frames.
    if (!still) {
      pin(scrollerOf(btn), KEEP_T + 40);
      if (leave) leave.hold(KEEP_T + 40);
      else {
        holdRoom(btn, row, KEEP_T + 40);
        // The card keeps its height while the can plays (what's under it, e.g. the next
        // section, doesn't jump up when the brightness / blur rows go), then glides.
        if (row && row.parentElement) lockH(row.parentElement, KEEP_T + 40, { fade: false, clip: true });
      }
    }
    const into = hold();
    const box = sheetBox(btn);
    const wrap = document.createElement('div');
    wrap.className = 'dust-clip';
    Object.assign(wrap.style, { left: box.left + 'px', top: box.top + 'px', width: box.width + 'px', height: box.height + 'px' });
    into.appendChild(wrap);
    // Copies of the button, the tag (and the rows that go), in the clip's own coordinates.
    const local = (g, r) => { g.style.left = r.left - box.left + 'px'; g.style.top = r.top - box.top + 'px'; return g; };
    // (Battery saver / Reduce motion: no can, so the button just goes — a copy of it would
    // fade over the text that takes its room — and only the tag / the rows fade.)
    const items = still ? [] : [{ el: btn, r: br }];
    const nb = items.length;
    if (part && !leave) items.push({ el: part, r: pr });
    // (They only fade where they were: copied light.)
    if (leave) for (const n of leave.block) items.push({ el: n, r: n.getBoundingClientRect(), lite: true });
    // An own palette: its card in the grid goes too (fades where it is).
    let also = null;
    try { also = o.also ? document.querySelector(o.also) : null; } catch (_) {}
    if (also) {
      const q = also.getBoundingClientRect();
      if (q.width >= 1 && q.height >= 1 && visible(also, q)) items.push({ el: also, r: q, lite: true });
      else also = null;
    }
    const nk = items.length;
    // The rows under the row that may go with what it held (a background's brightness,
    // saturation, blur…): copied now, shown only if they do go, then they fade where they were.
    const sibs = [];
    if (!still && !leave && row) {
      for (let n = row.nextElementSibling; n && sibs.length < 10; n = n.nextElementSibling) {
        if (n.classList.contains('dust-gap')) continue;
        const q = n.getBoundingClientRect();
        if (q.width >= 1 && q.height >= 1 && visible(n, q)) sibs.push({ el: n, r: q, lite: true });
      }
    }
    for (const x of sibs) items.push(x);
    btn.setAttribute('data-dust-btn', '');
    let copies = [];
    try { copies = ghosts(items, wrap).map((g, i) => local(g, items[i].r)); } finally { btn.removeAttribute('data-dust-btn'); }
    const bg = still ? null : copies[0];
    const others = copies.slice(nb, nk);
    if (sibs.length) {
      const sc = copies.slice(nk);
      for (const g of sc) g.style.visibility = 'hidden';
      const mo = new MutationObserver(() => {
        sibs.forEach((x, i) => {
          const g = sc[i];
          if (!g || x.el.isConnected || g.style.visibility !== 'hidden') return;
          g.style.visibility = 'visible';
          try { g.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 170, easing: 'ease-out', fill: 'forwards' }); } catch (_) {}
        });
      });
      mo.observe(row.parentElement, { childList: true });
      setTimeout(() => mo.disconnect(), KEEP_T);
    }
    // (Watched only from here on: the copies, laid out beside the rows a moment ago, are no
    // change of the list.)
    if (!still && !leave && row) flow(row, 40, 340);
    if (also && !still) regrid(also.parentElement, 120, 320);
    if (also) hideFor(also, 400);
    // In the copy of the row the button is the can's now.
    for (const c of others) for (const n of c.querySelectorAll('[data-dust-btn]')) n.style.visibility = 'hidden';
    if (!still) hideFor(btn, 400);
    if (part) hideFor(part, 400);
    let over = false;
    const finish = () => {
      if (over) return;
      over = true;
      wrap.remove();
      release();
    };
    if (still) {
      for (const g of others) { try { g.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 150, easing: 'ease-out', fill: 'forwards' }); } catch (_) {} }
      setTimeout(finish, 190);
      return true;
    }
    for (const g of others) {
      try { g.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: leave ? 'none' : 'scale(.86)' }], { duration: leave ? 200 : 220, easing: 'ease-out', fill: 'forwards' }); } catch (_) {}
    }
    const cx = br.left + br.width / 2 - box.left;
    const cy = br.top + br.height / 2 - box.top;
    // The chip goes under the can: the can's front hides it as it drops in.
    const [chip, cw0, ch] = chipOf(o.chip);
    wrap.appendChild(chip);
    const cw = cw0 || Math.max(22, chip.getBoundingClientRect().width);
    Object.assign(chip.style, { left: cx - cw / 2 + 'px', top: cy - ch / 2 + 'px', opacity: '0' });
    const b = document.createElement('div');
    b.className = 'dust-bin';
    b.style.left = cx - SIZE / 2 + 'px';
    b.style.top = cy - SIZE / 2 + 'px';
    b.innerHTML = BIN;
    wrap.appendChild(b);
    const lid = b.querySelector('.bin-lid');
    const T = KEEP_T;
    const close = 590;
    try {
      // The button gives way to the can, the tag fades where it is.
      bg.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(.6)' }], { duration: 130, easing: 'cubic-bezier(.3, 0, .2, 1)', fill: 'forwards' });
      canAnim(b, lid, T, close);
      riseAndDrop(chip, br, cw, ch, row, btn, 70);
    } catch (_) {
      finish();
      return true;
    }
    setTimeout(finish, T + 60);
    return true;
  };

  // The can: pops up in place, gives a little when the lid shuts, then goes.
  const canAnim = (b, lid, T, close) => {
    const at = (ms) => Math.min(1, ms / T);
    b.animate([
      { offset: 0, opacity: 0, transform: 'translateY(4px) scale(.55)' },
      { offset: at(60), opacity: 1, transform: 'translateY(1px) scale(.8)', easing: 'cubic-bezier(.2, .9, .3, 1.25)' },
      { offset: at(220), opacity: 1, transform: 'scale(1)' },
      { offset: at(close), opacity: 1, transform: 'scale(1)' },
      { offset: at(close + 50), opacity: 1, transform: 'scale(1.06, .9)' },
      { offset: at(close + 110), opacity: 1, transform: 'scale(.98, 1.03)' },
      { offset: at(close + 150), opacity: 1, transform: 'scale(1)', easing: 'cubic-bezier(.5, 0, .9, .6)' },
      { offset: 1, opacity: 0, transform: 'translateY(2px) scale(.7)' },
    ], { duration: T, easing: 'linear', fill: 'both' });
    lid.animate([
      { offset: 0, transform: 'rotate(0deg)' },
      { offset: at(150), transform: 'rotate(0deg)', easing: 'cubic-bezier(.2, .8, .3, 1)' },
      { offset: at(300), transform: 'translateY(-1.2px) rotate(34deg)' },
      { offset: at(close - 40), transform: 'translateY(-1.2px) rotate(34deg)', easing: 'cubic-bezier(.5, 0, .9, .5)' },
      { offset: at(close + 20), transform: 'rotate(-5deg)', easing: 'ease-out' },
      { offset: at(close + 85), transform: 'rotate(2deg)', easing: 'ease-in-out' },
      { offset: at(close + 140), transform: 'rotate(0deg)' },
      { offset: 1, transform: 'rotate(0deg)' },
    ], { duration: T, fill: 'both' });
  };
  // The chip: rises out of the button's place (left of the can, never higher than a little
  // above the button), hangs a beat, then drops into the open can.
  // How high it may go: up to the row's top, or to the text above the button when the
  // controls sit under the text (a narrow window); lower than that it hangs further left.
  const riseAndDrop = (chip, br, cw, ch, row, btn, delay) => {
    let ceil = br.top - 22;
    if (row) {
      ceil = row.getBoundingClientRect().top;
      let k = 0;
      for (const n of row.querySelectorAll('*')) {
        if (++k > 200) break;
        if (n === btn || btn.contains(n) || n.contains(btn)) continue;
        const q = n.getBoundingClientRect();
        if (q.height > 0 && q.bottom <= br.top + 1 && q.right > br.left - 30 && q.left < br.right) ceil = Math.max(ceil, q.bottom);
      }
    }
    const room = br.top + br.height / 2 - ceil - (ch / 2 + 4) - 2;
    const lift = Math.max(0, Math.min(17, br.height / 2 + 4, room));
    const half = Math.max(0, br.width / 2 - cw / 2 + 2);
    const hx = lift >= 13 ? -Math.min(10, half) : -Math.min(26, half);
    const x0 = -Math.max(0, Math.min(br.width / 2 - cw / 2 - 2, 16));
    const end = Math.min(0.5, 13 / cw);
    chip.animate([
      { offset: 0, opacity: 0, transform: `translate(${x0}px, 3px) scale(.5)`, easing: 'cubic-bezier(.2, .8, .3, 1)' },
      { offset: 0.3, opacity: 1, transform: `translate(${hx}px, ${2 - lift}px) scale(1) rotate(-4deg)`, easing: 'ease-in-out' },
      { offset: 0.5, opacity: 1, transform: `translate(${hx + 2}px, ${-lift}px) scale(1) rotate(-7deg)`, easing: 'cubic-bezier(.5, 0, .75, .3)' },
      { offset: 0.8, opacity: 1, transform: `translate(-1px, -6px) scale(.72) rotate(3deg)`, easing: 'cubic-bezier(.3, 0, .6, 1)' },
      { offset: 0.94, opacity: 1, transform: `translate(0px, 5px) scale(${end}) rotate(5deg)` },
      { offset: 1, opacity: 0, transform: `translate(0px, 7px) scale(${end}) rotate(5deg)` },
    ], { duration: 510, delay, fill: 'both' });
  };

  // ---------- Round 19: the can for a row that goes, Empty, Reset ----------
  // (Settings: a calendar, a template, a world clock, Recently deleted → Empty, Erase all
  // data.) The can used to stand at the screen spot of the pressed button while the page
  // moved under it: a calendar's open row closed and the list (even the sheet's scroll)
  // slid up under the can, other cities and templates flowed into the button's room,
  // Recently deleted's description re-wrapped there, "Click again to erase" shrank to
  // "Delete" and its description re-wrapped under the can; what was deleted flew across
  // other rows' text. Now, as for a background (`keep`): the can stands in the pressed
  // button's own place, inside a clip the size of the sheet, and that place stays as it was
  // until the can has gone — whatever went with the button keeps its room (`holdGone`), a
  // card that empties keeps its height (`lockH`), a button that stays keeps its width
  // (`holdSize`); then it all glides to where it ends up. What goes shrinks where it is,
  // towards the can, and only then drops in; the rest of its row fades where it was.
  // While the rooms are held the sheet must not scroll by itself. Dioxus can lay the page
  // out halfway through its changes, before a room is put back: a sheet scrolled near its
  // end (an own palette's editor, a calendar's open row) was cut short for that moment, its
  // scroll clamped, and the whole sheet moved under the can. A little room after the end
  // (never seen: nothing is shorter by the time it's drawn) and no scroll anchoring meanwhile.
  const pin = (sc, ms) => {
    if (!sc) return;
    const was = sc.style.overflowAnchor;
    sc.style.overflowAnchor = 'none';
    const tail = document.createElement('div');
    tail.className = 'dust-gap';
    tail.setAttribute('aria-hidden', 'true');
    tail.style.cssText = `display:block;height:${Math.ceil(sc.clientHeight)}px;margin:0;padding:0;border:0;flex:none;visibility:hidden;`;
    sc.appendChild(tail);
    // Let go as the rooms do: shrinking, so a sheet scrolled to its end glides down to its
    // new end instead of jumping there.
    setTimeout(() => {
      sc.style.overflowAnchor = was;
      if (calm() || !tail.animate) { tail.remove(); return; }
      try {
        const a = tail.animate([{ height: tail.style.height }, { height: '0px' }], { duration: 360, easing: GLIDE, fill: 'forwards' });
        a.onfinish = () => tail.remove();
      } catch (_) { tail.remove(); }
      setTimeout(() => tail.remove(), 900);
    }, ms);
  };
  const scrollerOf = (el) => {
    for (let a = el.parentElement; a && a !== document.body && a !== root; a = a.parentElement) {
      const cs = getComputedStyle(a);
      if (/(auto|scroll)/.test(cs.overflowY + ' ' + cs.overflowX)) return a;
    }
    return null;
  };
  // Whatever leaves the page with `btn` (the button alone, its controls, its row, the whole
  // list when it was the last one) keeps its room for `ms`: the outermost piece that went
  // gets a stand-in of its size, in its place, before anything is drawn without it; then the
  // stand-in closes smoothly.
  const holdGone = (btn, top, ms) => {
    const chain = [];
    for (let n = btn; n && n.parentElement && n !== top && n !== document.body && chain.length < 12; n = n.parentElement) {
      const p = n.parentElement;
      const cs = getComputedStyle(n);
      const pcs = getComputedStyle(p);
      const flex = /flex/.test(pcs.display);
      const grid = /grid/.test(pcs.display);
      const x = flex && pcs.flexDirection.startsWith('row');
      chain.push({
        n, p, next: n.nextSibling, prev: n.previousSibling,
        r: n.getBoundingClientRect(), pos: cs.position,
        m: [cs.marginTop, cs.marginRight, cs.marginBottom, cs.marginLeft].map((v) => parseFloat(v) || 0),
        x, gap: flex || grid ? parseFloat(x ? pcs.columnGap : pcs.rowGap) || 0 : 0,
      });
    }
    if (!chain.length) return;
    let sp = null;
    let c = null;
    const mo = new MutationObserver(() => {
      if (sp || btn.isConnected) return;
      let k = -1;
      for (let i = chain.length - 1; i >= 0; i--) if (!chain[i].n.isConnected && chain[i].p.isConnected) { k = i; break; }
      if (k < 0) return;
      mo.disconnect();
      c = chain[k];
      if (c.pos === 'absolute' || c.pos === 'fixed') return;
      sp = document.createElement('div');
      sp.className = 'dust-gap';
      sp.setAttribute('aria-hidden', 'true');
      sp.style.cssText = `box-sizing:border-box;flex:none;display:${c.x ? 'inline-block' : 'block'};width:${c.r.width}px;height:${c.r.height}px;`
        + `margin:${c.m.map((v) => v + 'px').join(' ')};padding:0;border:0;visibility:hidden;vertical-align:middle;`;
      if (c.next && c.next.parentNode === c.p) c.p.insertBefore(sp, c.next);
      else if (c.prev && c.prev.parentNode === c.p) c.prev.after(sp);
      else c.p.appendChild(sp);
    });
    mo.observe(top || document.body, { childList: true, subtree: true });
    setTimeout(() => {
      mo.disconnect();
      if (!sp) return;
      if (!sp.isConnected || calm() || !sp.animate) { sp.remove(); return; }
      if (c.x) {
        // In a row (of chips, which wraps): what's beside it and below glides to where it
        // ends up, a chip that moves up a line too.
        const near = [...c.p.children].filter((k) => k !== sp).map((k) => [k, k.getBoundingClientRect()]);
        const below = [];
        for (let a = c.p; a && a !== top && a.parentElement && below.length < 40; a = a.parentElement) {
          for (let s = a.nextElementSibling, j = 0; s && j < 12; s = s.nextElementSibling, j++) below.push([s, s.getBoundingClientRect().top]);
        }
        sp.remove();
        for (const [k, q] of near) { const r = k.getBoundingClientRect(); slide(k, q.left - r.left, q.top - r.top, 0, 300); }
        for (const [k, t] of below) if (k.isConnected) slide(k, 0, t - k.getBoundingClientRect().top, 0, 300);
        return;
      }
      const prop = c.x ? 'width' : 'height';
      const m = c.x ? 'marginLeft' : 'marginTop';
      const size = c.x ? c.r.width : c.r.height;
      const from = { [prop]: size + 'px', margin: c.m.map((v) => v + 'px').join(' ') };
      const to = { [prop]: '0px', margin: '0px' };
      try {
        const a = sp.animate([from, { ...to, [m]: -c.gap + 'px' }], { duration: Math.min(560, 280 + size * 0.25), easing: GLIDE, fill: 'forwards' });
        a.onfinish = () => sp.remove();
      } catch (_) { sp.remove(); }
      setTimeout(() => sp.remove(), 800);
    }, ms);
  };
  // A card that empties keeps its height (what comes into it meanwhile fades in late), then
  // glides to its new one.
  const lockH = (el, ms, opt = {}) => {
    const st = el.style;
    const was = [st.height, st.overflow];
    st.height = el.getBoundingClientRect().height + 'px';
    if (opt.clip !== false) st.overflow = 'hidden';
    const known = new Set(el.children);
    const t0 = now();
    const mo = new MutationObserver(() => {
      if (opt.fade === false) return;
      for (const n of el.children) {
        if (known.has(n) || n.classList.contains('dust-gap')) continue;
        known.add(n);
        try { n.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, delay: Math.max(0, ms - 320 - (now() - t0)), easing: 'ease-out', fill: 'backwards' }); } catch (_) {}
      }
    });
    mo.observe(el, { childList: true });
    setTimeout(() => {
      mo.disconnect();
      let over = false;
      const done = () => { if (!over) { over = true; if (opt.clip !== false) st.overflow = was[1]; } };
      const h0 = el.getBoundingClientRect().height;
      st.height = was[0];
      const h1 = el.getBoundingClientRect().height;
      if (!el.isConnected || calm() || Math.abs(h1 - h0) < 0.5) { done(); return; }
      try {
        const a = el.animate([{ height: h0 + 'px' }, { height: h1 + 'px' }], { duration: 320, easing: GLIDE });
        a.onfinish = done;
        a.oncancel = done;
      } catch (_) { done(); }
      setTimeout(done, 800);
    }, ms);
  };
  // A button that stays (its words change): its place stays as it was, empty, while the can
  // stands there; then it shows again and glides to its new width.
  const holdSize = (btn, ms) => {
    const st = btn.style;
    const was = [st.minWidth, st.visibility];
    const w0 = btn.getBoundingClientRect().width;
    st.minWidth = w0 + 'px';
    st.visibility = 'hidden';
    setTimeout(() => {
      st.visibility = was[1];
      if (!btn.isConnected) { st.minWidth = was[0]; return; }
      const a0 = btn.getBoundingClientRect().width;
      st.minWidth = was[0];
      const a1 = btn.getBoundingClientRect().width;
      if (calm()) return;
      try { btn.animate([{ minWidth: a0 + 'px', opacity: 0 }, { minWidth: a1 + 'px', opacity: 1 }], { duration: 300, easing: GLIDE }); } catch (_) {}
    }, ms);
  };
  // Cards in a grid after one that went glide into their new places.
  const regrid = (p, delay, dur) => {
    if (!p) return;
    const kids = [...p.children].map((n) => [n, n.getBoundingClientRect()]);
    lockH(p, KEEP_T + 40, { fade: false, clip: false });
    const mo = new MutationObserver(() => {
      mo.disconnect();
      for (const [n, q] of kids) {
        if (!n.isConnected) continue;
        const r = n.getBoundingClientRect();
        slide(n, q.left - r.left, q.top - r.top, delay, dur);
      }
    });
    mo.observe(p, { childList: true });
    setTimeout(() => mo.disconnect(), 1500);
  };
  const drop = (o, btn) => {
    if (calm()) return false;
    const br = btn.getBoundingClientRect();
    if (br.width < 1 || br.height < 1 || !visible(btn, br)) return false;
    let rows = [];
    try {
      if (o.all) rows = [...document.querySelectorAll(o.all)];
      else if (o.row) { const r = btn.closest(o.row); if (r) rows = [r]; }
    } catch (_) {}
    rows = rows.filter((r) => !r.closest('.dust-layer'));
    // A row the button isn't in: the old way.
    if (o.row && !rows.length) return false;
    // Reset: nothing leaves, the button stays (only its words change).
    const stay = !o.row && !o.all;
    const top = scrollerOf(btn);
    // Empty: the card that holds the button and the rows.
    let card = null;
    if (o.all) {
      if (rows[0]) for (let a = btn.parentElement; a && a !== top; a = a.parentElement) { if (a.contains(rows[0])) { card = a; break; } }
      if (!card) card = btn.closest('.set-card');
    }
    const pieces = [];
    for (const row of rows.slice(0, 12)) {
      let part = row;
      try { if (o.part) part = row.matches(o.part) ? row : row.querySelector(o.part); } catch (_) {}
      if (!part) continue;
      let r = part.getBoundingClientRect();
      // (Its line scrolled away above an open row: the whole row goes in.)
      if ((r.width < 1 || r.height < 1 || !visible(part, r)) && !o.all && part !== row) {
        part = row;
        r = part.getBoundingClientRect();
      }
      if (r.width < 1 || r.height < 1 || !visible(part, r) || pieces.length >= 8) continue;
      pieces.push({ el: part, r });
    }
    const n = pieces.length;
    const stagger = 45;
    const extra = Math.max(0, n - 1) * stagger;
    const T = KEEP_T + extra;
    const close = 590 + extra;
    // The rooms let go only once the can has gone (its last frame can come a frame late).
    pin(top, T + 40);
    if (stay) holdSize(btn, T + 40);
    else holdGone(btn, top, T + 40);
    if (card) lockH(card, T + 40);
    const into = hold();
    const box = sheetBox(btn);
    const wrap = document.createElement('div');
    wrap.className = 'dust-clip';
    Object.assign(wrap.style, { left: box.left + 'px', top: box.top + 'px', width: box.width + 'px', height: box.height + 'px' });
    into.appendChild(wrap);
    const local = (g, r) => { g.style.left = r.left - box.left + 'px'; g.style.top = r.top - box.top + 'px'; return g; };
    // Copies: the button (gives way to the can), the rest of the row (fades where it was),
    // what goes into the can.
    const items = [{ el: btn, r: br }];
    const row = !o.all && rows[0];
    if (row && !(n && pieces[0].el === row)) {
      const rr = row.getBoundingClientRect();
      if (rr.width >= 1 && rr.height >= 1 && visible(row, rr)) items.push({ el: row, r: rr, lite: true });
    }
    const nf = items.length;
    for (const p of pieces) items.push(p);
    btn.setAttribute('data-dust-btn', '');
    for (const p of pieces) p.el.setAttribute('data-dust-part', '');
    let copies = [];
    try {
      copies = ghosts(items, wrap).map((g, i) => local(g, items[i].r));
    } finally {
      btn.removeAttribute('data-dust-btn');
      for (const p of pieces) p.el.removeAttribute('data-dust-part');
    }
    const bc = copies[0];
    const rest = copies.slice(1, nf);
    const fly = copies.slice(nf);
    // In the copies the button is the can's now, and what flies is only where it flies.
    for (const g of [...rest, ...fly]) for (const x of g.querySelectorAll('[data-dust-btn]')) x.style.visibility = 'hidden';
    for (const g of rest) for (const x of g.querySelectorAll('[data-dust-part]')) x.style.visibility = 'hidden';
    if (!stay) hideFor(btn, 400);
    if (row) hideFor(row, 400);
    for (const p of pieces) hideFor(p.el, 450);
    let over = false;
    const finish = () => {
      if (over) return;
      over = true;
      wrap.remove();
      release();
    };
    // The can stands on the button's icon when it leads a long button, else in its middle.
    let ar = br;
    const ic = btn.querySelector('svg');
    if (ic && br.width > br.height * 2.4) {
      const q = ic.getBoundingClientRect();
      if (q.width > 0 && q.height > 0) ar = q;
    }
    const cx = ar.left + ar.width / 2;
    const cy = br.top + br.height / 2;
    let chip = null;
    let cw = 0;
    let ch = 0;
    if (!n) {
      let w0;
      [chip, w0, ch] = chipOf(o.chip || { glyph: 'paper' });
      wrap.appendChild(chip);
      cw = w0 || Math.max(22, chip.getBoundingClientRect().width);
      Object.assign(chip.style, { left: cx - box.left - cw / 2 + 'px', top: cy - box.top - ch / 2 + 'px', opacity: '0' });
    }
    const b = document.createElement('div');
    b.className = 'dust-bin';
    b.style.left = cx - box.left - SIZE / 2 + 'px';
    b.style.top = cy - box.top - SIZE / 2 + 'px';
    b.innerHTML = BIN;
    wrap.appendChild(b);
    const lid = b.querySelector('.bin-lid');
    try {
      bc.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(.6)' }], { duration: 130, easing: 'cubic-bezier(.3, 0, .2, 1)', fill: 'forwards' });
      for (const g of rest) g.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, easing: 'ease-out', fill: 'forwards' });
      canAnim(b, lid, T, close);
      if (chip) riseAndDrop(chip, br, cw, ch, btn.closest('.srow') || btn.parentElement, btn, 70);
      // What goes: shrinks where it is, towards the can's side, then drops in behind its front.
      const mouthY = cy - SIZE / 2 + SIZE * 0.38;
      fly.forEach((g, i) => {
        const { r } = pieces[i];
        const rcx = r.left + r.width / 2;
        const rcy = r.top + r.height / 2;
        const sx = Math.min(1, (SIZE * 0.5) / r.width);
        const sy = Math.min(1, Math.max(sx, (SIZE * 0.34) / r.height));
        const ax = Math.min(Math.max(cx, r.left + SIZE * 0.3), r.right - SIZE * 0.3);
        g.animate([
          { offset: 0, opacity: 1, transform: 'none' },
          { offset: 0.42, opacity: 1, transform: `translate(${ax - rcx}px, ${-3}px) scale(${Math.min(1, sx * 1.3)}, ${Math.min(1, sy * 1.15)})` },
          { offset: 0.8, opacity: 0.95, transform: `translate(${cx - rcx}px, ${mouthY - rcy - 4}px) scale(${sx}, ${sy})` },
          { offset: 1, opacity: 0, transform: `translate(${cx - rcx}px, ${mouthY - rcy + 7}px) scale(${sx * 0.7}, ${sy * 0.7})` },
        ], { duration: 470, delay: 60 + i * stagger, easing: 'cubic-bezier(.45, 0, .6, 1)', fill: 'both' });
      });
    } catch (_) {
      finish();
      return true;
    }
    setTimeout(finish, T + 60);
    return true;
  };

  window.__monoDust = { crumble, trash, settle };
})();
