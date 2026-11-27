// Mono's sync relay: a Cloudflare Worker that keeps one encrypted box per group of paired
// devices. It never sees a calendar — only the box id, a write token and ciphertext (see
// src/sync.rs in the app). Deploy: relay/README.md.
//
// API
//   GET  /v1/box/<32 hex>   200 + body + ETag | 304 (If-None-Match matches) | 404
//   PUT  /v1/box/<32 hex>   Authorization: Bearer <token>, If-Match: <etag> to replace the box,
//                           If-None-Match: * to create it  →  200 + ETag | 400 | 401 | 412 |
//                           413 | 429 (too many requests from this address) | 507 (relay full)
//
// Each box is a Durable Object: its storage is strongly consistent and requests to one box
// run one at a time, so If-Match really means "only if nobody wrote in between". (Workers KV
// is eventually consistent — a write can take a minute to show up elsewhere — which would let
// two devices overwrite each other's changes, and its free plan allows only 1,000 writes a day.)
//
// Abuse limits (anyone can reach the relay, and there are no accounts): a box holds at most
// MAX_BYTES of Mono ciphertext; each client address (for IPv6: each /56 network) may create
// NEW_BOXES boxes a day, and each address (IPv6: each /64) may make UPLOADS uploads per ten
// minutes; all boxes together may not grow past HARD_TOTAL (no new boxes past SOFT_TOTAL, so
// the people already syncing keep syncing); a box nobody synced with for KEEP_MS is deleted.

import { DurableObject } from "cloudflare:workers";

const DAY = 24 * 60 * 60 * 1000;
// The most a box may hold (src/sync.rs MAX_BODY). The calendar is compressed before it is
// encrypted: tens of thousands of events fit.
const MAX_BYTES = 2 * 1024 * 1024;
// A Durable Object stores values of up to 2 MB: bigger boxes are kept in pieces.
const CHUNK = 1_000_000;
// A box no device synced with (read or wrote) for this long is deleted; its devices still
// have the calendar and upload it again if they come back.
const KEEP_MS = 180 * DAY;
// Reading a box pushes its deletion back, at most once a week (each push is a write).
const TOUCH_MS = 7 * DAY;
// Per client address. New boxes are counted in storage (a day is longer than an idle Durable
// Object stays in memory); uploads in memory (a busy client keeps its counter alive).
// An IPv6 client is counted by its network (`v6bits`, see clientKey), not by its address: one
// home connection gets a /64 at least, often a /56, and may use any address in it.
const NEW_BOXES = { limit: 10, windowMs: DAY, v6bits: 56 };
const UPLOADS = { limit: 300, windowMs: 10 * 60 * 1000, v6bits: 64 };
// All boxes together, in bytes (the free plan stores 5 GB in all, with some overhead).
const SOFT_TOTAL = 3_000_000_000;
const HARD_TOTAL = 4_000_000_000;

const BOX = /^\/v1\/box\/([0-9a-f]{32})$/;
// The app's write token: 32 bytes, base64url (43 characters).
const TOKEN = /^[A-Za-z0-9_-]{43}$/;
// What the app uploads: "m1." + base64url(nonce ‖ ciphertext).
const BODY = /^m1\.[A-Za-z0-9_-]+$/;

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, PUT, OPTIONS",
  "Access-Control-Allow-Headers": "Authorization, If-Match, If-None-Match, Content-Type",
  "Access-Control-Expose-Headers": "ETag",
  "Access-Control-Max-Age": "86400",
};

// no-transform: Cloudflare must not compress the answers on the way — that would turn the
// ETag into a weak W/"…" one (and drop Content-Length).
function reply(status, body = null, headers = {}) {
  return new Response(status === 204 || status === 304 ? null : body, {
    status,
    headers: { ...CORS, "Cache-Control": "no-store, no-transform", "X-Content-Type-Options": "nosniff", ...headers },
  });
}

async function sha256hex(text) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

// Compare without leaking where two strings differ.
function same(a, b) {
  if (a.length !== b.length) return false;
  let x = 0;
  for (let i = 0; i < a.length; i++) x |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return x === 0;
}

