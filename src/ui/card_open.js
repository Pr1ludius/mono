// Round 48 — an event opens out of its tile: a plain copy of the tile grows into the card's
// place while its title glides to the card's, then the card itself comes in over it; closed, it
// goes back into the tile. The card (Dioxus's) only fades: the copy is this script's own, so
// nothing the app draws is moved or measured in between. Without a tile to come from (the
// keyboard, a tile scrolled away), with reduced motion or in Battery saver, the card keeps its
// plain entrance (card-in, style.css).
(() => {
  if (window.__monoCardOpen) return;
  const app = document.querySelector('.app');
  if (!app) return;
  window.__monoCardOpen = 1;
  const EASE = 'cubic-bezier(.45, .05, .12, 1)', IN = 480, OUT = 320;
  const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.classList.contains('low-power') || document.hidden;
  let tile = null, tileAt = 0, last = null;
  document.addEventListener('pointerdown', (e) => {
    const t = e.target instanceof Element && e.target.closest('.app [data-ev]');
    if (t) { tile = t; tileAt = performance.now(); }
  }, { capture: true, passive: true });
  const seen = (r) => r.width > 4 && r.height > 4 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
  // The part of a tile that shows in the pane it scrolls in.
  const shown = (el) => {
    const r = el.getBoundingClientRect(), sc = el.closest('.tg-scroll');
    if (!sc) return r;
    const b = sc.getBoundingClientRect(), top = Math.max(r.top, b.top), bottom = Math.min(r.bottom, b.bottom);
    return new DOMRect(r.left, top, r.width, bottom - top);
  };
  const box = (r, rad) => ({ left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', borderRadius: rad });
  const ghost = (el, card) => {
    const g = document.createElement('div');
    g.className = 'card-ghost';
    g.setAttribute('aria-hidden', 'true');
    for (const c of [card, getComputedStyle(el).backgroundColor]) {
      const i = document.createElement('i');
      i.style.background = c;
      g.appendChild(i);
    }
    app.appendChild(g);
    return g;
  };
  const drop = () => { if (last && last.g) { last.g.remove(); last.g = null; } document.querySelectorAll('.card-ghost, .card-ghost-title').forEach((n) => n.remove()); };
  const open = (card) => {
    drop();
    const el = tile && tile.isConnected && performance.now() - tileAt < 1500 ? tile : null;
    last = null;
    if (!el || still()) return;
    const id = el.dataset.ev, a = shown(el);
    // (Where it will stand: its layout box, without its entrance's scale.)
    card.classList.add('from-tile');
    const b = card.getBoundingClientRect();
    if (!seen(a) || !seen(b)) { card.classList.remove('from-tile'); return; }
    const cs = getComputedStyle(card), rad = cs.borderRadius, bg = cs.backgroundColor, tr = getComputedStyle(el).borderRadius;
    last = { id, el, bg, rad, r: b, card };
    const g = (last.g = ghost(el, bg));
    const opt = { duration: IN, easing: EASE, fill: 'both' };
    g.animate([box(a, tr), box(b, rad)], opt);
    g.lastChild.animate([{ opacity: 1 }, { opacity: 0 }], { duration: IN * 0.75, easing: 'ease-in-out', fill: 'both' });
    g.animate([{ opacity: 1 }, { opacity: 1, offset: 0.72 }, { opacity: 0 }], { duration: IN + 60, fill: 'both' });
    card.animate([{ opacity: 0 }, { opacity: 0, offset: 0.5 }, { opacity: 1 }], { duration: IN, easing: 'linear' });
    // The title, from the tile's to the card's.
    const h = card.querySelector('.card-titles h3'), et = el.querySelector('.ev-title, .mv-title') || el;
    if (h && a.height > 14) {
      const hr = h.getBoundingClientRect(), er = et.getBoundingClientRect(), hs = getComputedStyle(h);
      const k = parseFloat(getComputedStyle(et).fontSize) / parseFloat(hs.fontSize);
      const c = document.createElement('div');
      c.className = 'card-ghost-title';
      c.setAttribute('aria-hidden', 'true');
      c.textContent = h.textContent;
      c.style.cssText = 'left:' + hr.left + 'px;top:' + hr.top + 'px;width:' + hr.width + 'px;font:' + hs.font + ';letter-spacing:' + hs.letterSpacing + ';color:' + hs.color;
      app.appendChild(c);
      const x = er.left - hr.left, y = er.top - hr.top;
      c.animate([{ transform: 'translate(' + x + 'px,' + y + 'px) scale(' + k + ')' }, { transform: 'none' }], opt);
      c.animate([{ opacity: 0 }, { opacity: 1, offset: 0.25 }, { opacity: 1 }], { duration: IN, fill: 'both' });
      h.style.opacity = '0';
      setTimeout(() => { h.style.removeProperty('opacity'); c.remove(); }, IN + 10);
    }
    const mine = last;
    setTimeout(() => { if (mine.g === g) mine.g = null; g.remove(); }, IN + 80);
  };
  const close = () => {
    const was = last;
    drop();
    last = null;
    if (!was || still() || app.classList.contains('has-inspector') || document.querySelector('.modal-wrap.open')) return;
    const el = was.el.isConnected ? was.el : app.querySelector('.stage [data-ev="' + CSS.escape(was.id) + '"]');
    if (!el || el.dataset.ev !== was.id) return;
    const a = shown(el);
    if (!seen(a)) return;
    const g = ghost(el, was.bg);
    g.animate([box(was.r, was.rad), box(a, getComputedStyle(el).borderRadius)], { duration: OUT, easing: 'cubic-bezier(.4, 0, .2, 1)', fill: 'both' });
    g.lastChild.animate([{ opacity: 0 }, { opacity: 1 }], { duration: OUT * 0.5, easing: 'ease-out', fill: 'both' });
    g.animate([{ opacity: 1 }, { opacity: 0.9, offset: 0.6 }, { opacity: 0 }], { duration: OUT, fill: 'both' });
    setTimeout(() => g.remove(), OUT + 20);
  };
  new MutationObserver((ms) => {
    let add = null, gone = null;
    for (const m of ms) {
      for (const n of m.addedNodes) if (n.nodeType === 1 && n.classList.contains('event-card')) add = n;
      for (const n of m.removedNodes) if (n.nodeType === 1 && n.classList.contains('event-card')) gone = n;
    }
    if (add) open(add); else if (gone) close();
  }).observe(app, { childList: true });
  // (A card that grew, scrolled or was moved: it goes back from where it is now.)
  document.addEventListener('pointerdown', () => { if (last && last.card.isConnected) last.r = last.card.getBoundingClientRect(); }, { capture: true, passive: true });
  document.addEventListener('keydown', () => { if (last && last.card.isConnected) last.r = last.card.getBoundingClientRect(); }, { capture: true, passive: true });
})();
