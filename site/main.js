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
  var themeListeners = [];

  function syncThemeUI() {
    var btn = $('[data-theme-toggle]');
    if (btn) btn.setAttribute('aria-label', theme === 'light' ? 'Switch to dark theme' : 'Switch to light theme');
    var meta = $('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', theme === 'light' ? '#E9F1FF' : '#060914');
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
    var H = 40, FIRST = 8, LAST = 21;
    var DN = ['Fri', 'Sat', 'Sun', 'Mon'];
    var DL = ['Friday', 'Saturday', 'Sunday', 'Monday'];
    var colours = ['c-orange', 'c-indigo', 'c-green', 'c-blue'];
    var added = 0;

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

    function put(day, start, hours, title, cls, time, fresh) {
      var el = make('div', 'ev ' + cls + (fresh ? ' new' : ''));
      el.style.top = (Math.round((start - FIRST) * H) + 1) + 'px';
      el.style.height = (Math.round(hours * H) - 3) + 'px';
      el.appendChild(make('b', '', title));
      el.appendChild(make('small', '', time));
      var old = $('.ev.new', board);
      if (fresh && old) old.classList.remove('new');
      cols[day].appendChild(el);
    }
    put(0, 8, 1, 'Yoga', 'c-green', '08:00');
    put(0, 9.5, 2, 'Deep work', 'c-blue', '09:30');
    put(0, 15, 1, 'Dentist', 'c-red', '15:00');
    put(1, 9, 3, 'Hike', 'c-green', '09:00');
    put(2, 9, 1, 'Run', 'c-green', '09:00');
    put(3, 10, 1, 'Standup', 'c-blue', '10:00');
    put(3, 14, 1.5, 'Spanish', 'c-indigo', '14:00');

    function add(raw) {
      var text = String(raw || '').trim();
      if (!text) return;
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
      var time = pad(hour) + ':' + pad(min);
      put(day, hour + min / 60, 1, title, colours[added++ % colours.length], time, true);
      if (msg) msg.textContent = 'Added: ' + title + ' — ' + DL[day] + ', ' + time + note;
    }

    // The field types examples by itself; Add with an empty field takes the one on show.
    var phrases = ['movie on Saturday at 7pm', 'lunch tomorrow at 1pm', 'gym today at 6pm', 'call Mia on Monday at 10'];
    var shown = phrases[0];
    if (!reduced) {
      var i = 0, n = phrases[0].length, dir = -1, hold = 30;
      setInterval(function () {
        if (document.hidden || input.value) return;
        if (hold > 0) { hold--; return; }
        n += dir;
        if (n <= 0) { n = 0; dir = 1; i = (i + 1) % phrases.length; hold = 4; }
        else if (n >= phrases[i].length) { n = phrases[i].length; dir = -1; hold = 28; }
        shown = phrases[i];
        input.placeholder = phrases[i].slice(0, n) + (dir === 1 ? '|' : '');
      }, 65);
    }

    form.addEventListener('submit', function (e) {
      e.preventDefault();
      add(input.value || shown);
      input.value = '';
    });
    $$('[data-sug]').forEach(function (b) {
      b.addEventListener('click', function () { add(b.textContent); });
    });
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
      ['Glass that feels alive', 'Water on the glass, ink smoke or a violet storm under the panels. They answer your taps and rest when you look away.']
    ];
    var idx = 0;
    var last = [];
    var POS = ['p0', 'pp1', 'pp2', 'pp3', 'pm1', 'pm2', 'jump'];

    function render() {
      for (var i = 0; i < N; i++) {
        var o = (((i - idx) % N) + N) % N;
        if (o > 3) o -= N;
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
    }
    function go(n) { idx = ((n % N) + N) % N; render(); }

    cards.forEach(function (c, i) { c.addEventListener('click', function () { go(i); }); });
    var prev = $('[data-reel-prev]');
    var next = $('[data-reel-next]');
    if (prev) prev.addEventListener('click', function () { go(idx - 1); });
    if (next) next.addEventListener('click', function () { go(idx + 1); });
    render();
  }

  // ---------- Make it yours: the screen recording ----------
  // One clip for computers and one for phones, each in a light and a dark version. Only the one
  // that is on show is fetched, and only once the section is near.
  function initClips() {
    var clips = $$('[data-clip]');
    if (!clips.length) return;
    var near = false;
    var phone = window.matchMedia ? window.matchMedia('(max-width: 700px)') : null;

    function current() {
      var want = phone && phone.matches ? 'phone' : 'desk';
      for (var i = 0; i < clips.length; i++) if (clips[i].getAttribute('data-clip') === want) return clips[i];
      return clips[0];
    }

    function sync(fade) {
      var cur = current();
      cur.poster = cur.getAttribute('data-' + theme + '-poster') || '';
      clips.forEach(function (v) { if (v !== cur && !v.paused) v.pause(); });
      if (!near) return;
      var src = cur.getAttribute('data-' + theme);
      if (cur.getAttribute('data-now') === src) {
        if (cur.paused && !reduced) play(cur);
        return;
      }
      var at = cur.currentTime || 0;
      function swap() {
        cur.setAttribute('data-now', src);
        cur.src = src;
        cur.muted = true;
        cur.addEventListener('loadeddata', function once() {
          cur.removeEventListener('loadeddata', once);
          try { if (at && isFinite(cur.duration)) cur.currentTime = at % cur.duration; } catch (e) {}
          cur.classList.remove('swap');
        });
        if (reduced) { cur.controls = true; cur.classList.remove('swap'); cur.load(); } else play(cur);
      }
      if (fade && cur.getAttribute('data-now')) { cur.classList.add('swap'); setTimeout(swap, 300); } else swap();
    }
    function play(v) {
      var p = v.play();
      if (p && p.catch) p.catch(function () {});
    }

    sync(false);
    themeListeners.push(function () { sync(true); });
    if (phone) {
      var onSize = function () { sync(false); };
      if (phone.addEventListener) phone.addEventListener('change', onSize);
      else if (phone.addListener) phone.addListener(onSize);
    }
    var section = document.getElementById('yours');
    if ('IntersectionObserver' in window && section) {
      new IntersectionObserver(function (entries) {
        var on = entries[entries.length - 1].isIntersecting;
        if (on) { near = true; sync(false); } else clips.forEach(function (v) { if (!v.paused) v.pause(); });
      }, { rootMargin: '500px 0px' }).observe(section);
    } else {
      near = true;
      sync(false);
    }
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
    initTheme();
    initTilt();
    initMonth();
    initQuick();
    initReel();
    initClips();
    initDownload();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