// An ETag without the W/ a proxy may have put in front of it: the relay only makes strong
// ETags (from the content), so a weak copy of one still names the same version.
function bare(tag) {
  return (tag || "").trim().replace(/^W\//i, "").trim();
}

// Does an If-Match / If-None-Match header (possibly a list) name this ETag?
function names(header, etag) {
  return (header || "").split(",").some((t) => t.trim() === "*" || bare(t) === etag);
}

function bearer(request) {
  const auth = request.headers.get("Authorization") || "";
  return auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
}

// The 8 groups of an IPv6 address, each as 4 hex digits ("::1" → 0000 … 0001), or null when
// `ip` isn't one. A dotted IPv4 tail (::ffff:192.0.2.1) becomes the last two groups.
function hextets(ip) {
  let s = ip.trim().toLowerCase().replace(/^\[/, "").replace(/\]$/, "").split("%")[0];
  if (!s.includes(":")) return null;
  const v4 = /^(.*:)(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(s);
  if (v4) {
    const b = v4.slice(2).map(Number);
    if (b.some((x) => x > 255)) return null;
    s = v4[1] + ((b[0] << 8) | b[1]).toString(16) + ":" + ((b[2] << 8) | b[3]).toString(16);
  }
  const halves = s.split("::");
  if (halves.length > 2) return null;
  const head = halves[0] ? halves[0].split(":") : [];
  const tail = halves.length === 2 && halves[1] ? halves[1].split(":") : [];
  const fill = 8 - head.length - tail.length;
  if (halves.length === 2 ? fill < 1 : fill !== 0) return null;
  const g = [...head, ...Array(fill).fill("0"), ...tail];
  return g.every((x) => /^[0-9a-f]{1,4}$/.test(x)) ? g.map((x) => x.padStart(4, "0")) : null;
}

// What the per-address limits count for the client at `ip` (CF-Connecting-IP): an IPv4
// address as it is; an IPv6 address by its first `v6bits` bits (a multiple of 4), e.g.
// "2001:0db8:0001:0200::/56", since whoever has one address of a network can use them all.
// An IPv4-mapped address (::ffff:a.b.c.d) counts as that IPv4 address, or every client that
// arrives that way would share one key.
function clientKey(ip, v6bits) {
  const g = hextets(ip);
  if (!g) return ip;
  if (g.slice(0, 5).every((x) => x === "0000") && g[5] === "ffff") {
    return [g[6], g[7]].flatMap((x) => [parseInt(x.slice(0, 2), 16), parseInt(x.slice(2), 16)]).join(".");
  }
  const hex = g.join("").slice(0, v6bits / 4).padEnd(32, "0");
  const groups = hex.match(/.{4}/g).slice(0, Math.ceil(v6bits / 16));
  return groups.join(":") + "::/" + v6bits;
}

// A request body, but at most `max` bytes: null when there is more. Read piece by piece and
// given up on as soon as it is too long — an upload sent in chunks has no Content-Length to
// check first, and request.text() would keep all of it (up to 100 MB) in memory.
async function readCapped(stream, max) {
  if (!stream) return new Uint8Array(0);
  const reader = stream.getReader();
  const parts = [];
  let n = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    n += value.byteLength;
    if (n > max) {
      await reader.cancel().catch(() => {});
      return null;
    }
    parts.push(value);
  }
  const all = new Uint8Array(n);
  let at = 0;
  for (const p of parts) {
    all.set(p, at);
    at += p.byteLength;
  }
  return all;
}

const limiter = (env, key) => env.LIMITS.get(env.LIMITS.idFromName("ip:" + key));
const budget = (env) => env.BUDGET.get(env.BUDGET.idFromName("total"));

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method === "OPTIONS") return reply(204);
    if (url.pathname === "/") return reply(200, "Mono sync relay\n", { "Content-Type": "text/plain; charset=utf-8" });
    const m = BOX.exec(url.pathname);
    if (!m) return reply(404, "not found\n");
    const box = env.BOXES.get(env.BOXES.idFromName(m[1]));
    if (request.method === "GET") return box.fetch(request);
    if (request.method !== "PUT") {
      return reply(405, "method not allowed\n", { Allow: "GET, PUT, OPTIONS" });
    }
    if (Number(request.headers.get("Content-Length") || 0) > MAX_BYTES) return reply(413, "too big\n");
    if (!TOKEN.test(bearer(request))) return reply(401, "missing token\n");
    const ip = request.headers.get("CF-Connecting-IP") || "unknown";
    if (!(await limiter(env, clientKey(ip, UPLOADS.v6bits)).take("put", UPLOADS.limit, UPLOADS.windowMs, false))) {
      return reply(429, "too many uploads, try again later\n", { "Retry-After": "600" });
    }
    // Read here, not in the box: an oversized upload (with no Content-Length, so not refused
    // above) is cut off at MAX_BYTES and never keeps a box busy.
    const body = await readCapped(request.body, MAX_BYTES);
    if (body === null) return reply(413, "too big\n");
    const headers = new Headers(request.headers);
    headers.delete("Content-Length");
    headers.delete("Transfer-Encoding");
    // The box needs the address only to count new boxes; set here, so a client can't.
    headers.set("X-Mono-Client", clientKey(ip, NEW_BOXES.v6bits));
    return box.fetch(new Request(request.url, { method: "PUT", headers, body }));
  },
};

export class SyncBox extends DurableObject {
  async fetch(request) {
    return request.method === "GET" ? this.get(request) : this.put(request);
  }

