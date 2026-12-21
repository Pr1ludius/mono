// Mono's interface sounds (see sound.rs): three built-in packs synthesised with Web Audio (no
// files), and sounds of the user's own. Installed once per page as window.__mono_sound;
// `monoIdb` (IndexedDB, web) comes before this.
//
// Graph: pack voices → the pack's low-pass → master (0.9) → safety clipper → speakers.
// Files skip the pack's low-pass. The clipper is exactly linear below 0.5, so the built-in
// packs (peaks around 0.1) pass untouched; only an over-loud file is rounded off.
//
// Energy: the audio hardware sleeps again 2.5 s after the last sound ends, and whenever the
// window is hidden (a running AudioContext keeps it awake).
(function () {
  if (window.__mono_sound) return;
  const S = { ctx: null };

  // ---- voices (every voice takes the context and its output, so it also renders offline) ----

  // Soft: one round note — sine fundamental + quiet octave and twelfth, a few-ms attack, an
  // exponential tail, and a low-pass that closes as it fades.
  const note = (c, out, t0, freq, len, vol, cutoff) => {
    const g = c.createGain();
    const f = c.createBiquadFilter();
    f.type = 'lowpass';
    f.frequency.setValueAtTime(cutoff || 1800, t0);
    f.frequency.exponentialRampToValueAtTime(Math.max(300, (cutoff || 1800) * 0.45), t0 + len);
    g.gain.setValueAtTime(0.0001, t0);
    g.gain.exponentialRampToValueAtTime(vol, t0 + 0.008);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + len);
    f.connect(g); g.connect(out);
    [[1, 1], [2, 0.18], [3, 0.04]].forEach(([mul, amp]) => {
      const o = c.createOscillator();
      const og = c.createGain();
      o.type = 'sine';
      o.frequency.setValueAtTime(freq * mul, t0);
      og.gain.value = amp;
      o.connect(og); og.connect(f);
      o.start(t0); o.stop(t0 + len + 0.05);
    });
  };

  // A muffled body "thump" (filtered noise): Soft's delete / drop, and the wooden knocks.
  const thump = (c, out, t0, vol, cutoff, len) => {
    const n = Math.floor(c.sampleRate * len);
    const buf = c.createBuffer(1, n, c.sampleRate);
    const d = buf.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / n, 3);
    const src = c.createBufferSource();
    src.buffer = buf;
    const f = c.createBiquadFilter();
    f.type = 'lowpass'; f.frequency.value = cutoff;
    const g = c.createGain(); g.gain.value = vol;
    src.connect(f); f.connect(g); g.connect(out);
    src.start(t0);
  };

  // One decaying sine partial (the building block of bells and bars).
  const partial = (c, out, t0, freq, amp, len, attack, detune) => {
    const o = c.createOscillator();
    const g = c.createGain();
    o.type = 'sine';
    o.frequency.setValueAtTime(freq, t0);
    if (detune) o.detune.setValueAtTime(detune, t0);
    g.gain.setValueAtTime(0.0001, t0);
    g.gain.exponentialRampToValueAtTime(amp, t0 + attack);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + len);
    o.connect(g); g.connect(out);
    o.start(t0); o.stop(t0 + len + 0.05);
  };

  // Crystal: a small struck glass / celesta bar. Bar-like (inharmonic) partials that die out
  // high first, a faint detuned twin of the fundamental for shimmer, a soft 4 ms strike.
  const bell = (c, out, t0, freq, len, vol, attack) => {
    const a = attack || 0.004;
    partial(c, out, t0, freq, vol, len, a);
    partial(c, out, t0, freq, vol * 0.22, len * 0.9, a, 7);
    partial(c, out, t0, freq * 2.76, vol * 0.12, len * 0.42, a);
    partial(c, out, t0, freq * 5.40, vol * 0.035, len * 0.2, a);
  };

  // Wood: a marimba / kalimba "tok". Strong fundamental, the bar's 4th and ~10th partials that
  // are gone within a few tenths, and the soft knock of the mallet.
  const tok = (c, out, t0, freq, len, vol, attack) => {
    const a = attack || 0.002;
    partial(c, out, t0, freq, vol, len, a);
    partial(c, out, t0, freq * 3.93, vol * 0.13, len * 0.3, a);
    partial(c, out, t0, freq * 9.2, vol * 0.025, len * 0.1, a);
    thump(c, out, t0, vol * 0.55, Math.min(1800, freq * 3), 0.018);
  };

  // ---- the packs: name → (c, out, t, v) ----
  const PACKS = {
    // The original sounds (unchanged).
    soft: {
      cutoff: 2400,
      q: 0.4,
      play(c, o, name, t, v) {
        switch (name) {
          case 'complete':
            note(c, o, t, 659.25, 0.22, 0.060 * v, 1700);          // E5
            note(c, o, t + 0.075, 987.77, 0.42, 0.050 * v, 2100);  // B5
            break;
          case 'uncheck':
            note(c, o, t, 523.25, 0.20, 0.040 * v, 1300);          // C5
            break;
          case 'create':
            note(c, o, t, 783.99, 0.30, 0.040 * v, 1900);          // G5
            thump(c, o, t, 0.05 * v, 900, 0.05);
            break;
          case 'delete':
            thump(c, o, t, 0.16 * v, 420, 0.12);
            note(c, o, t, 220.0, 0.22, 0.040 * v, 700);            // A3
            break;
          case 'drop':
            thump(c, o, t, 0.09 * v, 650, 0.06);
            note(c, o, t, 440.0, 0.12, 0.022 * v, 1100);
            break;
          case 'theme':
            note(c, o, t, 392.0, 0.40, 0.030 * v, 900);
            note(c, o, t + 0.05, 587.33, 0.55, 0.022 * v, 1200);
            break;
          case 'reminder':
            note(c, o, t, 587.33, 0.5, 0.05 * v, 1700);            // D5
            note(c, o, t + 0.16, 783.99, 0.5, 0.045 * v, 1800);    // G5
            note(c, o, t + 0.32, 1174.66, 0.9, 0.04 * v, 2000);    // D6
            break;
          // Changes from another device: two quiet taps of one note.
          case 'update':
            note(c, o, t, 880.0, 0.16, 0.0252 * v, 1500);           // A5
            note(c, o, t + 0.11, 880.0, 0.26, 0.0196 * v, 1400);
            break;
          // Good morning: a slow, quiet rising arpeggio.
          case 'summary':
            note(c, o, t, 523.25, 0.55, 0.022 * v, 1300);          // C5
            note(c, o, t + 0.13, 659.25, 0.55, 0.020 * v, 1400);   // E5
            note(c, o, t + 0.26, 783.99, 0.8, 0.019 * v, 1500);    // G5
            break;
        }
      },
    },

    // Bright little bells, short and clear (never above ~5 kHz: the low-pass rounds them).
    crystal: {
      cutoff: 5200,
      q: 0.5,
      play(c, o, name, t, v) {
        switch (name) {
          case 'complete':
            bell(c, o, t, 783.99, 0.34, 0.0475 * v);               // G5
            bell(c, o, t + 0.07, 1174.66, 0.62, 0.0419 * v);       // D6
            break;
          case 'uncheck':
            bell(c, o, t, 587.33, 0.30, 0.0298 * v);               // D5
            break;
          case 'create':
            bell(c, o, t, 880.0, 0.46, 0.0312 * v);                // A5
            bell(c, o, t + 0.035, 1760.0, 0.22, 0.0072 * v);       // A6, a glint
            break;
          case 'delete':
            bell(c, o, t, 880.0, 0.16, 0.0191 * v);                // A5
            bell(c, o, t + 0.07, 587.33, 0.34, 0.0270 * v);        // D5, falling
            break;
          case 'drop':
            bell(c, o, t, 1046.5, 0.16, 0.0173 * v);               // C6
            break;
          case 'theme':
            bell(c, o, t, 783.99, 0.75, 0.0229 * v, 0.018);        // G5, swelling in
            bell(c, o, t + 0.05, 1174.66, 0.85, 0.0171 * v, 0.022); // D6
            break;
          case 'reminder':
            bell(c, o, t, 783.99, 0.6, 0.0484 * v);                // G5
            bell(c, o, t + 0.17, 987.77, 0.6, 0.0439 * v);         // B5
            bell(c, o, t + 0.34, 1318.51, 1.1, 0.0409 * v);        // E6
            break;
          case 'update':
            bell(c, o, t, 1046.5, 0.16, 0.0256 * v);               // C6
            bell(c, o, t + 0.11, 1046.5, 0.26, 0.0205 * v);
            break;
          case 'summary':
            bell(c, o, t, 659.25, 0.6, 0.0212 * v);                // E5
            bell(c, o, t + 0.13, 783.99, 0.6, 0.0197 * v);         // G5
            bell(c, o, t + 0.26, 987.77, 0.9, 0.0197 * v);         // B5
            break;
        }
      },
    },

    // Warm wooden taps, like a small marimba.
    wood: {
      cutoff: 2600,
      q: 0.5,
      play(c, o, name, t, v) {
        switch (name) {
          case 'complete':
            tok(c, o, t, 392.0, 0.26, 0.0697 * v);                 // G4
            tok(c, o, t + 0.08, 587.33, 0.42, 0.0627 * v);         // D5
            break;
          case 'uncheck':
            tok(c, o, t, 261.63, 0.22, 0.0462 * v);                // C4
            break;
          case 'create':
            tok(c, o, t, 440.0, 0.32, 0.048 * v);                 // A4
            break;
          case 'delete':
            tok(c, o, t, 146.83, 0.26, 0.0445 * v);                // D3
            thump(c, o, t, 0.0741 * v, 380, 0.10);
            break;
          case 'drop':
            tok(c, o, t, 349.23, 0.14, 0.0255 * v);                // F4
            thump(c, o, t, 0.0375 * v, 600, 0.05);
            break;
          case 'theme':
            tok(c, o, t, 293.66, 0.45, 0.034 * v, 0.010);         // D4, a yarn mallet
            tok(c, o, t + 0.05, 440.0, 0.55, 0.026 * v, 0.010);   // A4
            break;
          case 'reminder':
            tok(c, o, t, 587.33, 0.34, 0.0720 * v);                // D5
            tok(c, o, t + 0.18, 440.0, 0.34, 0.0667 * v);          // A4
            tok(c, o, t + 0.36, 587.33, 0.8, 0.0667 * v);          // D5
            break;
          case 'update':
            tok(c, o, t, 659.25, 0.14, 0.0365 * v);                // E5
            tok(c, o, t + 0.11, 659.25, 0.22, 0.0282 * v);
            break;
          case 'summary':
            tok(c, o, t, 261.63, 0.5, 0.028 * v);                 // C4
            tok(c, o, t + 0.13, 329.63, 0.5, 0.026 * v);          // E4
            tok(c, o, t + 0.26, 392.0, 0.5, 0.025 * v);           // G4
            tok(c, o, t + 0.39, 523.25, 0.8, 0.024 * v);          // C5
            break;
        }
      },
    },
  };

  // ---- the output chain ----
  // Linear below 0.5 (exactly: the curve's points lie on the line), then rounded towards 0.95.
  const clipCurve = (() => {
    const n = 2049, k = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const x = (i * 2) / (n - 1) - 1, a = Math.abs(x);
      k[i] = a <= 0.5 ? x : Math.sign(x) * (0.5 + 0.45 * Math.tanh((a - 0.5) / 0.45));
    }
    return k;
  })();
  // Master, clipper and one low-pass per pack, for a context (live, or offline for a render).
  const chain = (c) => {
    const master = c.createGain();
    master.gain.value = 0.9;
    const clip = c.createWaveShaper();
    clip.curve = clipCurve;
    master.connect(clip); clip.connect(c.destination);
    const buses = {};
    const bus = (p) => {
      if (!buses[p]) {
        const lp = c.createBiquadFilter();
        lp.type = 'lowpass';
        lp.frequency.value = PACKS[p].cutoff;
        lp.Q.value = PACKS[p].q;
        lp.connect(master);
        buses[p] = lp;
      }
      return buses[p];
    };
    return { master, bus };
  };

  // ---- loudness (ITU-R BS.1770 K-weighting; momentary = 400 ms windows) ----
  const biquad = (x, b0, b1, b2, a1, a2) => {
    const y = new Float32Array(x.length);
    let x1 = 0, x2 = 0, y1 = 0, y2 = 0;
    for (let i = 0; i < x.length; i++) {
      const v = b0 * x[i] + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
      x2 = x1; x1 = x[i]; y2 = y1; y1 = v; y[i] = v;
    }
    return y;
  };
  const kWeight = (x, fs) => {
    // High shelf (+4 dB above ~1.7 kHz), then the RLB high-pass at ~38 Hz.
    let w = (2 * Math.PI * 1681.974450955533) / fs;
    const A = Math.pow(10, 3.99984385397 / 40), q1 = 0.7071752369554193;
    let al = Math.sin(w) / (2 * q1), cw = Math.cos(w), sA = Math.sqrt(A);
    let a0 = A + 1 - (A - 1) * cw + 2 * sA * al;
    const s = biquad(
      x,
      (A * (A + 1 + (A - 1) * cw + 2 * sA * al)) / a0,
      (-2 * A * (A - 1 + (A + 1) * cw)) / a0,
      (A * (A + 1 + (A - 1) * cw - 2 * sA * al)) / a0,
      (2 * (A - 1 - (A + 1) * cw)) / a0,
      (A + 1 - (A - 1) * cw - 2 * sA * al) / a0,
    );
    w = (2 * Math.PI * 38.13547087602444) / fs;
    al = Math.sin(w) / (2 * 0.5003270373238773); cw = Math.cos(w);
    a0 = 1 + al;
    return biquad(s, (1 + cw) / 2 / a0, -(1 + cw) / a0, (1 + cw) / 2 / a0, (-2 * cw) / a0, (1 - al) / a0);
  };
  // { peak, lufs: loudest 400 ms window (LUFS-M max), dur: until the tail is 60 dB down }.
  S.measure = (x, fs) => {
    let peak = 0, last = 0;
    for (let i = 0; i < x.length; i++) { const a = Math.abs(x[i]); if (a > peak) peak = a; }
    for (let i = 0; i < x.length; i++) if (Math.abs(x[i]) > peak / 1000) last = i;
    const k = kWeight(x, fs);
    const win = Math.round(0.4 * fs), hop = Math.round(0.01 * fs);
    let best = 0;
    for (let s = 0; s < Math.max(1, k.length - win + hop); s += hop) {
      let sum = 0;
      const e = Math.min(k.length, s + win);
      for (let i = s; i < e; i++) sum += k[i] * k[i];
      if (sum > best) best = sum;
    }
    const ms = best / win;
    return { peak, lufs: ms > 0 ? -0.691 + 10 * Math.log10(ms) : -Infinity, dur: last / fs };
  };

  // ---- your own files ----
  // Played for at most CAP seconds (the last FADE seconds fade out); levelled to the loudness
  // of the Soft pack's version of the same sound (LUFS-M max, measured — see sound.rs), never
  // boosted more than 12 dB, and kept below half of full scale.
  const CAP = 30, FADE = 0.6;
  const TARGET = { complete: -36.8, uncheck: -45.0, create: -42.8, delete: -44.6, drop: -51.5, theme: -41.6, reminder: -34.3, update: -45.3, summary: -40.5 };
  const decode = (c, data) => new Promise((res, rej) => {
    try {
      const p = c.decodeAudioData(data, res, rej);
      if (p && p.then) p.then(res, rej);
    } catch (e) { rej(e); }
  });
  const prepare = (c, buf, name) => {
    const fs = buf.sampleRate, full = buf.duration;
    let out = buf;
    if (full > CAP + 0.05) {
      const n = Math.round(CAP * fs);
      out = c.createBuffer(buf.numberOfChannels, n, fs);
      const fade = Math.round(FADE * fs);
      for (let ch = 0; ch < buf.numberOfChannels; ch++) {
        const d = out.getChannelData(ch);
        d.set(buf.getChannelData(ch).subarray(0, n));
        for (let i = 0; i < fade; i++) d[n - fade + i] *= 0.5 + 0.5 * Math.cos((Math.PI * i) / fade);
      }
    }
    // Loudness of the mix of all channels.
    const len = out.length, mono = new Float32Array(len);
    for (let ch = 0; ch < out.numberOfChannels; ch++) {
      const d = out.getChannelData(ch);
      for (let i = 0; i < len; i++) mono[i] += d[i] / out.numberOfChannels;
    }
    const m = S.measure(mono, fs);
    if (!(m.peak > 0)) return { buf: out, gain: 0, full, peak: 0, lufs: -Infinity };
    let gain = Math.pow(10, ((TARGET[name] ?? -33) - m.lufs) / 20);
    gain = Math.min(gain, 4, 0.5 / m.peak);
    return { buf: out, gain, full, peak: m.peak, lufs: m.lufs };
  };
  // Decoded files, by "key#rev" (a promise each, so one decode serves every caller).
  S.files = new Map();
  const fileEntry = (spec) => {
    const id = spec.key + '#' + spec.rev;
    let p = S.files.get(id);
    if (!p) {
      for (const k of S.files.keys()) if (k.startsWith(spec.key + '#')) S.files.delete(k);
      p = (async () => {
        let data;
        if (spec.url) {
          const r = await fetch(spec.url).catch(() => null);
          if (!r || !r.ok) throw 'missing';
          data = await r.arrayBuffer();
        } else {
          // The file, or (kept in a private window, which can't store files) its bytes.
          const v = typeof monoIdb === 'function' ? await monoIdb('readonly', (st) => st.get(spec.key)).catch(() => null) : null;
          if (v instanceof Blob) data = await v.arrayBuffer();
          else if (v && v.buf) data = v.buf;
          else throw 'missing';
        }
        const buf = await decode(S.ctx, data).catch(() => { throw 'decode'; });
        return prepare(S.ctx, buf, spec.n);
      })();
      S.files.set(id, p);
      p.catch(() => { if (S.files.get(id) === p) S.files.delete(id); });
    }
    return p;
  };
  // What is sounding now, per sound: a new start of the same sound ends the old one softly.
  const live = new Map();
  const playFile = (c, e, spec, t) => {
    const prev = live.get(spec.n);
    if (prev) {
      try { prev.g.gain.setTargetAtTime(0, t, 0.015); prev.src.stop(t + 0.1); } catch (_) {}
    }
    const src = c.createBufferSource();
    src.buffer = e.buf;
    const g = c.createGain();
    g.gain.value = e.gain * spec.v;
    src.connect(g); g.connect(S.out.master);
    live.set(spec.n, { src, g });
    src.onended = () => { if (live.get(spec.n) && live.get(spec.n).src === src) live.delete(spec.n); };
    src.start(t);
    return e.buf.duration;
  };

  // ---- the live context ----
  S.init = () => {
    if (!S.ctx) {
      const C = window.AudioContext || window.webkitAudioContext;
      if (!C) return null;
      S.ctx = new C();
      S.out = chain(S.ctx);
    }
    return S.ctx;
  };
  S.idle = null;
  S.until = 0;
  S.sleep = () => {
    for (const x of live.values()) { try { x.src.stop(); } catch (_) {} }
    live.clear();
    if (S.ctx && S.ctx.state === 'running') S.ctx.suspend();
  };
  document.addEventListener('visibilitychange', () => { if (document.hidden) S.sleep(); });
  // Running within 400 ms, or not at all (a browser that waits for a click to allow sound
  // would otherwise play a morning chime at the first click, much later).
  const wake = (c) => {
    if (c.state === 'running') return Promise.resolve(true);
    return Promise.race([
      c.resume().then(() => c.state === 'running', () => false),
      new Promise((r) => setTimeout(() => r(false), 400)),
    ]);
  };
  const rest = (secs) => {
    clearTimeout(S.idle);
    const now = performance.now();
    S.until = Math.max(S.until, now + secs * 1000);
    S.idle = setTimeout(S.sleep, Math.max(2500, S.until - now + 500));
  };
  // Round 25 — the audio engine's very first start blocks the page for some 150 ms (WebKit; a
  // later wake from sleep does not): paid by the first sound, it froze the animation that sound
  // goes with (a theme switch's first frames). With sounds on it starts once beforehand, at rest
  // (no input for a moment, nothing moving, the window shown), silent, and sleeps again as after
  // any sound.
  S.warm = () => {
    if (S.ctx || S.warmT) return;
    let last = performance.now();
    const poke = () => { last = performance.now(); };
    // (Round 46: the pointer moving too — a hover that froze for a moment read as a lag.)
    const EV = ['pointerdown', 'pointermove', 'keydown', 'wheel'];
    for (const e of EV) addEventListener(e, poke, { capture: true, passive: true });
    const moving = () => document.getAnimations && document.getAnimations().some((a) => a.playState === 'running' && a.effect && isFinite(a.effect.getComputedTiming().endTime));
    const tick = () => {
      // (Round 37: hidden, it waits to be shown instead of looking every 0.7 s.)
      if (!S.ctx && document.hidden) { document.addEventListener('visibilitychange', () => { S.warmT = setTimeout(tick, 2000); }, { once: true }); return; }
      if (!S.ctx && (performance.now() - last < 1200 || moving())) { S.warmT = setTimeout(tick, 700); return; }
      for (const e of EV) removeEventListener(e, poke, { capture: true });
      if (S.ctx) return;
      const c = S.init();
      if (c) wake(c).then(() => rest(0));
    };
    S.warmT = setTimeout(tick, 2000);
  };
  // spec = { n: sound, k: 'pack' | 'file' | 'off', p: pack, v: volume, key, rev, url }.
  // Resolves with 'ok', 'off', 'mute' (the browser doesn't allow sound yet) or, for a file
  // that can't be played, 'missing' / 'decode' — the pack's version plays instead then.
  // The last 30 sounds asked for, with what happened (for checking: `__mono_sound.history`).
  S.history = [];
  S.play = async (spec) => {
    const r = await play(spec);
    S.history.push({ n: spec && spec.n, k: spec && spec.k, p: spec && spec.p, v: spec && spec.v, r, at: Date.now() });
    if (S.history.length > 30) S.history.shift();
    return r;
  };
  const play = async (spec) => {
    if (!spec || spec.k === 'off' || !(spec.v > 0)) return 'off';
    if (spec.if === 'notify' && !(window.Notification && Notification.permission === 'granted')) return 'off';
    const c = S.init();
    if (!c) return 'mute';
    clearTimeout(S.idle);
    let problem = null, entry = null;
    if (spec.k === 'file') {
      entry = await fileEntry(spec).catch((e) => { problem = typeof e === 'string' ? e : 'decode'; return null; });
    }
    if (!(await wake(c))) { rest(0); return 'mute'; }
    const t = c.currentTime + 0.02;
    if (entry) {
      rest(playFile(c, entry, spec, t));
      return 'ok';
    }
    const pack = PACKS[spec.p] ? spec.p : 'soft';
    PACKS[pack].play(c, S.out.bus(pack), spec.n, t, spec.v);
    rest(1.5);
    return problem || 'ok';
  };
  // Stop a sound that is still playing (a long file's preview).
  S.stop = (n) => {
    const x = live.get(n);
    if (x && S.ctx) { try { x.g.gain.setTargetAtTime(0, S.ctx.currentTime, 0.02); x.src.stop(S.ctx.currentTime + 0.12); } catch (_) {} }
  };
  // Files are decoded whole before they are cut to CAP seconds: longer ones than this are
  // turned away first (10 minutes of stereo are already some 230 MB of samples). Keep in step
  // with `sound::MAX_FILE_SECS`.
  const MAX_LEN = 600;
  // A file's length from its metadata alone (nothing decoded): seconds, or NaN when this
  // browser can't tell in time (decoding finds out then).
  const lengthOf = (src) => new Promise((res) => {
    const a = document.createElement('audio');
    let done = false;
    const end = (x) => {
      if (done) return;
      done = true;
      clearTimeout(t);
      a.removeAttribute('src');
      try { a.load(); } catch (_) {}
      res(x);
    };
    const t = setTimeout(() => end(NaN), 5000);
    a.preload = 'metadata';
    a.muted = true;
    a.addEventListener('loadedmetadata', () => end(a.duration), { once: true });
    a.addEventListener('error', () => end(NaN), { once: true });
    a.src = src;
  });
  // A chosen file: can it be played here, and how long is it? → { ok, secs, buf } or
  // { ok: false, e } (e: 'long' over MAX_LEN, else 'decode'). `src`: a URL of the same file,
  // to read its length before decoding it.
  S.probe = async (data, src) => {
    const c = S.init();
    if (!c) return { ok: false, e: 'decode' };
    if (src) {
      const len = await lengthOf(src);
      if (isFinite(len) && len > MAX_LEN) return { ok: false, e: 'long' };
    }
    try {
      const buf = await decode(c, data);
      if (!(buf.duration > 0.01)) return { ok: false, e: 'decode' };
      if (buf.duration > MAX_LEN) return { ok: false, e: 'long' };
      return { ok: true, secs: buf.duration, buf };
    } catch (_) {
      return { ok: false, e: 'decode' };
    }
  };
  // Keep a probed file decoded for its first play (returns what plays).
  S.keep = (spec, buf) => {
    for (const k of S.files.keys()) if (k.startsWith(spec.key + '#')) S.files.delete(k);
    const e = prepare(S.ctx, buf, spec.n);
    S.files.set(spec.key + '#' + spec.rev, Promise.resolve(e));
    return e;
  };
  // A file longer than CAP: what plays of it (its first CAP seconds, faded out) as a 16-bit
  // WAV, stored instead of the whole file, so later starts decode only that. null = the file
  // is short enough as it is.
  S.trimmed = (e) => (e.full > CAP + 0.05 ? wav(e.buf) : null);
  const wav = (b) => {
    const n = b.length, fs = b.sampleRate, many = b.numberOfChannels > 2;
    const chs = many ? 1 : b.numberOfChannels;
    const src = [];
    if (many) {
      const m = new Float32Array(n);
      for (let k = 0; k < b.numberOfChannels; k++) {
        const d = b.getChannelData(k);
        for (let i = 0; i < n; i++) m[i] += d[i] / b.numberOfChannels;
      }
      src.push(m);
    } else {
      for (let k = 0; k < chs; k++) src.push(b.getChannelData(k));
    }
    // Little-endian, as WAV wants (and as every device Mono runs on is).
    const pcm = new Int16Array(n * chs);
    for (let i = 0, o = 0; i < n; i++) {
      for (let k = 0; k < chs; k++, o++) {
        const x = Math.max(-1, Math.min(1, src[k][i]));
        pcm[o] = x < 0 ? x * 0x8000 : x * 0x7fff;
      }
    }
    const h = new DataView(new ArrayBuffer(44));
    const tag = (o, s) => { for (let i = 0; i < 4; i++) h.setUint8(o + i, s.charCodeAt(i)); };
    tag(0, 'RIFF'); h.setUint32(4, 36 + pcm.byteLength, true); tag(8, 'WAVE');
    tag(12, 'fmt '); h.setUint32(16, 16, true); h.setUint16(20, 1, true); h.setUint16(22, chs, true);
    h.setUint32(24, fs, true); h.setUint32(28, fs * chs * 2, true); h.setUint16(32, chs * 2, true); h.setUint16(34, 16, true);
    tag(36, 'data'); h.setUint32(40, pcm.byteLength, true);
    return new Blob([h.buffer, pcm.buffer], { type: 'audio/wav' });
  };
  S.forget = (key) => {
    for (const k of S.files.keys()) if (k.startsWith(key + '#')) S.files.delete(k);
  };

  // Offline rendering of a pack sound (measurements, notification sounds): Float32Array.
  S.render = async (pack, name, v, fs, secs) => {
    const OC = window.OfflineAudioContext || window.webkitOfflineAudioContext;
    const c = new OC(1, Math.round((secs || 2) * fs), fs);
    const out = chain(c);
    PACKS[pack].play(c, out.bus(pack), name, 0.02, v == null ? 1 : v);
    const r = await c.startRendering();
    return r.getChannelData(0);
  };
  S.packs = Object.keys(PACKS);
  S.CAP = CAP;
  window.__mono_sound = S;
  // Sounds asked for before the engine was installed.
  const q = window.__monoSndQ;
  if (q) { delete window.__monoSndQ; q.forEach((x) => S.play(x)); }
})();

