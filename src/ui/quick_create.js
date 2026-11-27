// Round 42 — a phone's quick create (ui/quick_create.rs; style.css "Round 42 — phone quick create").
// 1. The box on the grid: a finger on one of its handles, or on the box, drags it at once (no long
//    press; the grid doesn't scroll under it), in 15-minute steps; held near the top of the grid or
//    the sheet's top edge, the grid scrolls on. Rust gets each new step and the last one (fin).
// 2. The sheet: its grabber (its top row, its "when" line) pulls it up into the whole editor and
//    down again, or away, following the finger; let go, it eases to where it goes (Rust: sheet).
// 3. The box stays in sight above the compact sheet: the grid scrolls it up, smoothly (room below
//    the last hour lets a late one go up as far), and eases back once the sheet is gone.
// 4. Going, the box and the sheet's content fade out where they were (Rust takes them at once).
// 5. The sheet opens without the keyboard (its title isn't focused: the keyboard comes up when
//    it is tapped), and a tap on one of its fields doesn't scroll the page (below).
// Reduced motion / battery saver: no easing (the grid's scroll is instant, nothing fades).
window.__monoQcSend = (m) => dioxus.send(m);
if (!window.__monoQc) {
  window.__monoQc = true;
  const send = (m) => { try { window.__monoQcSend(m); } catch (_) {} };
  const root = document.documentElement;
  const still = () => root.classList.contains('low-power') || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const phone = matchMedia('(max-width: 640px)');
  const buzz = () => {
    const ua = navigator.userActivation;
    try { if (navigator.vibrate && (!ua || ua.hasBeenActive)) navigator.vibrate(6); } catch (_) {}
  };
  const sheetOpen = () => document.querySelector('.inspector.qc.open');
  const boxEl = () => document.querySelector('.stage .tg-days:not(.pf-ghost) > .ev.qc');
  // Two measures that never show: where the compact sheet's top will be once the keyboard has
  // settled (the sheet's own bottom eases), and the room the whole editor may take.
  const probe = (css) => {
    const p = document.createElement('div');
    p.setAttribute('aria-hidden', 'true');
    p.style.cssText = 'position:fixed;left:0;width:0;visibility:hidden;pointer-events:none;' + css;
    document.body.appendChild(p);
    return p;
  };
  const cTop = probe('bottom:calc(6px + max(var(--kb, 0px), env(safe-area-inset-bottom, 0px)));height:0');
  const fTall = probe('top:0;height:calc(var(--kbv, var(--vvh, 100vh)) - env(safe-area-inset-top, 0px) - 16px)');
  const fullH = () => fTall.getBoundingClientRect().height;

  // ---- the compact sheet's height: down to its calendars' row; while the keyboard is up, down to
  //      its "when" line (the calendars fold away under it, style.css): on a 402 pt phone the
  //      keyboard and the whole compact sheet left the grid 8 pt, the box out of sight ----
  let qcH = 0;
  const measure = () => {
    const s = document.querySelector('.inspector.qc');
    const b = s && s.querySelector(':scope > .insp:not(.qc-ghost-body)');
    const kb = root.classList.contains('kb-open');
    const last = b && b.querySelector(kb ? ':scope > .qc-when' : ':scope > .qc-cals');
    if (!last) return;
    const h = Math.ceil(last.offsetTop + last.offsetHeight + (kb ? 10 : 16) + (s.offsetHeight - b.offsetHeight));
    if (h > 40 && h !== qcH) qcH = h;
    if (s.style.getPropertyValue('--qc-ch') !== qcH + 'px') s.style.setProperty('--qc-ch', qcH + 'px');
    cTop.style.height = qcH + 'px';
  };
  let ro = null, roFor = null;
  const watch = () => {
    const s = sheetOpen(), b = s && s.querySelector(':scope > .insp:not(.qc-ghost-body)');
    if (b === roFor) return;
    if (ro) ro.disconnect();
    roFor = b;
    if (!b || !window.ResizeObserver) return;
    ro = new ResizeObserver(() => { measure(); fit(); });
    for (const el of b.querySelectorAll(':scope > .qc-top, :scope > .insp-title-wrap, :scope > .qc-when, :scope > .qc-cals')) ro.observe(el);
  };

  // ---- 3. the box above the sheet ----
  let roomSc = null, roomT = 0;
  const roomFree = () => {
    const sc = roomSc;
    roomSc = null;
    clearTimeout(roomT);
    if (!sc || !sc.isConnected) return;
    const v = sc.style.getPropertyValue('--card-room');
    const room = parseFloat(v) || 0;
    const max = sc.scrollHeight - sc.clientHeight - room;
    if (sc.scrollTop <= max + 0.5 || still()) { sc.style.removeProperty('--card-room'); return; }
    sc.scrollTo({ top: Math.max(0, max), behavior: 'smooth' });
    roomT = setTimeout(() => { if (sc.style.getPropertyValue('--card-room') === v) sc.style.removeProperty('--card-room'); }, 520);
  };
  let bd = null, sd = null;
  const fit = () => {
    const s = sheetOpen(), b = boxEl();
    if (!s || !b || bd || sd || !phone.matches || s.classList.contains('qc-full')) return;
    const sc = b.closest('.tg-scroll');
    if (!sc) return;
    measure();
    const top = cTop.getBoundingClientRect().top;
    const v = sc.getBoundingClientRect();
    if (roomSc && roomSc !== sc) roomSc.style.removeProperty('--card-room');
    clearTimeout(roomT);
    const room = Math.max(0, Math.round(v.bottom - top));
    if (room > (parseFloat(sc.style.getPropertyValue('--card-room')) || 0)) sc.style.setProperty('--card-room', room + 'px');
    roomSc = sc;
    const r = b.getBoundingClientRect();
    // (Its handles clear of both edges; where the room is too short for it all — the keyboard up
    // on a phone — its top shows, and the rest goes under the sheet.)
    const lo = v.top + 14, hi = Math.min(v.bottom, top) - 14;
    let d = 0;
    if (r.bottom > hi) d = Math.min(r.bottom - hi, r.top - lo);
    else if (r.top < lo) d = r.top - lo;
    if (Math.abs(d) < 2) return;
    const want = Math.max(0, Math.min(sc.scrollHeight - sc.clientHeight, sc.scrollTop + d));
    sc.scrollTo({ top: want, behavior: still() ? 'auto' : 'smooth' });
  };
  const fitSoon = () => { requestAnimationFrame(() => fit()); setTimeout(fit, 420); };
  if (window.visualViewport) visualViewport.addEventListener('resize', () => { if (sheetOpen()) { measure(); fitSoon(); } });

  // ---- 1. the box ----
  const minAt = (body, y) => { const r = body.getBoundingClientRect(); return (y - r.top) * 1440 / (r.height || 1); };
  const boxStep = () => {
    if (!bd || !bd.body.isConnected) return;
    const dm = Math.round((minAt(bd.body, bd.y) - bd.m0) / 15) * 15;
    let col = bd.c0;
    if (bd.k === 'm') {
      const r = bd.days.getBoundingClientRect();
      col = Math.max(0, Math.min(bd.n - 1, Math.floor((bd.x - r.left) / (r.width / bd.n))));
    }
    if (dm === bd.dm && col === bd.col) return;
    bd.dm = dm; bd.col = col;
    send({ t: 'b', k: bd.k, dm, col, fin: false });
    buzz();
  };
  const edge = () => {
    if (!bd) return;
    bd.raf = requestAnimationFrame(edge);
    const v = bd.sc.getBoundingClientRect(), s = sheetOpen();
    const lo = v.top + 14, hi = Math.min(v.bottom, s ? s.getBoundingClientRect().top : v.bottom) - 6;
    // (Only toward where the finger went: a handle pressed near an edge doesn't scroll by itself;
    // the further past the edge, the faster, up to 8 px a frame.)
    let dy = 0;
    if (bd.y < lo && bd.y < bd.y0 - 10) dy = -Math.min(1, (lo - bd.y) / 60) * 8;
    else if (bd.y > hi && bd.y > bd.y0 + 10) dy = Math.min(1, (bd.y - hi) / 60) * 8;
    if (!dy) return;
    const t0 = bd.sc.scrollTop;
    bd.sc.scrollTop = Math.max(0, t0 + dy);
    if (bd.sc.scrollTop !== t0) boxStep();
  };
  document.addEventListener('pointerdown', (e) => {
    const t = e.target && e.target.closest ? e.target : null;
    const b = t && t.closest('.ev.qc');
    if (!b || !e.isPrimary || bd) return;
    // (Not the grid's: no new event, no long press, no page swipe.)
    e.stopPropagation();
    const body = b.closest('.tg-body'), days = b.parentElement, sc = b.closest('.tg-scroll');
    if (!body || !days || !sc) return;
    const h = t.closest('.qc-h');
    const k = h ? (h.classList.contains('s') ? 's' : 'e') : 'm';
    const c0 = parseInt(b.getAttribute('data-col'), 10) || 0;
    bd = { k, id: e.pointerId, x: e.clientX, y: e.clientY, y0: e.clientY, body, days, sc, n: days.querySelectorAll(':scope > .tg-col').length || 1, m0: minAt(body, e.clientY), c0, col: c0, dm: 0, raf: 0 };
    root.setAttribute('data-qc-drag', k);
    bd.raf = requestAnimationFrame(edge);
  }, true);
  addEventListener('pointermove', (e) => {
    if (bd && e.pointerId === bd.id) { bd.x = e.clientX; bd.y = e.clientY; boxStep(); return; }
    if (sd && e.pointerId === sd.id) sheetMove(e);
  }, true);
  const boxEnd = (e) => {
    if (!bd || e.pointerId !== bd.id) return;
    boxStep();
    cancelAnimationFrame(bd.raf);
    send({ t: 'b', k: bd.k, dm: bd.dm, col: bd.col, fin: true });
    bd = null;
    root.removeAttribute('data-qc-drag');
    setTimeout(fit, 60);
  };

  // ---- 2. the sheet ----
  let swallow = 0;
  document.addEventListener('pointerdown', (e) => {
    const t = e.target && e.target.closest ? e.target : null;
    const s = t && t.closest('.inspector.qc.open');
    if (!s || !e.isPrimary || sd || !phone.matches || !t.closest('.qc-grab, .qc-bar, .qc-when') || t.closest('button')) return;
    measure();
    sd = { id: e.pointerId, s, y0: e.clientY, y: e.clientY, h0: s.getBoundingClientRect().height, full: s.classList.contains('qc-full'), ch: qcH || s.offsetHeight, fh: fullH(), moved: false, pts: [[e.timeStamp, e.clientY]] };
  }, true);
  const apply = (d, H) => {
    const s = d.s;
    if (H >= d.ch) {
      const over = H - d.fh;
      // (Past the whole editor's height it gives a little, less and less.)
      const h = over > 0 ? d.fh + 40 * (1 - 1 / (1 + over / 120)) : H;
      s.style.maxHeight = h + 'px';
      s.style.transform = 'none';
    } else {
      s.style.maxHeight = d.ch + 'px';
      s.style.transform = 'translateY(' + (d.ch - H) + 'px)';
    }
  };
  const sheetMove = (e) => {
    const d = sd;
    d.y = e.clientY;
    d.pts.push([e.timeStamp, e.clientY]);
    if (d.pts.length > 6) d.pts.shift();
    const dy = d.y - d.y0;
    if (!d.moved) {
      if (Math.abs(dy) < 6) return;
      d.moved = true;
      clearTimeout(d.s.__qcT);
      d.s.style.transition = 'none';
    }
    apply(d, d.h0 - dy);
  };
  const settle = (s, to) => {
    s.style.removeProperty('transition');
    // (Read with the transitions back on: the change below goes from where the finger left it.)
    void getComputedStyle(s).maxHeight;
    if (to === 'dismiss') {
      s.style.transform = 'translateY(calc(100% + 26px + max(var(--kb, 0px), env(safe-area-inset-bottom, 0px))))';
    } else {
      s.style.transform = 'none';
      s.style.maxHeight = (to === 'full' ? fullH() : qcH) + 'px';
    }
    clearTimeout(s.__qcT);
    s.__qcT = setTimeout(() => { s.style.removeProperty('max-height'); s.style.removeProperty('transform'); }, still() ? 0 : 640);
    const b = s.querySelector(':scope > .insp');
    if (to === 'compact' && b && b.scrollTop) b.scrollTo({ top: 0, behavior: still() ? 'auto' : 'smooth' });
    // The whole editor gets the room the keyboard took.
    if (to === 'full') { const a = document.activeElement; if (a && a.closest && a.closest('.inspector') && a.blur) a.blur(); }
  };
  const sheetEnd = (e) => {
    if (!sd || e.pointerId !== sd.id) return;
    const d = sd;
    sd = null;
    if (!d.moved) return;
    swallow = performance.now();
    const dy = d.y - d.y0, H = d.h0 - dy;
    const p0 = d.pts[0], p1 = d.pts[d.pts.length - 1];
    const v = p1[0] > p0[0] ? (p1[1] - p0[1]) / (p1[0] - p0[0]) : 0;
    let to;
    if (H < d.ch - 70 || (!d.full && v > 0.55 && dy > 12)) to = 'dismiss';
    else if (d.full) to = v > 0.45 || H < d.fh - 90 ? 'compact' : 'full';
    else to = v < -0.45 || H > d.ch + 90 ? 'full' : 'compact';
    settle(d.s, to);
    send({ t: 'sheet', v: to });
    if (to === 'compact') setTimeout(fit, 520);
  };
  addEventListener('pointerup', (e) => { boxEnd(e); sheetEnd(e); }, true);
  addEventListener('pointercancel', (e) => { boxEnd(e); sheetEnd(e); }, true);
  // (The grabber's own tap opens or folds the sheet: not after a pull.)
  addEventListener('click', (e) => {
    if (performance.now() - swallow < 400 && e.target && e.target.closest && e.target.closest('.inspector.qc')) { e.preventDefault(); e.stopPropagation(); }
    swallow = 0;
  }, true);

  // ---- 4. going: the box and the sheet's content fade out where they were ----
  let lastTop = 0;
  document.addEventListener('scroll', (e) => {
    const t = e.target;
    if (t && t.classList && t.classList.contains('insp') && t.parentElement && t.parentElement.classList.contains('qc')) lastTop = t.scrollTop;
  }, { capture: true, passive: true });
  const ghostBox = (n, days) => {
    if (still()) return;
    const g = n.cloneNode(true);
    g.classList.remove('qc');
    g.classList.add('qc-ghost');
    g.setAttribute('aria-hidden', 'true');
    days.appendChild(g);
    const a = g.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(.97)' }], { duration: 260, easing: 'cubic-bezier(.32, .72, 0, 1)', fill: 'forwards' });
    a.finished.then(() => g.remove(), () => g.remove());
    setTimeout(() => g.remove(), 600);
  };
  const ghostBody = (n, ins) => {
    const g = n.cloneNode(true);
    const a = n.querySelectorAll('input, textarea, select'), b = g.querySelectorAll('input, textarea, select');
    for (let i = 0; i < a.length && i < b.length; i++) try { b[i].value = a[i].value; } catch (_) {}
    g.classList.add('qc-ghost-body');
    g.setAttribute('aria-hidden', 'true');
    g.inert = true;
    ins.appendChild(g);
    g.scrollTop = lastTop;
    const done = () => { g.remove(); mo.disconnect(); };
    const mo = new MutationObserver(() => { if ([...ins.children].some((c) => c !== g)) done(); });
    mo.observe(ins, { childList: true });
    setTimeout(done, still() ? 0 : 700);
  };
  let was = null;
  new MutationObserver((ms) => {
    for (const m of ms) {
      if (m.type !== 'childList') continue;
      for (const n of m.removedNodes) {
        if (n.nodeType !== 1 || !m.target.isConnected) continue;
        if (n.classList.contains('ev') && n.classList.contains('qc') && m.target.classList.contains('tg-days') && !m.target.classList.contains('pf-ghost')) ghostBox(n, m.target);
        else if (n.classList.contains('insp') && !n.classList.contains('qc-ghost-body') && m.target.classList.contains('inspector') && m.target.classList.contains('qc') && !m.target.classList.contains('open') && n.querySelector(':scope > .qc-top')) ghostBody(n, m.target);
      }
    }
    const s = sheetOpen(), b = boxEl();
    const now = s ? [s, s.className, b, s.querySelector(':scope > .insp')] : null;
    if (!now) {
      was = null;
      if (ro) { ro.disconnect(); ro = null; roFor = null; }
      if (roomSc && !document.querySelector('.inspector.qc.open')) roomFree();
      return;
    }
    if (was && now.every((x, i) => x === was[i])) return;
    was = now;
    measure();
    watch();
    fitSoon();
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });


  // ---- 5. a tap on one of the sheet's fields: the keyboard, the page left where it is ----
  // iOS scrolled the whole page to lift a tapped field over the keyboard (349 pt for the title on
  // a Pro Max), so the compact sheet, which Mono itself puts above the keyboard (--kb), went half
  // off the top of the screen. A tap (no drag, no long press) on a field of the sheet that has no
  // focus yet focuses it as the app does, without that scroll (as the setup card's name, Round 35
  // in index.html); its caret goes after what is typed. A tap in a focused field places the caret
  // as usual.
  if (/iP(hone|ad|od)/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)) {
    let tapF = null;
    document.addEventListener('touchstart', (e) => {
      tapF = null;
      const f = e.target && e.target.closest ? e.target.closest('input, textarea') : null;
      if (!f || f === document.activeElement || e.touches.length !== 1 || f.disabled || !f.closest('.inspector.qc.open')) return;
      if (f.tagName === 'INPUT' && /^(button|checkbox|radio|range|color|file|submit|reset|image|hidden)$/.test(f.type)) return;
      tapF = { f, x: e.touches[0].clientX, y: e.touches[0].clientY, t: e.timeStamp };
    }, { passive: true, capture: true });
    document.addEventListener('touchmove', (e) => {
      if (tapF && e.touches[0] && Math.abs(e.touches[0].clientX - tapF.x) + Math.abs(e.touches[0].clientY - tapF.y) > 12) tapF = null;
    }, { passive: true, capture: true });
    document.addEventListener('touchend', (e) => {
      const s = tapF;
      tapF = null;
      if (!s || e.timeStamp - s.t > 600 || !s.f.isConnected) return;
      e.preventDefault();
      s.f.focus({ preventScroll: true });
      if (!s.f.classList.contains('time-field')) try { const n = s.f.value.length; s.f.setSelectionRange(n, n); } catch (_) {}
    }, { passive: false, capture: true });
  }
}
await new Promise(() => {});
