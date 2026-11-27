// Mono's moving backgrounds (see backdrop.rs). A video plays in a <video> (muted unless its
// look's "Video sound" is on); a GIF or an animated WebP is decoded into frames once and drawn
// on a canvas, so its speed can change. Installed once per page as window.__monoBg; `monoIdb`
// (IndexedDB, web) comes before this.
//
// Energy: nothing runs while the window is hidden or not focused (html.idle), and Battery
// saver (html.low-power) or the system's "Reduce motion" show the first frame, still. A
// video's sound fades out (0.4 s) before it pauses and fades back in when it plays again.
(function () {
  if (window.__monoBg) return;
  const root = document.documentElement;
  const reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  // Decoded frames may use at most this much memory (smaller on small devices).
  const BUDGET = (navigator.deviceMemory && navigator.deviceMemory <= 4 ? 64 : 150) * 1024 * 1024;
  let report = () => {};
  let gen = 0;          // bumped by every load: results of an older one are thrown away
  let key = null;       // the file being shown (reported with errors)
  let player = null;
  let speed = 1, paused = false;
  // Sound of a video: wanted, its gain (0–1), and whether it may start without a click (the
  // apps allow it; a browser wants a click or key on the page first, then it is `heard`).
  let sound = false, gain = 0, free = false, heard = false, listening = false;
  const FADE = 400;
  const mayHear = () => free || heard || !!(navigator.userActivation && navigator.userActivation.hasBeenActive);
  const onGesture = () => {
    heard = true;
    listening = false;
    removeEventListener('pointerdown', onGesture, true);
    removeEventListener('keydown', onGesture, true);
    if (sound) update();
  };
  // The first click or key lets the sound in (only listened for while sound waits for it).
  const awaitGesture = () => {
    if (listening) return;
    listening = true;
    addEventListener('pointerdown', onGesture, true);
    addEventListener('keydown', onGesture, true);
  };

  const mode = () => {
    if (root.classList.contains('low-power') || (reduce && reduce.matches)) return 'still';
    if (paused || document.hidden || root.classList.contains('idle')) return 'hold';
    // Round 37 — energy: three minutes without input (html.untouched, ui::Root) and it slows
    // to a stop and holds there, as the drift and the effects do; any input and it eases back
    // up to speed (`nap`). A video playing its sound plays on.
    if (root.classList.contains('untouched') && !(sound && gain > 0.004 && mayHear())) return 'nap';
    return 'play';
  };
  // The speed's share while a player naps (1 → 0 over NAP_OUT ms) and wakes (0 → 1, NAP_IN ms),
  // eased; `at(now)` says where it is, `to(goal, now, live)` turns it round from where it is.
  const NAP_OUT = 1600, NAP_IN = 900;
  const napper = () => {
    const n = { k: 1, goal: 1, k0: 1, t0: 0 };
    n.at = (now) => {
      if (n.k === n.goal) return n.k;
      const span = (n.goal ? NAP_IN : NAP_OUT) * Math.abs(n.goal - n.k0);
      const x = span > 0 ? Math.min(1, Math.max(0, (now - n.t0) / span)) : 1;
      n.k = x >= 1 ? n.goal : n.k0 + (n.goal - n.k0) * x * x * (3 - 2 * x);
      return n.k;
    };
    // (live: it was running till now; else it goes on from where it held.)
    n.to = (goal, now, live) => { if (live) n.at(now); n.goal = goal; n.k0 = n.k; n.t0 = now; };
    return n;
  };
  const update = () => { if (player) player.apply(mode(), speed); };
  new MutationObserver(update).observe(root, { attributes: true, attributeFilter: ['class'] });
  if (reduce && reduce.addEventListener) reduce.addEventListener('change', update);
  document.addEventListener('visibilitychange', update);

  const box = () => document.querySelector('.backdrop .bg-anim');
  const teardown = () => {
    if (player) { player.destroy(); player = null; }
    const b = box();
    if (b) b.replaceChildren();
  };
  const fail = (my, e) => {
    if (my !== gen) return;
    teardown();
    root.dataset.anim = 'failed';
    report({ t: 'error', e: typeof e === 'string' ? e : 'decode', k: key || '' });
  };

  // ---- players ----
  function framesPlayer(canvas, frames, delays) {
    const ctx = canvas.getContext('2d');
    const total = delays.reduce((a, b) => a + b, 0) || 1;
    let i = 0, acc = 0, last = 0, timer = 0, spd = 1;
    const nap = napper();
    const draw = (k) => { ctx.clearRect(0, 0, canvas.width, canvas.height); ctx.drawImage(frames[k], 0, 0); };
    // Time runs `spd` times faster (times the nap's share); frames due in the meantime are
    // skipped, not queued.
    const advance = () => {
      const now = performance.now(), k0 = nap.k, k = nap.at(now);
      acc = (acc + (now - last) * spd * (k0 + k) / 2) % (total * 4);
      last = now;
      let moved = false;
      while (acc >= delays[i]) { acc -= delays[i]; i = (i + 1) % frames.length; moved = true; }
      if (moved) draw(i);
    };
    // (Napping, it stops once still; while the speed turns, a look at least every 100 ms.)
    const schedule = () => {
      if (nap.k === 0 && nap.goal === 0) return;
      const k = Math.max(nap.k, 0.05), turning = nap.k !== nap.goal;
      timer = setTimeout(tick, Math.max(16, Math.min(turning ? 100 : Infinity, (delays[i] - acc) / (spd * k))));
    };
    const tick = () => { timer = 0; advance(); schedule(); };
    return {
      apply(m, s) {
        const live = !!timer;
        if (timer) { clearTimeout(timer); timer = 0; advance(); }
        spd = s;
        const now = performance.now();
        if (m === 'play' || m === 'nap') {
          const g = m === 'nap' ? 0 : 1;
          if (!live || nap.goal !== g) nap.to(g, now, live);
          if (frames.length > 1) { last = now; schedule(); }
        } else if (m === 'still') {
          nap.k = nap.goal = nap.k0 = 1;
          if (i !== 0 || acc !== 0) { i = 0; acc = 0; draw(0); }
        }
      },
      destroy() { clearTimeout(timer); timer = 0; for (const f of frames) if (f.close) f.close(); },
    };
  }

  function videoPlayer(v) {
    let still = false, waiting = null, dog = 0, seen = -1, fadeT = 0, dead = false;
    // The volume eases to `to` over FADE ms (muted at 0); `then` runs once it got there. A new
    // fade drops the old one with its `then` (a pause that is no longer wanted).
    const fade = (to, then) => {
      if (fadeT) { clearInterval(fadeT); fadeT = 0; }
      const from = v.muted ? 0 : v.volume;
      const end = () => { if (to <= 0) v.muted = true; if (then) then(); };
      if (Math.abs(from - to) < 0.004) { if (to > 0) { v.volume = to; v.muted = false; } end(); return; }
      if (to > 0 && v.muted) { v.volume = 0; v.muted = false; }
      const t0 = performance.now();
      fadeT = setInterval(() => {
        const k = Math.min(1, (performance.now() - t0) / FADE), e = k * k * (3 - 2 * k);
        try { v.volume = Math.max(0, Math.min(1, from + (to - from) * e)); } catch (x) {}
        if (k >= 1) { clearInterval(fadeT); fadeT = 0; end(); }
      }, 30);
    };
    // A browser that pauses a video unmuted without a click: quiet again, on it plays, and the
    // sound comes with the next click or key.
    v.addEventListener('pause', () => {
      if (dead || v.muted || mode() !== 'play') return;
      if (fadeT) { clearInterval(fadeT); fadeT = 0; }
      v.muted = true;
      heard = false;
      awaitGesture();
      const p = v.play();
      if (p && p.catch) p.catch(() => {});
    });
    const halt = (m) => {
      unwatch();
      v.pause();
      if (m === 'still' && !still) { still = true; try { v.currentTime = 0; } catch (e) {} }
    };
    // WebKit can stop a looping WebM on its last frame: still "playing", never "ended", time
    // standing still, and no event says so. While it plays, a look every 0.7 s: time that
    // hasn't moved at the very end starts the loop again (where the file's length is unknown,
    // the end of what has been read counts).
    const end = () => {
      if (isFinite(v.duration) && v.duration > 0) return v.duration;
      const b = v.buffered;
      return b && b.length ? b.end(b.length - 1) : Infinity;
    };
    const watch = () => {
      const t = v.currentTime;
      if (t === seen && t > 0 && !v.paused && t >= end() - 0.25) {
        try { v.currentTime = 0; } catch (e) {}
        const p = v.play();
        if (p && p.catch) p.catch(() => {});
        seen = -1;
        return;
      }
      seen = t;
    };
    const unwatch = () => { if (dog) { clearInterval(dog); dog = 0; } seen = -1; };
    // Round 37 — napping (see `mode`): the playback rate eases down to a tenth, then the video
    // pauses; waking, it eases up from there. (Browsers take rates down to about 0.07.)
    const nap = napper(), FLOOR = 0.1;
    let rate = 1, rampT = 0;
    const setRate = (k) => { try { v.playbackRate = rate * Math.max(FLOOR, k); } catch (e) {} };
    const unramp = () => { if (rampT) { clearInterval(rampT); rampT = 0; } };
    const ramp = () => {
      if (rampT) return;
      rampT = setInterval(() => {
        const k = nap.at(performance.now());
        if (nap.goal === 0 && k <= FLOOR) { unramp(); nap.k = 0; halt('hold'); return; }
        setRate(k);
        if (k === nap.goal) unramp();
      }, 80);
    };
    return {
      apply(m, s) {
        rate = s;
        v.defaultPlaybackRate = s;
        if (m === 'play' || m === 'nap') {
          const g = m === 'nap' ? 0 : 1, now = performance.now(), live = !v.paused;
          if (!live || nap.goal !== g) nap.to(g, now, live);
          // Already at rest: it stays paused.
          if (g === 0 && nap.k === 0) { unramp(); fade(0); halt('hold'); return; }
          setRate(nap.k);
          if (nap.k !== g) ramp();
          still = false;
          if (!dog) dog = setInterval(watch, 700);
          const p = v.play();
          // Autoplay refused (rare for a muted video): start with the next click or key.
          if (p && p.catch) p.catch(() => {
            if (waiting) return;
            waiting = () => { removeEventListener('pointerdown', waiting, true); removeEventListener('keydown', waiting, true); waiting = null; update(); };
            addEventListener('pointerdown', waiting, true);
            addEventListener('keydown', waiting, true);
          });
          if (sound && !mayHear()) awaitGesture();
          fade(sound && mayHear() ? gain : 0);
          return;
        }
        unramp();
        if (m === 'still') nap.k = nap.goal = nap.k0 = 1;
        v.playbackRate = s * Math.max(FLOOR, nap.k);
        if (!v.muted && !v.paused && v.volume > 0.004) {
          // The sound goes first, then the picture stops.
          fade(0, () => halt(m));
        } else {
          fade(0);
          halt(m);
        }
      },
      destroy() {
        dead = true;
        unramp();
        if (fadeT) { clearInterval(fadeT); fadeT = 0; }
        v.muted = true;
        unwatch();
        if (waiting) { removeEventListener('pointerdown', waiting, true); removeEventListener('keydown', waiting, true); }
        v.pause();
        v.removeAttribute('src');
        try { v.load(); } catch (e) {}
        if (v._url) URL.revokeObjectURL(v._url);
      },
    };
  }

  // ---- decoding ----
  const gifDelay = (ms) => (ms > 10 ? ms : 100);   // like browsers: 0–10 ms means 100 ms

  // Frame size: enough to cover the window at its pixel density, never enlarged; smaller
  // (and, if still too much, every n-th frame) to stay within the memory budget. Every frame
  // is still decoded whole, so the work has a limit too (about a minute of 1080p frames).
  const WORK = 2e9;
  function plan(w, h, n) {
    if (!(w > 0 && h > 0) || w > 8192 || h > 8192 || w * h > 36e6 || n > 5000 || w * h * n > WORK) throw 'too_large';
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const vw = (innerWidth + 80) * dpr, vh = (innerHeight + 80) * dpr;
    const bytes = (k) => Math.max(1, Math.round(w * k)) * Math.max(1, Math.round(h * k)) * 4;
    let s = Math.min(1, Math.max(vw / w, vh / h));
    if (bytes(s) * n > BUDGET) s = Math.sqrt(BUDGET / (n * w * h * 4));
    const floor = Math.min(1, 480 / Math.max(w, h));
    let step = 1;
    if (s < floor) { s = floor; step = Math.ceil((bytes(s) * n) / BUDGET); }
    return { w: Math.max(1, Math.round(w * s)), h: Math.max(1, Math.round(h * s)), step };
  }

  // Collects frames (every `step`-th, durations of skipped ones added to the kept one).
  // Frames are made from pixel data (an ImageData copy), not from a canvas that is drawn on
  // again right after: WebKit sometimes took the next frame's content that way. `made`
  // lists every frame made, so a decode given up half-way can close them (see load).
  function collector(p, onFirst, made) {
    const frames = [], delays = [];
    let k = 0;
    const opts = (w, h) => (w === p.w && h === p.h ? undefined : { resizeWidth: p.w, resizeHeight: p.h, resizeQuality: 'medium' });
    return {
      frames, delays,
      // src: an ImageData or a VideoFrame (ImageDecoder), or a function making one (only
      // called for frames that are kept).
      async add(src, ms) {
        if (k++ % p.step === 0) {
          if (typeof src === 'function') src = src();
          const w = src.displayWidth || src.width, h = src.displayHeight || src.height;
          let bmp;
          if (window.createImageBitmap) {
            const o = opts(w, h);
            bmp = await (o ? createImageBitmap(src, o) : createImageBitmap(src));
          } else {
            const c = canvasOf(w, h);
            c.getContext('2d').putImageData(src, 0, 0);
            bmp = c;
            if (w !== p.w || h !== p.h) { bmp = canvasOf(p.w, p.h); bmp.getContext('2d').drawImage(c, 0, 0, p.w, p.h); }
          }
          frames.push(bmp);
          made.push(bmp);
          delays.push(ms);
          if (frames.length === 1) onFirst(p.w, p.h, bmp);
        } else {
          delays[delays.length - 1] += ms;
        }
      },
    };
  }
  const canvasOf = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; };
  // A moment for the page between frames (a message, unlike a timer, isn't slowed down
  // while the window is in the background).
  const yields = [];
  const chan = new MessageChannel();
  chan.port1.onmessage = () => { const r = yields.shift(); if (r) r(); };
  const breathe = () => new Promise((r) => { yields.push(r); chan.port2.postMessage(0); });
  // …given whenever ~10 ms of work went by (frames differ a lot in size), and the place to
  // notice a decode that is no longer wanted.
  const pacer = (stale) => {
    let since = performance.now();
    return async () => {
      if (performance.now() - since < 10) return;
      await breathe();
      if (stale()) throw 'stale';
      since = performance.now();
    };
  };

  // WebCodecs (Chromium, Edge / WebView2): decoded by the browser.
  async function viaImageDecoder(buf, mime, onFirst, stale, made) {
    const dec = new ImageDecoder({ data: buf, type: mime });
    try {
      await dec.tracks.ready;
      await dec.completed;
      const track = dec.tracks.selectedTrack;
      const n = Math.max(1, track ? track.frameCount : 1);
      const first = await dec.decode({ frameIndex: 0 });
      const p = plan(first.image.displayWidth, first.image.displayHeight, n);
      const out = collector(p, onFirst, made);
      for (let i = 0; i < n; i++) {
        const r = i === 0 ? first : await dec.decode({ frameIndex: i });
        try { await out.add(r.image, gifDelay((r.image.duration || 0) / 1000)); } finally { r.image.close(); }
        if (stale()) throw 'stale';
      }
      return out;
    } finally {
      dec.close();
    }
  }

  // GIF89a / GIF87a, decoded here (WebKit has no ImageDecoder).
  function parseGif(u8) {
    const sig = String.fromCharCode.apply(null, u8.subarray(0, 6));
    if (sig !== 'GIF89a' && sig !== 'GIF87a') throw 'decode';
    const W = u8[6] | (u8[7] << 8), H = u8[8] | (u8[9] << 8), pf = u8[10];
    let p = 13, gct = null;
    if (pf & 0x80) { const n = 2 << (pf & 7); gct = u8.subarray(p, p + 3 * n); p += 3 * n; }
    const frames = [];
    let gce = { disposal: 0, delay: 0, trans: -1 };
    const skip = () => { while (p < u8.length && u8[p] !== 0) p += u8[p] + 1; p++; };
    while (p < u8.length) {
      const b = u8[p++];
      if (b === 0x3b) break;                                     // trailer
      if (b === 0x21) {                                          // extension
        const label = u8[p++];
        if (label === 0xf9 && u8[p] >= 4) {
          const f = u8[p + 1];
          gce = { disposal: (f >> 2) & 7, delay: (u8[p + 2] | (u8[p + 3] << 8)) * 10, trans: f & 1 ? u8[p + 4] : -1 };
        }
        skip();
      } else if (b === 0x2c) {                                   // image
        if (p + 9 > u8.length) break;
        const x = u8[p] | (u8[p + 1] << 8), y = u8[p + 2] | (u8[p + 3] << 8);
        const w = u8[p + 4] | (u8[p + 5] << 8), h = u8[p + 6] | (u8[p + 7] << 8), f = u8[p + 8];
        p += 9;
        let lct = null;
        if (f & 0x80) { const n = 2 << (f & 7); lct = u8.subarray(p, p + 3 * n); p += 3 * n; }
        const minCode = u8[p++];
        const start = p;
        skip();
        // A file cut off inside the frame ends where the file ends.
        frames.push({ x, y, w, h, ct: lct || gct, interlaced: !!(f & 0x40), minCode, start, end: Math.min(p, u8.length), ...gce });
        gce = { disposal: 0, delay: 0, trans: -1 };
      } else {
        break;
      }
    }
    return { W, H, frames };
  }

  // LZW: the frame's sub-blocks → one colour index per pixel.
  const prefix = new Uint16Array(4096), suffix = new Uint8Array(4096), stack = new Uint8Array(4097);
  function lzw(u8, fr, out) {
    const minCode = fr.minCode;
    if (minCode < 1 || minCode > 11) return 0;
    const clear = 1 << minCode, eoi = clear + 1;
    let size = minCode + 1, mask = (1 << size) - 1, next = eoi + 1;
    for (let i = 0; i < clear; i++) { prefix[i] = 0; suffix[i] = i; }
    let old = -1, first = 0, acc = 0, bits = 0, op = 0;
    let p = fr.start, left = 0;                                   // left: bytes left in this sub-block
    const npix = out.length;
    while (op < npix) {
      while (bits < size) {
        // The frame's data ends (or the file does): what was decoded is all there is.
        if (left === 0) { if (p >= fr.end || u8[p] === 0) return op; left = u8[p++]; }
        if (p >= fr.end) return op;
        acc |= u8[p++] << bits; bits += 8; left--;
      }
      let code = acc & mask;
      acc >>>= size; bits -= size;
      if (code === clear) { size = minCode + 1; mask = (1 << size) - 1; next = eoi + 1; old = -1; continue; }
      if (code === eoi) break;
      if (old === -1) {
        if (code >= clear) return op;
        out[op++] = code; old = code; first = code;
        continue;
      }
      const inCode = code;
      let sp = 0;
      if (code >= next) { if (code > next) return op; stack[sp++] = first; code = old; }
      while (code >= clear) { stack[sp++] = suffix[code]; code = prefix[code]; }
      first = code;
      stack[sp++] = first;
      while (sp > 0 && op < npix) out[op++] = stack[--sp];
      if (next < 4096) {
        prefix[next] = old; suffix[next] = first; next++;
        if (next === mask + 1 && size < 12) { size++; mask = (1 << size) - 1; }
      }
      old = inCode;
    }
    return op;
  }

  async function viaGif(u8, onFirst, stale, made) {
    const g = parseGif(u8);
    if (!g.frames.length) throw 'decode';
    const W = g.W || g.frames[0].w, H = g.H || g.frames[0].h;
    const p = plan(W, H, g.frames.length);
    // A frame is drawn only where it covers the picture, and is never much bigger than it: a
    // damaged file can claim 65535 × 65535 pixels in a few bytes.
    const maxPx = Math.min(36e6, Math.max(4 * W * H, 1 << 16));
    const out = collector(p, onFirst, made);
    const pause = pacer(stale);
    const px = new Uint8ClampedArray(W * H * 4);
    let saved = null, prev = null;
    const grey = new Uint8Array(768);
    for (let i = 0; i < 256; i++) grey[3 * i] = grey[3 * i + 1] = grey[3 * i + 2] = i;
    for (let n = 0; n < g.frames.length; n++) {
      const fr = g.frames[n];
      // What the previous frame asked to leave behind.
      if (prev && prev.disposal === 2) {
        for (let y = Math.max(0, prev.y); y < Math.min(H, prev.y + prev.h); y++) px.fill(0, (y * W + Math.max(0, prev.x)) * 4, (y * W + Math.min(W, prev.x + prev.w)) * 4);
      } else if (prev && prev.disposal === 3 && saved) {
        px.set(saved);
      }
      if (fr.disposal === 3) saved = px.slice();
      // Entirely off the picture: nothing to draw.
      const shown = fr.w > 0 && fr.h > 0 && fr.x < W && fr.y < H;
      if (shown && fr.w * fr.h > maxPx) throw 'too_large';
      const idx = new Uint8Array(shown ? fr.w * fr.h : 0);
      if (shown) { lzw(u8, fr, idx); await pause(); }
      const ct = fr.ct || grey, nc = ct.length / 3;
      // Interlaced rows come in four passes.
      const rowOf = (r) => {
        if (!fr.interlaced) return r;
        const a = Math.ceil(fr.h / 8), b = Math.ceil((fr.h - 4) / 8), c = Math.ceil((fr.h - 2) / 4);
        if (r < a) return r * 8;
        if (r < a + b) return (r - a) * 8 + 4;
        if (r < a + b + c) return (r - a - b) * 4 + 2;
        return (r - a - b - c) * 2 + 1;
      };
      for (let r = 0; shown && r < fr.h; r++) {
        if ((r & 63) === 63) await pause();
        const y = fr.y + rowOf(r);
        if (y >= H) continue;
        for (let c = 0; c < fr.w; c++) {
          const x = fr.x + c;
          if (x >= W) break;
          const k = idx[r * fr.w + c];
          if (k === fr.trans || k >= nc) continue;
          const o = (y * W + x) * 4;
          px[o] = ct[3 * k]; px[o + 1] = ct[3 * k + 1]; px[o + 2] = ct[3 * k + 2]; px[o + 3] = 255;
        }
      }
      await out.add(() => new ImageData(px.slice(), W, H), gifDelay(fr.delay));
      prev = fr;
      if (stale()) throw 'stale';
      await pause();
    }
    return out;
  }

  // Animated WebP, taken apart here: each frame's own bitstream becomes a small still WebP the
  // browser can decode, then frames are placed and blended like the format says.
  const str4 = (u8, p) => String.fromCharCode(u8[p], u8[p + 1], u8[p + 2], u8[p + 3]);
  const le24 = (u8, p) => u8[p] | (u8[p + 1] << 8) | (u8[p + 2] << 16);
  const le32 = (u8, p) => (le24(u8, p) + u8[p + 3] * 16777216);
  function chunks(u8, from, to) {
    const out = [];
    let p = from;
    while (p + 8 <= to) {
      const size = le32(u8, p + 4), end = Math.min(to, p + 8 + size + (size & 1));
      out.push({ id: str4(u8, p), body: p + 8, size, raw: u8.subarray(p, end) });
      p = end;
    }
    return out;
  }
  function stillWebp(u8, f) {
    const parts = chunks(u8, f.data, f.end);
    const alph = parts.find((c) => c.id === 'ALPH');
    const img = parts.find((c) => c.id === 'VP8 ' || c.id === 'VP8L');
    if (!img) throw 'decode';
    const list = [];
    if (img.id === 'VP8 ' && alph) {
      const x = new Uint8Array(18);
      x.set([86, 80, 56, 88, 10, 0, 0, 0, 0x10]);                 // "VP8X", size 10, alpha
      const w = f.w - 1, h = f.h - 1;
      x.set([w & 255, (w >> 8) & 255, (w >> 16) & 255, h & 255, (h >> 8) & 255, (h >> 16) & 255], 12);
      list.push(x, alph.raw);
    }
    list.push(img.raw);
    const len = 4 + list.reduce((a, b) => a + b.length, 0);
    const head = new Uint8Array(12);
    head.set([82, 73, 70, 70, len & 255, (len >> 8) & 255, (len >> 16) & 255, (len >>> 24) & 255, 87, 69, 66, 80]);
    return new Blob([head, ...list], { type: 'image/webp' });
  }
  async function viaWebp(u8, onFirst, stale, made) {
    if (str4(u8, 0) !== 'RIFF' || str4(u8, 8) !== 'WEBP') throw 'decode';
    let W = 0, H = 0;
    const frames = [];
    for (const c of chunks(u8, 12, u8.length)) {
      if (c.id === 'VP8X') { W = 1 + le24(u8, c.body + 4); H = 1 + le24(u8, c.body + 7); }
      if (c.id === 'ANMF') {
        const b = c.body;
        frames.push({ x: 2 * le24(u8, b), y: 2 * le24(u8, b + 3), w: 1 + le24(u8, b + 6), h: 1 + le24(u8, b + 9),
          delay: le24(u8, b + 12), noBlend: !!(u8[b + 15] & 2), dispose: !!(u8[b + 15] & 1), data: b + 16, end: b + c.size });
      }
    }
    if (!frames.length) {                                         // a still WebP
      const bmp = await createImageBitmap(new Blob([u8], { type: 'image/webp' }));
      const p = plan(bmp.width, bmp.height, 1), out = collector(p, onFirst, made);
      const c = canvasOf(bmp.width, bmp.height), cx = c.getContext('2d');
      cx.drawImage(bmp, 0, 0);
      bmp.close();
      await out.add(cx.getImageData(0, 0, c.width, c.height), 100);
      return out;
    }
    const p = plan(W, H, frames.length);
    const out = collector(p, onFirst, made);
    const pause = pacer(stale);
    const full = canvasOf(W, H), ctx = full.getContext('2d', { willReadFrequently: true });
    for (let n = 0; n < frames.length; n++) {
      const f = frames[n];
      const bmp = await createImageBitmap(stillWebp(u8, f));
      if (f.noBlend) ctx.clearRect(f.x, f.y, f.w, f.h);
      ctx.drawImage(bmp, f.x, f.y);
      bmp.close();
      await out.add(() => ctx.getImageData(0, 0, W, H), gifDelay(f.delay));
      if (f.dispose) ctx.clearRect(f.x, f.y, f.w, f.h);
      if (stale()) throw 'stale';
      await pause();
    }
    return out;
  }

  // `made` (optional) gets every frame made, also those of a decode that stops half-way.
  async function decode(buf, mime, onFirst, stale, made) {
    made = made || [];
    if (window.ImageDecoder && !window.__monoNoImageDecoder) {
      let ok = false;
      try { ok = await ImageDecoder.isTypeSupported(mime); } catch (e) {}
      if (ok) return viaImageDecoder(buf, mime, onFirst, stale, made);
    }
    const u8 = new Uint8Array(buf);
    if (mime === 'image/gif') return viaGif(u8, onFirst, stale, made);
    if (mime === 'image/webp') return viaWebp(u8, onFirst, stale, made);
    throw 'decode';
  }
  const closeAll = (list) => { for (const f of list) if (f && f.close) f.close(); list.length = 0; };

  // ---- loading ----
  // o = { key, mime, url }: `url` on the desktop (served by the app), else IndexedDB.
  async function load(o) {
    const my = ++gen;
    key = o.key;
    teardown();
    root.dataset.anim = 'loading';
    const stale = () => my !== gen;
    // What this load made, cleaned up on every way out but success.
    const made = [];
    let vid = null, kept = false, size = 0;
    try {
      let blob = null;
      if (!o.url) {
        // The file, or (kept in a private window, which can't store files) its bytes.
        const v = await monoIdb('readonly', (st) => st.get(o.key));
        blob = v instanceof Blob ? v : v && v.buf ? new Blob([v.buf], { type: v.type || o.mime }) : null;
        if (!blob) throw 'missing';
        size = blob.size;
      } else {
        // The app's copy may be gone (deleted by hand): then the glow shows, quietly.
        const probe = await fetch(o.url, { headers: { Range: 'bytes=0-0' } }).catch(() => null);
        if (!probe || !probe.ok) throw 'missing';
        const m = /\/(\d+)\s*$/.exec(probe.headers.get('Content-Range') || '');
        size = m ? +m[1] : 0;
      }
      if (stale()) return;
      const holder = box();
      if (!holder) throw 'missing';
      if (o.mime.startsWith('video/')) {
        const v = (vid = document.createElement('video'));
        v.muted = true; v.defaultMuted = true; v.loop = true; v.playsInline = true;
        v.setAttribute('muted', ''); v.setAttribute('playsinline', ''); v.setAttribute('aria-hidden', 'true');
        v.disablePictureInPicture = true;
        v.preload = 'auto';
        const src = o.url || (v._url = URL.createObjectURL(blob));
        // No answer at all (slow, or held back while the window is hidden) is not a broken file.
        await firstFrame(v, src, 'slow');
        if (stale()) { videoPlayer(v).destroy(); return; }
        holder.replaceChildren(v);
        player = videoPlayer(v);
        kept = true;
        const read = o.url
          ? (a, n) => fetch(o.url, { headers: { Range: 'bytes=' + a + '-' + (a + n - 1) } }).then((r) => r.arrayBuffer()).then((b) => new Uint8Array(b))
          : (a, n) => blob.slice(a, a + n).arrayBuffer().then((b) => new Uint8Array(b));
        describe(my, v, o, read, size);
      } else {
        const buf = o.url ? await (await fetch(o.url)).arrayBuffer() : await blob.arrayBuffer();
        if (!buf.byteLength) throw 'missing';
        if (stale()) return;
        const canvas = document.createElement('canvas');
        canvas.setAttribute('aria-hidden', 'true');
        // The first frame shows while the rest is still being decoded.
        const onFirst = (w, h, bmp) => {
          if (stale()) return;
          canvas.width = w; canvas.height = h;
          canvas.getContext('2d').drawImage(bmp, 0, 0);
          holder.replaceChildren(canvas);
          root.dataset.anim = 'ready';
        };
        const anim = await decode(buf, o.mime, onFirst, stale, made);
        if (stale()) { closeAll(made); return; }
        player = framesPlayer(canvas, anim.frames, anim.delays);
        kept = true;
      }
      root.dataset.anim = 'ready';
      update();
    } catch (e) {
      // A video that failed or timed out stops loading and lets go of its file; frames of a
      // decode given up half-way are closed.
      if (!kept) {
        if (vid) videoPlayer(vid).destroy();
        closeAll(made);
      }
      if (e !== 'stale') fail(my, e === 'missing' || e === 'too_large' || e === 'slow' ? e : 'decode');
    }
  }

  // A video's first frame (or `late` after 20 s without an answer).
  const firstFrame = (v, src, late) => new Promise((res, rej) => {
    const t = setTimeout(() => rej(late), 20000);
    v.addEventListener('loadeddata', () => { clearTimeout(t); res(); }, { once: true });
    v.addEventListener('error', () => { clearTimeout(t); rej('decode'); }, { once: true });
    v.src = src;
  });

  // ---- what a video is (for the note under its controls, see backdrop.rs `VideoInfo`) ----
  const be32 = (u8, p) => u8[p] * 16777216 + ((u8[p + 1] << 16) | (u8[p + 2] << 8) | u8[p + 3]);
  const VIDEO_4CC = ['avc1', 'avc3', 'hvc1', 'hev1', 'dvh1', 'dvhe', 'av01', 'vp09', 'vp08', 'apch', 'apcn', 'apcs', 'apco', 'ap4h', 'ap4x', 'mp4v'];
  // The codec's four letters ("avc1", "vp09" …) or ''. MP4 / MOV: the top-level boxes are
  // walked (a few small reads, also past a huge mdat) to the moov box, whose sample
  // descriptions name it. WebM: its CodecID, near the start.
  async function codecOf(read, len, mime) {
    try {
      if (mime === 'video/webm') {
        const s = new TextDecoder('latin1').decode(await read(0, Math.min(len || 1 << 19, 1 << 19)));
        const ids = [['V_AV1', 'av01'], ['V_VP9', 'vp09'], ['V_VP8', 'vp08'], ['V_MPEG4/ISO/AVC', 'avc1'], ['V_MPEGH/ISO/HEVC', 'hvc1']];
        for (const [id, c] of ids) if (s.includes(id)) return c;
        return '';
      }
      let off = 0;
      for (let n = 0; n < 64 && (!len || off + 8 <= len); n++) {
        const h = await read(off, 16);
        if (h.length < 8) break;
        let size = be32(h, 0), head = 8;
        if (size === 1 && h.length >= 16) { size = be32(h, 8) * 4294967296 + be32(h, 12); head = 16; }
        else if (size === 0) size = len - off;
        if (!(size >= head)) break;
        if (str4(h, 4) === 'moov') {
          const m = await read(off, Math.min(size, 4 << 20));
          for (let p = 4; p + 20 <= m.length; p++) {
            if (m[p] === 0x73 && m[p + 1] === 0x74 && m[p + 2] === 0x73 && m[p + 3] === 0x64) {
              const f = str4(m, p + 16);
              if (VIDEO_4CC.includes(f)) return f;
            }
          }
          return '';
        }
        off += size;
      }
    } catch (e) {}
    return '';
  }
  // Reported once the video shows: its size, pixels and codec; then once more with its frame
  // rate: the frames decoded over at least 1.5 s of the video's own time (dropped ones count
  // too, so the speed or a slow screen don't change it). Looked at twice a second while it
  // plays, for two minutes of playing at most; while it stands still (the window in the
  // background, Battery saver) nothing is looked at until it plays again.
  async function describe(my, v, o, read, size) {
    const info = { t: 'info', k: o.key || '', w: v.videoWidth || 0, h: v.videoHeight || 0, b: size || 0, c: '', f: 0 };
    info.c = await codecOf(read, size, o.mime);
    if (my !== gen) return;
    report(info);
    if (!v.getVideoPlaybackQuality) return;
    let base = null, n = 0;
    const tick = () => {
      if (my !== gen || n > 240) return;
      if (v.paused) { v.addEventListener('playing', () => setTimeout(tick, 500), { once: true }); return; }
      n++;
      const now = { f: v.getVideoPlaybackQuality().totalVideoFrames, t: v.currentTime };
      if (!base || now.t < base.t || now.f < base.f) base = now;           // (again) from here, also after a loop
      else if (now.t - base.t >= 1.5 && now.f > base.f) {
        report(Object.assign({}, info, { f: Math.round((now.f - base.f) / (now.t - base.t)) }));
        return;
      }
      setTimeout(tick, 500);
    };
    setTimeout(tick, 500);
  }

  // ---- checking a new file before it is kept ----
  // o = { mime, url } (desktop: the copy under a temporary key) or { mime, input } (web: the
  // file input itself). Resolves { ok: true, thumb } once its first frame could be shown
  // (thumb: a small JPEG of it for the look's card), else { ok: false, e }.
  const THUMB = 320;
  const thumbOf = (src, w, h) => {
    try {
      const k = Math.min(1, THUMB / Math.max(w, h));
      const c = canvasOf(Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k)));
      c.getContext('2d').drawImage(src, 0, 0, c.width, c.height);
      return c.toDataURL('image/jpeg', 0.72);
    } catch (e) {
      return '';
    }
  };
  async function probe(o) {
    let url = null;
    try {
      let blob = null;
      if (o.input) {
        const el = document.getElementById(o.input);
        blob = el && el.files && el.files[0];
        if (!blob) throw 'missing';
      }
      if (o.mime.startsWith('video/')) {
        const v = document.createElement('video');
        v.muted = true; v.playsInline = true; v.preload = 'auto';
        url = o.url || URL.createObjectURL(blob);
        try {
          await firstFrame(v, url, 'decode');
          if (!(v.videoWidth > 0 && v.videoHeight > 0)) throw 'decode';
          return { ok: true, thumb: thumbOf(v, v.videoWidth, v.videoHeight) };
        } finally {
          v.removeAttribute('src');
          try { v.load(); } catch (e) {}
        }
      }
      const buf = o.url ? await (await fetch(o.url)).arrayBuffer() : await blob.arrayBuffer();
      if (!buf.byteLength) throw 'missing';
      // Decoded up to the first frame only (then "stale" stops it).
      let thumb = null;
      const made = [];
      try {
        await decode(buf, o.mime, (w, h, bmp) => { thumb = thumbOf(bmp, w, h); }, () => thumb !== null, made);
      } catch (e) {
        if (e !== 'stale') throw e;
      } finally {
        closeAll(made);
      }
      if (thumb === null) throw 'decode';
      return { ok: true, thumb };
    } catch (e) {
      return { ok: false, e: e === 'too_large' || e === 'missing' ? e : 'decode' };
    } finally {
      if (url && !o.url) URL.revokeObjectURL(url);
    }
  }

  window.__monoBg = {
    install(send) { report = send; },
    // Show the file of a look (null: no moving background).
    load(o) {
      if (!o) { gen++; teardown(); delete root.dataset.anim; return; }
      load(o);
    },
    play(s, p) { speed = s; paused = p; update(); },
    // A video's sound: on / off, its gain (0–1), and whether it may start without a click.
    sound(on, g, f) {
      sound = !!on; gain = Math.max(0, Math.min(1, +g || 0)); free = !!f;
      if (sound && !mayHear()) awaitGesture();
      update();
    },
    probe,
    // For checks from the console: decode a file's frames without showing them.
    _decode: (buf, mime, made) => decode(buf, mime, () => {}, () => false, made),
    _state: () => ({ player: !!player, mode: mode(), speed, paused, sound, gain, heard: mayHear() }),
  };
  // Calls that came before this script ran.
  for (const [k, a] of window.__monoBgQ || []) window.__monoBg[k](...a);
  window.__monoBgQ = null;
})();

