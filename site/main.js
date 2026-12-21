// Mono home page, "Claude Duet". Made from the design canvas by duet_site.py: the page's own code, plus a small boot at the end.
const LOOKS = [];
// A frame that shows Mono in one look after another. `turn` is this page's own way of changing the picture.
class Looks {
  constructor(host, phone, turn) { this.h = host; this.p = phone; this.turn = turn; this.i = 0; this.o = {}; }
  layer(i, o) {
    const e = document.createElement('div'); e.className = 'ly'; const m = new Image(); m.alt = ''; m.draggable = false;
    if (i < LOOKS.length) { m.src = LOOKS[i][this.p ? 3 : 2]; e.append(m); } else { const w = document.createElement('div'), b = document.createElement('b'); w.className = this.p ? 'own p' : 'own'; b.style.backgroundImage = `url("${o.url}")`; m.src = this.p ? '' : ''; w.append(b, document.createElement('u'), document.createElement('u'), m); e.append(w); }
    e.ready = m.decode().catch(() => {}); return e;
  }
  warm(i) { if (i < LOOKS.length - 1) { const a = new Image(); a.src = LOOKS[i + 1][this.p ? 3 : 2]; } }
  seen() { return this.h.getClientRects().length > 0; }
  // Only the frame in use loads pictures: the computer one on a computer, the phone one on a phone.
  sync() { if (!this.seen() || this.top) return; this.top = this.layer(this.i, this.o); this.h.append(this.top); }
  async show(i, o, live) {
    this.i = i; this.o = o; if (!this.seen()) { if (this.top) { this.top.remove(); this.top = null; } return; } const id = this.n = (this.n || 0) + 1, e = this.layer(i, o); await e.ready; if (id !== this.n) return;
    const old = this.top; this.top = e; if (!old || !live) { this.h.append(e); old && old.remove(); return; } this.turn(this.h, old, e, o); this.warm(i);
  }
}
// The same frame for films. The next one is already running when it opens over the old one, so the picture never blinks.
class Films extends Looks {
  constructor(host, phone, turn, list) { super(host, phone, turn); this.list = list; }
  layer(i) {
    const e = document.createElement('div'), f = document.createElement('div'), m = new Image(), v = document.createElement('video'), t = this.list[i], k = this.p ? 3 : 1; e.className = 'ly'; f.className = 'fr'; m.alt = ''; m.draggable = false; m.src = t[k + 1];
    v.muted = v.defaultMuted = v.loop = v.playsInline = true; v.setAttribute('playsinline', ''); v.preload = this.on ? 'auto' : 'metadata'; v.className = 'wait'; v.addEventListener('playing', () => v.classList.remove('wait'), { once: true }); v.src = t[k]; e.v = v; f.append(m, v); e.append(f);

    e.ready = Promise.race([m.decode().catch(() => {}), new Promise((ok) => setTimeout(ok, 1200))]); if (this.on) v.play().catch(() => {}); return e;
  }
  warm() {}
  play(on) { this.on = on; const v = this.top && this.top.v; if (v) on ? v.play().catch(() => {}) : v.pause(); }
}
const NS = 'http://www.w3.org/2000/svg', c01 = (x) => Math.max(0, Math.min(1, x)), io3 = (x) => (x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2), mix = (a, b, t) => a + (b - a) * t;
// One movement through several moments, with no stop at any of them.
const flow = (T, V) => {
  const n = T.length, D = [], M = []; for (let i = 0; i < n - 1; i++) D.push((V[i + 1] - V[i]) / (T[i + 1] - T[i])); M[0] = D[0]; M[n - 1] = D[n - 2]; for (let i = 1; i < n - 1; i++) M[i] = D[i - 1] * D[i] <= 0 ? 0 : 2 * D[i - 1] * D[i] / (D[i - 1] + D[i]);
  return (t) => { if (t <= T[0]) return V[0]; if (t >= T[n - 1]) return V[n - 1]; let i = 0; while (t > T[i + 1]) i++; const h = T[i + 1] - T[i], u = (t - T[i]) / h, a = u * u, b = a * u; return (2 * b - 3 * a + 1) * V[i] + (b - 2 * a + u) * h * M[i] + (3 * a - 2 * b) * V[i + 1] + (b - a) * h * M[i + 1]; };
};
// The visitor's own picture: made smaller here, in the browser, and sent nowhere.
async function ownPhoto(file) { const u = URL.createObjectURL(file), m = new Image(); m.src = u; try { await m.decode(); const k = Math.min(1, 2400 / Math.max(m.naturalWidth, m.naturalHeight)), c = document.createElement('canvas'); c.width = Math.max(1, m.naturalWidth * k); c.height = Math.max(1, m.naturalHeight * k); c.getContext('2d').drawImage(m, 0, 0, c.width, c.height); return URL.createObjectURL(await new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error('empty'))), 'image/jpeg', .88))); } finally { URL.revokeObjectURL(u); } }
const OWN = ['Any picture will do. It stays in this browser.', 'That is your photo in Mono. It has not left this browser.', 'This browser cannot open that file. Try a JPG or a PNG.'];
class Duet {
  constructor() {
    this.state = { v: 0, f: 0, l: 0, o: 0 };
    ['root', 'th', 'stage', 'views', 'viewsm', 'fxm', 'fx', 'op', 'lk', 'lkm', 'seal', 'tip', 'fin', 'pin'].forEach((k) => { this[k + 'Ref'] = (e) => { this[k + 'E'] = e; }; });
    this.VW = [['Week', 'assets/duet/v-week.mp4?v=2', 'assets/duet/v-week.jpg?v=2', 'assets/duet/v-week-ph.mp4?v=2', 'assets/duet/v-week-ph.jpg?v=2', 'Seven days side by side.'], ['Day', 'assets/duet/v-day.mp4?v=2', 'assets/duet/v-day.jpg?v=2', 'assets/duet/v-day-ph.mp4?v=2', 'assets/duet/v-day-ph.jpg?v=2', 'One day, hour by hour.'], ['Month', 'assets/duet/v-month.mp4?v=2', 'assets/duet/v-month.jpg?v=2', 'assets/duet/v-month-ph.mp4?v=2', 'assets/duet/v-month-ph.jpg?v=2', 'The whole month at a glance.'], ['Year', 'assets/duet/v-year.mp4?v=2', 'assets/duet/v-year.jpg?v=2', 'assets/duet/v-year-ph.mp4?v=2', 'assets/duet/v-year-ph.jpg?v=2', 'Twelve months on one screen.']];
    this.FX = [['Black magic', 'assets/duet/fx-magic.mp4?v=2', 'assets/duet/fx-magic.jpg?v=2', 'assets/duet/fx-magic-ph.mp4?v=2', 'assets/duet/fx-magic-ph.jpg?v=2', 'Dark ink curls around the glass.'], ['Snow', 'assets/duet/fx-snow.mp4?v=2', 'assets/duet/fx-snow.jpg?v=2', 'assets/duet/fx-snow-ph.mp4?v=2', 'assets/duet/fx-snow-ph.jpg?v=2', 'Snow falls and piles up on the panels.'], ['Water', 'assets/duet/fx-water.mp4?v=2', 'assets/duet/fx-water.jpg?v=2', 'assets/duet/fx-water-ph.mp4?v=2', 'assets/duet/fx-water-ph.jpg?v=2', 'Drops run down, and light ripples behind.']];
  }
  componentDidMount() {
    performance.mark('mono-start'); const r = this.rootE, q = (s) => [...r.querySelectorAll(s)]; this.calm = matchMedia('(prefers-reduced-motion: reduce)').matches; this.still = false; const live = this.live = !this.calm && !this.still; if (!live) r.classList.add('flat'); if (this.still) r.classList.add('still');
    this.off = []; const on = (e, n, f, o) => { e.addEventListener(n, f, o); this.off.push(() => e.removeEventListener(n, f, o)); };
    this.mos = q('.mo'); this.kids = this.mos.map((m) => [...m.children].filter((e) => !e.matches('.dot'))); this.pls = q('.pl'); this.rises = live ? q('[data-rise]').map((e) => ({ e, c: 0 })) : []; this.soft = live ? q('[data-rise],[data-first],.pc').map((e) => ({ e, b: 14, pc: e.matches('.pc'), first: 'first' in e.dataset })) : []; this.sp = { s: 0, v: 0 }; this.C = []; this.hits = []; this.kn = { m: live ? 0 : 1, mv: 0, fo: live ? 0 : 1, fv: 0, sc: 1, sv: 0, tight: !live }; this.glow = 0;
    this.step = (now) => { this.tk = 0; const dt = this.tt ? Math.min(.04, (now - this.tt) / 1000) : .016; this.tt = now; if (this.frame(dt)) this.tk = requestAnimationFrame(this.step); };
    if (live) { r.classList.add('js'); q('.wd').forEach((h) => { const t = h.textContent.trim().split(/\s+/); h.setAttribute('aria-label', h.textContent); h.textContent = ''; t.forEach((w, i) => { const s = document.createElement('span'), b = document.createElement('span'); s.className = 'w'; s.setAttribute('aria-hidden', 'true'); s.style.setProperty('--i', i); b.textContent = w; s.append(b); h.append(s, i < t.length - 1 ? ' ' : ''); }); }); q('.mo .t').forEach((h) => { h.innerHTML = [...h.textContent].map((c) => `<span>${c}</span>`).join(''); }); }
    this.size = () => { r.style.setProperty('--vh', (this.still ? 900 : Math.max(620, Math.min(1100, innerHeight))) + 'px'); this.thread(); this.thumbs(); if (this.paint) { this.paint.fit(); this.ring(); } };
    this.size(); on(window, 'resize', this.size); this.ro = new ResizeObserver(() => this.thread()); this.ro.observe(r); if (document.fonts) document.fonts.ready.then(() => { this.key = ''; this.size(); });
    q('video').forEach((v) => { v.muted = true; v.defaultMuted = true; });
    // A new look opens as a circle from the button you pressed, the way Mono itself changes its theme. Left alone, it opens from the side where the line is.
    const turn = (h, old, e, o) => { const b = h.getBoundingClientRect(), x = o.x == null ? b.width : Math.max(0, Math.min(b.width, o.x - b.left)), y = Math.max(0, Math.min(b.height, (o.y == null ? (this.tipY || 0) - scrollY : o.y) - b.top)), R = Math.hypot(Math.max(x, b.width - x), Math.max(y, b.height - y)) + 4; h.append(e);
      e.firstElementChild.animate([{ scale: 1.09 }, { scale: 1 }], { duration: 1500, easing: 'cubic-bezier(.16,1,.3,1)' }); old.firstElementChild && old.firstElementChild.animate([{ scale: 1 }, { scale: 1.05 }], { duration: 1150, easing: 'cubic-bezier(.45,0,.12,1)', fill: 'forwards' });
      e.animate([{ clipPath: `circle(0px at ${x}px ${y}px)` }, { clipPath: `circle(${R}px at ${x}px ${y}px)` }], { duration: 1150, easing: 'cubic-bezier(.5,0,.1,1)' }).finished.then(() => { while (h.firstChild !== e && h.contains(e)) h.firstChild.remove(); }).catch(() => {}); };
    this.frames = []; this.films = [new Films(this.fxE, false, turn, this.FX), new Films(this.fxmE, true, turn, this.FX)]; this.vws = [new Films(this.viewsE, false, turn, this.VW), new Films(this.viewsmE, true, turn, this.VW)]; const sync = () => [...this.frames, ...this.films, ...this.vws].forEach((l) => l.sync()); sync(); on(window, 'resize', sync);
    this.paint = this.tape(); this.sys();
    this.mo = new MutationObserver(() => this.thumbs(live)); q('.tabs').forEach((e) => this.mo.observe(e, { subtree: true, attributes: true, attributeFilter: ['aria-pressed'] })); this.hands(on); this.folds(on);
    if (!live) { q('[data-v]').forEach((v) => { v.preload = 'metadata'; if (this.calm) v.controls = true; }); this.mos[0] && this.mos[0].classList.add('on'); q('[data-own]').forEach((e) => e.classList.add('in2')); performance.mark('mono-done'); return; }
    this.vio = new IntersectionObserver((es) => es.forEach((e) => { const t = e.target, f = [...this.films, ...this.vws].find((x) => x.h === t); t.__vis = e.isIntersecting; if (f) f.play(t.__vis); else this.playing(t === this.stageE ? this.pls[this.best || 0].firstElementChild : t); }), { threshold: .15 });
    q('[data-v]').filter((v) => !v.closest('.pl')).concat(this.stageE, this.fxE, this.fxmE, this.viewsE, this.viewsmE).forEach((v) => this.vio.observe(v));
    // while nobody has touched the tabs, the views take turns; the circle opens from the tab that lights up
    this.auto = setInterval(() => { const h = [this.viewsE, this.viewsmE].find((e) => e && e.__vis); if (!h || this.vheld || h.matches(':hover') || document.hidden) return; const i = (this.state.v + 1) % this.VW.length; this.setState({ v: i }); const tb = [...r.querySelectorAll('#views .tab')].filter((x) => x.getClientRects().length)[i], b = tb && tb.getBoundingClientRect(); this.vws.forEach((l) => l.show(i, b ? { x: b.left + b.width / 2, y: b.top + b.height / 2 } : {}, true)); }, 5200);


    this.lio = new IntersectionObserver((es) => es.forEach((e) => { e.target.__vis = e.isIntersecting; if (e.target === this.sealE) this.paint.run(e.isIntersecting); }), { threshold: .12 }); [this.sealE].forEach((e) => this.lio.observe(e));

    this.io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('in2'); this.io.unobserve(e.target); } }), { rootMargin: '0px 0px -12% 0px' }); this.watch = () => q('.wd,.fd,.st,.hl').forEach((e) => { if (!('own' in e.dataset)) this.io.observe(e); });

    on(window, 'scroll', () => this.kick(), { passive: true }); on(r, 'click', (e) => { const a = e.target.closest && e.target.closest('a[href^="#"]'); if (!a || a.closest('.bar') && a.querySelector('[data-logo]') || e.metaKey || e.ctrlKey) return; e.preventDefault(); this.go(a.getAttribute('href').slice(1)); });
    if (scrollY < 40) this.opening(); else { this.watch(); performance.mark('mono-done'); } this.kick();
  }
  componentWillUnmount() { (this.off || []).forEach((f) => f()); clearInterval(this.auto); clearTimeout(this.pt); this.paint && this.paint.run(false); [this.raf, this.tk, this.gr].forEach((x) => cancelAnimationFrame(x)); [this.ro, this.io, this.vio, this.lio, this.mo].forEach((o) => o && o.disconnect()); document.documentElement.style.overflow = ''; }

  // Links inside the page: one calm move that any touch of yours interrupts.
  go(id) {
    const t = document.getElementById(id); if (!t) return; const h = t.querySelector('h2,h3'), y0 = scrollY, max = this.docH - innerHeight, y1 = Math.max(0, Math.min(max, id === 'top' ? 0 : id === 'day' && this.W > 860 ? this.base + this.steps[0] - innerHeight / 2 : this.base + this.topOf(h) - innerHeight * .13)), D = Math.min(1900, 620 + Math.abs(y1 - y0) * .17), t0 = performance.now(); cancelAnimationFrame(this.gr);
    const ev = ['wheel', 'touchstart', 'keydown'], stop = () => { cancelAnimationFrame(this.gr); ev.forEach((n) => removeEventListener(n, stop)); }; ev.forEach((n) => addEventListener(n, stop, { passive: true }));
    const tick = (w) => { const u = c01((w - t0) / D); scrollTo({ top: mix(y0, y1, io3(u)), behavior: 'instant' }); if (u < 1) this.gr = requestAnimationFrame(tick); else { stop(); try { history.replaceState(null, '', id === 'top' ? location.pathname + location.search : '#' + id); } catch (x) {} const f = h && id !== 'top' ? h : null; if (f) { f.tabIndex = -1; f.style.outline = 'none'; f.focus({ preventScroll: true }); } } }; this.gr = requestAnimationFrame(tick);
  }

  // Everything you can press answers the hand: it goes down at once, springs back, and a pen goes round it.
  hands(on) {
    const r = this.rootE;
    r.querySelectorAll('.btn,.tab,.get,summary').forEach((e) => { let t = 0, k = 0; on(e, 'pointerdown', (v) => { if (v.button) return; clearTimeout(k); t = performance.now(); e.classList.add('dn'); if (e.matches('.get')) this.spot(e, v); if (e.matches('.btn') && this.live) { const b = e.getBoundingClientRect(), s = document.createElement('span'), i = document.createElement('i'), R = Math.hypot(b.width, b.height) / 5 + 1; s.className = 'ink'; i.style.left = v.clientX - b.left + 'px'; i.style.top = v.clientY - b.top + 'px'; s.append(i); e.append(s); i.animate([{ transform: 'scale(0)' }, { transform: `scale(${R})` }], { duration: 420, easing: 'cubic-bezier(.2,.8,.3,1)', fill: 'forwards' }); s.animate([{ opacity: 1 }, { opacity: 1, offset: .35 }, { opacity: 0 }], { duration: 900, easing: 'ease-out', fill: 'forwards' }).finished.then(() => s.remove(), () => s.remove()); } });
      ['pointerup', 'pointercancel', 'pointerleave'].forEach((n) => on(e, n, () => { clearTimeout(k); k = setTimeout(() => e.classList.remove('dn'), Math.max(0, 130 - (performance.now() - t))); })); });
    r.querySelectorAll('.get').forEach((e) => { ['pointerenter', 'pointerleave'].forEach((n) => on(e, n, (v) => this.spot(e, v))); });
    if (!this.live) return; let seed = 20;
    r.querySelectorAll('.btn,.nl,.leg a').forEach((e) => {
      const ring = e.matches('.btn'), s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path'), sd = seed++; s.setAttribute('class', 'pen'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('pathLength', 1); p.setAttribute('stroke', ring ? 'url(#rg)' : '#4C9BFF'); s.append(p); e.append(s); let a, size = '', shown = false;
      const shape = () => { const w = e.offsetWidth, h = e.offsetHeight; if (size === w + 'x' + h) return; size = w + 'x' + h; const P = []; if (ring) for (let i = 0; i <= 64; i++) { const u = i / 64, o = (118 + 398 * u) * Math.PI / 180, c = Math.cos(o), z = Math.sin(o), g = 5.5 + 4 * u, f = (x) => Math.sign(x) * Math.pow(Math.abs(x), .42); P.push([w / 2 + (w / 2 + g) * f(c), h / 2 + (h / 2 + g) * f(z)]); } else for (let i = 0; i <= 12; i++) P.push([mix(-3, w + 4, i / 12), h / 2 + 14 - Math.sin(i / 12 * Math.PI) * 1.5]); p.setAttribute('d', this.smooth(this.shake(P, ring ? 1.5 : 1.3, ring ? 44 : 26, 15, sd))); };
      const draw = (w) => { if (w === shown) return; shown = w; shape(); if (a) a.cancel(); p.style.opacity = 1; a = p.animate(w ? [{ strokeDashoffset: 1.02 }, { strokeDashoffset: 0 }] : [{ strokeDashoffset: 0 }, { strokeDashoffset: -1.02 }], { duration: w ? (ring ? 620 : 440) : 380, easing: w ? 'cubic-bezier(.3,.1,.1,1)' : 'cubic-bezier(.5,0,.3,1)', fill: 'forwards' }); if (!w) a.finished.then(() => { p.style.opacity = 0; }, () => {}); };
      e.__pen = draw; on(e, 'pointerenter', () => draw(true)); on(e, 'pointerleave', (v) => (v.pointerType === 'touch' ? setTimeout(() => draw(false), 420) : draw(false))); });
  }
  spot(e, v) { const b = e.getBoundingClientRect(); e.style.setProperty('--x', v.clientX - b.left + 'px'); e.style.setProperty('--y', v.clientY - b.top + 'px'); }
  // The white pill of a switch runs to the chosen word, stretching on the way.
  thumbs(move) {
    this.rootE.querySelectorAll('.tabs').forEach((g) => { const t = g.querySelector('.th'), a = g.querySelector('[aria-pressed=true]'); if (!a) { if (move && t.style.opacity !== '0') t.animate([{ opacity: 1 }, { opacity: 0 }], 300); t.style.opacity = 0; t.__p = null; return; } const n = [a.offsetLeft, a.offsetTop, a.offsetWidth], o = t.__p; if (o && n.join() === o.join()) return; if (!n[2]) return; t.__p = n; const T = (x, y) => `translate(${x}px,${y}px)`; t.style.cssText = `opacity:1;width:${n[2]}px;transform:${T(n[0], n[1])}`;
      if (move && o) { const l = Math.min(o[0], n[0]), w = Math.max(o[0] + o[2], n[0] + n[2]) - l, row = o[1] === n[1]; t.animate([{ transform: T(o[0], o[1]), width: o[2] + 'px', easing: 'cubic-bezier(.4,0,.6,1)' }, { transform: T(row ? mix(l, n[0], .25) : mix(o[0], n[0], .5), row ? n[1] : mix(o[1], n[1], .5)), width: (row ? mix(n[2], w, .62) : mix(o[2], n[2], .5)) + 'px', offset: .3, easing: 'cubic-bezier(.16,1,.3,1)' }, { transform: T(n[0], n[1]), width: n[2] + 'px' }], { duration: 640 }); } });
  }
  // Which system is this? Its card is marked by the pen, and the first button carries its sign.
  sys() {
    const u = navigator.userAgent, r = this.rootE, web = /iPhone|iPad|Android|Linux|CrOS/.test(u) || (/Mac/.test(u) && navigator.maxTouchPoints > 1), i = web ? 2 : /Windows/.test(u) ? 1 : /Mac/.test(u) ? 0 : 2, c = r.querySelectorAll('.get')[i]; c.classList.add('you'); c.querySelector('.rec b').textContent = ['Recommended for your Mac', 'Recommended for your PC', 'Recommended'][i];
    const d = r.querySelector('[data-dl]'), w = r.querySelector('[data-web]'); if (i < 2) d.querySelector('use').setAttribute('href', i ? '#i-windows' : '#i-apple'); else { d.classList.replace('b', 'q'); w.classList.replace('q', 'b'); w.style.order = -1; }
    const s = this.ringE = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path'); s.setAttribute('class', 'ring'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('pathLength', 1); s.append(p); c.parentNode.append(s); this.ring();
  }
  ring() {
    const s = this.ringE, c = this.rootE.querySelector('.get.you'); if (!s || !c) return; const w = c.offsetWidth, h = c.offsetHeight; s.style.cssText = `left:${c.offsetLeft}px;top:${c.offsetTop}px;width:${w}px;height:${h}px`; const P = [], R = 30, g = 7, L = -g, T = -g, X = w + g, Y = h + g, seg = (a, b) => { const n = Math.max(2, Math.round(Math.hypot(b[0] - a[0], b[1] - a[1]) / 26)); for (let i = 0; i < n; i++) P.push([mix(a[0], b[0], i / n), mix(a[1], b[1], i / n)]); }, arc = (x, y, o) => { for (let i = 0; i < 4; i++) { const k = o + i / 4 * Math.PI / 2; P.push([x + R * Math.cos(k), y + R * Math.sin(k)]); } };
    seg([L + 3, T + h * .3], [L, T + R]); arc(L + R, T + R, Math.PI); seg([L + R, T], [X - R, T]); arc(X - R, T + R, -Math.PI / 2); seg([X, T + R], [X, Y - R]); arc(X - R, Y - R, 0); seg([X - R, Y], [L + R, Y]); arc(L + R, Y - R, Math.PI / 2); seg([L, Y - R], [L - 4, T + h * .2]); P.push([L - 4, T + h * .2]); s.firstChild.setAttribute('d', this.smooth(this.shake(P, 2.4, 90, 24, 31)));
  }
  // Your plans travel to the server. On your side of the lock they are words, on the other side letters nobody can read.
  tape() {
    const c = this.sealE, g = c.getContext('2d'), AB = [...'abcdefghijklnopqrstuvxyz23456789'], TXT = [['Job interview 09:30', 'Lunch with Anna 12:30', 'Surprise for Leo', 'Flight to Lisbon 19:15'], ['Doctor 10:40', 'Call Mum', 'Rent is due', 'Dinner with Sam 20:00', 'First day at work'], ['Dentist 13:00', 'Ask for a raise', 'Film night 21:00', 'Pick up the ring', 'Yoga 18:30']], SP = [34, 25, 30]; let R = [], AW = [], W = 0, H = 0, fs = 0, raf = 0, last = 0, T = 0, roll = 0, on = false;
    const any = (w) => { const l = AW.map((a) => [Math.abs(a[1] - w), a[0]]).sort((a, b) => a[0] - b[0]); return l[Math.random() * 6 | 0][1]; };
    const fit = () => { const w = c.clientWidth, h = c.clientHeight; if (!w || (w === W && h === H)) return; W = w; H = h; const d = Math.min(2, devicePixelRatio || 1); c.width = W * d; c.height = H * d; g.setTransform(d, 0, 0, d, 0, 0); fs = H / 4.7; build(); draw(); };
    const build = () => { g.font = `500 ${fs}px Lora, Georgia, serif`; AW = AB.map((a) => [a, g.measureText(a).width]); R = TXT.map((l, k) => { const G = []; let x = 0, n = 0; while (x < W + 420 || n < l.length) { const s = l[n++ % l.length]; let a = 0; [...s].forEach((ch, i) => { const b = g.measureText(s.slice(0, i + 1)).width; G.push({ c: ch, w: b - a, z: any(b - a), x: x + (a + b) / 2 }); a = b; }); x += a + fs * 1.15; } return { G, L: x, o: R[k] ? R[k].o : [.12, .47, .78][k] * x }; }); };
    const draw = () => { if (!W) return; g.clearRect(0, 0, W, H); g.font = `500 ${fs}px Lora, Georgia, serif`; g.textAlign = 'center'; g.textBaseline = 'middle'; const M = W / 2, lx = (y) => M + 3.2 * Math.sin(y * .021 + T * .9) + 2 * Math.sin(y * .047 - T * .6);
      R.forEach((r, k) => { const y = H * (k + .5) / 3, m = lx(y); r.G.forEach((q) => { const x = (q.x + r.o) % r.L - 210; if (x < -60 || x > W + 60) return; const d = x - m, e = Math.max(0, 1 - Math.abs(d) / (fs * .8)); if (d < 0) { if (q.c === ' ') return; g.fillStyle = e > .02 ? `rgb(${250 - 174 * e | 0},${251 - 96 * e | 0},${252 + 3 * e | 0})` : '#FAFBFC'; g.fillText(q.c, x, y); } else { g.fillStyle = e > .02 ? `rgb(${155 - 79 * e | 0},${107 + 48 * e | 0},${242 + 13 * e | 0})` : '#9B6BF2'; g.fillText(q.z, x, y - 7 * e * Math.sin(e * 3.1)); } }); });
      const p = new Path2D(); for (let y = 0; y <= H; y += 8) y ? p.lineTo(lx(y), y) : p.moveTo(lx(0), 0); const a = g.createLinearGradient(0, 0, 0, H); a.addColorStop(0, '#4C9BFF'); a.addColorStop(1, '#9B6BF2'); g.strokeStyle = a; g.lineCap = 'round'; [[26, .07], [12, .16], [3, 1]].forEach(([w, o]) => { g.lineWidth = w; g.globalAlpha = o; g.stroke(p); }); g.globalAlpha = 1; };
    const step = (t) => { raf = 0; if (!on) return; const dt = last ? Math.min(.05, (t - last) / 1000) : 0; last = t; T += dt; R.forEach((r, k) => { r.o = (r.o + SP[k] * (W < 600 ? .72 : 1) * dt) % r.L; }); roll += dt; if (roll > .08) { roll = 0; R.forEach((r) => { for (let i = 0; i < 4; i++) { const q = r.G[Math.random() * r.G.length | 0]; q.z = any(q.w); } }); } draw(); raf = requestAnimationFrame(step); };
    const ready = () => { W = 0; fit(); }; if (document.fonts) document.fonts.load('500 40px Lora').then(ready, ready); fit();
    return { fit, run: (v) => { on = v; last = 0; if (v && !raf) raf = requestAnimationFrame(step); } };
  }
  // Questions open and close with a real movement, and one gives way to the other.
  folds(on) {
    const all = [...this.rootE.querySelectorAll('details')], E = { duration: 620, easing: 'cubic-bezier(.3,1,.3,1)' };
    const set = (d, open) => { if (d.classList.contains('up') === open) return; const s = d.firstElementChild, p = d.lastElementChild; d.classList.toggle('up', open); if (!this.live) { d.open = open; return; } const h0 = d.offsetHeight; if (d.__a) d.__a.cancel(); d.open = true; const h1 = open ? d.offsetHeight : s.offsetHeight; d.style.overflow = 'hidden'; p.animate(open ? [{ opacity: 0, transform: 'translateY(-14px)' }, { opacity: 1, transform: 'none' }] : [{ opacity: 1 }, { opacity: 0 }], { duration: open ? 560 : 260, easing: 'ease-out', fill: open ? 'none' : 'forwards' });
      const a = d.__a = d.animate([{ height: h0 + 'px' }, { height: h1 + 'px' }], E); a.onfinish = () => { d.style.overflow = ''; d.open = open; p.getAnimations().forEach((x) => x.cancel()); d.__a = null; }; };
    all.forEach((d) => on(d.firstElementChild, 'click', (e) => { e.preventDefault(); const w = !d.classList.contains('up'); all.forEach((x) => set(x, x === d && w)); }));
  }
  look(i, o) { this.setState({ l: i }); this.frames.forEach((l) => l.show(i, o, !this.calm && !this.still)); }
  async own(e) { const f = e.target.files && e.target.files[0]; e.target.value = ''; if (!f) return; this.held = true; try { const url = await ownPhoto(f); this.setState({ o: 1 }); this.look(LOOKS.length, { url }); } catch (x) { this.setState({ o: 2 }); } }
  playing(v) { const pl = v.closest('.pl'); if (pl ? this.stageE.__vis && pl.classList.contains('on') : v.__vis) v.play().catch(() => {}); else v.pause(); }
  // Moments of the day follow each other like leaves: the next one comes over the last, its picture moving a little slower.
  page(i) {
    const was = this.best, L = this.pls; if (i === was) return; this.best = i; this.mos.forEach((m, k) => m.classList.toggle('on', k === i)); const b = L[i], v = b.firstElementChild; if (was == null) { L.forEach((x) => x.classList.toggle('on', x === b)); return; }
    const a = L[was], d = i > was ? 1 : -1, o = { duration: 1050, easing: 'cubic-bezier(.2,.9,.2,1)' }; L.forEach((x) => { x.getAnimations({ subtree: true }).forEach((n) => n.cancel()); x.classList.toggle('on', x === b); x.classList.toggle('was', x === a); x.style.zIndex = x === b ? 2 : x === a ? 1 : 0; }); v.currentTime = 0; [a, b].forEach((x) => this.playing(x.firstElementChild));
    b.animate([{ transform: `translateY(${100 * d}%)` }, { transform: 'none' }], o); v.animate([{ transform: `translateY(${-80 * d}%)` }, { transform: 'none' }], o); a.firstElementChild.animate([{ transform: 'none', opacity: 1 }, { transform: `translateY(${-12 * d}%)`, opacity: .4 }], o).finished.then(() => a.classList.remove('was'), () => {});
    this.mos[i].querySelectorAll('.t>span').forEach((c, k) => c.animate([{ opacity: 0, transform: `translateY(${.7 * d}em)` }, { opacity: 1, transform: 'none' }], { duration: 620, delay: k * 45, easing: 'cubic-bezier(.19,1,.22,1)', fill: 'backwards' }));
  }
  // Another place in the same film: the old frame stays on top until the new one is there, then melts.
  jump(v, t) { if (this.live && v.readyState > 1) { const c = document.createElement('canvas'); c.width = v.videoWidth; c.height = v.videoHeight; c.getContext('2d').drawImage(v, 0, 0); c.className = 'snap'; v.after(c); let k = 0; const go = () => { v.removeEventListener('seeked', go); clearTimeout(k); c.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 460, easing: 'ease-in-out' }).finished.then(() => c.remove(), () => c.remove()); }; v.addEventListener('seeked', go); k = setTimeout(go, 900); } v.currentTime = t; }

  // One line through the page, drawn the way a hand would: it wanders, its loops differ, it never runs dead straight.
  noise(x, s) { const h = (n) => { const v = Math.sin(n * 127.1 + s * 311.7) * 43758.5453; return (v - Math.floor(v)) * 2 - 1; }, i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f); return h(i) * (1 - u) + h(i + 1) * u; }
  shake(P, amp, long, short, seed) { let l = 0; return P.map((p, i) => { const a = P[Math.max(0, i - 1)], b = P[Math.min(P.length - 1, i + 1)], dx = b[0] - a[0], dy = b[1] - a[1], k = Math.hypot(dx, dy) || 1; if (i) l += Math.hypot(p[0] - P[i - 1][0], p[1] - P[i - 1][1]); const w = amp * (p[2] ?? 1) * (this.noise(l / long, seed) + .34 * this.noise(l / short, seed + 7)); return [p[0] - dy / k * w, p[1] + dx / k * w]; }); }
  smooth(P) { const f = (v) => v.toFixed(1); let d = `M${f(P[0][0])} ${f(P[0][1])}`; for (let i = 0; i < P.length - 1; i++) { const a = P[i - 1] || P[i], b = P[i], c = P[i + 1], e = P[i + 2] || c; d += `C${f(b[0] + (c[0] - a[0]) / 6)} ${f(b[1] + (c[1] - a[1]) / 6)} ${f(c[0] - (e[0] - b[0]) / 6)} ${f(c[1] - (e[1] - b[1]) / 6)} ${f(c[0])} ${f(c[1])}`; } return d; }
  topOf(e) { let y = 0; for (; e && e !== this.rootE; e = e.offsetParent) y += e.offsetTop; return y; }
  measure() {
    this.docH = document.documentElement.scrollHeight; this.base = this.rootE.getBoundingClientRect().top + scrollY; this.W = this.rootE.clientWidth; this.finY = this.topOf(this.finE); this.dayY = this.topOf(this.stageE.parentNode.parentNode); this.steps = this.mos.map((m) => this.topOf(m) + m.offsetHeight / 2);
    this.rises.forEach((o) => { o.on = o.e.getClientRects().length > 0; o.y = this.topOf(o.e); }); this.soft.forEach((o) => { o.on = o.e.getClientRects().length > 0; if (!o.on) return; o.h = o.e.offsetHeight; if (o.pc) { const s = o.e.parentNode, d = s.parentNode; o.T = this.topOf(d); o.B = o.T + d.offsetHeight; o.sh = s.offsetHeight; } else o.y = this.topOf(o.e); }); if (this.W <= 860) this.kids.forEach((k) => k.forEach((e) => { e.style.opacity = ''; }));
  }
  bend(out, a, c1, c2, z, w0, w1, G) { const n = Math.max(4, Math.round((Math.hypot(c1[0] - a[0], c1[1] - a[1]) + Math.hypot(c2[0] - c1[0], c2[1] - c1[1]) + Math.hypot(z[0] - c2[0], z[1] - c2[1])) / G)); for (let i = 1; i <= n; i++) { const t = i / n, u = 1 - t, q = (k) => u * u * u * a[k] + 3 * u * u * t * c1[k] + 3 * u * t * t * c2[k] + t * t * t * z[k]; out.push([q(0), q(1), Math.min(1, w0 + t * 4, w1 + u * 4)]); } }
  part(P, i0, i1) { const f = (v) => v.toFixed(1); let d = `M${f(P[i0][0])} ${f(P[i0][1])}`; for (let i = i0; i < i1; i++) { const a = P[i - 1] || P[i], b = P[i], c = P[i + 1], e = P[i + 2] || c; d += `C${f(b[0] + (c[0] - a[0]) / 6)} ${f(b[1] + (c[1] - a[1]) / 6)} ${f(c[0] - (e[0] - b[0]) / 6)} ${f(c[1] - (e[1] - b[1]) / 6)} ${f(c[0])} ${f(c[1])}`; } return d; }
  thread() {
    const r = this.rootE, s = this.thE; if (!r || !s) return; this.measure(); const b = r.getBoundingClientRect(), H = this.finY, W = b.width; s.style.height = H + 'px'; const phone = W <= 860;
    const pts = [...r.querySelectorAll('[data-th]')].filter((e) => e.getClientRects().length).map((e) => { const q = e.getBoundingClientRect(); return { x: q.left - b.left + q.width / 2, y: q.top - b.top + q.height / 2 - (this.still && e.dataset.th === 'loop' && e.closest('#views') ? 44 : 0), k: e.dataset.th, sk: 'sk' in e.dataset }; }); if (pts.length < 3) return; const key = W + ':' + innerHeight + ':' + this.docH + pts.map((p) => Math.round(p.x) + ',' + Math.round(p.y)).join(' '); if (key === this.key) return; this.key = key;
    const P = [], rails = [], end = pts.length - 1 - pts.filter((p) => p.sk).length, U = phone ? .42 : 1, G = phone ? 14 : 22, put = (x, y, w = 1) => P.push([x, y, w]), last = () => P[P.length - 1], bez = (a, c1, c2, z, w0 = 1, w1 = 1) => this.bend(P, a, c1, c2, z, w0, w1, G);
    // a loop as a hand makes it: egg-shaped, leaning, and it never closes where it began
    const loop = (R, lean, flat, drift, side) => { const [x, y] = last(), n = Math.max(12, Math.round(R * 5.5 / G * 1.6)); for (let i = 1; i <= n; i++) { const o = i / n * Math.PI * 2, e = 1 + .2 * Math.sin(o * .5 + .6) - .12, X = (Math.cos(o) - 1) * R * e * side, Y = Math.sin(o) * R * flat * e, c = Math.cos(lean), z = Math.sin(lean); put(x + X * c - Y * z, y + X * z + Y * c + drift * i / n, .35); } };
    const clampX = (x) => Math.max(phone ? 7 : 14, Math.min(W - (phone ? 7 : 14), x)); let nr = 0;
    const way = (q, i) => { const x = q.k === 'start' && !phone ? -20 : clampX(q.x), y = q.y; if (!P.length) { put(x, y, .4); return; } const [px, py] = last(), dy = y - py;
      if (q.k === 'run') { const w = x - px; bez([px, py], [px + w * .10, py - 26], [px + w * .17, py + 16], [px + w * .27, py + 12]); bez(last(), [px + w * .37, py + 8], [px + w * .40, y - 10], [px + w * .52, y - 2]); bez(last(), [px + w * .66, y + 8], [px + w * .84, y + 26], [x, y]); return; }
      if (q.k === 'peak') { bez([px, py], [px + (x - px) * .62, py - 22], [x - 46, y + 120], [x - 12, y + 16], 1, .5); bez(last(), [x + 12, y - 44], [x + 40, y - 6], [x + 10, y + 64], .5, .6); loop(17, .5, .9, 30, 1); return; }
      if (q.k === 'rail' && nr) { const A = (phone ? [-10, 17, -11, 15] : [-52, 30, -38, 34])[(nr - 1) % 4], m = py + dy * [.52, .46, .58, .5][(nr - 1) % 4]; bez([px, py], [px + A * .2, py + dy * .2], [px + A * 1.15, m - dy * .2], [px + A, m], .1, 1);
        if (nr === 2) loop(phone ? 7 : 30, -.35, .72, phone ? 10 : 36, 1); if (nr === 4) { loop(phone ? 6 : 16, .3, .9, phone ? 8 : 30, 1); } const [cx, cy] = last(); bez([cx, cy], [cx + A * .3, cy + (y - cy) * .35], [x - A * .3, cy + (y - cy) * .72], [x, y], 1, .1); nr++; return; }
      // a long way down the margin is never a ruler line: it leans out, comes back and sometimes curls
      if (!q.k && Math.abs(x - px) < 60 && dy > 380) { const n = Math.max(2, Math.round(dy / (phone ? 210 : 330))), out = x > W / 2 ? 1 : -1, room = phone ? 5 : Math.max(16, Math.min(46, (out > 0 ? W - x : x) - 16)), lean = phone ? 4 : 10; for (let k = 1; k <= n; k++) { const [a, c] = last(), o = k === n ? 0 : [1, -.55, .7, -.8, .45][(k + i) % 5] * room * out, z = k === n ? y : py + dy * (k + [.12, -.16, .08][(k + i) % 3]) / n, tx = x + o; bez([a, c], [a + (tx - a) * .05 + out * lean, c + (z - c) * .36], [tx - out * lean * 1.3, z - (z - c) * .34], [tx, z], 1, k === n && i === end ? 0 : 1); if (!phone && k < n && (k + i) % 2 === 0) loop([19, 27, 14][k % 3], [.35, -.3, .6][(k + i) % 3], .8, 30, -out); } return; }
      if (q.k === 'rail' && !nr && !phone && px - x > 300) { const w = x - px, h = Math.min(y - (this.still ? 106 : 74), py + dy * .5), R = Math.min(64, (y - h) * .7); bez([px, py], [px - 10, h + 4], [px + w * .12, h + 8], [px + w * .34, h + 2]); bez(last(), [px + w * .58, h - 8], [x + R * 2.6, h + 8], [x + R, h + 4]); bez(last(), [x + R * .35, h + 3], [x, h + R * .4], [x, y], 1, .1); nr++; return; }
      if (q.k === 'loop' && !phone && nr > 1 && x - px > 300) { bez([px, py], [px - 34, py + dy * .42], [px + 22, py + dy * .60], [px + 6, py + dy * .68], .1, 1); const [a, c] = last(); bez([a, c], [a - 14, c + dy * .16], [a + (x - a) * .34, y + dy * .10], [a + (x - a) * .52, y - dy * .04]); bez(last(), [a + (x - a) * .72, y - dy * .20], [x - 30, y - dy * .16], [x, y]); nr = -99; }
      else if (!q.k && Math.abs(x - px) > 300 && dy < 320) { const w = x - px, g = Math.sign(w), R = phone ? 34 : W < 1280 ? 42 : 84, h = y - (phone ? 16 : 30); bez([px, py], [px - 2, h - dy * .05], [px + w * .05, h + 6], [px + w * .3, h - 4], .8, 1); bez(last(), [px + w * .55, h - 14], [x - g * R * 2.4, h + 8], [x - g * R, h + 6]); bez(last(), [x - g * R * .4, h + 5], [x, h + R * .4], [x, h + R * 1.35], 1, .8); }
      else { if (q.k === 'rail') nr++; const far = Math.abs(x - px) > 60, e = far ? [.34, .62, .44, .56, .3][i % 5] : .5; bez([px, py], [px + (far ? 0 : 16 * U), py + dy * (1 - e) * .8], [x - (far || i === end ? 0 : 16 * U), y - dy * e], [x, y], q.k === 'rail' ? 1 : .8, i === end ? 0 : q.k === 'rail' ? .1 : .8); }
      if (q.k === 'loop') { if (i % 2) { loop(phone ? 26 : 84, -.28, .7, phone ? 18 : 46, 1); const [a, c] = last(); bez([a, c], [a + 14 * U, c + 30 * U], [a + 20 * U, c + 50 * U], [a + 8 * U, c + 84 * U]); loop(phone ? 9 : 27, .4, .86, phone ? 12 : 34, 1); } else loop(phone ? 18 : 52, .32, .74, phone ? 14 : 40, 1); } };
    let sk = 0; pts.forEach((q, i) => { if (q.sk) sk++; way(q, i - sk); if (q.k === 'rail') rails.push(P.length - 1); });
    const q = this.Q = this.shake(P, phone ? 3.8 : 8.5, phone ? 96 : 168, phone ? 34 : 52, 3), q2 = this.shake(q, phone ? .7 : 1.25, phone ? 60 : 88, 30, 11), U1 = this.U = [0]; for (let i = 1; i < q.length; i++) U1.push(U1[i - 1] + Math.hypot(q[i][0] - q[i - 1][0], q[i][1] - q[i - 1][1])); this.L = U1[U1.length - 1];
    // drawn in short lengths, so the browser only ever repaints the one the pen is on
    const g = s.querySelector('[data-ch]'), N = 44, n = Math.ceil((q.length - 1) / N); while (this.C.length > n) this.C.pop().p.forEach((x) => x.remove()); while (this.C.length < n) { const p = [0, 1].map(() => g.appendChild(document.createElementNS(NS, 'path'))); this.C.push({ p, d: ['', ''] }); }
    this.C.forEach((c, k) => { const i0 = k * N, i1 = Math.min(q.length - 1, i0 + N); c.a = U1[i0]; c.b = U1[i1]; c.st = -1; [q, q2].forEach((Z, j) => { const d = this.part(Z, i0, i1); if (d !== c.d[j]) { c.d[j] = d; c.p[j].setAttribute('d', d); c.p[j].setAttribute('pathLength', (c.b - c.a).toFixed(1)); } }); });
    // how far the pen should be for each place on the page; the runs across the page are spread out so it never darts
    const Z = 16, T = []; let top = 0, i = 0; for (let y = 0; y <= H + Z; y += Z) { while (i < q.length && q[i][1] <= y) i++; top = Math.max(top, U1[Math.max(0, i - 1)]); T.push(top); } const blur = (A, R) => { const S = [0]; A.forEach((v) => S.push(S[S.length - 1] + v)); return A.map((_, k) => { const R1 = Math.min(R, k, A.length - 1 - k); return (S[k + R1 + 1] - S[k - R1]) / (2 * R1 + 1); }); }, M = blur(blur(T, phone ? 6 : 11), phone ? 6 : 11); this.at = (y) => { const k = Math.max(0, Math.min(M.length - 1.001, y / Z)), j = Math.floor(k); return mix(M[j], M[j + 1], k - j); };
    this.hits = rails.map((k, j) => ({ l: U1[k], m: this.mos[j], on: this.hits[j] ? this.hits[j].on : false })); this.tie();
    if (this.live) { this.sp.s = Math.min(this.sp.s, this.L + this.kn.L); this.ink(this.sp.s); this.kick(); } else { this.ink(1e9); this.wind(1, 1); }
  }
  ink(s) {
    this.C.forEach((c) => { const st = s <= c.a ? 0 : s >= c.b ? 2 : 1; if (st !== c.st) { c.st = st; c.p.forEach((x) => { x.style.display = st ? '' : 'none'; if (st === 2) x.style.strokeDasharray = 'none'; }); } if (st === 1) { const v = `${(s - c.a).toFixed(1)} ${(c.b - c.a + 60).toFixed(0)}`; c.p.forEach((x) => { x.style.strokeDasharray = v; }); } });
    const U = this.U, Q = this.Q; let a = 0, b = U.length - 1; while (b - a > 1) { const m = (a + b) >> 1; if (U[m] <= s) a = m; else b = m; } const k = c01((s - U[a]) / (U[b] - U[a] || 1)), x = mix(Q[a][0], Q[b][0], k), y = mix(Q[a][1], Q[b][1], k); this.tipY = y + this.base; if (this.live) this.tipE.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`;
  }
  kick() { if (this.live && !this.tk) { this.tt = 0; this.tk = requestAnimationFrame(this.step); } }
  // One clock for everything that follows the scroll. It stops when nothing is left to move.
  frame(dt) {
    if (!this.at) return false; const y = scrollY - this.base, vh = innerHeight, near = (a, b, t) => b + (a - b) * Math.exp(-dt / t), read = y + vh * .62, max = this.docH - vh - this.base; let busy = false, to = 0;
    if (!this.hold) to = read <= this.finY ? this.at(read) : this.L + this.kn.L * c01((read - this.finY) / Math.max(1, max + vh * .56 - this.finY));
    const s = this.sp, w = 7.4; s.v += ((to - s.s) * w * w - 2 * w * s.v) * dt; s.s = Math.max(0, s.s + s.v * dt); if (Math.abs(to - s.s) < .4 && Math.abs(s.v) < 5) { s.s = to; s.v = 0; } else busy = true;
    if (s.s !== this.was) { this.was = s.s; this.ink(s.s); this.hits.forEach((h) => { const on = s.s >= h.l - 2; if (on !== h.on) { h.on = on; h.m && h.m.classList.toggle('hit', on); } }); }
    const g = c01(Math.abs(s.v) / 160), gl = near(this.glow, g, g > this.glow ? .08 : .45); this.glow = gl < .004 && !g ? 0 : gl; if (this.glow) busy = true; this.tipE.style.opacity = s.s > this.L || s.s < 2 ? 0 : this.glow.toFixed(3);
    for (const o of this.rises) { if (!o.on) continue; const p = c01((y + vh - o.y) / (vh * .72)), n = near(o.c, p, .1); o.c = Math.abs(n - p) < .0006 ? p : n; if (o.c !== p) busy = true; if (o.c !== o.d) { o.d = o.c; const e = 1 - Math.pow(1 - o.c, 3); o.e.style.transform = o.c >= 1 ? 'none' : `translate3d(0,${((1 - e) * vh * .11).toFixed(2)}px,0) scale(${(.91 + .09 * e).toFixed(4)})`; } }
    // A picture is sharp while most of it is on the screen; coming in from below or leaving at the top, it is out of focus.
    const V = this.veil ? 1 - io3(c01((performance.now() - this.veil) / 2400)) : 0; if (V) busy = true; else this.veil = 0;
    for (const o of this.soft) { if (!o.on) continue; let t = o.y - y; if (o.pc) { t = o.T - y; if (t < 0) t = Math.min(0, o.B - o.sh - y); t += (o.sh - o.h) / 2; } const seen = Math.min(vh, t + o.h) - Math.max(0, t); let to = 14; if (seen > 0) { const x = c01((.74 - seen / Math.min(o.h, vh * .92)) / .56); to = 14 * x * x * (3 - 2 * x); if (o.first && V) to = Math.max(to, 22 * V); } const n = seen > 0 ? near(o.b, to, .13) : to; o.b = Math.abs(n - to) < .08 ? to : n; if (o.b !== to) busy = true; const k = Math.round(o.b * 4) / 4; if (k !== o.q) { o.q = k; o.e.style.filter = k ? `blur(${k}px)` : ''; } }
    const mid = y + vh / 2; let best = 0, bd = 1e9; this.steps.forEach((c, i) => { const z = Math.abs(c - mid); if (z < bd) { bd = z; best = i; } }); this.page(best);
    if (this.W > 860 && y + vh > this.dayY - vh && y < this.finY) this.kids.forEach((k, i) => { const z = c01((Math.abs(this.steps[i] - mid) / (vh * .78) - .22) / .5), p = 1 - .86 * z * z * (3 - 2 * z), o = k.o == null ? p : near(k.o, p, .1), v = Math.abs(o - p) < .004 ? p : o; if (v !== p) busy = true; if (v !== k.o) { k.o = v; k.forEach((e) => { e.style.opacity = v.toFixed(3); }); } });
    const K = this.kn, f = c01((s.s - this.L) / K.L), tight = f >= K.fe; if (tight !== K.tight) { K.tight = tight; if (tight) K.sv = -3.2; this.pinE.querySelectorAll('[data-own]').forEach((e) => e.classList.toggle('in2', tight)); }
    const t = tight ? 1 : 0; K.mv += ((t - K.m) * 56 - 13.5 * K.mv) * dt; K.m += K.mv * dt; K.fv += ((t - K.fo) * 150 - 13 * K.fv) * dt; K.fo += K.fv * dt; K.sv += ((1 - K.sc) * 210 - 13 * K.sv) * dt; K.sc += K.sv * dt;
    const rest = Math.abs(t - K.m) + Math.abs(K.mv) + Math.abs(t - K.fo) + Math.abs(K.fv) + Math.abs(1 - K.sc) + Math.abs(K.sv); if (rest < .012) { K.m = K.fo = t; K.mv = K.fv = K.sv = 0; K.sc = 1; } else busy = true; if (f > 0 || K.f) this.wind(f, K.m);
    return busy;
  }

  // The end of the line: it winds round the mark like thread round a spool, behind it and in front of it, then pulls tight and underlines the last words.
  leaf(sh, fl, f) { const z = (v) => 912 + (v - 912) * f; sh.setAttribute('d', `M112 112H912V${z(456)}L${z(456)} 912H112Z`); fl.setAttribute('d', `M912 ${z(456)}Q${z(720.5)} ${z(450)} ${z(531)} ${z(531)}Q${z(450)} ${z(720.5)} ${z(456)} 912Z`); }
  tie() {
    const p = this.pinE, q = (s) => p.querySelector(s), w = p.clientWidth, h = p.clientHeight, K = this.kn, S = K.S = Math.round(Math.max(128, Math.min(250, h * .28, w * .42))), cx = K.cx = w / 2, cy = K.cy = h * (this.still ? .36 : .385), mk = K.mk = q('.mk'), bye = q('.bye'), gl = K.gl = q('.gl'), top = cy + S / 2 + Math.max(46, Math.min(84, h * .085));
    mk.style.cssText = `width:${S}px;height:${S}px;margin-left:${-S / 2}px;top:${cy - S / 2}px`; const gr = this.still ? Math.min(S * 2, cy) : S * 2; gl.style.cssText = `width:${gr * 2}px;height:${gr * 2}px;margin-left:${-gr}px;top:${cy - gr}px;opacity:${this.live ? K.m : 1}`; bye.style.top = top + 'px'; K.sh = mk.querySelector('[data-s]'); K.fl = mk.querySelector('[data-f]'); K.svg = [...p.querySelectorAll('.kn')].map((s) => [s.querySelector('path'), s.querySelector('circle')]); const g = q('#kng'); g.setAttribute('x1', cx - S * 1.3); g.setAttribute('x2', cx + S * 1.3);
    K.xe = this.Q[this.Q.length - 1][0]; K.tw = bye.offsetWidth; K.th = bye.offsetHeight; K.ty = top + bye.offsetHeight + 11; K.sh0 = null; const z = this.knot(0), t = z.U[z.U.length - 1]; K.L = t; K.fa = z.U[z.i1] / t; K.fe = z.U[z.i2] / t; K.last = '';
  }
  knot(m) {
    const { S, cx, cy, xe, tw, ty, th } = this.kn, T = 3, N = 46, G = S < 180 ? 13 : 20, O = [], P = [[xe, 0, 0]], F = [0];
    for (let i = 0; i <= T * N; i++) { const o = i / N * Math.PI * 2, u = i / (T * N), c = Math.cos(o), s = Math.sin(o), rx = S * .5 + 17 + 8 * this.noise(u * 7, 4), x0 = cx - rx * c, y0 = cy + S * (-.27 + .56 * u) + S * .13 * s - (x0 - cx) * (.10 + .05 * this.noise(u * 4, 9)), q = S / 250, a = S / 2 + (14 + 8.5 * u * T + 6.5 * this.noise(u * 11, 2)) * Math.max(.75, q), R = a / Math.pow(Math.pow(Math.abs(c), 6) + Math.pow(Math.abs(s), 6), 1 / 6), x1 = cx - R * c + 6 * q * this.noise(u * 4.3, 14), y1 = cy + R * s + 7 * q * this.noise(u * 3.7, 21); O.push([mix(x0, x1, m), mix(y0, y1, m), s]); }
    const a = O[0], dx = a[0] - xe, mid = [xe + dx * .46, cy + S * .5]; if (dx < S * 1.3) this.bend(P, P[0], [xe - 1, a[1] * .62], [a[0] - 3, a[1] * .46], [a[0], a[1]], 0, 0, G); else { this.bend(P, P[0], [xe - 4, cy * .62], [mid[0] - dx * .26, mid[1] + S * .2], mid, 0, 1, G); this.bend(P, mid, [mid[0] + dx * .24, mid[1] - S * .18], [a[0] - 5, a[1] - S * .8], [a[0], a[1]], 1, 0, G); } const i1 = P.length - 1; while (F.length < P.length) F.push(0);
    O.slice(1).forEach((p) => { P.push([p[0], p[1], .15 + .4 * m]); F.push(p[2] > 0 ? 1 : 0); }); const i2 = P.length - 1, e = P[i2], x0 = cx - tw / 2 + 2, x1 = cx + tw / 2 - 4; const ox = Math.min(e[0] - 8, x0 - Math.max(16, S * .1)), oy = ty - th * .62; this.bend(P, e, [e[0] - 3, e[1] + (oy - e[1]) * .45], [ox, e[1] + (oy - e[1]) * .5], [ox, oy], .1, .3, G); this.bend(P, [ox, oy], [ox, ty - th * .1], [ox + (x0 - ox) * .25, ty + 4], [x0 + 4, ty], .3, .5, 9); this.bend(P, [x0 + 4, ty], [x0 + tw * .3, ty - 8], [x0 + tw * .72, ty + 8], [x1 + S * .16, ty - S * .05], .6, .2, G); while (F.length < P.length) F.push(1);
    const Q = this.shake(P, S < 180 ? 2.6 : 4, 120, 38, 6), U = [0]; for (let i = 1; i < Q.length; i++) U.push(U[i - 1] + Math.hypot(Q[i][0] - Q[i - 1][0], Q[i][1] - Q[i - 1][1])); return { Q, U, F, i1, i2, T };
  }
  wind(f, m) {
    const K = this.kn, key = f.toFixed(4) + m.toFixed(4) + K.fo.toFixed(4) + K.sc.toFixed(4); if (key === K.last) return; K.last = key; K.f = f; const z = this.knot(m), { Q, U, F, i1, i2 } = z, n = U.length - 1, l = f < K.fa ? f / K.fa * U[i1] : f < K.fe ? mix(U[i1], U[i2], (f - K.fa) / (K.fe - K.fa)) : mix(U[i2], U[n], (f - K.fe) / (1 - K.fe || 1)); let i = 0; while (i < n - 1 && U[i + 1] < l) i++; const k = c01((l - U[i]) / (U[i + 1] - U[i] || 1)), tip = [mix(Q[i][0], Q[i + 1][0], k), mix(Q[i][1], Q[i + 1][1], k)], P = Q.slice(0, i + 1).concat([tip]), d = ['', '']; let a = 0;
    for (let j = 1; j < P.length; j++) if (j === P.length - 1 || F[j + 1] !== F[j]) { d[F[j]] += this.part(P, a, j); a = j; } if (f <= 0) d[0] = ''; const run = this.live && f > 0 && f < 1 ? this.glow : 0; K.svg.forEach(([p, c], j) => { p.setAttribute('d', d[j]); c.setAttribute('r', F[i + 1] === j ? (4 * run).toFixed(2) : 0); c.setAttribute('cx', tip[0]); c.setAttribute('cy', tip[1]); });
    const o = c01((i - i1 + k) / (i2 - i1)) * z.T * Math.PI * 2, pull = (1 - m) * Math.min(1, o) * (o ? 1 : 0); K.mk.style.transform = `translate(${(-5 * Math.cos(o) * pull).toFixed(2)}px,${(3 * Math.sin(o) * pull).toFixed(2)}px) rotate(${(-3.2 * Math.sin(o + .6) * pull).toFixed(2)}deg) scale(${K.sc.toFixed(4)})`; K.gl.style.opacity = c01(m * .9 + .1 * f).toFixed(3); this.leaf(K.sh, K.fl, Math.max(0, K.fo));
  }

  // The opening: the line comes in, draws the mark in one stroke, the sheet fills with colour and its corner folds, then it settles in the header.
  // The opening: the line comes in, draws the mark in one stroke and leaves; the sheet rolls down inside it, its corner folds, and it settles in the header.
  opening() {
    const r = this.rootE, o = this.opE, q = (s) => o.querySelector(s), W = document.documentElement.clientWidth, H = innerHeight; if (!o) return; cancelAnimationFrame(this.raf); cancelAnimationFrame(this.gr); scrollTo(0, 0); this.hold = true; this.sp.s = this.sp.v = 0; r.classList.remove('land'); r.classList.add('opn'); r.querySelectorAll('.hero .in2').forEach((e) => e.classList.remove('in2')); document.documentElement.style.overflow = 'hidden'; this.kick();
    const S = Math.min(W * .5, H * .4, 340), X = (W - S) / 2, Y = (H - S) / 2 - H * .02, k = S / 800, P = (x, y) => `${(X + (x - 112) * k).toFixed(1)} ${(Y + (y - 112) * k).toFixed(1)}`, A = (x, y) => `A${118 * k} ${118 * k} 0 0 1 ${P(x, y)}`, hy = Y + 204 * k, lx = X - Math.min(W * .17, 230), lr = Math.min(62, W * .07);
    const line = q('[data-l]'), mark = q('[data-mark]'), sh = q('[data-s]'), fl = q('[data-f]'), hc = q('[data-hc]'), au = q('[data-a]'), wp = q('[data-w]'), bg = q('[data-bg]'), g = o.querySelector('#opg');
    const pre = `M${-W * .04} ${hy + H * .13}C${W * .04} ${hy - H * .03} ${lx - lr * 3.2} ${hy + H * .2} ${lx - lr * 1.4} ${hy + lr * .9}C${lx - lr * .5} ${hy - lr * .2} ${lx + lr * .3} ${hy - lr * 2.6} ${lx + lr * .8} ${hy - lr * 2.5}C${lx + lr * 1.35} ${hy - lr * 2.4} ${lx + lr * .15} ${hy - lr * .1} ${lx - lr * .35} ${hy + lr * .4}C${lx - lr * .62} ${hy + lr * .68} ${lx - lr * .1} ${hy + lr * .42} ${lx + lr * .5} ${hy + lr * .12}`;
    const box = `S${X - 30} ${hy} ${P(112, 316)}L${P(912, 316)}V${(Y + 344 * k).toFixed(1)}Q${P(720.5, 450)} ${P(531, 531)}Q${P(450, 720.5)} ${P(456, 912)}H${(X + 118 * k).toFixed(1)}${A(112, 794)}V${(Y + 118 * k).toFixed(1)}${A(230, 112)}H${(X + 682 * k).toFixed(1)}${A(912, 230)}V${(Y + 682 * k).toFixed(1)}${A(794, 912)}H${(X + S * .5).toFixed(1)}`;
    const out = `C${X + S * .2} ${Y + S} ${X + S * .3} ${Y + S + (H - Y - S) * .42} ${X + S * .04} ${Y + S + (H - Y - S) * .4}S${X + S * .1} ${Y + S + (H - Y - S) * .78} ${X - S * .2} ${H + 30}`; const len = (d) => { line.setAttribute('d', d); return line.getTotalLength(); };
    const a = len(pre), b = len(pre + box), L = len(pre + box + out); const N = Math.round(L / 9), raw = [...Array(N + 1)].map((_, i) => { const q = line.getPointAtLength(L * i / N); return [q.x, q.y]; }), hand = Math.max(3.2, S * .0165), ink = (h) => line.setAttribute('d', this.smooth(this.shake(raw, hand * h, 74, 25, 5))); line.setAttribute('pathLength', L); ink(1); let hs = 1; g.setAttribute('x1', 0); g.setAttribute('x2', W); const logo = r.querySelector('[data-logo]').getBoundingClientRect();
    const so = (x) => 1 - Math.pow(1 - x, 4), head = flow([0, 520, 1540, 1900, 2420], [0, a * .62, b, b + (L - b) * .3, L]), tail = flow([1000, 1680, 2060, 2560], [0, a * .97, a + (L - a) * .52, L]), spring = (x) => (x <= 0 ? 0 : 1 - Math.exp(-5.2 * x) * Math.cos(7.2 * x));
    const place = (z, n) => { const s = (S + (logo.width - S) * z) * n, x = X + (logo.left - X) * z + (S + (logo.width - S) * z - s) / 2, y = Y + (logo.top - Y) * z - Math.sin(Math.PI * z) * H * .035 + (S + (logo.width - S) * z - s) / 2; mark.setAttribute('transform', `translate(${x.toFixed(2)} ${y.toFixed(2)}) scale(${(s / 800).toFixed(5)}) translate(-112 -112)`); };
    // the page arrives in order while the mark is still flying: words, then the line, then the window from below
    let went = false; const land = () => { if (went) return; went = true; this.hold = false; r.classList.add('land'); this.watch(); this.veil = performance.now() + 1150; this.kick(); r.querySelectorAll('[data-first]').forEach((e) => { if (e.getClientRects().length) e.animate([{ opacity: 0, transform: `translateY(${H * .2}px) scale(.95)` }, { opacity: 1, offset: .55 }, { opacity: 1, transform: 'none' }], { duration: 2300, delay: 900, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'backwards' }); }); clearTimeout(this.pt); this.pt = setTimeout(() => { const b = r.querySelector('.cta .btn.b'); if (b && b.__pen && scrollY < 200) b.__pen(true); }, 2700); };
    this.done = () => { cancelAnimationFrame(this.raf); land(); r.classList.remove('opn'); document.documentElement.style.overflow = ''; this.done = null; performance.mark('mono-done'); r.querySelector('[data-logo]').animate([{ transform: 'scale(1)' }, { transform: 'scale(.93)', offset: .3 }, { transform: 'scale(1)' }], { duration: 620, easing: 'ease-in-out' }); };
    const t0 = performance.now(); const tick = (now) => {
      const t = now - t0, hd = head(t), tl = tail(t); line.style.strokeDasharray = `0 ${tl.toFixed(1)} ${Math.max(.01, hd - tl).toFixed(1)} ${L}`; line.style.opacity = hd - tl < 2 ? 0 : 1 - c01((t - 2260) / 260);
      const h = 1 - io3(c01((t - 1480) / 460)) * .82; if (Math.abs(h - hs) > .004) { hs = h; ink(h); } const dr = so(c01((t - 1080) / 520)), wi = io3(c01((t - 1180) / 560)); hc.setAttribute('transform', `translate(0 ${(-210 * (1 - dr)).toFixed(1)})`); wp.setAttribute('height', (800 * wi).toFixed(1)); au.style.opacity = wi >= 1 ? 1 : 0; const fo = spring((t - 1690) / 900); this.leaf(sh, fl, Math.max(0, fo)); fl.style.opacity = t > 1700 ? 1 : 0; const pz = c01((t - 1660) / 520);
      place(io3(c01((t - 1980) / 800)), 1 - .055 * Math.sin(Math.PI * pz) * (1 - pz) * 1.6); bg.style.opacity = 1 - io3(c01((t - 2200) / 520)); if (t > 2200) land();
      if (t < 2800) this.raf = requestAnimationFrame(tick); else this.done && this.done(); };
    this.raf = requestAnimationFrame(tick);
  }
  // What the canvas engine did: keep the state, and show it in the tabs and the three texts that follow it.
  setState(o) { Object.assign(this.state, o); this.render(); }
  render() {
    const v = this.renderVals(), set = (e, a, x) => { if (e.getAttribute(a) !== x) e.setAttribute(a, x); };
    document.querySelectorAll('[data-pick]').forEach((b) => { const [k, i] = b.dataset.pick.split(':'); set(b, 'aria-pressed', v[k][+i].on); });
    document.querySelectorAll('[data-text]').forEach((e) => { const x = v[e.dataset.text]; if (e.textContent !== x) e.textContent = x; });
    document.querySelectorAll('[data-label]').forEach((e) => set(e, 'aria-label', v[e.dataset.label]));
  }
  renderVals() {
    const s = this.state, pickV = (i, e) => { this.vheld = true; if (i === this.state.v) return; this.setState({ v: i }); const b = e.currentTarget.getBoundingClientRect(); this.vws.forEach((l) => l.show(i, { x: b.left + b.width / 2, y: b.top + b.height / 2 }, !this.calm && !this.still)); };

    return { rootRef: this.rootRef, thRef: this.thRef, stageRef: this.stageRef, viewsRef: this.viewsRef, fxRef: this.fxRef, viewsmRef: this.viewsmRef, fxmRef: this.fxmRef, opRef: this.opRef, lkRef: this.lkRef, lkmRef: this.lkmRef, sealRef: this.sealRef, tipRef: this.tipRef, finRef: this.finRef, pinRef: this.pinRef, fxAlt: 'Mono with a living effect. ' + this.FX[s.f][5], ownText: OWN[s.o], own: (e) => this.own(e), lkText: s.l < LOOKS.length ? LOOKS[s.l][1] : 'And this one is yours.', lkAlt: 'Mono with a different look. ' + (s.l < LOOKS.length ? LOOKS[s.l][1] : 'Your own photo is behind it.'),
      lk: LOOKS.map((t, i) => ({ name: t[0], on: i === s.l ? 'true' : 'false', pick: (e) => { this.held = true; if (i === this.state.l) return; const b = e.currentTarget.getBoundingClientRect(); this.look(i, { x: b.left + b.width / 2, y: b.top + b.height / 2 }); } })),
      tabs: this.VW.map((t, i) => ({ name: t[0], on: i === s.v ? 'true' : 'false', pick: (e) => pickV(i, e) })), vwAlt: 'Mono in its ' + this.VW[s.v][0].toLowerCase() + ' view. ' + this.VW[s.v][5],
      fx: this.FX.map((t, i) => ({ name: t[0], on: i === s.f ? 'true' : 'false', pick: (e) => { if (i === this.state.f) return; this.setState({ f: i }); const b = e.currentTarget.getBoundingClientRect(); this.films.forEach((l) => l.show(i, { x: b.left + b.width / 2, y: b.top + b.height / 2 }, !this.calm && !this.still)); } })), fxText: this.FX[s.f][5],
      skip: () => this.done && this.done(), replay: () => { if (!this.still && !this.calm) this.opening(); } };
  }
}

// Boot: hand the page its elements, answer the clicks the engine used to wire, then start.
(() => {
  const boot = () => {
    const c = new Duet();
    document.querySelectorAll('[data-ref]').forEach((e) => c[e.dataset.ref + 'Ref'](e));
    document.addEventListener('click', (e) => {
      const b = e.target.closest('[data-pick],[data-act]'); if (!b) return;
      const v = c.renderVals();
      if (b.dataset.pick) { const [k, i] = b.dataset.pick.split(':'); v[k][+i].pick({ currentTarget: b, target: e.target }); } else v[b.dataset.act](e);
    });
    c.render(); c.componentDidMount();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot); else boot();
})();
