/* Mono website: theme, language (EN/RU), scroll reveals, the animated product tour and
   the legal pages' table of contents. No network requests, no cookies, no tracking.
   Loaded in <head> (not deferred) so the theme and language are set before first paint.
   The only thing ever stored is the theme or language you pick yourself, in this browser. */
(function () {
  'use strict';

  var root = document.documentElement;
  var LANG_KEY = 'mono-site.lang';
  var THEME_KEY = 'mono-site.theme';

  function load(key) { try { return localStorage.getItem(key); } catch (e) { return null; } }
  function save(key, value) { try { localStorage.setItem(key, value); } catch (e) {} }
  function media(q) { return !!(window.matchMedia && window.matchMedia(q).matches); }

  // A share or sync pairing link opened on the home page: hand it to the web app (web/). The calendar
  // (or the pairing code) stays in the #fragment, which browsers never send to the server.
  if (root.getAttribute('data-page') === 'home' && /^#(share|sync)=/.test(location.hash)) {
    location.replace('web/' + location.hash);
    return;
  }

  // ---------- Theme: your choice, else the system's, else dark ----------
  var theme = load(THEME_KEY);
  if (theme !== 'light' && theme !== 'dark') theme = media('(prefers-color-scheme: light)') ? 'light' : 'dark';
  root.setAttribute('data-theme', theme);

  // ---------- Language: ?lang=, then the #en-/#ru- anchor, then your choice, then the browser ----------
  function pickLang() {
    var q = /[?&]lang=(en|ru)\b/.exec(location.search);
    if (q) return q[1];
    var h = /^#(en|ru)-/.exec(location.hash);
    if (h) return h[1];
    var saved = load(LANG_KEY);
    if (saved === 'en' || saved === 'ru') return saved;
    var list = (navigator.languages && navigator.languages.length) ? navigator.languages : [navigator.language || 'en'];
    for (var i = 0; i < list.length; i++) {
      var l = String(list[i]).toLowerCase();
      if (l.indexOf('ru') === 0) return 'ru';
      if (l.indexOf('en') === 0) return 'en';
    }
    return 'en';
  }
  var lang = pickLang();
  root.setAttribute('data-lang', lang);
  root.lang = lang;
  root.classList.add('js');
  var reduced = media('(prefers-reduced-motion: reduce)');
  if (!reduced) root.classList.add('motion-ok');

  var STR = {
    en: { toLight: 'Switch to light theme', toDark: 'Switch to dark theme' },
    ru: { toLight: 'Включить светлую тему', toDark: 'Включить тёмную тему' }
  };

  var listeners = []; // called after a language change

  // Jump (no smooth scrolling) to an element, below the sticky header.
  function jumpTo(el) {
    try { el.scrollIntoView({ block: 'start', behavior: 'instant' }); } catch (e) { el.scrollIntoView(true); }
  }

  // ---------- Translated attributes: data-ru-<attr>="…" next to the English attr ----------
  function applyAttrs() {
    var els = document.querySelectorAll('[data-tr]');
    for (var i = 0; i < els.length; i++) {
      var el = els[i];
      var attrs = el.attributes;
      for (var j = attrs.length - 1; j >= 0; j--) {
        var name = attrs[j].name;
        if (name.indexOf('data-ru-') !== 0) continue;
        var target = name.slice(8);
        var enName = 'data-en-' + target;
        if (!el.hasAttribute(enName)) {
          el.setAttribute(enName, target === 'text' ? el.textContent : (el.getAttribute(target) || ''));
        }
        var value = el.getAttribute('data-' + lang + '-' + target);
        if (target === 'text') el.textContent = value;
        else el.setAttribute(target, value);
      }
    }
  }

  function syncLangButtons() {
    var btns = document.querySelectorAll('[data-set-lang]');
    for (var i = 0; i < btns.length; i++) {
      btns[i].setAttribute('aria-pressed', String(btns[i].getAttribute('data-set-lang') === lang));
    }
  }

  function syncThemeUI() {
    var t = root.getAttribute('data-theme');
    var btns = document.querySelectorAll('[data-theme-toggle]');
    for (var i = 0; i < btns.length; i++) {
      btns[i].setAttribute('aria-label', t === 'light' ? STR[lang].toDark : STR[lang].toLight);
    }
    var meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', t === 'light' ? '#F5F5F7' : '#121214');
  }

  // After a switch, keep the address in step with the language, so a reload shows the one
  // picked last: pickLang() puts ?lang= and an #en-/#ru- anchor before the saved choice.
  function syncUrl() {
    var search = location.search.replace(/([?&])lang=(en|ru)\b&?/, '$1').replace(/[?&]$/, '');
    var hash = location.hash.replace(/^#(en|ru)-/, '#' + lang + '-');
    if (search === location.search && hash === location.hash) return;
    try { history.replaceState(history.state, '', location.pathname + search + hash); } catch (e) {}
  }

  function setLang(next) {
    if (next === lang) return;
    var keep = currentSectionId(); // legal pages: stay on the same section
    lang = next;
    root.setAttribute('data-lang', lang);
    root.lang = lang;
    save(LANG_KEY, lang);
    syncUrl();
    applyAttrs();
    syncLangButtons();
    syncThemeUI();
    for (var i = 0; i < listeners.length; i++) listeners[i]();
    if (keep) {
      var target = document.getElementById(lang + '-' + keep);
      if (target) jumpTo(target);
    }
  }

  function setTheme(next, x, y) {
    function apply() {
      root.setAttribute('data-theme', next);
      syncThemeUI();
    }
    save(THEME_KEY, next);
    if (!document.startViewTransition || reduced) { apply(); return; }
    // Circular reveal from the button, like the app.
    root.classList.add('vt-theme');
    var vt = document.startViewTransition(apply);
    vt.ready.then(function () {
      var r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      root.animate(
        { clipPath: ['circle(0px at ' + x + 'px ' + y + 'px)', 'circle(' + r + 'px at ' + x + 'px ' + y + 'px)'] },
        { duration: 700, easing: 'cubic-bezier(.32, .72, 0, 1)', pseudoElement: '::view-transition-new(root)' }
      );
    }).catch(function () {});
    vt.finished.then(done, done);
    function done() { root.classList.remove('vt-theme'); }
  }

  // ---------- Reveal on scroll ----------
  function initReveal() {
    var els = document.querySelectorAll('.reveal');
    if (!('IntersectionObserver' in window) || reduced) {
      for (var i = 0; i < els.length; i++) els[i].classList.add('in');
      return;
    }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); }
      });
    }, { rootMargin: '0px 0px -6% 0px', threshold: 0.08 });
    for (var j = 0; j < els.length; j++) io.observe(els[j]);
  }

  // ---------- Product tour ----------
  var WD = {
    en: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
    ru: ['Вс', 'Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб']
  };
  var WD_LONG = {
    en: ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'],
    ru: ['Воскресенье', 'Понедельник', 'Вторник', 'Среда', 'Четверг', 'Пятница', 'Суббота']
  };
  var MONTH = {
    en: ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
    ru: ['Январь', 'Февраль', 'Март', 'Апрель', 'Май', 'Июнь', 'Июль', 'Август', 'Сентябрь', 'Октябрь', 'Ноябрь', 'Декабрь']
  };
  var MONTH_OF = {
    en: MONTH.en,
    ru: ['января', 'февраля', 'марта', 'апреля', 'мая', 'июня', 'июля', 'августа', 'сентября', 'октября', 'ноября', 'декабря']
  };
  var GREET = { en: ['Good morning', 'Good afternoon', 'Good evening'], ru: ['Доброе утро', 'Добрый день', 'Добрый вечер'] };
  var MINI_DOW = { en: ['M', 'T', 'W', 'T', 'F', 'S', 'S'], ru: ['П', 'В', 'С', 'Ч', 'П', 'С', 'В'] };
  var PHRASE = { en: 'lunch tomorrow 1pm', ru: 'обед завтра в 13' };

  function pad(n) { return (n < 10 ? '0' : '') + n; }
  function addDays(d, n) { return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n); }

  function initTour() {
    var mock = document.querySelector('.mock');
    if (!mock) return;
    var tour = mock.closest('.tour');
    var qa = mock.querySelector('.mk-qa');
    var txt = mock.querySelector('.mk-qa-text');
    var ev = mock.querySelector('.mk-new');
    var toast = mock.querySelector('.mk-toast');
    var heads = mock.querySelectorAll('.mk-dh');
    var cols = mock.querySelectorAll('.mk-col');
    var nowLine = mock.querySelector('.mk-now');
    var nowLabel = mock.querySelector('.mk-nowlabel');
    var hourLabels = mock.querySelectorAll('.mk-hours span:not(.mk-nowlabel)');
    var pauseBtn = document.querySelector('.tour-pause');

    // Dates. Wide screens show the Week view the switcher has selected: Monday to Sunday, like
    // the mini-calendar and the app's default week. The columns hold fixed sets of events (k2
    // is today's, with the now line; k3 is tomorrow's, where quick add puts the lunch), so CSS
    // `order` moves each set to its day of the week. On a Sunday the week starts on Sunday (the
    // app's other week start), so tomorrow is always in view. Narrow screens hide the switcher
    // and show today and the days around it, in a row (the classes in style.css hide k0, k6…).
    var narrow = window.matchMedia ? window.matchMedia('(max-width: 760px)') : null;

    function renderDates() {
      var now = new Date();
      var today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
      var week = !(narrow && narrow.matches);
      var ws = today.getDay() === 0 ? 0 : 1; // the week's first day: 0 Sunday, 1 Monday
      var t = (today.getDay() - ws + 7) % 7; // today's place in the week: 0…5
      for (var i = 0; i < heads.length; i++) {
        var p = week ? (t + i - 2 + 7) % 7 : i; // where set k<i> goes on screen
        var d = addDays(today, week ? p - t : i - 2);
        var we = d.getDay() === 0 || d.getDay() === 6;
        heads[i].querySelector('.mk-dn').textContent = WD[lang][d.getDay()];
        heads[i].querySelector('.mk-dd').textContent = d.getDate();
        heads[i].classList.toggle('we', we);
        heads[i].style.order = week ? String(p + 1) : '';
        if (cols[i]) {
          cols[i].classList.toggle('we', we);
          cols[i].style.order = week ? String(p + 1) : '';
          // The entrance cascade runs left to right, whatever the order.
          if (week) cols[i].style.setProperty('--k', String(p));
          else cols[i].style.removeProperty('--k');
        }
      }
      mock.querySelector('.mk-month').textContent = MONTH[lang][today.getMonth()];
      mock.querySelector('.mk-title .yr').textContent = today.getFullYear();
      var h = now.getHours();
      mock.querySelector('.mk-greet').textContent = GREET[lang][h >= 5 && h < 12 ? 0 : h >= 12 && h < 18 ? 1 : 2];
      mock.querySelector('.mk-date').textContent = lang === 'ru'
        ? WD_LONG.ru[today.getDay()] + ', ' + today.getDate() + ' ' + MONTH_OF.ru[today.getMonth()]
        : WD_LONG.en[today.getDay()] + ', ' + today.getDate() + ' ' + MONTH_OF.en[today.getMonth()];
      renderMini(today, ws);
    }

    // The sidebar's month, starting on the same day as the week.
    function renderMini(today, ws) {
      var grid = mock.querySelector('.mk-mini-g');
      var title = mock.querySelector('.mk-mini-t');
      if (!grid) return;
      title.textContent = MONTH[lang][today.getMonth()] + ' ' + today.getFullYear();
      var first = new Date(today.getFullYear(), today.getMonth(), 1);
      var offset = (first.getDay() - ws + 7) % 7;
      var days = new Date(today.getFullYear(), today.getMonth() + 1, 0).getDate();
      var cells = Math.ceil((offset + days) / 7) * 7;
      var dow = MINI_DOW[lang]; // Monday first
      if (ws === 0) dow = dow.slice(6).concat(dow.slice(0, 6));
      var html = '';
      for (var i = 0; i < 7; i++) html += '<span class="dow">' + dow[i] + '</span>';
      for (var c = 0; c < cells; c++) {
        var d = addDays(first, c - offset);
        var cls = d.getMonth() !== today.getMonth() ? 'out' : (d.getDate() === today.getDate() ? 'today' : '');
        html += '<span' + (cls ? ' class="' + cls + '"' : '') + '>' + d.getDate() + '</span>';
      }
      grid.innerHTML = html;
    }

    // The red now line: the real time when it falls inside the visible hours (8:00-18:00).
    function placeNow() {
      var d = new Date();
      var h = d.getHours() + d.getMinutes() / 60;
      var real = h >= 8 && h < 17.9;
      var pos = real ? h : 11 + 20 / 60;
      var top = 'calc(' + (pos - 8).toFixed(3) + ' * var(--hh))';
      nowLine.style.top = top;
      nowLabel.style.top = 'calc(' + (Math.max(pos, 8.25) - 8).toFixed(3) + ' * var(--hh))';
      nowLabel.textContent = pad(d.getHours()) + ':' + pad(d.getMinutes());
      nowLabel.hidden = !real;
      for (var i = 0; i < hourLabels.length; i++) {
        var hour = 8 + i;
        hourLabels[i].style.visibility = real && Math.abs(hour - pos) < 0.3 ? 'hidden' : '';
      }
    }

    renderDates();
    placeNow();
    setInterval(placeNow, 30000);
    if (narrow) {
      if (narrow.addEventListener) narrow.addEventListener('change', renderDates);
      else if (narrow.addListener) narrow.addListener(renderDates);
    }

    // Animation state
    var STOP = {};
    var gen = 0;
    var userPaused = false;
    var visible = false;
    var started = false;

    function paused() { return userPaused || !visible || document.hidden; }

    // Waits `ms` of unpaused time; rejects if the loop was restarted meanwhile.
    function wait(ms, g) {
      return new Promise(function (resolve, reject) {
        var left = ms;
        var last = Date.now();
        (function tick() {
          if (g !== gen) { reject(STOP); return; }
          var t = Date.now();
          if (!paused()) left -= t - last;
          last = t;
          if (left <= 0) { resolve(); return; }
          setTimeout(tick, Math.min(Math.max(left, 16), 100));
        })();
      });
    }

    function clear() {
      qa.classList.remove('open', 'has-res', 'enter');
      txt.textContent = '';
      ev.classList.remove('show');
      toast.classList.remove('show');
    }

    function finalState() {
      qa.classList.add('open', 'has-res');
      qa.classList.remove('enter');
      txt.textContent = PHRASE[lang];
      ev.classList.add('show');
      toast.classList.remove('show');
    }

    async function loop(g) {
      for (;;) {
        clear();
        await wait(1100, g);
        qa.classList.add('open');
        await wait(700, g);
        var s = PHRASE[lang];
        for (var i = 1; i <= s.length; i++) {
          txt.textContent = s.slice(0, i);
          await wait(48 + Math.random() * 70 + (s.charAt(i - 1) === ' ' ? 70 : 0), g);
        }
        await wait(320, g);
        qa.classList.add('has-res');
        await wait(1300, g);
        qa.classList.add('enter');
        await wait(240, g);
        qa.classList.remove('open', 'has-res', 'enter');
        ev.classList.add('show');
        await wait(300, g);
        toast.classList.add('show');
        await wait(2600, g);
        toast.classList.remove('show');
        await wait(3400, g);
        ev.classList.remove('show');
        await wait(1000, g);
      }
    }

    function restart() {
      gen++;
      if (reduced) { finalState(); return; }
      if (!started) { clear(); return; }
      loop(gen).catch(function () {});
    }

    clear();
    if (reduced) finalState();

    function onVisible() {
      if (started) return;
      started = true;
      mock.classList.add('is-in');
      if (!reduced) {
        var g = ++gen;
        wait(900, g).then(function () { return loop(g); }).catch(function () {});
      }
    }

    if ('IntersectionObserver' in window) {
      new IntersectionObserver(function (entries) {
        visible = entries[entries.length - 1].isIntersecting;
        if (visible) onVisible();
      }, { threshold: 0.2 }).observe(tour || mock);
    } else {
      visible = true;
      onVisible();
    }

    if (pauseBtn) {
      pauseBtn.addEventListener('click', function () {
        userPaused = !userPaused;
        pauseBtn.classList.toggle('paused', userPaused);
        mock.classList.toggle('is-paused', userPaused);
        root.classList.toggle('motion-paused', userPaused);
      });
    }

    listeners.push(function () { renderDates(); restart(); });
  }

  // ---------- Legal pages: table of contents and #s7-style anchors ----------
  function activeArticle() {
    return document.querySelector('.doc[data-l="' + lang + '"]');
  }

  // The section (s1, s2, …) at the top of the screen, to keep it across a language switch.
  function currentSectionId() {
    var art = activeArticle();
    if (!art) return null;
    var hs = art.querySelectorAll('.prose h2[id]');
    var id = null;
    for (var i = 0; i < hs.length; i++) {
      if (hs[i].getBoundingClientRect().top < 140) id = hs[i].id.replace(/^(en|ru)-/, '');
    }
    return id;
  }

  function initDoc() {
    if (!document.querySelector('.doc')) return;

    function goToHash() {
      var m = /^#(s\d+)$/.exec(location.hash);
      if (!m) return;
      var el = document.getElementById(lang + '-' + m[1]);
      if (el) jumpTo(el);
    }
    goToHash();
    window.addEventListener('hashchange', goToHash);

    var ticking = false;
    function markToc() {
      ticking = false;
      var art = activeArticle();
      if (!art) return;
      var id = currentSectionId();
      var links = art.querySelectorAll('.toc a');
      for (var i = 0; i < links.length; i++) {
        var on = id && links[i].getAttribute('href') === '#' + lang + '-' + id;
        links[i].classList.toggle('on', !!on);
        if (on) links[i].setAttribute('aria-current', 'location');
        else links[i].removeAttribute('aria-current');
      }
    }
    window.addEventListener('scroll', function () {
      if (!ticking) { ticking = true; requestAnimationFrame(markToc); }
    }, { passive: true });
    listeners.push(markToc);
    markToc();

    // Close the mobile contents list after a jump.
    var mobile = document.querySelectorAll('.toc-m');
    for (var i = 0; i < mobile.length; i++) {
      mobile[i].addEventListener('click', function (e) {
        if (e.target.closest('a')) this.removeAttribute('open');
      });
    }
  }

  // ---------- Download: mark the visitor's system ----------
  // Only the browser's own description of the device is read; nothing leaves the page.
  function detectOS() {
    var ua = navigator.userAgent || '';
    var p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
    if (/iPhone|iPad|iPod|Android/i.test(ua)) return '';
    if (/^Win/i.test(p) || /Windows NT/.test(ua)) return 'win';
    // iPadOS calls itself a Mac; its touch screen gives it away.
    if (/^Mac/i.test(p) || /Mac OS X/.test(ua)) return navigator.maxTouchPoints > 1 ? '' : 'mac';
    return '';
  }

  function initDownload() {
    var os = detectOS();
    var card = os && document.querySelector('.dl-card[data-os="' + os + '"]');
    if (!card) return; // other systems: the buttons lead to the Download section
    card.classList.add('mine');
    var btn = card.querySelector('.dl-btn');
    btn.classList.remove('btn-glass', 'glass');
    btn.classList.add('btn-primary');
    // The hero's and the final call's button download for this system directly…
    var mains = document.querySelectorAll('[data-dl-main]');
    for (var i = 0; i < mains.length; i++) {
      mains[i].href = btn.href;
      var labels = mains[i].querySelectorAll('[data-dl-label]');
      for (var j = 0; j < labels.length; j++) labels[j].hidden = labels[j].getAttribute('data-dl-label') !== os;
    }
    // …and then show the one-line first-launch note while the file downloads.
    document.addEventListener('click', function (e) {
      if (!e.target.closest('[data-dl-main]')) return;
      setTimeout(function () {
        try { card.scrollIntoView({ block: 'center', behavior: reduced ? 'auto' : 'smooth' }); } catch (err) { card.scrollIntoView(); }
      }, 250);
    });
  }

  // ---------- Wire up ----------
  function init() {
    applyAttrs();
    syncLangButtons();
    syncThemeUI();

    document.addEventListener('click', function (e) {
      var langBtn = e.target.closest('[data-set-lang]');
      if (langBtn) { setLang(langBtn.getAttribute('data-set-lang')); return; }
      var themeBtn = e.target.closest('[data-theme-toggle]');
      if (themeBtn) {
        var r = themeBtn.getBoundingClientRect();
        var next = root.getAttribute('data-theme') === 'light' ? 'dark' : 'light';
        setTheme(next, r.left + r.width / 2, r.top + r.height / 2);
      }
    });

    initReveal();
    initTour();
    initDoc();
    initDownload();

    if (/\[(AUTHOR NAME|CONTACT EMAIL|WEBSITE URL|REPO URL|RELEASES URL|SOURCE CODE URL|HOSTING PROVIDER|SYNC RELAY PROVIDER|COUNTRY\/JURISDICTION|LIABILITY CAP)\]/.test(root.innerHTML)) {
      console.warn('Mono website: this page still contains placeholders such as https://github.com/pr1ludius/mono. See README.md before publishing.');
    }
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