  async get(request) {
    // One read for the metadata and every piece: always one consistent version.
    const all = await this.ctx.storage.list();
    const meta = all.get("meta");
    if (!meta) return reply(404, "empty\n");
    // Still in use: keep it (pushed back at most once a week).
    const alarm = await this.ctx.storage.getAlarm();
    if (alarm === null || alarm - Date.now() < KEEP_MS - TOUCH_MS) await this.ctx.storage.setAlarm(Date.now() + KEEP_MS);
    if (names(request.headers.get("If-None-Match"), meta.etag)) return reply(304, null, { ETag: meta.etag });
    let body = "";
    for (let i = 0; i < meta.chunks; i++) body += all.get("c" + i) ?? "";
    return reply(200, body, { ETag: meta.etag, "Content-Type": "application/octet-stream" });
  }

  async put(request) {
    const token = bearer(request);
    if (!TOKEN.test(token)) return reply(401, "missing token\n");
    // The Worker has already cut the body off at MAX_BYTES; checked again all the same.
    const bytes = await readCapped(request.body, MAX_BYTES);
    if (bytes === null) return reply(413, "too big\n");
    const body = new TextDecoder().decode(bytes);
    if (!BODY.test(body)) return reply(400, "not a Mono box\n");
    const tokenHash = await sha256hex(token);
    const etag = '"' + (await sha256hex(body)).slice(0, 32) + '"';
    const ifMatch = request.headers.get("If-Match");
    const ifNone = (request.headers.get("If-None-Match") || "").trim();
    const ip = request.headers.get("X-Mono-Client") || "unknown";
    // Check and write as one step: no other request to this box runs in between.
    return this.ctx.blockConcurrencyWhile(async () => {
      const meta = await this.ctx.storage.get("meta");
      if (meta && !same(meta.token, tokenHash)) return reply(401, "wrong token\n");
      if (ifNone === "*" && meta) return reply(412, "exists\n", { ETag: meta.etag });
      if (ifMatch && (!meta || !names(ifMatch, meta.etag))) {
        return reply(412, "changed\n", meta ? { ETag: meta.etag } : {});
      }
      if (!meta && ifNone !== "*") return reply(412, "a new box needs If-None-Match: *\n");
      if (meta && !ifMatch) return reply(412, "replacing a box needs If-Match\n", { ETag: meta.etag });
      if (!meta && !(await limiter(this.env, ip).take("new", NEW_BOXES.limit, NEW_BOXES.windowMs, true))) {
        return reply(429, "too many new boxes from this address, try again tomorrow\n", { "Retry-After": "86400" });
      }
      const delta = body.length - (meta ? meta.size : 0);
      if (delta !== 0 && !(await budget(this.env).change(delta, !meta))) return reply(507, "the relay is full\n");
      const entries = {};
      let n = 0;
      for (let at = 0; at < body.length || n === 0; at += CHUNK) entries["c" + n++] = body.slice(at, at + CHUNK);
      entries.meta = { etag, token: tokenHash, chunks: n, size: body.length, updated: Date.now() };
      await this.ctx.storage.put(entries);
      if (meta && meta.chunks > n) {
        const old = [];
        for (let i = n; i < meta.chunks; i++) old.push("c" + i);
        await this.ctx.storage.delete(old);
      }
      await this.ctx.storage.setAlarm(Date.now() + KEEP_MS);
      return reply(200, null, { ETag: etag });
    });
  }

  // Nobody synced with it for KEEP_MS: forget the box.
  async alarm() {
    const meta = await this.ctx.storage.get("meta");
    if (meta && meta.size) await budget(this.env).change(-meta.size, false);
    await this.ctx.storage.deleteAll();
  }
}

// Counts requests from one client address in fixed windows.
export class Limiter extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.mem = new Map();
  }

  // One more of `kind` if fewer than `limit` happened in this window. `durable`: counted in
  // storage (forgotten when the window ends) rather than in memory.
  async take(kind, limit, windowMs, durable) {
    const now = Date.now();
    let w = durable ? await this.ctx.storage.get(kind) : this.mem.get(kind);
    if (!w || now - w.start >= windowMs) w = { start: now, n: 0 };
    if (w.n >= limit) return false;
    w.n += 1;
    if (durable) {
      await this.ctx.storage.put(kind, w);
      await this.ctx.storage.setAlarm(w.start + windowMs);
    } else {
      this.mem.set(kind, w);
    }
    return true;
  }

  // The window is over: nothing about this address is kept.
  async alarm() {
    await this.ctx.storage.deleteAll();
  }
}

// The space all boxes use together (one number, no personal data).
export class Budget extends DurableObject {
  // Add `delta` bytes; refused (false) when growth would pass the limits.
  async change(delta, isNew) {
    const total = (await this.ctx.storage.get("total")) || 0;
    const next = Math.max(0, total + delta);
    if (delta > 0 && (next > HARD_TOTAL || (isNew && next > SOFT_TOTAL))) return false;
    await this.ctx.storage.put("total", next);
    return true;
  }
}