// ===== Round 15 — perf: the slow drift, stepped =====
// The glow's three lights (style.css: drift1–3) and the colour backdrop's (grad-drift) move a
// few pixels a second: soft gradients under the glass. As CSS animations the whole window is
// redrawn at the screen's full rate while they run, and every glass panel blurs what is under
// it again each time (measured: about a sixth of the GPU's time on an M3 at full size). Here
// the same paths, easing and lengths are written as plain transforms six or seven times a
// second instead (html.drift-js turns the CSS animations off): a step moves a light by a
// pixel or two of a gradient that changes by well under one colour level per pixel, so it
// looks the same, for a fraction of the GPU work. Time stands still while the window is
// hidden or in the background (html.idle), as the CSS pause did; "Still", Battery saver and
// reduced motion keep the lights at rest, as before. A running effect (effects.js) steps the
// drift from its own frames, so both reach the screen together. Keep the keyframes below and
// in style.css the same.
(function () {
  if (window.__monoDrift) return;
  const root = document.documentElement;
  const reduce = window.matchMedia ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  // A step moves a light by at most about two pixels (of a gradient that changes by well under
  // one colour level per pixel): six or seven steps a second, fewer while the lights turn at
  // the ends of their swing (ms, px).
  const STEP = 100, STEP_MAX = 600, PX = 2;
  // [element, seconds (Normal), seconds (Slow), to: translate x, y (vmax), scale]
  const BLOBS = [['.backdrop .b1', 38, 84, 18, 12, 1.15], ['.backdrop .b2', 46, 101, -16, -10, 1.1], ['.backdrop .b3', 52, 114, -22, 8, 0.85]];
  // The colour backdrop's light (64 s): [at, translate x, y (%), rotate (deg), scale].
  const GRAD = [[0, 0, 0, 0, 1], [0.35, 6, 3, 9, 1.06], [0.7, -3, 6, -6, 1.1], [1, -6, -2, 4, 1.03]];
  // CSS ease-in-out: cubic-bezier(.42, 0, .58, 1), solved for x.
  const ease = (x) => {
    let t = x;
    for (let i = 0; i < 6; i++) {
      const u = 1 - t, xt = 3 * 0.42 * t * u * u + 3 * 0.58 * t * t * u + t * t * t - x;
      const d = 3 * 0.42 * u * u + 6 * 0.16 * t * u + 3 * 0.42 * t * t;
      if (Math.abs(xt) < 1e-6 || !d) break;
      t = Math.min(1, Math.max(0, t - xt / d));
    }
    return 3 * t * t * (1 - t) + t * t * t;
  };
  // Where an alternating animation of `dur` ms is after `t` ms (0 → 1 → 0 …).
  const phase = (t, dur) => { const p = (t / dur) % 2; return p > 1 ? 2 - p : p; };
  // Each light's own clock (ms), as each CSS animation had: it runs while it moves, holds
  // while the window rests or the lights are hidden, and starts over after being at rest.
  const clock = { glow: 0, colour: 0 };
  let wall = 0, timer = 0, seekAt = 0, extAt = 0, mode = null;
  // (Round 19: and after 3 minutes with no input, html.untouched — ui::Root.)
  const resting = () => document.hidden || root.classList.contains('idle') || root.classList.contains('untouched');
  const atRest = () => root.classList.contains('low-power') || !!(reduce && reduce.matches) || root.classList.contains('widget-mode') || root.classList.contains('widget-window');
  // Still, Battery saver, reduced motion: the glow has no animation (at rest, from the start
  // next time); hidden under another backdrop it is only paused where it is (style.css).
  const glowRest = () => atRest() || root.dataset.motion === 'still';
  // What moves now: 'glow', 'colour' or null.
  function what() {
    const bd = root.dataset.backdrop || 'glow';
    if (bd === 'colour') return !atRest() && root.dataset.drift === 'on' ? 'colour' : null;
    if (glowRest()) return null;
    // The lights show: not under a photo, plain or colour backdrop, nor an animated one that
    // plays, nor with the Paper palette.
    const hidden = bd === 'photo' || bd === 'plain' || (bd === 'anim' && root.dataset.anim !== 'failed') || root.dataset.palette === 'paper';
    return hidden ? null : 'glow';
  }
  // How far the lights move in the next `dt` ms, at most (px).
  function reach(dt) {
    const W = innerWidth, H = innerHeight;
    let d = 0;
    if (mode === 'glow') {
      const vm = Math.max(W, H) / 100, slow = root.dataset.motion === 'slow';
      for (const [, n, sl, x, y, sc] of BLOBS) {
        const dur = (slow ? sl : n) * 1000;
        const de = Math.abs(ease(phase(clock.glow + dt, dur)) - ease(phase(clock.glow, dur)));
        // The move, and the rim's move as it grows or shrinks (a light is 31–40 vmax across).
        d = Math.max(d, de * (Math.hypot(x, y) + Math.abs(sc - 1) * 31) * vm);
      }
    } else if (mode === 'colour') {
      // The layer is 1.6 times the window; its far side swings round with the rotation.
      const at = (t) => { const p = phase(t, 64000); let k = 1; while (k < GRAD.length - 1 && p > GRAD[k][0]) k++; const a = GRAD[k - 1], b = GRAD[k], e = ease((p - a[0]) / (b[0] - a[0])); return [1, 2, 3, 4].map((i) => a[i] + (b[i] - a[i]) * e); };
      const a = at(clock.colour), b = at(clock.colour + dt), w = W * 1.6, h = H * 1.6;
      d = Math.hypot((b[0] - a[0]) * w / 100, (b[1] - a[1]) * h / 100) + (Math.abs(b[2] - a[2]) * Math.PI / 180 + Math.abs(b[3] - a[3])) * Math.hypot(w, h) / 2;
    }
    return d;
  }
  // Until the next step: as long as the lights move less than PX in it.
  function gap() {
    let ms = STEP;
    while (ms < STEP_MAX && reach(ms + 50) <= PX) ms += 50;
    return ms;
  }
  function draw() {
    if (mode === 'glow') {
      const slow = root.dataset.motion === 'slow';
      for (const [sel, n, sl, x, y, sc] of BLOBS) {
        const el = document.querySelector(sel);
        if (!el) continue;
        const e = ease(phase(clock.glow, (slow ? sl : n) * 1000));
        el.style.transform = `translate(${(x * e).toFixed(3)}vmax, ${(y * e).toFixed(3)}vmax) scale(${(1 + (sc - 1) * e).toFixed(5)})`;
      }
    } else if (mode === 'colour') {
      const bd = document.querySelector('.backdrop');
      if (!bd) return;
      const p = phase(clock.colour, 64000);
      let k = 1;
      while (k < GRAD.length - 1 && p > GRAD[k][0]) k++;
      const a = GRAD[k - 1], b = GRAD[k], e = ease((p - a[0]) / (b[0] - a[0]));
      const v = (i) => (a[i] + (b[i] - a[i]) * e).toFixed(4);
      bd.style.setProperty('--gd', `translate3d(${v(1)}%, ${v(2)}%, 0) rotate(${v(3)}deg) scale(${v(4)})`);
    }
  }
  function step(now) {
    if (wall && mode) clock[mode] += now - wall;
    wall = now;
    seekAt = now;
    draw();
  }
  function tick() {
    timer = 0;
    if (!mode || resting()) { wall = 0; return; }
    const now = performance.now();
    // A running effect steps the drift from its frames (frame() below): wait for it.
    if (now - extAt > 250) step(now);
    timer = setTimeout(tick, gap());
  }
  const blobs = (f) => { for (const [sel] of BLOBS) { const el = document.querySelector(sel); if (el) f(el); } };
  // Something changed (backdrop, motion, focus, power): what moves, and whether to run.
  function kick() {
    const m = what();
    if (m !== mode) {
      // At rest now (no CSS animation): back to the start, and from the start next time. (The
      // colour light goes with its backdrop; it starts over whenever it comes back.)
      if (mode === 'glow' && glowRest()) { blobs((el) => { el.style.transform = ''; }); clock.glow = 0; }
      if (mode === 'colour') { const bd = document.querySelector('.backdrop'); if (bd) bd.style.removeProperty('--gd'); clock.colour = 0; }
      wall = 0;
      mode = m;
      // The lights are layers of their own only while they move here.
      if (root.classList.contains('drift-glow') !== (mode === 'glow')) root.classList.toggle('drift-glow', mode === 'glow');
      if (mode) draw();
    }
    if (!mode || resting()) { wall = 0; if (timer) { clearTimeout(timer); timer = 0; } return; }
    if (!wall) wall = performance.now();
    if (!timer) timer = setTimeout(tick, STEP);
  }
  root.classList.add('drift-js');
  new MutationObserver(kick).observe(root, { attributes: true, attributeFilter: ['class', 'data-backdrop', 'data-motion', 'data-anim', 'data-palette', 'data-drift'] });
  document.addEventListener('visibilitychange', kick);
  if (reduce && reduce.addEventListener) reduce.addEventListener('change', kick);
  window.__monoDrift = {
    // effects.js, on a frame it draws: step now if a step is due.
    frame(now) {
      extAt = now;
      if (mode && now - seekAt >= STEP && !resting()) step(now);
    },
    _state: () => ({ mode, glow: clock.glow, colour: clock.colour, running: !!timer }),
  };
  kick();
})();
