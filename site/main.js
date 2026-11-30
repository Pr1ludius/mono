/* Mono website, home page: theme, the drawn previews, the quick-add demo, the clip carousel,
   the screen recording and the download buttons. No network requests, no cookies, no tracking.
   Loaded in <head> (not deferred) so the theme is set before first paint. The only thing ever
   stored is the theme you pick yourself, in this browser. The legal pages use legal.js. */
(function () {
  'use strict';

  var root = document.documentElement;
  var THEME_KEY = 'mono-site.theme';

  function load(key) { try { return localStorage.getItem(key); } catch (e) { return null; } }
  function save(key, value) { try { localStorage.setItem(key, value); } catch (e) {} }
  function media(q) { return !!(window.matchMedia && window.matchMedia(q).matches); }
  function $(sel, el) { return (el || document).querySelector(sel); }
  function $$(sel, el) { return Array.prototype.slice.call((el || document).querySelectorAll(sel)); }
  function make(tag, cls, text) {
    var el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    return el;
  }
  function pad(n) { return (n < 10 ? '0' : '') + n; }

  // A share or sync pairing link opened on the home page: hand it to the web app (web/). The calendar
  // (or the pairing code) stays in the #fragment, which browsers never send to the server.
  if (/^#(share|sync)=/.test(location.hash)) {
    location.replace('web/' + location.hash);
    return;
  }

  // ---------- Theme: your choice, else the system's ----------
  var saved = load(THEME_KEY);
  var chosen = saved === 'light' || saved === 'dark';
  var theme = chosen ? saved : (media('(prefers-color-scheme: dark)') ? 'dark' : 'light');
  root.setAttribute('data-theme', theme);
  root.classList.add('js');
  var reduced = media('(prefers-reduced-motion: reduce)');
  // The opening (style.css) plays for a visitor who arrives at the top of the page from outside;
  // not after a click inside this site, and not over a link to a section.
  // ?intro=1 plays it whatever the visitor came from (to look at it again), ?intro=0 never.
  try {
    var which = (/[?&]intro=(\d)/.exec(location.search) || [])[1];
    var arrived = !location.hash && !(document.referrer && document.referrer.indexOf(location.origin) === 0);
    if (!reduced && which !== '0' && (which || arrived)) {
      root.classList.add('intro-on');
      // the opening is played at the top of the page: a reload must not bring an old place back
      history.scrollRestoration = 'manual';
    }
  } catch (e) {}
  var themeListeners = [];

  // The browser's own bars take the colour of the page's top edge: --top in style.css.
  var TOP = { light: '#B9D8FF', dark: '#0A2A64' };
  function syncThemeColor() {
    var meta = $('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', TOP[theme]);
  }
  // Now, not when the page is ready: the tag is above this script, and the bars are tinted
  // from the first paint.
  syncThemeColor();

  function syncThemeUI() {
    var btn = $('[data-theme-toggle]');
    if (btn) btn.setAttribute('aria-label', theme === 'light' ? 'Switch to dark theme' : 'Switch to light theme');
    syncThemeColor();
  }

  function setTheme(next, x, y) {
    function apply() {
      theme = next;
      root.setAttribute('data-theme', next);
      syncThemeUI();
      for (var i = 0; i < themeListeners.length; i++) themeListeners[i]();
    }
    if (!document.startViewTransition || reduced || x == null) { apply(); return; }
    // The new theme spreads out in a circle from the button, like in the app.
    root.classList.add('vt-theme');
    var vt = document.startViewTransition(apply);
    vt.ready.then(function () {
      var r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      root.animate(
        { clipPath: ['circle(0px at ' + x + 'px ' + y + 'px)', 'circle(' + r + 'px at ' + x + 'px ' + y + 'px)'] },
        { duration: 700, easing: 'cubic-bezier(.32, .72, 0, 1)', pseudoElement: '::view-transition-new(root)' }
      );
    }).catch(function () {});
    function done() { root.classList.remove('vt-theme'); }
    vt.finished.then(done, done);
  }

  function initTheme() {
    syncThemeUI();
    var btn = $('[data-theme-toggle]');
    if (btn) {
      btn.addEventListener('click', function () {
        var r = btn.getBoundingClientRect();
        chosen = true;
        var next = theme === 'light' ? 'dark' : 'light';
        save(THEME_KEY, next);
        setTheme(next, r.left + r.width / 2, r.top + r.height / 2);
      });
    }
    // Until you pick one yourself, the page follows the system.
    if (window.matchMedia) {
      var mq = window.matchMedia('(prefers-color-scheme: dark)');
      var follow = function (e) { if (!chosen) setTheme(e.matches ? 'dark' : 'light'); };
      if (mq.addEventListener) mq.addEventListener('change', follow);
      else if (mq.addListener) mq.addListener(follow);
    }
  }

  // ---------- Away from the page's ends ----------
  // .mid on <html> while neither end of the page is near (style.css: what a phone shows where the
  // page is not drawn yet). The edge colour comes back 400 px before either end
  // (the page's first and last 300 px are in that colour).
  function initMid() {
    var mid = false;
    function set() {
      var y = window.pageYOffset, near = 400;
      var now = y > near && y < document.documentElement.scrollHeight - innerHeight - near;
      if (now !== mid) { mid = now; root.classList.toggle('mid', mid); }
    }
    window.addEventListener('scroll', set, { passive: true });
    window.addEventListener('resize', set);
    set();
  }

  // ---------- The opening ----------
  // Two acts (style.css, "The opening"): the mark made of digits, then the first screen built by
  // pointers. While it runs the page stays at its top and cannot be scrolled, because the
  // pointers aim at where things are on the screen; a click, a tap or a key ends the show softly
  // (skip, below). Whatever happens, after fourteen seconds everything is put right.
  function initIntro() {
    if (!root.classList.contains('intro-on')) return;
    var host = $('.intro');
    var over = false, free = false, skipped = false, digits = null, B = null;
    var KEYS = { ' ': 1, Spacebar: 1, ArrowUp: 1, ArrowDown: 1, PageUp: 1, PageDown: 1, Home: 1, End: 1 };
    function hold(e) { if (e.cancelable) e.preventDefault(); }
    function key(e) { if (KEYS[e.key]) e.preventDefault(); skip(); }
    function top() { if (window.pageYOffset) window.scrollTo(0, 0); }
    // the window's height, for the layer when it lies on the page (style.css: .free, and phones)
    function size() { root.style.setProperty('--ih', innerHeight + 'px'); }
    // The first screen stands: the page can be scrolled and used, while the pointers still leave.
    // "Click to skip": fades in after a moment and fades out slowly when there is nothing left to skip
    var hint = make('span', 'intro-hint', media('(hover: none)') ? 'Tap to skip' : 'Click to skip');
    function hintOff() {
      hint.classList.remove('on');
      setTimeout(function () { if (hint.parentNode) hint.parentNode.removeChild(hint); }, 1600);
    }
    function release() {
      if (free) return;
      free = true;
      hintOff();
      window.removeEventListener('wheel', hold);
      window.removeEventListener('touchmove', hold);
      window.removeEventListener('keydown', key);
      window.removeEventListener('scroll', top);
      try { history.scrollRestoration = 'auto'; } catch (e) {}
      if (host) host.classList.add('free');
      releaseBuilds();
    }
    function finish() {
      if (over) return;
      over = true;
      release();
      root.classList.remove('intro-on', 'intro-build');
      hero.parts.forEach(unmark);
      if (host && host.parentNode) host.parentNode.removeChild(host);
      window.removeEventListener('resize', size);
      releaseBuilds();
    }
    // A click, a tap or a key: no more of the show. Nothing is rushed: the digits fade, the
    // pointers and outlines withdraw, and what is still to come simply arrives, softly and in
    // order, in about a second. Then the page is the visitor's.
    function skip() {
      if (skipped || free || over) return;
      skipped = true;
      hintOff();
      if (digits) digits.stop();
      root.classList.add('intro-build');
      if (B) B.skip();
      else setTimeout(finish, soften(hero.parts, 40, true) + 150);
      setTimeout(release, 500);
    }
    var hero = { parts: [], script: function () {} };
    if (!host) { finish(); return; }
    try { hero = PLANS.hero(); } catch (e) { finish(); return; }
    try { history.scrollRestoration = 'manual'; } catch (e) {}
    size();
    window.addEventListener('resize', size);
    window.scrollTo(0, 0);
    window.addEventListener('wheel', hold, { passive: false });
    window.addEventListener('touchmove', hold, { passive: false });
    window.addEventListener('keydown', key);
    window.addEventListener('scroll', top);
    host.addEventListener('pointerdown', skip);
    document.body.appendChild(hint);
    setTimeout(function () { if (!free && !skipped) hint.classList.add('on'); }, 1500);
    setTimeout(finish, 14000);
    try {
      digits = digitsIntro(host, function () {
        // act two: the first screen is built (the digits get the parts' boxes to fly to)
        try {
          root.classList.add('intro-build');
          var layer = make('div', 'b-layer');
          host.appendChild(layer);
          B = Build(layer, null, function () { return 1.04; });
          hero.script(B);
          B.run(hero.parts.filter(Boolean), finish, release);
          return B.boxes();
        } catch (e) { finish(); return null; }
      });
    } catch (e) { finish(); }
  }

  // Act one: Mono's mark put together out of small digits. The mark is drawn once off screen (the
  // real icon gives its rounded outline, the name is set in the page's own face) and read back as
  // a fine grid of points; each point gets a digit that comes in from the edge of the window and
  // settles on it. A few more digits circle around the mark, never behind it, so it stays easy
  // to read. Near the pointer the digits step aside. `go` is called when the mark lets go.
  function digitsIntro(host, go) {
    var W = innerWidth, Hh = innerHeight;
    var dpr = Math.min(2, window.devicePixelRatio || 1);
    var cv = make('canvas', 'intro-cv');
    cv.width = Math.round(W * dpr); cv.height = Math.round(Hh * dpr);
    var g = cv.getContext && cv.getContext('2d');
    if (!g) { go(); return { stop: function () {} }; }
    host.appendChild(cv);
    // stopped from outside (the visitor skips): the picture fades and nothing more is asked for
    var halted = false;
    function stop() {
      halted = true;
      started = true;
      cv.classList.add('out');
      setTimeout(function () { if (cv.parentNode) cv.parentNode.removeChild(cv); }, 700);
    }
    var dark = root.getAttribute('data-theme') === 'dark';
    var ink = dark ? 'rgb(244,246,251)' : 'rgb(20,22,28)';
    var plate = dark ? 'rgb(82,90,120)' : 'rgb(150,161,190)';      // the icon's own plate
    var icon = new Image();
    var started = false;
    icon.onload = icon.onerror = function () { if (!started) { started = true; run(); } };
    icon.src = dark ? 'assets/icon-dark-192.png' : 'assets/icon-192.png';
    setTimeout(function () { if (!started) { started = true; run(); } }, 700);

    function run() {
      // ---- the mark, off screen. On a wide window the icon and the name stand side by side; on a
      // narrow one the icon stands above the name, so that the name can be large enough to read.
      // The name is set a little open (lighter than bold, the letters slightly apart) and read on
      // a fine grid, so that the bowls of its o's stay open: made of digits, a tight bold "Mono"
      // read as "Mana".
      var narrow = W < 700;
      var F = narrow ? Math.max(64, Math.min(W * 0.27, 120)) : Math.max(70, Math.min(W * 0.15, 190));   // size of the name's letters
      var S = Math.round(F * (narrow ? 1.45 : 1.765)), gap = Math.round(F * (narrow ? 0.3 : 0.588));
      var face = '600 ' + F + 'px -apple-system, BlinkMacSystemFont, "SF Pro Display", "Segoe UI", system-ui, sans-serif';
      var off = document.createElement('canvas');
      var og = off.getContext('2d');
      function pen() {
        og.font = face;
        try { og.letterSpacing = (F * 0.04).toFixed(1) + 'px'; } catch (e) {}
        og.textBaseline = 'middle';
        og.fillStyle = '#000';
      }
      pen();
      var tw = Math.ceil(og.measureText('Mono').width);
      var ix = 0, tx, ty;                                       // where the icon and the name are drawn
      if (narrow) {
        off.width = Math.max(S, tw) + 8; off.height = Math.round(S + gap + F * 1.05);
        ix = Math.round((off.width - S) / 2); tx = Math.round((off.width - tw) / 2); ty = S + gap + F * 0.52;
      } else {
        off.width = S + gap + tw + 8; off.height = S;
        tx = S + gap; ty = S / 2 + F * 0.04;
      }
      og = off.getContext('2d');
      pen();                                                    // sizing the canvas cleared its settings
      og.fillText('Mono', tx, ty);
      if (icon.naturalWidth) { try { og.drawImage(icon, ix, 0, S, S); } catch (e) {} }
      var px;
      try { px = og.getImageData(0, 0, off.width, off.height).data; } catch (e) { px = null; }
      var step = Math.max(3, Math.round(F / 21));               // a fine grid: the mark is drawn in detail
      var x0 = Math.round((W - off.width) / 2), y0 = Math.round((Hh - off.height) / 2);
      // The colour of a digit by its place in the mark. The name is ink. The icon is told in four
      // tones, by where its parts are (its fine red line would fall between the digits if it were
      // read from the picture): the plate, the event block, the block's bright edge, and the
      // "now" line, on one row of digits.
      var lineRow = Math.round((0.575 * S - step / 2) / step) * step + Math.floor(step / 2);
      function inIcon(x, y) { return x >= ix && x < ix + S && y < S; }
      function tone(x, y) {
        if (!inIcon(x, y)) return ink;
        var u = (x - ix) / S, v = y / S;
        if (y === lineRow && u > 0.09 && u < 0.87) return 'rgb(255,69,58)';
        if (u > 0.2 && u < 0.87 && v > 0.24 && v < 0.77) {
          if (u < 0.3) return dark ? 'rgb(64,156,255)' : 'rgb(10,132,255)';
          return dark ? 'rgb(96,140,214)' : 'rgb(108,168,250)';
        }
        return plate;
      }
      var pts = [];
      if (px) {
        for (var y = Math.floor(step / 2); y < off.height; y += step) {
          for (var x = Math.floor(step / 2); x < off.width; x += step) {
            var k = (y * off.width + x) * 4;
            // a letter's edge has to be well covered to count, which keeps its strokes lean
            if (px[k + 3] > (inIcon(x, y) ? 110 : 165)) pts.push({ tx: x0 + x, ty: y0 + y, c: tone(x, y) });
          }
        }
      }
      if (!pts.length) { cv.parentNode.removeChild(cv); go(); return; }

      var parts = [];
      var cx = W / 2, cy = Hh / 2, far = Math.max(W, Hh) * 0.75;
      function rnd(a, b) { return a + Math.random() * (b - a); }
      function digit() { return String(Math.floor(Math.random() * 10)); }
      var size = Math.max(7, Math.round(step * 1.34));
      pts.forEach(function (q) {
        var ang = rnd(0, Math.PI * 2), r = rnd(far * 0.4, far);
        parts.push({ x: cx + Math.cos(ang) * r, y: cy + Math.sin(ang) * r, tx: q.tx, ty: q.ty, c: q.c, f: size, d: digit(),
          wait: rnd(0, 0.28) + Math.hypot(q.tx - cx, q.ty - cy) / far * 0.25, k: rnd(6.5, 10.5), vx: 0, vy: 0, a: 0, set: true });
      });
      // the ring: a few digits that circle slowly around the mark, well clear of it
      var air = dark ? ['rgb(43,162,255)', 'rgb(135,145,255)', 'rgb(91,108,255)', 'rgb(185,194,255)'] : ['rgb(10,132,255)', 'rgb(91,63,224)', 'rgb(135,145,255)', 'rgb(61,90,254)'];
      var ring = Math.round(Math.max(30, Math.min(84, W / 17)));
      for (var i = 0; i < ring; i++) {
        var big = i % 3 === 0;
        parts.push({ ring: true, th: rnd(0, Math.PI * 2), rx: off.width / 2 + rnd(54, 54 + W * 0.1), ry: off.height / 2 + rnd(46, 46 + Hh * 0.12),
          w: rnd(0.05, 0.15) * (i % 4 === 0 ? -1 : 1), c: air[i % air.length], f: big ? Math.round(size * 1.7) : size + 2, d: digit(),
          wait: rnd(0.25, 0.9), a: 0, top: big ? 0.22 : 0.4, x: 0, y: 0 });
      }
      // drawn in order of size and colour, so the font and the fill change rarely
      parts.sort(function (a, b) { return a.f - b.f || (a.c < b.c ? -1 : a.c > b.c ? 1 : 0); });

      var mx = -9999, my = -9999;
      function move(e) { var t = e.touches ? e.touches[0] : e; if (t) { mx = t.clientX; my = t.clientY; } }
      window.addEventListener('mousemove', move, { passive: true });
      window.addEventListener('touchstart', move, { passive: true });

      var HOLD = 1.75, OUT = 1.05;                            // seconds: the mark lets go at, all gone after
      // When the mark lets go, its digits fly to the outlines of the parts the first screen is
      // about to be built from (their boxes come from the builder), spread along the outlines by
      // their length, and fade there as the outlines themselves appear.
      function aim(boxes) {
        if (!boxes || !boxes.length) return;
        var total = 0;
        boxes.forEach(function (b) { total += 2 * (b.width + b.height); });
        var list = parts.filter(function (p) { return p.set; });
        for (var s = list.length - 1; s > 0; s--) { var o = Math.floor(Math.random() * (s + 1)), tmp = list[s]; list[s] = list[o]; list[o] = tmp; }
        var i = 0;
        boxes.forEach(function (b) {
          var len = 2 * (b.width + b.height), n = Math.max(4, Math.round(list.length * len / total));
          for (var k = 0; k < n && i < list.length; k++, i++) {
            var d = (k + Math.random() * 0.7) / n * len, p = list[i];
            if (d < b.width) { p.ox = b.left + d; p.oy = b.top; }
            else if (d < b.width + b.height) { p.ox = b.left + b.width; p.oy = b.top + d - b.width; }
            else if (d < 2 * b.width + b.height) { p.ox = b.left + b.width - (d - b.width - b.height); p.oy = b.top + b.height; }
            else { p.ox = b.left; p.oy = b.top + b.height - (d - 2 * b.width - b.height); }
            p.aim = true; p.k2 = rnd(3.6, 7);
          }
        });
      }
      var mono = 'px ui-monospace, "SF Mono", Menlo, Consolas, monospace';
      var t = 0, last = performance.now(), gone = false;
      function frame(now) {
        if (halted) return;
        var dt = Math.min(0.05, (now - last) / 1000);
        last = now;
        t += dt;
        if (!gone && t >= HOLD) { gone = true; aim(go()); }
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
        g.clearRect(0, 0, W, Hh);
        g.textAlign = 'center'; g.textBaseline = 'middle';
        var out = t > HOLD ? (t - HOLD) / OUT : 0;
        var col = '', fnt = 0;
        for (var j = 0; j < parts.length; j++) {
          var p = parts[j];
          var live = t - p.wait;
          if (live <= 0) continue;
          if (p.ring) {
            p.th += p.w * dt;
            p.x = cx + Math.cos(p.th) * p.rx; p.y = cy + Math.sin(p.th) * p.ry;
            p.a = Math.min(p.top, live * 0.6) * (out > 0 ? Math.max(0, 1 - out * 1.4) : 1);
            if (Math.random() < 0.004) p.d = digit();
          } else if (out > 0 && p.aim) {                      // let go: to its place on an outline
            var e2 = 1 - Math.exp(-dt * p.k2);
            p.x += (p.ox - p.x) * e2; p.y += (p.oy - p.y) * e2;
            p.a = out < 0.5 ? 1 : Math.max(0, 1 - (out - 0.5) * 2.2);
          } else if (out > 0) {
            if (!p.go) {                                    // no outline to go to: away from the middle, and up
              var dx = p.x - cx, dy = p.y - cy, d = Math.hypot(dx, dy) || 1;
              var sp = rnd(160, 520);
              p.vx = dx / d * sp + rnd(-50, 50); p.vy = dy / d * sp - rnd(40, 190); p.fade = rnd(1, 1.5); p.go = true;
            }
            p.x += p.vx * dt; p.y += p.vy * dt;
            p.a = Math.max(0, 1 - out * p.fade);
          } else {
            if (!p.home) {
              var e = 1 - Math.exp(-dt * p.k);               // eases in on its place, never overshoots
              p.x += (p.tx - p.x) * e; p.y += (p.ty - p.y) * e;
              // once there it sits exactly on its point and keeps its digit: the mark stands still and sharp
              if (Math.abs(p.tx - p.x) < 0.4 && Math.abs(p.ty - p.y) < 0.4) { p.x = p.tx; p.y = p.ty; p.home = true; }
              else if (Math.random() < 0.05) p.d = digit();
            }
            p.a = Math.min(1, live * 2.6);
          }
          if (p.a <= 0.01) continue;
          var rx = p.x, ry = p.y;
          var qx = rx - mx, qy = ry - my, q = qx * qx + qy * qy;
          if (q < 4900) {                                    // within 70 px of the pointer: step aside a little
            var dd = Math.sqrt(q) || 1, push = 1 - dd / 70;
            rx += qx / dd * push * push * 26; ry += qy / dd * push * push * 26;
          }
          if (p.f !== fnt) { fnt = p.f; g.font = '600 ' + fnt + mono; }
          if (p.c !== col) { col = p.c; g.fillStyle = col; }
          g.globalAlpha = p.a;
          g.fillText(p.d, rx, ry);
        }
        g.globalAlpha = 1;
        if (t < HOLD + OUT + 0.05) requestAnimationFrame(frame);
        else {
          window.removeEventListener('mousemove', move);
          window.removeEventListener('touchstart', move);
          if (cv.parentNode) cv.parentNode.removeChild(cv);
        }
      }
      requestAnimationFrame(frame);
    }
    return { stop: stop };
  }

  // ---------- Built in front of the visitor ----------
  // The first screen (the opening's second act) and every later section, the first time it comes
  // into view, are put together by "agents": pointers with a name and a colour (style.css, "Built
  // in front of the visitor"). A plan names the parts of a section and says who builds what, in
  // which order; Build turns it into one timed run of flights and arrivals.
  var ROLES = { layout: '#0A84FF', type: '#7B61FF', copy: '#1FA94F', ui: '#FF8D28', motion: '#FF375F' };

  // A heading's words, each in a span of its own, so they can arrive one after another.
  function splitWords(el) {
    var out = [];
    (function walk(node) {
      Array.prototype.slice.call(node.childNodes).forEach(function (n) {
        if (n.nodeType === 3) {
          var frag = document.createDocumentFragment();
          n.nodeValue.split(/(\s+)/).forEach(function (tok) {
            if (!tok) return;
            if (/^\s+$/.test(tok)) { frag.appendChild(document.createTextNode(tok)); return; }
            var s = make('span', 'b-w', tok);
            out.push(s);
            frag.appendChild(s);
          });
          node.replaceChild(frag, n);
        } else if (n.nodeType === 1 && n.tagName !== 'BR') walk(n);
      });
    })(el);
    return out;
  }
  // A part that waits to be built: unseen (.b-part) until its agent makes it (.b-in). The kind
  // says how it arrives: open (the bar), type (a heading, word by word), copy (text, wiped in),
  // ui (a control), lift (a picture or a panel), frame (a container).
  function mark(el, kind) {
    if (!el) return null;
    var p = { el: el, kind: kind, words: null, bp: null, r: null };
    // "fan": nothing of its own is hidden; its cards wait folded behind the one in front (.b-fold)
    if (kind === 'fan') { el.classList.add('b-fold'); return p; }
    el.classList.add('b-part', 'b-k-' + kind);
    if (kind === 'type') { p.words = splitWords(el); el.classList.add('b-words'); }
    return p;
  }
  function unmark(p) {
    if (!p) return;
    p.el.classList.remove('b-part', 'b-in', 'b-soft', 'b-calm', 'b-words', 'b-fold', 'b-k-' + p.kind);
    if (p.words) p.words.forEach(function (w) { w.classList.remove('b-in', 'b-calm'); });
  }
  // What is not built yet simply arrives, one part after another, with no pointer (.b-soft).
  // `calm` (when the opening is skipped): slower and evenly, a plain fade with no quick start
  // (.b-calm), words included. Returns how long it all takes, in ms.
  function soften(parts, gap, calm) {
    var k = 0, each = gap || 55, cls = calm ? 'b-calm' : 'b-soft';
    parts.forEach(function (p) {
      if (!p) return;
      if (p.words) {
        p.words.forEach(function (w) {
          if (w.classList.contains('b-in')) return;
          setTimeout(function () { if (calm) w.classList.add('b-calm'); w.classList.add('b-in'); }, each * 0.8 * k++);
        });
        return;
      }
      if (p.kind === 'fan') { setTimeout(function () { p.el.classList.remove('b-fold'); }, each * k++); return; }
      if (p.el.classList.contains('b-in')) return;
      setTimeout(function () { p.el.classList.add(cls, 'b-in'); }, each * k++);
    });
    return each * k + (calm ? 1400 : 1100);
  }
  function svgEl(tag) { return document.createElementNS('http://www.w3.org/2000/svg', tag); }

  // One run. `layer` takes the outlines and the pointers; `base` is the element whose box the
  // layer covers (none: the window); `rate` gives the speed, asked every frame.
  function Build(layer, base, rate) {
    var b0 = base ? base.getBoundingClientRect() : { left: 0, top: 0, width: innerWidth, height: innerHeight };
    var steps = [], moves = [], agents = [], seen = [], last = 0, built = 0, lines = 0;
    var halted = false, finished = false, runParts = [], runDone = null;
    function at(ms, fn) { steps.push({ at: ms, fn: fn }); if (ms > last) last = ms; }
    function made(ms) { if (ms > built) built = ms; }               // when the last part arrives
    function boxOf(el) {
      if (!el || !el.getClientRects().length) return null;
      var r = el.getBoundingClientRect();
      return { left: r.left - b0.left, top: r.top - b0.top, width: r.width, height: r.height };
    }
    // A part's box. A heading's is the box around its words, not the full width its line takes.
    function rect(p) {
      if (!p) return null;
      if (!p.r) {
        var r = boxOf(p.el);
        if (r && p.words && p.words.length) {
          var x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
          p.words.forEach(function (w) {
            var q = boxOf(w);
            if (!q) return;
            x0 = Math.min(x0, q.left); y0 = Math.min(y0, q.top); x1 = Math.max(x1, q.left + q.width); y1 = Math.max(y1, q.top + q.height);
          });
          if (x1 > x0) r = { left: x0 - 10, top: y0 - 4, width: x1 - x0 + 20, height: y1 - y0 + 8 };
        }
        p.r = r;
        if (r) seen.push(p);
      }
      return p.r;
    }
    function reveal(p) {
      if (p.kind === 'fan') p.el.classList.remove('b-fold');
      else p.el.classList.add('b-in');
      if (p.bp) p.bp.classList.add('done');
    }
    function put(a) { a.el.style.transform = 'translate3d(' + a.x.toFixed(1) + 'px,' + a.y.toFixed(1) + 'px,0)'; }

    var B = { W: b0.width, H: b0.height, at: at };
    // where the parts are, for the digits of the opening to fly to
    B.boxes = function () { return seen.map(function (p) { return p.r; }); };
    // the dashed outline of a part, in the colour of the agent that will build it
    B.outline = function (p, role, radius) {
      var r = rect(p);
      if (!r || p.bp) return;
      var svg = svgEl('svg'), q = svgEl('rect');
      svg.setAttribute('class', 'bp');
      svg.style.left = r.left + 'px'; svg.style.top = r.top + 'px';
      svg.style.width = r.width + 'px'; svg.style.height = r.height + 'px';
      svg.style.setProperty('--ac', ROLES[role]);
      q.setAttribute('x', 1); q.setAttribute('y', 1);
      q.setAttribute('width', Math.max(0, r.width - 2)); q.setAttribute('height', Math.max(0, r.height - 2));
      q.setAttribute('rx', Math.min(radius == null ? 16 : radius, r.height / 2, r.width / 2));
      svg.appendChild(q);
      layer.appendChild(svg);
      p.bp = svg;
      at(60 + (lines++) * 40, function () { svg.classList.add('on'); });
    };
    B.make = function (p, when) { if (rect(p)) { at(when, function () { reveal(p); }); made(when); } };
    B.agent = function (role) {
      var el = make('div', 'agent');
      el.style.setProperty('--ac', ROLES[role]);
      var svg = svgEl('svg'), path = svgEl('path');
      svg.setAttribute('viewBox', '0 0 24 24');
      path.setAttribute('d', 'M3.5 2.5l16 6.9-6.8 2.5-2.6 6.8z');
      svg.appendChild(path);
      el.appendChild(svg);
      el.appendChild(make('b', '', role));
      layer.appendChild(el);
      var a = { el: el, x: -300, y: -300, px: null, py: null, side: 1, t: 0, bend: agents.length % 2 ? 1 : -1 };
      agents.push(a);
      put(a);
      a.wait = function (ms) { a.t += ms; return a; };
      a.until = function (ms) { if (ms > a.t) a.t = ms; return a; };
      // a flight; without a length of time it takes as long as the distance asks, along a soft arc
      a.go = function (x1, y1, ms) {
        if (a.px == null) {             // the first flight: in from the nearer side, about level with where it is going
          a.side = x1 < B.W / 2 ? -1 : 1;
          a.px = a.side < 0 ? -64 : B.W + 44;
          a.py = y1 + a.bend * 34;
          a.x = a.px; a.y = a.py;
          put(a);
        }
        var x0 = a.px, y0 = a.py, d = Math.hypot(x1 - x0, y1 - y0);
        var dur = ms || Math.max(360, Math.min(720, 240 + d * 0.5));
        var from = a.t;
        at(from, function () {
          el.classList.add('on');
          moves.push({ a: a, x0: x0, y0: y0, x1: x1, y1: y1, t0: from, t1: from + dur, bend: ms ? 0 : a.bend * Math.min(72, d * 0.16) });
        });
        a.px = x1; a.py = y1; a.t = from + dur;
        if (a.t > last) last = a.t;
        return a;
      };
      // to a point of a part: fx, fy are fractions of its box, dx, dy are added on
      a.to = function (p, fx, fy, ms, dx, dy) {
        var r = rect(p);
        if (!r) return a;
        var y1 = r.top + r.height * fy + (dy || 0);
        if (!base) y1 = Math.min(y1, B.H - 30);
        return a.go(r.left + r.width * fx + (dx || 0), y1, ms);
      };
      a.click = function () {
        at(a.t, function () { el.classList.remove('click'); el.getBoundingClientRect(); el.classList.add('click'); });
        a.t += 130;
        return a;
      };
      // the pointer rests on the part for a beat, the part arrives, and it stays a moment longer
      a.make = function (p) {
        if (!rect(p)) return a;
        var when = a.t + 80;
        at(when, function () { reveal(p); });
        made(when);
        a.t += 170;
        return a;
      };
      // a heading is written: the pointer runs along its lines and the words arrive under it
      a.write = function (p) {
        if (!rect(p)) return a;
        var ws = (p.words || []).map(function (w) { return { el: w, r: boxOf(w) }; }).filter(function (w) { return w.r; });
        if (!ws.length) return a.make(p);
        var each = Math.max(80, Math.min(150, 1000 / ws.length));
        var line = ws[0].r.top;
        a.go(ws[0].r.left - 6, ws[0].r.top + ws[0].r.height * 0.6);
        ws.forEach(function (w) {
          if (Math.abs(w.r.top - line) > w.r.height * 0.5) { line = w.r.top; a.go(w.r.left - 6, w.r.top + w.r.height * 0.6, 140); }
          at(a.t, function () { w.el.classList.add('b-in'); });
          a.go(w.r.left + w.r.width + 3, w.r.top + w.r.height * 0.6, each);
        });
        at(a.t, function () { if (p.bp) p.bp.classList.add('done'); });
        made(a.t);
        return a;
      };
      // a row or a column of like parts: the pointer passes along them in one movement and they
      // arrive one after another behind it
      a.sweep = function (list, fx, fy, per) {
        var ps = list.filter(function (p) { return rect(p); });
        if (!ps.length) return a;
        a.to(ps[0], fx, fy);
        var t0 = a.t + 80;
        ps.forEach(function (p, i) { var when = t0 + i * per; at(when, function () { reveal(p); }); made(when); });
        if (ps.length > 1) a.to(ps[ps.length - 1], fx, fy, per * (ps.length - 1) + 80);
        else a.t += 170;
        return a;
      };
      a.leave = function () {
        if (a.px == null) return a;
        a.wait(220);
        var from = a.t, dir = a.side;
        a.go(a.px + dir * 120, a.py + 46, 700);
        at(from + 180, function () { el.classList.remove('on'); });
        return a;
      };
      return a;
    };
    // Run it. `parts` are all the parts of the plan (also those not on show), put right at the
    // end; `ready` is called once the last part has arrived (the pointers are still leaving).
    B.run = function (parts, done, ready) {
      runParts = parts; runDone = done;
      agents.forEach(function (a) { a.leave(); });
      if (ready) at(built + 700, ready);
      steps.sort(function (a, b) { return a.at - b.at; });
      var clock = 0, prev = performance.now(), next = 0, end = Math.max(last, built + 1300) + 150;
      function ease(u) { return u < 0.5 ? 16 * u * u * u * u * u : 1 - Math.pow(-2 * u + 2, 5) / 2; }
      function frame(now) {
        if (halted) return;
        clock += Math.min(50, now - prev) * rate();
        prev = now;
        while (next < steps.length && steps[next].at <= clock) { try { steps[next].fn(); } catch (e) {} next++; }
        for (var i = moves.length - 1; i >= 0; i--) {
          var m = moves[i], u = Math.min(1, (clock - m.t0) / Math.max(1, m.t1 - m.t0));
          var e = m.bend ? ease(u) : u * u * (3 - 2 * u);
          var dx = m.x1 - m.x0, dy = m.y1 - m.y0, d = Math.hypot(dx, dy) || 1, arc = Math.sin(Math.PI * e) * m.bend;
          m.a.x = m.x0 + dx * e - dy / d * arc; m.a.y = m.y0 + dy * e + dx / d * arc;
          put(m.a);
          if (u >= 1) moves.splice(i, 1);
        }
        if (clock < end) { requestAnimationFrame(frame); return; }
        if (finished) return;
        finished = true;
        parts.forEach(unmark);
        if (layer.parentNode) layer.parentNode.removeChild(layer);
        if (done) done();
      }
      requestAnimationFrame(frame);
    };
    // The visitor has seen enough: the run stops where it is, the pointers and the outlines
    // withdraw, and the parts still to come arrive softly, in order. Nothing is rushed.
    B.skip = function () {
      if (halted || finished) return;
      halted = true;
      agents.forEach(function (a) { a.el.classList.remove('on'); });
      Array.prototype.forEach.call(layer.querySelectorAll('.bp'), function (o) { o.classList.add('done'); });
      var took = soften(runParts, 40, true);
      setTimeout(function () {
        if (finished) return;
        finished = true;
        runParts.forEach(unmark);
        if (layer.parentNode) layer.parentNode.removeChild(layer);
        if (runDone) runDone();
      }, took + 150);
    };
    return B;
  }

  // ---- the plans: the parts of each section, and who builds what, in which order ----
  var PLANS = {
    hero: function () {
      var nav = mark($('.nav'), 'open'), h1 = mark($('.hero .h1'), 'type'), hic = mark($('.hic'), 'ui'), lead = mark($('.hside .lead'), 'copy');
      var btns = $$('.cta .btn').map(function (b) { return mark(b, 'ui'); });
      var mac = mark($('.mac'), 'lift'), phone = mark($('.phone'), 'lift'), c1 = mark($('.cd1'), 'ui'), c2 = mark($('.cd2'), 'ui');
      return { parts: [nav, h1, hic, lead].concat(btns, [mac, phone, c1, c2]), script: function (B) {
        var layout = B.agent('layout'), type = B.agent('type'), copy = B.agent('copy'), ui = B.agent('ui'), motion = B.agent('motion');
        B.outline(nav, 'layout', 999); B.outline(h1, 'type'); B.outline(hic, 'type', 22); B.outline(lead, 'copy');
        btns.forEach(function (b) { B.outline(b, 'ui', 999); });
        B.outline(mac, 'layout', 28); B.outline(phone, 'ui', 44); B.outline(c1, 'copy', 24); B.outline(c2, 'motion', 24);
        // layout: the bar is drawn open from its left end; then the big window is lifted into place
        layout.wait(380).to(nav, 0, 0.5, 0, 16).make(nav).to(nav, 1, 0.5, 720, -14);
        layout.wait(60).to(mac, 0.5, 0.2, 0, 0, 46).make(mac).to(mac, 0.5, 0.2, 800);
        // type: the headline is written (and the icon beside it, on a phone, set down)
        type.wait(480).write(h1);
        B.make(hic, 1150);
        // copy: the paragraph, then the small card at the top
        copy.wait(820).to(lead, 0.02, 0.26).make(lead).to(lead, 0.95, 0.8, 720);
        copy.wait(80).to(c1, 0.5, 0.5).click().make(c1);
        // ui: the buttons are clicked into being, then the phone is set down
        ui.wait(1150);
        btns.forEach(function (b) { ui.to(b, 0.5, 0.55).click().make(b); });
        ui.wait(60).to(phone, 0.5, 0.22, 0, 0, 46).make(phone).to(phone, 0.5, 0.22, 760);
        // motion: the last card
        motion.until(1900).to(c2, 0.5, 0.5).click().make(c2);
      } };
    },
    // the panel first, then what is written on it, then what you use, then the calendar
    '#try': function (sec) {
      var frame = mark($('.play', sec), 'frame'), h = mark($('.h2', sec), 'type'), lead = mark($('.lead', sec), 'copy');
      var q = mark($('.qwrap', sec), 'ui'), sug = mark($('.sugrow', sec), 'ui'), msg = mark($('.qmsg', sec), 'copy'), board = mark($('.board', sec), 'lift');
      return { parts: [frame, h, lead, q, sug, msg, board], script: function (B) {
        var layout = B.agent('layout'), type = B.agent('type'), copy = B.agent('copy'), ui = B.agent('ui');
        B.outline(frame, 'layout', 44); B.outline(h, 'type'); B.outline(lead, 'copy'); B.outline(q, 'ui', 999); B.outline(sug, 'ui', 22); B.outline(board, 'layout', 28);
        layout.wait(120).to(frame, 0.02, 0.05).make(frame).wait(160).to(board, 0.5, 0.14, 0, 0, 46).make(board).to(board, 0.5, 0.14, 760);
        type.wait(320).write(h);
        copy.wait(760).to(lead, 0.02, 0.3).make(lead).to(lead, 0.9, 0.75, 650).to(msg, 0.1, 0.5).make(msg);
        ui.wait(980).to(q, 0.84, 0.5).click().make(q).to(sug, 0.3, 0.5).click().make(sug);
      } };
    },
    '#yours': function (sec) {
      var h = mark($('.h2', sec), 'type'), lead = mark($('.lead', sec), 'copy'), win = mark($('.vwin', sec), 'focus'), ph = mark($('.vphone', sec), 'lift'), cap = mark($('.vcap', sec), 'ui');
      return { parts: [h, lead, win, ph, cap], script: function (B) {
        var type = B.agent('type'), copy = B.agent('copy'), layout = B.agent('layout'), ui = B.agent('ui');
        B.outline(h, 'type'); B.outline(lead, 'copy'); B.outline(win, 'layout', 26); B.outline(ph, 'layout', 44); B.outline(cap, 'ui', 22);
        type.wait(140).write(h);
        copy.wait(560).to(lead, 0.04, 0.3).make(lead).to(lead, 0.94, 0.75, 650);
        layout.wait(760).to(win, 0.5, 0.1, 0, 0, 46).make(win).to(win, 0.5, 0.1, 800).to(ph, 0.5, 0.1, 0, 0, 46).make(ph).to(ph, 0.5, 0.1, 800);
        ui.until(1500).to(cap, 0.5, 0.5).click().make(cap);
      } };
    },
    // the card in front is set down; one click, and the others fan out from behind it; then the
    // words under it and the buttons that turn the cards
    '#motion': function (sec) {
      var h = mark($('.h2', sec), 'type'), fan = mark($('.cover', sec), 'fan'), front = mark($('.reel.p0', sec) || $('.reel', sec), 'lift');
      var title = mark($('[data-reel-title]', sec), 'copy'), text = mark($('[data-reel-text]', sec), 'copy'), nav = mark($('.reel-nav', sec), 'ui');
      return { parts: [h, front, fan, title, text, nav], script: function (B) {
        var type = B.agent('type'), motion = B.agent('motion'), copy = B.agent('copy'), ui = B.agent('ui');
        B.outline(h, 'type'); B.outline(front, 'motion', 30); B.outline(title, 'copy', 14); B.outline(text, 'copy', 14); B.outline(nav, 'ui', 999);
        type.wait(140).write(h);
        motion.wait(560).to(front, 0.5, 0.5, 0, 0, 46).make(front).to(front, 0.5, 0.5, 700).wait(120).click().make(fan).wait(420);
        copy.wait(1500).to(title, 0.12, 0.5).make(title).to(text, 0.1, 0.3).make(text).to(text, 0.9, 0.7, 600);
        ui.wait(2150).to(nav, 0.5, 0.5).click().make(nav);
      } };
    },
    '#download': function (sec) {
      var icon = mark($('.dl-head .ic', sec), 'ui'), h = mark($('.h2', sec), 'type'), facts = mark($('.facts', sec), 'ui');
      var plats = $$('.plat', sec).map(function (p) { return mark(p, 'lift'); });
      return { parts: [icon, h].concat(plats, [facts]), script: function (B) {
        var ui = B.agent('ui'), type = B.agent('type'), layout = B.agent('layout');
        B.outline(icon, 'ui', 22); B.outline(h, 'type');
        plats.forEach(function (p) { B.outline(p, 'layout', 36); });
        B.outline(facts, 'ui', 22);
        ui.wait(120).to(icon, 0.5, 0.5).click().make(icon);
        type.wait(260).write(h);
        layout.wait(520).sweep(plats, 0.5, 0.14, 180);
        ui.until(layout.t - 300).to(facts, 0.5, 0.5).click().make(facts);
      } };
    },
    '#faq': function (sec) {
      var h = mark($('.h2', sec), 'type');
      var items = $$('.faq details', sec).map(function (d) { return mark(d, 'lift'); });
      return { parts: [h].concat(items), script: function (B) {
        var type = B.agent('type'), layout = B.agent('layout');
        B.outline(h, 'type');
        items.forEach(function (d) { B.outline(d, 'layout', 26); });
        type.wait(140).write(h);
        layout.wait(380).sweep(items, 0.05, 0.5, 120);
      } };
    },
    // the footer is always drawn by agents: the line across, the mark, the small print, the links
    '.foot-sec': function (sec) {
      var foot = mark($('.foot', sec), 'copy'), brand = mark($('.foot .brand', sec), 'ui'), cr = mark($('.foot-copy', sec), 'copy'), note = mark($('.foot-note', sec), 'copy');
      var links = $$('.flink', sec).map(function (a) { return mark(a, 'ui'); });
      return { always: true, parts: [foot, brand, cr].concat(links, [note]), script: function (B) {
        var layout = B.agent('layout'), ui = B.agent('ui'), copy = B.agent('copy');
        B.outline(brand, 'ui', 12); B.outline(cr, 'copy', 10);
        links.forEach(function (a) { B.outline(a, 'ui', 10); });
        B.outline(note, 'copy', 10);
        // layout draws the line across; ui sets the mark down and then the links, one sweep;
        // copy writes the small print
        layout.wait(120).to(foot, 0, 0).make(foot).to(foot, 1, 0, 900);
        ui.wait(420).to(brand, 0.5, 0.5).click().make(brand).wait(160).sweep(links, 0.5, 0.5, 95);
        copy.wait(640).to(cr, 0.04, 0.5).make(cr).to(cr, 0.96, 0.5, 520).wait(120).to(note, 0.01, 0.5).make(note).to(note, 0.7, 0.5, 900);
      } };
    }
  };

  // Every section below the first screen is built the first time it comes into view. Nothing is
  // held back for visitors who ask for less motion, or where the browser cannot tell what is in view.
  // A visitor in a hurry is not made to watch: a section that comes by while the page is being
  // scrolled fast, or that a link in the page is only passing on its way elsewhere, simply
  // appears, softly, with no pointers; the section the link leads to is built when it arrives.
  //
  // THE SWITCH (a trial): with AGENTS_BELOW false, the sections below the first screen are not
  // built by agents; each simply arrives, softly, part after part, when it comes into view. The
  // opening still builds the first screen with agents. Set it to true to have the agents back
  // everywhere. To compare without editing: ?agents=1 or ?agents=0 in the address.
  var AGENTS_BELOW = false;
  try {
    var asked = (/[?&]agents=(\d)/.exec(location.search) || [])[1];
    if (asked) AGENTS_BELOW = asked === '1';
  } catch (e) {}
  var releaseBuilds = function () {};
  function initBuilds() {
    if (reduced || !('IntersectionObserver' in window)) return;
    var waiting = [];
    Object.keys(PLANS).forEach(function (sel) {
      if (sel === 'hero') return;
      var sec = $(sel);
      if (!sec) return;
      try { waiting.push({ sec: sec, plan: PLANS[sel](sec), done: false }); } catch (e) {}
    });
    // how fast the page is moving, in pixels a second, from the last two scroll events
    var pace = 0, lastY = window.pageYOffset, lastT = performance.now();
    window.addEventListener('scroll', function () {
      var now = performance.now(), y = window.pageYOffset, dt = now - lastT;
      if (dt > 4) { pace = Math.abs(y - lastY) / dt * 1000; lastY = y; lastT = now; }
      atEnd();
    }, { passive: true });
    function hurry() { return performance.now() - lastT < 160 && pace > 1500; }
    // where a link in the page is taking the visitor
    var dest = null, destTimer = 0;
    document.addEventListener('click', function (e) {
      var a = e.target && e.target.closest ? e.target.closest('a[href^="#"]') : null;
      var id = a ? a.getAttribute('href').slice(1) : '';
      var el = id ? document.getElementById(id) : null;
      if (!el) return;
      dest = el.closest('.sec') || el;
      clearTimeout(destTimer);
      destTimer = setTimeout(function () { dest = null; }, 2600);
    });
    function start(w) {
      if (w.done) return;
      var agents = AGENTS_BELOW || w.plan.always;
      // the footer waits for the page to come to rest, so that its agents are seen at work
      if (w.plan.always && hurry()) { setTimeout(function () { start(w); }, 140); return; }
      w.done = true;
      var parts = w.plan.parts.filter(Boolean);
      if (!agents || (!w.plan.always && ((dest && dest !== w.sec) || (!dest && hurry())))) {
        soften(parts, AGENTS_BELOW ? 55 : 75);
        setTimeout(function () { parts.forEach(unmark); }, 2100);
        return;
      }
      try {
        var layer = make('div', 'b-layer');
        w.sec.appendChild(layer);
        // The footer's agents work a fifth faster than the others would (1.14 against 0.95), and
        // its parts arrive a fifth faster with them (--br). A section the visitor has already
        // left is finished quickly.
        var quick = !!w.plan.always;
        if (quick) w.sec.style.setProperty('--br', '1.2');
        var B = Build(layer, w.sec, function () {
          var r = w.sec.getBoundingClientRect();
          return r.bottom < 0 || r.top > innerHeight ? 4 : (quick ? 1.14 : 0.95);
        });
        w.plan.script(B);
        B.run(parts, function () { if (quick) w.sec.style.removeProperty('--br'); });
      } catch (e) { parts.forEach(unmark); }
    }
    // Without agents, "Try it" and "Make it yours" do not arrive as a block. Each part arrives
    // when it comes into view itself, in reading order, a breath apart, in the way of its kind
    // (the panel fades in, the heading comes word by word out of a blur, text is wiped in, a
    // control rises, the picture is lifted), and a third slower than the agents would do it.
    var GENTLE = { '#try': 1, '#yours': 1 };
    var kicks = [], ends = [], unsent = [], allSent = false;
    function inView(el) { var r = el.getBoundingClientRect(); return r.height > 0 && r.top < innerHeight && r.bottom > 0; }
    // The end of the page. Nothing below can bring its last parts further up the window, and on
    // a tall one (a 4K screen, a screen stood on its side) the footer never reaches the line the
    // observers wait for. So whatever is in view there and still waiting starts now.
    function atEnd() {
      if (allSent || root.classList.contains('intro-on')) return;
      if (waiting.every(function (w) { return w.done; }) && !unsent.some(function (f) { return f(); })) { allSent = true; return; }
      if (innerHeight + window.pageYOffset < document.documentElement.scrollHeight - 6) return;
      waiting.forEach(function (w) { if (!w.done && inView(w.sec)) start(w); });
      ends.forEach(function (f) { f(); });
    }
    function gentle(w) {
      w.done = true;
      // a part that is not on show in this layout (the computer's frame on a phone) waits for nothing
      var parts = w.plan.parts.filter(function (p) {
        if (p && !p.el.getClientRects().length) { unmark(p); return false; }
        return !!p;
      });
      var queue = [], busy = false, left = parts.length;
      w.sec.style.setProperty('--br', '0.72');
      function arrive(p) {
        if (p.kind === 'fan') p.el.classList.remove('b-fold');
        else if (p.words) p.words.forEach(function (wd, i) { setTimeout(function () { wd.classList.add('b-in'); }, 85 * i); });
        else p.el.classList.add('b-in');
        setTimeout(function () { unmark(p); if (!--left) w.sec.style.removeProperty('--br'); }, 2700);
      }
      function next() {
        if (!queue.length || root.classList.contains('intro-on')) { busy = false; return; }
        busy = true;
        arrive(queue.shift());
        setTimeout(next, 150);
      }
      kicks.push(function () { if (!busy) next(); });
      function send(p) { if (p.sent) return; p.sent = true; each.unobserve(p.el); queue.push(p); }
      function go() {
        queue.sort(function (a, b) { return parts.indexOf(a) - parts.indexOf(b); });
        if (!busy) next();
      }
      var each = new IntersectionObserver(function (es) {
        es.forEach(function (e) {
          if (!e.isIntersecting) return;
          for (var i = 0; i < parts.length; i++) if (parts[i].el === e.target) send(parts[i]);
        });
        go();
      }, { rootMargin: '0px 0px -10% 0px', threshold: 0.12 });
      parts.forEach(function (p) { each.observe(p.el); });
      ends.push(function () { parts.forEach(function (p) { if (inView(p.el)) send(p); }); go(); });
      unsent.push(function () { return parts.some(function (p) { return !p.sent; }); });
    }
    if (!AGENTS_BELOW) waiting.forEach(function (w) { if (GENTLE['#' + w.sec.id]) gentle(w); });

    var io = new IntersectionObserver(function (es) {
      if (root.classList.contains('intro-on')) return;            // the opening has the stage
      es.forEach(function (e) {
        if (!e.isIntersecting) return;
        for (var i = 0; i < waiting.length; i++) if (waiting[i].sec === e.target) start(waiting[i]);
      });
    }, { rootMargin: '0px 0px -12% 0px', threshold: 0.08 });
    waiting.forEach(function (w) { if (!w.done) io.observe(w.sec); });
    // after the opening: whatever is already in view
    releaseBuilds = function () {
      kicks.forEach(function (k) { k(); });
      waiting.forEach(function (w) {
        if (w.done) return;
        var r = w.sec.getBoundingClientRect();
        if (r.top < innerHeight * 0.88 && r.bottom > 0) start(w);
      });
      atEnd();
    };
    window.addEventListener('resize', atEnd);
    setTimeout(atEnd, 400);
  }

  // ---------- The previews lean towards the pointer ----------
  function initTilt() {
    if (reduced || !media('(hover: hover)')) return;
    var mx = 0, my = 0, queued = false;
    window.addEventListener('mousemove', function (e) {
      mx = e.clientX / Math.max(1, innerWidth) - 0.5;
      my = e.clientY / Math.max(1, innerHeight) - 0.5;
      if (queued) return;
      queued = true;
      requestAnimationFrame(function () {
        queued = false;
        root.style.setProperty('--mx', mx.toFixed(3));
        root.style.setProperty('--my', my.toFixed(3));
      });
    }, { passive: true });
  }

  // ---------- Hero: the month in the drawn Mac window ----------
  function initMonth() {
    var grid = $('[data-month]');
    if (!grid) return;
    var pills = {
      3: [['c-blue', 'Standup']], 5: [['c-green', 'Run'], ['c-indigo', 'Spanish']], 7: [['c-orange', 'Movie']],
      10: [['c-blue', 'Design review']], 12: [['c-green', 'Gym']], 13: [['c-red', 'Dentist']], 14: [['c-green', 'Hike']],
      17: [['c-indigo', 'Workshop'], ['c-blue', 'Call with Mia']], 19: [['c-orange', 'Dinner']], 21: [['c-green', 'Run']],
      24: [['c-blue', 'Deep work']], 25: [['c-indigo', 'Workshop']], 26: [['c-blue', 'Design review'], ['c-red', 'Dentist']],
      27: [['c-green', 'Yoga'], ['c-orange', 'Dinner with Sam']], 28: [['c-green', 'Hike']], 29: [['c-orange', 'Movie']]
    };
    for (var i = 0; i < 35; i++) {
      var n = 2 + i;
      var out = n > 30;
      var cell = make('div', 'cell' + (out ? ' out' : (n === 27 ? ' today' : '')));
      cell.appendChild(make('b', '', String(out ? n - 30 : n)));
      var list = (!out && pills[n]) || [];
      for (var k = 0; k < list.length; k++) cell.appendChild(make('span', 'pillev ' + list[k][0], list[k][1]));
      grid.appendChild(cell);
    }
  }

  // ---------- Try it: a small quick add, read right here in the page ----------
  function initQuick() {
    var board = $('[data-board]');
    var form = $('[data-quick]');
    if (!board || !form) return;
    var input = form.elements.q;
    var msg = $('[data-quick-msg]');
    var chips = $$('[data-sug]');
    var H = 40, FIRST = 8, LAST = 21;
    var DN = ['Fri', 'Sat', 'Sun', 'Mon'];
    var DL = ['Friday', 'Saturday', 'Sunday', 'Monday'];
    var colours = ['c-orange', 'c-indigo', 'c-green', 'c-blue'];
    var added = 0;
    function say(text) { if (msg) msg.textContent = text; }

    var head = make('div', 'dhrow');
    var body = make('div', 'hrs');
    var gut = make('div', 'gut');
    for (var h = FIRST; h < LAST; h++) gut.appendChild(make('span', '', pad(h) + ':00'));
    body.appendChild(gut);
    var cols = [];
    for (var d = 0; d < 4; d++) {
      var dh = make('span', 'dh' + (d === 0 ? ' today' : ''), DN[d]);
      dh.appendChild(make('b', '', String(27 + d)));
      head.appendChild(dh);
      var col = make('div', 'col');
      cols.push(col);
      body.appendChild(col);
    }
    board.appendChild(head);
    board.appendChild(body);

    // What is on each day: { s, e (hours), el }. Events that overlap share the column's width
    // side by side, as in Mono; this small board holds up to MAXSIDE of them at one time.
    var days = [[], [], [], []];
    var MAXSIDE = 4;
    function lanes(list) {
      var sorted = list.slice().sort(function (a, b) { return a.s - b.s || a.e - b.e; });
      var groups = [], cur = null, end = -1;
      sorted.forEach(function (ev) {
        if (!cur || ev.s >= end) { cur = { items: [], ends: [] }; groups.push(cur); end = ev.e; }
        else end = Math.max(end, ev.e);
        var k = 0;
        while (cur.ends[k] > ev.s) k++;
        cur.ends[k] = ev.e;
        cur.items.push({ ev: ev, lane: k });
      });
      return groups;
    }
    function layout(day) {
      lanes(days[day]).forEach(function (g) {
        var n = g.ends.length;
        g.items.forEach(function (it) {
          it.ev.el.style.left = 'calc(' + (it.lane * 100 / n).toFixed(3) + '% + 3px)';
          it.ev.el.style.width = 'calc(' + (100 / n).toFixed(3) + '% - 6px)';
          it.ev.el.classList.toggle('n3', n >= 3);
        });
      });
    }
    function fits(day, s, e) {
      var most = 0;
      lanes(days[day].concat([{ s: s, e: e }])).forEach(function (g) { most = Math.max(most, g.ends.length); });
      return most <= MAXSIDE;
    }

    function put(day, start, hours, title, cls, time, fresh) {
      var el = make('div', 'ev ' + cls + (fresh ? ' new' : ''));
      el.style.top = (Math.round((start - FIRST) * H) + 1) + 'px';
      el.style.height = (Math.round(hours * H) - 3) + 'px';
      el.appendChild(make('b', '', title));
      el.appendChild(make('small', '', time));
      var old = $('.ev.new', board);
      if (fresh && old) old.classList.remove('new');
      cols[day].appendChild(el);
      days[day].push({ s: start, e: start + hours, el: el });
      layout(day);
      return el;
    }
    put(0, 8, 1, 'Yoga', 'c-green', '08:00');
    put(0, 9.5, 2, 'Deep work', 'c-blue', '09:30');
    put(0, 15, 1, 'Dentist', 'c-red', '15:00');
    put(1, 9, 3, 'Hike', 'c-green', '09:00');
    put(2, 9, 1, 'Run', 'c-green', '09:00');
    put(3, 10, 1, 'Standup', 'c-blue', '10:00');
    put(3, 14, 1.5, 'Spanish', 'c-indigo', '14:00');

    // A small, honest part of Mono's quick add: a day word, a time, and the rest is the title.
    function parse(raw) {
      var text = String(raw || '').trim();
      if (!text) return null;
      var t = text.toLowerCase();
      var day = 0, note = '';
      if (/day after tomorrow/.test(t)) day = 2;
      else if (/\b(tomorrow|tmrw)\b/.test(t)) day = 1;
      else if (/\bsat(urday)?\b/.test(t)) day = 1;
      else if (/\bsun(day)?\b/.test(t)) day = 2;
      else if (/\bmon(day)?\b/.test(t)) day = 3;
      else if (/\b(tue(s|sday)?|wed(nesday)?|thu(r|rs|rsday)?)\b/.test(t)) note = ' (this demo shows Fri–Mon)';
      var hour = 12, min = 0, ap = '';
      var m = /(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm)\b/.exec(t);
      if (m) ap = m[3];
      if (!m) m = /\bat\s+(\d{1,2})(?:[:.](\d{2}))?/.exec(t);
      if (!m) m = /(\d{1,2})[:.](\d{2})/.exec(t);
      if (!m) m = /(\d{1,2})/.exec(t);
      if (m) {
        hour = Number(m[1]);
        min = m[2] ? Number(m[2]) : 0;
        if (ap === 'pm' && hour < 12) hour += 12;
        else if (ap === 'am' && hour === 12) hour = 0;
        else if (!ap && hour < 8) hour += 12;
      }
      if (hour < FIRST || hour > LAST - 1) { hour = Math.max(FIRST, Math.min(LAST - 1, hour)); min = 0; }
      if (min > 59) min = 0;
      var title = text
        .replace(/\b(the\s+)?day after tomorrow\b|\b(tomorrow|tmrw|today|tonight|noon)\b/gi, ' ')
        .replace(/\b(on\s+|this\s+|next\s+)?(mon(day)?|tue(s|sday)?|wed(nesday)?|thu(r|rs|rsday)?|fri(day)?|sat(urday)?|sun(day)?)\b/gi, ' ')
        .replace(/(\bat\s+|@\s*)?\b\d{1,2}([:.]\d{2})?\s*(am|pm)?\b/gi, ' ')
        .replace(/\s+/g, ' ')
        .replace(/\s+(on|at)$/i, '')
        .trim();
      if (!title) title = 'New event';
      title = title.charAt(0).toUpperCase() + title.slice(1);
      return { day: day, hour: hour, min: min, start: hour + min / 60, title: title, time: pad(hour) + ':' + pad(min), note: note };
    }
    function free(p) { return !!p && fits(p.day, p.start, p.start + 1); }

    // The new event travels from where it was asked for (the field, or an example) to its hour.
    function glide(from, el, cls, title) {
      if (reduced || !from) return;
      var a = from.getBoundingClientRect(), b = el.getBoundingClientRect();
      if (!a.width || !b.width) return;
      var g = make('div', 'ev ghost ' + cls);
      g.appendChild(make('b', '', title));
      function place(r) {
        g.style.left = r.left + 'px'; g.style.top = r.top + 'px';
        g.style.width = r.width + 'px'; g.style.height = r.height + 'px';
      }
      place(a);
      document.body.appendChild(g);
      el.classList.add('wait');
      g.getBoundingClientRect();
      g.classList.add('go');
      place(b);
      setTimeout(function () { el.classList.remove('wait'); if (g.parentNode) g.parentNode.removeChild(g); }, 1020);
    }

    function add(raw, from) {
      var p = parse(raw);
      if (!p) return false;
      if (!free(p)) {
        say(DL[p.day] + ' at ' + p.time + ' is full: four events fit side by side on this small board. Mono itself has no limit.');
        return false;
      }
      var cls = colours[added++ % colours.length];
      var el = put(p.day, p.start, 1, p.title, cls, p.time, true);
      glide(from, el, cls, p.title);
      say('Added: ' + p.title + ' — ' + DL[p.day] + ', ' + p.time + p.note);
      return true;
    }

    // ---- The examples: always something that still has room on the board ----
    var pool = [
      'movie on Saturday at 7pm', 'coffee with Leo today at 4pm', 'call Mia on Monday at 10', 'brunch on Sunday at 11',
      'gym today at 6pm', 'lunch tomorrow at 1pm', 'team sync on Monday at 2pm', 'walk on Sunday at 5pm',
      'dinner today at 8pm', 'market on Saturday at 10', 'dentist on Monday at 9', 'museum on Sunday at 12',
      'lunch today at 1pm', 'haircut tomorrow at 3pm', 'piano on Monday at 7pm', 'call Mum on Sunday at 6pm',
      'call the bank today at 11', 'swim tomorrow at 5pm', 'lunch on Monday at 1pm', 'bake on Sunday at 2pm',
      'read today at 7pm', 'yoga tomorrow at 8am', 'review on Monday at 4pm', 'dinner on Sunday at 8pm',
      'walk today at 5pm', 'dinner on Saturday at 8pm', 'gym on Monday at 6pm'
    ];
    var at = 0;
    var shown = input.getAttribute('placeholder') || pool[0];
    // The next example that has room and is not on show already ('' when the board is full).
    function fresh() {
      for (var k = 0; k < pool.length; k++) {
        var ph = pool[(at + k) % pool.length];
        if (ph === shown || chips.some(function (c) { return c.getAttribute('data-sug') === ph; })) continue;
        if (free(parse(ph))) { at = (at + k + 1) % pool.length; return ph; }
      }
      return '';
    }
    function setChip(c, ph) {
      c.setAttribute('data-sug', ph);
      if (!ph) { c.hidden = true; return; }
      if (reduced) { c.textContent = ph; return; }
      c.classList.add('swap');
      setTimeout(function () { c.textContent = ph; c.classList.remove('swap'); }, 260);
    }
    chips.forEach(function (c) { c.setAttribute('data-sug', c.textContent); });

    // The field types examples by itself; Add with an empty field takes the one on show.
    var n = shown.length, dir = -1, hold = 30;
    function nextShown() {
      var ph = fresh();
      if (ph) shown = ph;
      n = 0; dir = 1; hold = 6;
      input.placeholder = reduced ? shown : '';
    }
    if (!reduced) {
      setInterval(function () {
        if (document.hidden || input.value) return;
        if (hold > 0) { hold--; return; }
        n += dir;
        if (n <= 0) { n = 0; dir = 1; hold = 4; var ph = fresh(); if (ph) shown = ph; }
        else if (n >= shown.length) { n = shown.length; dir = -1; hold = 28; }
        input.placeholder = shown.slice(0, n) + (dir === 1 ? '|' : '');
      }, 65);
    }
    // After each new event: the example just used, and any whose hour has filled up, change.
    function refresh(used) {
      chips.forEach(function (c) {
        var ph = c.getAttribute('data-sug');
        if (c === used || (ph && !free(parse(ph)))) setChip(c, fresh());
      });
      if (!free(parse(shown))) nextShown();
    }

    form.addEventListener('submit', function (e) {
      e.preventDefault();
      var own = input.value.trim();
      var ok = add(own || shown, input);
      input.value = '';
      if (!own) nextShown();
      if (ok) refresh(null);
    });
    chips.forEach(function (c) {
      c.addEventListener('click', function () {
        add(c.getAttribute('data-sug') || c.textContent, c);
        refresh(c);
      });
    });
  }

  // ---------- In motion: the small scenes that play on the card in front ----------
  // Each returns { start, stop } (or null with "reduce motion"): the carousel starts the scene of
  // the card in front while the section is on screen, and stops it when another card comes forward.

  // The assistant card: the question is typed, the assistant thinks, its answer runs in.
  function chatScene(root) {
    if (!root || reduced) return null;
    var me = $('.bub.me', root), ai = $('.bub.ai', root), ok = $('.bub.ok', root);
    if (!me || !ai || !ok) return null;
    var all = [me, ai, ok];
    // A bubble's words in two parts: written so far, and still to come (there, but unseen), so the
    // bubble has its full size from the first letter on.
    var parts = [me, ai].map(function (b) {
      var full = b.textContent;
      b.textContent = '';
      var on = make('span', 't-on', full), off = make('span', 't-off', '');
      b.appendChild(on); b.appendChild(off);
      return { full: full, on: on, off: off };
    });
    var timer = 0, run = 0;
    function set(p, k) { p.on.textContent = p.full.slice(0, k); p.off.textContent = p.full.slice(k); }
    function clear() { all.forEach(function (b) { b.classList.remove('in', 'typing', 'wait'); }); }
    function wait(ms, fn, token) { timer = setTimeout(function () { if (token === run) fn(); }, ms); }
    function type(p, k, ms, chunk, token, then) {
      set(p, k);
      if (k >= p.full.length) { then(); return; }
      wait(ms, function () { type(p, Math.min(p.full.length, k + chunk), ms, chunk, token, then); }, token);
    }
    function play() {
      var t = ++run;
      clearTimeout(timer);
      clear();
      root.classList.add('live');
      set(parts[0], 0); set(parts[1], 0);
      wait(400, function () {
        me.classList.add('in', 'typing');
        type(parts[0], 0, 55, 1, t, function () {
          wait(500, function () {
            me.classList.remove('typing');
            ai.classList.add('in', 'wait');
            wait(1200, function () {
              ai.classList.remove('wait');
              type(parts[1], 0, 24, 2, t, function () {
                wait(600, function () {
                  ok.classList.add('in');
                  wait(4500, function () { clear(); wait(600, play, t); }, t);
                }, t);
              });
            }, t);
          }, t);
        });
      }, t);
    }
    // When another card comes forward the talk simply stops where it is (it does not jump to
    // its end); it starts afresh the next time this card is in front.
    function stop() {
      run++;
      clearTimeout(timer);
      me.classList.remove('typing');
    }
    return { start: play, stop: stop };
  }

  // The languages card: one word in each of Mono's seven languages, in turn.
  function langScene(root) {
    if (!root || reduced) return null;
    var w = $('[data-lang-word]', root);
    if (!w) return null;
    var words = ['Today', 'Сегодня', 'Сьогодні', 'Heute', 'Aujourd’hui', 'Hoy', 'Vandaag'];
    var timer = 0, k = 0;
    function step() {
      w.classList.add('out');
      setTimeout(function () { k = (k + 1) % words.length; w.textContent = words[k]; w.classList.remove('out'); }, 460);
    }
    return {
      start: function () { clearInterval(timer); timer = setInterval(step, 1900); },
      stop: function () { clearInterval(timer); }
    };
  }

  // ---------- In motion: the clip carousel, round and round ----------
  function initReel() {
    var cards = $$('[data-cover] .reel');
    if (!cards.length) return;
    var N = cards.length;
    var title = $('[data-reel-title]');
    var text = $('[data-reel-text]');
    var dots = $$('[data-dots] .dot');
    var info = [
      ['Ask your assistant', 'Connect Claude or Cursor over MCP and ask about your day in plain words. It all runs on your computer.'],
      ['Type it the way you say it', 'Press ⌘K and write “dinner with Sam fri 7pm”. Mono reads dates, times and repeats in seven languages.'],
      ['Themes that bloom from your click', 'Light and dark, six palettes. The change spreads out from where you clicked, and the app icon follows.'],
      ['Focus, with sound around you', 'A focus timer, a Now mode and eight ambient sounds: rain, fireplace, forest, café, waves.'],
      ['Sync that only you can read', 'Pair your phone by scanning a QR code, no account needed. Your calendar is encrypted before it leaves the device.'],
      ['A sidebar you build yourself', 'Seventeen blocks: today, tasks, a focus timer, a note, a countdown and more. Switch on the ones you use.'],
      ['Sounds you choose', 'Three sound packs, and every sound has its own choice: done, added, moved, a reminder. Swap any of them for a file of your own, or switch it off.'],
      ['Speaks your language', 'Mono comes in English, Russian, Ukrainian, German, French, Spanish and Dutch, and quick add reads all seven.']
    ];
    var idx = 0;
    var last = [];
    var POS = ['p0', 'pp1', 'pp2', 'pp3', 'pp4', 'pm1', 'pm2', 'pm3', 'jump'];
    // The scene of each card, by the card's place in the row (cards without one: null).
    var scenes = cards.map(function (c) {
      return chatScene($('[data-chat]', c)) || langScene($('[data-langs]', c));
    });
    var playing = -1;
    var seen = !('IntersectionObserver' in window);
    function sync() {
      var want = seen ? idx : -1;
      if (want === playing) return;
      if (scenes[playing]) scenes[playing].stop();
      playing = want;
      if (scenes[playing]) scenes[playing].start();
    }

    function render() {
      for (var i = 0; i < N; i++) {
        var o = (((i - idx) % N) + N) % N;
        if (o > N / 2) o -= N;
        var jump = last[i] != null && Math.abs(last[i] - o) > 1;
        last[i] = o;
        var c = cards[i];
        for (var k = 0; k < POS.length; k++) c.classList.remove(POS[k]);
        c.classList.add(o === 0 ? 'p0' : (o > 0 ? 'pp' + o : 'pm' + (-o)));
        if (jump) c.classList.add('jump');
        c.setAttribute('aria-current', o === 0 ? 'true' : 'false');
        if (dots[i]) dots[i].classList.toggle('on', o === 0);
      }
      if (title && info[idx]) title.textContent = info[idx][0];
      if (text && info[idx]) text.textContent = info[idx][1];
      sync();
    }
    function go(n) { idx = ((n % N) + N) % N; render(); }

    // A card asked for at the point x of the window. Asking for a card at the side brings it to
    // the front. The card in front is asked for at the side only while it is still on its way
    // there (a second tap on the same spot, before the cards have settled): then the row turns
    // one more card that way, instead of nothing happening.
    var cover = $('[data-cover]');
    function side(x) {
      var r = cover.getBoundingClientRect(), mid = r.left + r.width / 2, half = cards[idx].offsetWidth / 2;
      return x > mid + half ? 1 : (x < mid - half ? -1 : 0);
    }
    function pick(i, x) {
      if (i < 0) return;
      if (i !== idx) go(i);
      else if (x != null && side(x)) go(idx + side(x));
    }
    // A finger: a tap on a card brings it forward, a swipe along the row turns it one card (to the
    // left: the next one). Both act on the touch itself. Safari on an iPhone may take a first tap
    // for a mere pointing-at, when something in the page changed at that moment (the cards play
    // little scenes), and send no click: the card lit up and stayed where it was. The click that
    // usually follows a tap is then left alone (`touched`). The page still scrolls up and down
    // from a finger on the cards (style.css: touch-action).
    var finger = null, touched = -1e4;
    function away(e) { return finger && e.pointerId === finger.id ? [e.clientX - finger.x, e.clientY - finger.y] : null; }
    cover.addEventListener('pointerdown', function (e) {
      finger = e.pointerType === 'mouse' || !e.isPrimary ? null : { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now(), card: e.target.closest ? e.target.closest('.reel') : null };
    });
    cover.addEventListener('pointermove', function (e) {
      var d = away(e);
      if (!d || finger.swiped || Math.abs(d[0]) < 36 || Math.abs(d[0]) < Math.abs(d[1]) * 1.2) return;
      finger.swiped = true;
      touched = performance.now();
      go(idx + (d[0] < 0 ? 1 : -1));
    });
    cover.addEventListener('pointerup', function (e) {
      var d = away(e), f = finger;
      finger = null;
      if (!d || f.swiped) return;
      if (Math.abs(d[0]) > 10 || Math.abs(d[1]) > 10 || performance.now() - f.t > 700) return;
      touched = performance.now();
      pick(cards.indexOf(f.card), e.clientX);
    });
    cover.addEventListener('pointercancel', function () { finger = null; });
    cards.forEach(function (c, i) {
      c.addEventListener('click', function (e) {
        if (performance.now() - touched < 700) return;          // the touch has done it already
        pick(i, e.detail ? e.clientX : null);                    // from the keyboard: no place
      });
    });
    var prev = $('[data-reel-prev]');
    var next = $('[data-reel-next]');
    if (prev) prev.addEventListener('click', function () { go(idx - 1); });
    if (next) next.addEventListener('click', function () { go(idx + 1); });
    if (!seen) {
      new IntersectionObserver(function (es) {
        seen = es[es.length - 1].isIntersecting;
        sync();
      }, { threshold: 0.25 }).observe($('[data-cover]'));
    }
    render();
  }

  // ---------- Good questions: an answer opens and closes smoothly ----------
  // <details> jumps open by itself. Here the box's height is animated between "question only" and
  // "question and answer"; a second click while it moves turns it round from where it is.
  function initFaq() {
    if (reduced) return;
    var items = [];
    $$('.faq details').forEach(function (d) {
      var s = $('summary', d);
      if (!s || !d.animate) return;
      var it = { d: d, s: s, anim: null, closing: false };
      items.push(it);
      s.addEventListener('click', function (e) {
        e.preventDefault();
        var open = !d.open || it.closing;
        // One answer at a time: the others fold away, and the page follows the question just
        // opened, so its first line never slides out of sight when a long answer above closes.
        var above = 0;
        if (open) {
          items.forEach(function (o) {
            if (o === it || !o.d.open || o.closing) return;
            if (o.d.compareDocumentPosition(d) & Node.DOCUMENT_POSITION_FOLLOWING) above += o.d.offsetHeight - shut(o);
            move(o, false);
          });
        }
        var to = move(it, open);
        if (!open) return;
        var top = d.getBoundingClientRect().top - above;
        var room = innerHeight - 20;
        if (top < 96 || top + to > room) follow(Math.min(top - 96, Math.max(top + to - room, top < 96 ? top - 96 : 0)), 620);
      });
    });
    // The page moves by dy with the same easing as the boxes, frame by frame (the browser's own
    // smooth scrolling ran to a different beat and the two fought).
    var following = 0;
    function follow(dy, ms) {
      var y0 = window.pageYOffset, t0 = performance.now(), id = ++following;
      function step(now) {
        if (id !== following) return;
        var u = Math.min(1, (now - t0) / ms), e = u < 0.5 ? 2 * u * u : 1 - Math.pow(-2 * u + 2, 2) / 2;
        window.scrollTo({ top: y0 + dy * e, behavior: 'instant' });
        if (u < 1) requestAnimationFrame(step);
      }
      requestAnimationFrame(step);
    }
    function shut(it) { return it.s.offsetHeight + (it.d.offsetHeight - it.d.clientHeight); }
    function move(it, open) {
      var d = it.d;
      var from = d.offsetHeight;
      if (it.anim) it.anim.cancel();
      d.classList.add('anim');
      d.classList.toggle('opening', open);
      d.classList.toggle('closing', !open);
      it.closing = !open;
      var to;
      if (open) { d.open = true; to = d.offsetHeight; } else to = shut(it);
      it.anim = d.animate({ height: [from + 'px', to + 'px'] }, { duration: Math.min(700, 380 + Math.abs(to - from) * 0.7), easing: 'cubic-bezier(.4, 0, .2, 1)' });
      it.anim.onfinish = function () {
        it.anim = null; it.closing = false;
        d.open = open;
        d.classList.remove('anim', 'opening', 'closing');
      };
      return to;
    }
  }

  // ---------- Make it yours: the backdrop video ----------
  // The picture of Mono there is a still (one per theme; style.css cross-fades them). Only the
  // video behind it runs. It is fetched once the page itself has loaded, for the frame on show
  // (the computer's or the phone's), and plays while that frame is near the screen. With "reduce
  // motion" or data saving on it is never fetched: the blurred first frame stays, which is also
  // what the app shows then.
  // The cards' pictures are asked for lazily. But a card standing off to the side, and the second
  // copy in a strip that loops, are cut off by their frames, and the browser would fetch them only
  // at the moment they show. So all of them are fetched as the visitor comes near the cards.
  function initReelPictures() {
    var cover = $('[data-cover]');
    var ims = $$('.reel img[loading="lazy"]');
    if (!cover || !ims.length) return;
    function fetchAll() { ims.forEach(function (im) { if (im.getClientRects().length) im.loading = 'eager'; }); }
    if (!('IntersectionObserver' in window)) { fetchAll(); return; }
    var io = new IntersectionObserver(function (es) {
      if (es.some(function (e) { return e.isIntersecting; })) { io.disconnect(); fetchAll(); }
    }, { rootMargin: '900px 0px' });
    io.observe(cover);
  }

  function initClips() {
    var stages = $$('[data-stage]');
    if (!stages.length) return;
    var saving = !!(navigator.connection && navigator.connection.saveData);
    if (reduced || saving) return;
    var near = [];
    var loaded = document.readyState === 'complete';
    function update() {
      stages.forEach(function (st, i) {
        var v = $('video', st);
        if (!v) return;
        var onShow = st.getClientRects().length > 0;       // the computer's frame or the phone's
        if (onShow && loaded && !v.getAttribute('src')) v.setAttribute('src', v.getAttribute('data-src'));
        if (!v.getAttribute('src')) return;
        if (onShow && near[i] && !document.hidden) {
          var p = v.play();
          if (p && p.catch) p.catch(function () {});
        } else v.pause();
      });
    }
    if (!loaded) window.addEventListener('load', function () { loaded = true; update(); });
    if ('IntersectionObserver' in window) {
      var io = new IntersectionObserver(function (es) {
        es.forEach(function (e) { near[stages.indexOf(e.target)] = e.isIntersecting; });
        update();
      }, { rootMargin: '300px 0px' });
      stages.forEach(function (st) { io.observe(st); });
    } else stages.forEach(function (st, i) { near[i] = true; });
    document.addEventListener('visibilitychange', update);
    window.addEventListener('resize', update);
    update();
  }

  // ---------- Download: mark the visitor's system ----------
  // Only the browser's own description of the device is read; nothing leaves the page.
  function detectOS() {
    var ua = navigator.userAgent || '';
    var p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
    if (/iPhone|iPad|iPod|Android/i.test(ua)) return 'web';
    if (/^Win/i.test(p) || /Windows NT/.test(ua)) return 'win';
    // iPadOS calls itself a Mac; its touch screen gives it away.
    if (/^Mac/i.test(p) || /Mac OS X/.test(ua)) return navigator.maxTouchPoints > 1 ? 'web' : 'mac';
    return 'web';
  }

  function initDownload() {
    var os = detectOS();
    var card = $('.plat[data-os="' + os + '"]');
    if (card) card.classList.add('mine');
    var main = $('[data-dl-main]');
    var label = $('[data-dl-label]');
    var file = card && $('[data-dl]', card);
    if (main && label && file && (os === 'mac' || os === 'win')) {
      main.href = file.href;
      label.textContent = os === 'mac' ? 'Download for Mac' : 'Download for Windows';
    }
  }

  function init() {
    initIntro();
    initMid();
    initTheme();
    initTilt();
    initMonth();
    initQuick();
    initReel();
    initFaq();
    initClips();
    initReelPictures();
    initDownload();
    initBuilds();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