// ===== Focus sounds (round 15): recordings + brown noise =====
// Ambient sounds for the focus timer (sound.rs, `Ambient`). Eight are real field recordings
// (public domain / CC0, see NOTICE.md), cut as seamless loops of 90–120 s and fetched only
// when first played: the apps keep them beside Mono (`/mono-amb/<name>`), the web under
// ./sounds/. Brown noise is made here. Installed once per page as window.__mono_amb.
//
// They play on an AudioContext of their own. The interface sounds' context above sleeps
// whenever the window is hidden; this one must not: the point of a focus sound is that it
// keeps playing while you work in other apps. Mono's idle / Battery saver handling never
// touches it; it is suspended only when nothing plays (the audio device may sleep then).
//
// Cost: a recording is decoded once (at 32 kHz: ~25–30 MB while it plays, freed 3 minutes
// after it stops) and looped by the audio thread; nothing else runs for it. Brown noise is
// two looping buffers and a planner that wakes every 3 s for its slow drift.
(function () {
  if (window.__mono_amb) return;
  // `pend`: the play on its way (waking the context, loading), see `pending`.
  const A = { ctx: null, cur: null, all: new Set(), vol: 0.5, cache: new Map(), timer: 0, want: null, seq: 0, pend: null, base: './sounds/' };

  // ---- raw material (made once per sound) ----
  // A small, fast, seedable random source.
  const prng = (seed) => {
    let s = seed >>> 0;
    return () => {
      s = (s + 0x6d2b79f5) >>> 0;
      let t = s;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  };
  // `n` samples of brown noise (−6 dB/oct above ~100 Hz: a leaky integrator, so it never
  // wanders off).
  const noise = (n, R) => {
    const d = new Float32Array(n);
    let b = 0;
    for (let i = 0; i < n; i++) { b = (b + 0.02 * (R() * 2 - 1)) / 1.02; d[i] = b * 3.5; }
    return d;
  };
  // n + x samples → n that loop without a seam: the last x fade into the first x (equal
  // power, as the two are unrelated noise).
  const XF = 0.4;
  const seamless = (d, n, x) => {
    for (let i = 0; i < x; i++) {
      const a = ((i + 0.5) / x) * (Math.PI / 2);
      d[i] = d[i] * Math.sin(a) + d[n + i] * Math.cos(a);
    }
    return d.subarray(0, n);
  };
  const buf = (c, sr, chans) => {
    const b = c.createBuffer(chans.length, chans[0].length, sr);
    chans.forEach((d, i) => b.getChannelData(i).set(d));
    return b;
  };
  // Looping stereo brown noise; width 0 = the same in both ears, 1 = unrelated.
  const bed = (c, secs, sr, width, R) => {
    const n = Math.round(secs * sr), x = Math.round(XF * sr), m = n + x;
    const a = Math.cos((width * Math.PI) / 2), b = Math.sin((width * Math.PI) / 2);
    const com = a > 0.01 ? noise(m, R) : null;
    const ch = [0, 1].map(() => {
      const d = noise(m, R);
      if (com) for (let i = 0; i < m; i++) d[i] = a * com[i] + b * d[i];
      return seamless(d, n, x);
    });
    return buf(c, sr, ch);
  };

  // A recording: fetched and decoded. `secs` is the loop's exact length: a decoder that keeps
  // the AAC encoder's priming (2112 samples of near-silence) puts it first — skipped, so the
  // loop has no gap; padding at the end is left out the same way.
  const decode = (c, data) => new Promise((ok, no) => {
    const p = c.decodeAudioData(data, ok, no);
    if (p && p.then) p.then(ok, no);
  });
  const record = async (c, file, secs, rate) => {
    const res = await fetch(A.base + file + '.m4a');
    if (!res.ok) throw new Error('focus sound ' + file + ': ' + res.status);
    const b = await decode(c, await res.arrayBuffer());
    const extra = b.duration - secs;
    let start = 0;
    if (extra > 0.004) {
      const d = b.getChannelData(0), k = Math.round(b.sampleRate * 0.02);
      let lead = 0, after = 0;
      for (let i = 0; i < k; i++) lead += d[i] * d[i];
      for (let i = k; i < k * 4 && i < d.length; i++) after += d[i] * d[i];
      if (lead * 3 < after * 0.1) start = Math.min(extra, 2112 / rate);
    }
    return { b, start, end: Math.min(b.duration, start + secs) };
  };
  // A recorded sound: one loop, begun at a random point of it.
  const rec = (file, secs, rate) => ({
    make: (c) => ({ rec: () => record(c, file, secs, rate) }),
    build(s, out, B, R) {
      const r = B.rec, len = r.end - r.start;
      const x = s.loop(r.b, out, 1, r.start + len * R() * 0.9);
      x.loopStart = r.start;
      x.loopEnd = r.end;
    },
  });

  // ---- a sound while it plays: its nodes and its planners ----
  const AHEAD = 45;
  const Run = (c, name, dest, R) => {
    const s = { c, name, R, srcs: [], nodes: [], plans: [], t0: c.currentTime, end: Infinity, ending: false };
    const keep = (x) => { s.nodes.push(x); return x; };
    s.bus = keep(c.createGain());
    s.bus.gain.value = 0;
    s.bus.connect(dest);
    s.lvl = keep(c.createGain());
    s.lvl.gain.value = SCAPES[name].level;
    s.lvl.connect(s.bus);
    s.gain = (v, d) => { const g = keep(c.createGain()); g.gain.value = v; if (d) g.connect(d); return g; };
    s.filter = (type, f, q, d) => {
      const b = keep(c.createBiquadFilter());
      b.type = type; b.frequency.value = f; b.Q.value = q;
      if (d) b.connect(d);
      return b;
    };
    s.loop = (b, d, rate, offset) => {
      const x = c.createBufferSource();
      x.buffer = b; x.loop = true;
      if (rate) x.playbackRate.value = rate;
      x.connect(d);
      x.start(c.currentTime, (offset || 0) % b.duration);
      s.srcs.push(x);
      return x;
    };
    s.plan = (f) => s.plans.push(f);
    // Gentle random moves of an AudioParam between lo and hi, one every dmin…dmax s.
    s.drift = (p, lo, hi, dmin, dmax, tau, log) => {
      let next = s.t0;
      s.plan((to) => {
        while (next < to) {
          const v = log ? lo * Math.pow(hi / lo, R()) : lo + (hi - lo) * R();
          p.setTargetAtTime(v, next, tau * (0.7 + 0.6 * R()));
          next += dmin + (dmax - dmin) * R();
        }
      });
    };
    return s;
  };

  // ---- the sounds ----
  // `level` brings each to about −23 LUFS (integrated, BS.1770) at full volume; the volume
  // slider then scales by its square.
  const SCAPES = {
    // Each recording is at −22 LUFS (the fireplace −23.4), brought to brown noise's −23.
    rain: {
      level: 0.89,
      ...rec('rain', 4410368 / 44100, 44100),
    },
    thunder: {
      level: 0.89,
      ...rec('thunder', 120, 48000),
    },
    waves: {
      level: 0.89,
      ...rec('waves', 5040128 / 48000, 48000),
    },
    stream: {
      level: 0.89,
      ...rec('stream', 4320256 / 48000, 48000),
    },
    forest: {
      level: 0.89,
      ...rec('forest', 5279744 / 48000, 48000),
    },
    night: {
      level: 0.89,
      ...rec('night', 4559872 / 48000, 48000),
    },
    fire: {
      level: 1.05,
      ...rec('fireplace', 120, 48000),
    },
    cafe: {
      level: 0.89,
      ...rec('cafe', 5040128 / 48000, 48000),
    },
    brown: {
      level: 0.34,
      make: (c, R) => ({ a: () => bed(c, 15.1, 22050, 0.8, R), b: () => bed(c, 19.7, 22050, 0.8, R) }),
      build(s, out, B) {
        // Two long loops of different lengths, so the mix never repeats; a soft top that drifts.
        const lp = s.filter('lowpass', 1500, 0.5, s.filter('highpass', 24, 0.5, out));
        s.loop(B.a, s.gain(0.72, lp));
        s.loop(B.b, s.gain(0.72, lp));
        s.drift(lp.frequency, 1100, 1900, 8, 15, 5, true);
      },
    },
  };

  // ---- playing ----
  // Linear below 0.6, then rounded towards 0.95 (a safety net; the sounds peak far lower).
  const soft = (() => {
    const n = 2049, k = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const x = (i * 2) / (n - 1) - 1, a = Math.abs(x);
      k[i] = a <= 0.6 ? x : Math.sign(x) * (0.6 + 0.35 * Math.tanh((a - 0.6) / 0.35));
    }
    return k;
  })();
  A.init = () => {
    if (A.ctx) return A.ctx;
    const C = window.AudioContext || window.webkitAudioContext;
    if (!C) return null;
    // 'playback': steady background sound may use larger buffers (fewer wake-ups). 32 kHz:
    // a decoded recording takes two thirds of the memory it would at 48 kHz, and nothing
    // these sounds carry is lost (rain's hiss tops out well below 16 kHz).
    try { A.ctx = new C({ latencyHint: 'playback', sampleRate: 32000 }); } catch (_) {
      try { A.ctx = new C({ latencyHint: 'playback' }); } catch (_) { A.ctx = new C(); }
    }
    A.volG = A.ctx.createGain();
    A.volG.gain.value = A.vol * A.vol;
    const sh = A.ctx.createWaveShaper();
    sh.curve = soft;
    A.volG.connect(sh); sh.connect(A.ctx.destination);
    // Held by the system while a sound should play (another app took the audio, the output
    // device changed): go on a moment later. Never against a wait for a click.
    A.ctx.onstatechange = () => {
      const c = A.ctx;
      if (A.all.size && !A.want && (c.state === 'suspended' || c.state === 'interrupted')) setTimeout(() => { if (A.all.size && c.state !== 'running') c.resume(); }, 800);
    };
    return A.ctx;
  };
  const plan = (s) => {
    if (s.ending) return;
    const to = Math.min(s.c.currentTime + AHEAD, s.end);
    for (const p of s.plans) p(to);
  };
  // A play still on its way (of `name`, or of any sound): the latest one asked for.
  const pending = (name) => !!A.pend && A.pend.seq === A.seq && (name == null || A.pend.name === name);
  const dispose = (s) => {
    clearTimeout(s.reap);
    for (const x of s.srcs) { try { x.stop(); } catch (_) {} try { x.disconnect(); } catch (_) {} }
    for (const x of s.nodes) { try { x.disconnect(); } catch (_) {} }
    A.all.delete(s);
    if (A.cur === s) A.cur = null;
    // Faded out for another sound: its buffers go now (with nothing playing: after 3 minutes).
    if (A.cur && A.cur.name !== s.name && !pending(s.name)) A.cache.delete(s.name);
    if (!A.all.size) rest();
  };
  // Nothing plays: the planner stops, the context sleeps, the buffers go after 3 minutes —
  // unless a sound is on its way meanwhile.
  const rest = () => {
    clearInterval(A.timer);
    A.timer = 0;
    setTimeout(() => { if (!A.all.size && !pending() && A.ctx && A.ctx.state === 'running') A.ctx.suspend(); }, 400);
    clearTimeout(A.forget);
    A.forget = setTimeout(() => { if (!A.all.size && !pending()) A.cache.clear(); }, 180000);
  };
  // Fade in (from where it is) and play on, or to `end` (audio-clock time) and fade out there.
  const retime = (s, fade, end) => {
    const g = s.bus.gain, t = s.c.currentTime, v = g.value;
    g.cancelScheduledValues(t);
    g.setValueAtTime(v, t);
    const f = Math.max(0.05, fade);
    if (end === Infinity) {
      g.linearRampToValueAtTime(1, t + Math.max(0.02, f * (1 - v)));
    } else {
      const span = Math.max(0.1, end - t), up = t + Math.max(0.02, Math.min(f, span / 2) * (1 - v));
      g.linearRampToValueAtTime(1, up);
      g.setValueAtTime(1, Math.max(up, end - Math.min(f, span / 2)));
      g.linearRampToValueAtTime(0, end);
    }
    s.end = end;
    clearTimeout(s.reap);
    if (end !== Infinity) s.reap = setTimeout(() => dispose(s), (end - t + 0.4) * 1000);
  };
  // Fade out now and let go.
  const finish = (s, fade) => {
    if (s.ending) return;
    s.ending = true;
    const g = s.bus.gain, t = s.c.currentTime, v = g.value, f = Math.max(0.05, fade);
    g.cancelScheduledValues(t);
    g.setValueAtTime(v, t);
    g.linearRampToValueAtTime(0, t + f);
    for (const x of s.srcs) { try { x.stop(t + f + 0.05); } catch (_) {} }
    clearTimeout(s.reap);
    s.reap = setTimeout(() => dispose(s), (f + 0.3) * 1000);
    if (A.cur === s) A.cur = null;
  };
  // A sound's buffers, made a piece at a time (the page stays responsive meanwhile).
  const pause = () => new Promise((r) => { const ch = new MessageChannel(); ch.port1.onmessage = () => r(); ch.port2.postMessage(0); });
  const realise = async (c, name, R) => {
    const parts = SCAPES[name].make(c, R), B = {};
    for (const k of Object.keys(parts)) { B[k] = await parts[k](); await pause(); }
    return B;
  };
  const stock = async (c, name) => {
    let p = A.cache.get(name);
    if (!p) {
      p = realise(c, name, prng((Math.random() * 4294967296) >>> 0));
      A.cache.set(name, p);
      p.catch(() => { if (A.cache.get(name) === p) A.cache.delete(name); });
    }
    return p;
  };
  const go = (name, fade, end, B) => {
    const c = A.ctx, cur = A.cur;
    // Only this sound's buffers (and the one fading out) stay.
    for (const k of [...A.cache.keys()]) if (k !== name && !(cur && k === cur.name)) A.cache.delete(k);
    if (cur && cur.name === name) { retime(cur, fade, end); return; }
    if (cur) finish(cur, fade);
    // A sleep asked for just before this play (the context still said 'running') ends here.
    c.resume().catch(() => {});
    const s = Run(c, name, A.volG, prng((Math.random() * 4294967296) >>> 0));
    SCAPES[name].build(s, s.lvl, B, s.R);
    A.cur = s;
    A.all.add(s);
    retime(s, fade, end);
    plan(s);
    if (!A.timer) A.timer = setInterval(() => A.all.forEach(plan), 3000);
  };
  // Running within 400 ms, or not yet (a browser that waits for a click before it allows sound).
  const wake = (c) => {
    if (c.state === 'running') return Promise.resolve(true);
    return Promise.race([
      c.resume().then(() => c.state === 'running', () => false),
      new Promise((r) => setTimeout(() => r(false), 400)),
    ]);
  };
  // Waiting for a click: the sound asked for starts with it.
  const GESTURES = ['pointerdown', 'keydown', 'touchend'];
  const onGesture = () => {
    GESTURES.forEach((e) => removeEventListener(e, onGesture, true));
    A.armed = false;
    const w = A.want;
    if (!w || !A.ctx) return;
    const left = w.at ? (w.at - Date.now()) / 1000 : null;
    if (left !== null && left < 1) { A.want = null; return; }
    A.ctx.resume();
    A.play(w.name, w.v, w.fade, left);
  };
  const arm = () => {
    if (A.armed) return;
    A.armed = true;
    GESTURES.forEach((e) => addEventListener(e, onGesture, true));
  };
  // A play is over without starting a sound (overtaken, failed, waiting for a click): with
  // nothing playing the engine rests (else the context would keep the audio device awake).
  const settle = (my) => {
    if (A.pend && A.pend.seq === my) A.pend = null;
    if (!A.all.size) rest();
  };
  // Play `name` at volume v (0…1), fading in over `fade` s (or over from what plays); `secs`:
  // fade out and end that many seconds from now (the focus session's end), null = play on.
  // Resolves 'ok', 'off' (no such sound), 'fail' (its recording couldn't be fetched or decoded;
  // what plays is left as it is) or 'mute': the browser waits for a click before it allows
  // sound — it starts with the next click then.
  A.play = async (name, v, fade, secs) => {
    if (!SCAPES[name]) return 'off';
    const c = A.init();
    if (!c) return 'mute';
    A.volume(v);
    // A later play or stop wins over this one while it waits.
    const my = ++A.seq;
    A.pend = { seq: my, name };
    A.want = { name, v, fade, at: secs > 0 ? Date.now() + secs * 1000 : 0 };
    if (!(await wake(c))) { settle(my); arm(); return 'mute'; }
    const w = A.want;
    if (!w || my !== A.seq) { settle(my); return 'ok'; }
    A.want = null;
    let B;
    try { B = await stock(c, w.name); } catch (_) { settle(my); return my === A.seq ? 'fail' : 'ok'; }
    if (my !== A.seq) { settle(my); return 'ok'; }
    A.pend = null;
    go(w.name, w.fade, w.at ? c.currentTime + Math.max(0.2, (w.at - Date.now()) / 1000) : Infinity, B);
    return 'ok';
  };
  A.stop = (fade) => {
    A.seq++;
    A.want = null;
    if (A.cur) finish(A.cur, fade == null ? 1.5 : fade);
    // Nothing plays (a sound let go while it loaded): rest now, not when its load ends.
    else if (A.ctx && !A.all.size) rest();
  };
  A.volume = (v) => {
    A.vol = Math.max(0, Math.min(1, +v || 0));
    if (A.volG) A.volG.gain.setTargetAtTime(A.vol * A.vol, A.ctx.currentTime, 0.06);
  };
  A.state = () => ({ name: A.cur ? A.cur.name : null, ctx: A.ctx ? A.ctx.state : 'none', waiting: !!A.want });
  // Back on screen after the system held the audio (another app, a device change): go on.
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && A.ctx && A.all.size && A.ctx.state !== 'running') A.ctx.resume();
  });
  // Offline render of a sound (checks, measurements): [left, right] Float32Arrays.
  A.render = async (name, secs, sr, seed) => {
    const OC = window.OfflineAudioContext || window.webkitOfflineAudioContext;
    const c = new OC(2, Math.round(secs * sr), sr);
    const R = prng(seed || 7);
    const B = await realise(c, name, R);
    const s = Run(c, name, c.destination, R);
    s.bus.gain.value = 1;
    SCAPES[name].build(s, s.lvl, B, R);
    s.plans.forEach((p) => p(secs));
    const r = await c.startRendering();
    return [r.getChannelData(0), r.getChannelData(1)];
  };
  A.names = Object.keys(SCAPES);
  window.__mono_amb = A;
})();
