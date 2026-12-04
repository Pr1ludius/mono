// Mono for Claude — the connector on connect.monocalendar.app (see README.md).
//
// Claude (claude.ai, the Claude apps, Claude Code) speaks MCP over HTTP to /mcp. Mono, running
// on the user's computer, keeps one WebSocket open to /link. A tool call from Claude is handed
// to that socket and Mono's answer handed back: the calendar stays on the user's computer, each
// answer passes through here in memory on its way to Claude, and nothing of it is stored or
// logged. When Mono isn't open, Claude hears so and can tell the user.
//
// - Room: a Durable Object per linked Mono. Holds Mono's socket (hibernating while idle), the
//   hash of the key Mono proves itself with, Claude's tokens (hashes only), and the tool list
//   Mono offers (no calendar data).
// - Directory: one Durable Object for the short pairing codes Mono shows, and for clients that
//   registered themselves (Dynamic Client Registration).
// - Limiter: request counters per client address, as in the sync relay.
//
// Linking is OAuth 2.1 with PKCE. Claude opens /authorize; the user types the code Mono shows
// (Settings → Data → AI assistants → Link Claude); Claude then gets an access token (1 hour)
// and a refresh token (90 days, a new one with every use) from /token. Only Claude's own
// callbacks (and loopback ones, for Claude Code) can receive a code, so a link from anyone
// else can't be used to get at a calendar.
import { DurableObject } from "cloudflare:workers";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const ACCESS_TTL = HOUR;
const REFRESH_TTL = 90 * DAY;
// A refresh token that was swapped for a new one still works this long, in case the answer
// carrying the new one was lost on the way (the client then retries with the old one).
const REFRESH_GRACE = 2 * MIN;
const CODE_TTL = 5 * MIN;
const PAIR_TTL = 10 * MIN;
// How long a tool call waits for Mono.
const CALL_WAIT = 25_000;
// A Mono that never linked Claude, or whose links all ran out, is forgotten after this.
const IDLE_ROOM = 30 * DAY;
const MAX_BODY = 1 << 20;
// The tool list Mono sends (JSON schemas; about 20 KB today).
const MAX_TOOLS = 256 * 1024;

const MODERN = ["2026-07-28"];
const LEGACY = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSIONS = [...MODERN, ...LEGACY];
const META_VERSION = "io.modelcontextprotocol/protocolVersion";
const META_CAPS = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER = "io.modelcontextprotocol/serverInfo";
// Mono's icon, the site's own files (assets/icon/make_icon.py). Claude shows a connector with an
// icon: MCP's serverInfo.icons where it reads them, else the address's favicon, so both point
// at the current icon (a favicon service once kept the old one for the site's domain).
const SITE = "https://monocalendar.app";
const ICONS = [
  { src: SITE + "/assets/favicon.svg", mimeType: "image/svg+xml", sizes: ["any"] },
  { src: SITE + "/assets/favicon-192.png", mimeType: "image/png", sizes: ["192x192"] },
];
const ICON_FILES = {
  "/favicon.ico": "/assets/favicon-192.png",
  "/favicon.svg": "/assets/favicon.svg",
  "/apple-touch-icon.png": "/assets/apple-touch-icon.png",
};
// The connector's own address in a browser: the website, with the icon for whoever looks.
const HOME = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Mono · Connector for Claude</title>
<link rel="icon" href="/favicon.svg" type="image/svg+xml"><link rel="icon" href="/favicon.ico" sizes="192x192" type="image/png">
<link rel="apple-touch-icon" href="/apple-touch-icon.png"><meta http-equiv="refresh" content="0; url=${SITE}/"></head>
<body><a href="${SITE}/">monocalendar.app</a></body></html>`;
const SCOPE = "calendar";
// Mono asks for this subprotocol and sends its key as a second one ("key.<key>"): a browser's
// WebSocket can't set headers, so this is how the web app can prove itself too.
const SUBPROTOCOL = "mono-link-1";

const ACCT = /^[0-9a-f]{32}$/;
// The key Mono keeps; also the secret half of codes and tokens: 32 bytes, base64url.
const SECRET = /^[A-Za-z0-9_-]{43}$/;
// Codes and tokens: "<acct>.<secret>", so each goes straight to its room.
const BEARER = /^([0-9a-f]{32})\.([A-Za-z0-9_-]{43})$/;
// Pairing codes: 8 consonants (RFC 8628's suggestion: easy to read and type, no words, no
// 0/O or 1/I), 20^8 ≈ 2.6·10^10, shown as BXKD-QRTM.
const PAIR_LETTERS = "BCDFGHJKLMNPQRSTVWXZ";
const PAIR = /^[BCDFGHJKLMNPQRSTVWXZ]{8}$/;

// What Claude hears when Mono can't answer.
const NOT_OPEN =
  "Mono isn't open on the user's computer right now, so the calendar can't be reached. Ask the user to open Mono there (in the background is enough), then try again.";
const NO_ANSWER =
  "Mono didn't answer in time — the computer may be asleep or offline. If you asked for a change, check with list_events whether it was made before trying again.";
// Used until Mono has said what it offers (it always has, once linked).
const INSTRUCTIONS =
  "Mono is the user's calendar (and to-do list) app, running on their computer. Times are wall-clock times in the user's time zone. Every change shows in Mono at once and the user can undo it there.";

// Who may receive an authorization code: Claude's own callback (claude.ai, the Claude apps)
// and loopback addresses (Claude Code and other programs on the user's own computer).
const CALLBACK_HOSTS = ["claude.ai", "claude.com"];
const LOOPBACK = ["localhost", "127.0.0.1"];

// Requests per client address.
const LIMITS = {
  page: { limit: 60, windowMs: 10 * MIN },
  // Typing a pairing code: the guard against guessing (counted in storage).
  pair: { limit: 12, windowMs: 10 * MIN, durable: true },
  register: { limit: 30, windowMs: HOUR },
  link: { limit: 60, windowMs: 10 * MIN },
  // A new Mono (a new room).
  room: { limit: 10, windowMs: DAY, durable: true },
};

// ---------------------------------------------------------------------------------------------
// Helpers

const enc = new TextEncoder();

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function randomSecret() {
  return b64url(crypto.getRandomValues(new Uint8Array(32)));
}

function randomPair() {
  // 20 letters: 240 of 256 byte values map evenly (12 times each); the rest are drawn again.
  let out = "";
  while (out.length < 8) {
    for (const b of crypto.getRandomValues(new Uint8Array(16))) {
      if (b < 240 && out.length < 8) out += PAIR_LETTERS[b % 20];
    }
  }
  return out;
}

async function sha256(text) {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", enc.encode(text)));
}

async function hashHex(text) {
  return [...(await sha256(text))].map((b) => b.toString(16).padStart(2, "0")).join("");
}

// Compare without leaking where two strings differ.
function same(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) return false;
  let x = 0;
  for (let i = 0; i < a.length; i++) x |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return x === 0;
}

// PKCE S256: base64url(SHA-256(verifier)) is the challenge.
async function pkceOk(verifier, challenge) {
  if (typeof verifier !== "string" || !/^[A-Za-z0-9._~-]{43,128}$/.test(verifier)) return false;
  return same(b64url(await sha256(verifier)), challenge);
}

// The body, or null when it's longer than `max` bytes.
async function readCapped(stream, max) {
  if (!stream) return new Uint8Array(0);
  const reader = stream.getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.byteLength;
    if (size > max) {
      await reader.cancel().catch(() => {});
      return null;
    }
    parts.push(value);
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out;
}

async function readText(request, max = MAX_BODY) {
  const bytes = await readCapped(request.body, max);
  return bytes === null ? null : new TextDecoder().decode(bytes);
}

// The 8 groups of an IPv6 address, each as 4 hex digits, or null when `ip` isn't one.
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

// What the limits count for the client at `ip`: an IPv4 address as it is, an IPv6 address by
// its /64 network (whoever has one address of it has them all).
function clientKey(ip) {
  const g = hextets(ip);
  if (!g) return ip;
  if (g.slice(0, 6).join(":") === "0000:0000:0000:0000:0000:ffff") {
    const n = (i) => parseInt(g[i], 16);
    return [n(6) >> 8, n(6) & 255, n(7) >> 8, n(7) & 255].join(".");
  }
  return g.slice(0, 4).join(":") + "::/64";
}

async function allowed(env, ip, kind) {
  const l = LIMITS[kind];
  const key = clientKey(ip || "unknown");
  return env.LIMITS.get(env.LIMITS.idFromName(key)).take(kind, l.limit, l.windowMs, !!l.durable);
}

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers":
    "Authorization, Content-Type, Accept, MCP-Protocol-Version, Mcp-Method, Mcp-Name, Last-Event-ID",
  "Access-Control-Expose-Headers": "WWW-Authenticate",
  "Access-Control-Max-Age": "86400",
};

function json(status, body, headers = {}) {
  return new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: {
      ...CORS,
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
      ...headers,
    },
  });
}

function oauthError(status, error, description) {
  return json(status, description ? { error, error_description: description } : { error });
}

function rpcError(id, code, message, data) {
  const error = data === undefined ? { code, message } : { code, message, data };
  return { jsonrpc: "2.0", id: id ?? null, error };
}

// ---------------------------------------------------------------------------------------------
// Clients and where their codes may go

// A redirect URI a code may be sent to.
function callbackOk(uri) {
  let u;
  try {
    u = new URL(uri);
  } catch {
    return false;
  }
  if (u.hash || u.username || u.password) return false;
  if (u.protocol === "https:") return CALLBACK_HOSTS.includes(u.hostname) && !u.port;
  if (u.protocol === "http:") return LOOPBACK.includes(u.hostname);
  return false;
}

// Is `asked` one of the client's registered redirect URIs? A loopback one may differ in its
// port (RFC 8252 §7.3: the program picks a free port each time).
function callbackMatches(asked, registered) {
  if (!callbackOk(asked)) return false;
  return registered.some((r) => {
    if (r === asked) return true;
    try {
      const a = new URL(asked);
      const b = new URL(r);
      return a.protocol === "http:" && LOOPBACK.includes(a.hostname) && a.hostname === b.hostname &&
        a.pathname === b.pathname && a.search === b.search;
    } catch {
      return false;
    }
  });
}

// Client ID Metadata Documents: an https client_id names a JSON document that describes the
// client (Claude's way). Kept for an hour.
const DOCS = new Map();

async function clientFromDocument(id) {
  const hit = DOCS.get(id);
  if (hit && hit.until > Date.now()) return hit.client;
  let u;
  try {
    u = new URL(id);
  } catch {
    return null;
  }
  if (u.protocol !== "https:" || u.port || u.username || u.password || u.hash || u.pathname === "/") return null;
  if (/^[\d.]+$/.test(u.hostname) || u.hostname.startsWith("[") || LOOPBACK.includes(u.hostname)) return null;
  let doc;
  try {
    const res = await fetch(id, { headers: { Accept: "application/json" }, redirect: "manual", signal: AbortSignal.timeout(5000) });
    if (!res.ok) return null;
    const bytes = await readCapped(res.body, 16 * 1024);
    if (!bytes) return null;
    doc = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return null;
  }
  if (!doc || doc.client_id !== id || !Array.isArray(doc.redirect_uris)) return null;
  const redirects = doc.redirect_uris.filter((r) => typeof r === "string").slice(0, 20);
  const client = { id, name: cleanName(doc.client_name) || u.hostname, redirects };
  DOCS.set(id, { client, until: Date.now() + HOUR });
  if (DOCS.size > 200) DOCS.delete(DOCS.keys().next().value);
  return client;
}

function cleanName(n) {
  return typeof n === "string" ? n.replace(/[\u0000-\u001f\u007f]/g, "").trim().slice(0, 60) : "";
}

async function findClient(env, id) {
  if (typeof id !== "string" || !id || id.length > 512) return null;
  if (id.startsWith("https://")) return clientFromDocument(id);
  if (!/^mono-[A-Za-z0-9_-]{22}$/.test(id)) return null;
  const c = await directory(env).client(id);
  return c ? { id, name: c.name, redirects: c.redirects } : null;
}

function directory(env) {
  return env.DIR.get(env.DIR.idFromName("directory"));
}

function room(env, acct) {
  return env.ROOMS.get(env.ROOMS.idFromName(acct));
}

// ---------------------------------------------------------------------------------------------
// The Worker

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const origin = url.origin;
    const path = url.pathname;
    const ip = request.headers.get("CF-Connecting-IP") || "";
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: CORS });

    if (path === "/.well-known/oauth-protected-resource" || path === "/.well-known/oauth-protected-resource/mcp") {
      return json(200, {
        resource: origin + "/mcp",
        authorization_servers: [origin],
        scopes_supported: [SCOPE],
        bearer_methods_supported: ["header"],
        resource_name: "Mono",
        resource_documentation: "https://monocalendar.app/",
      });
    }
    if (path === "/.well-known/oauth-authorization-server" || path === "/.well-known/oauth-authorization-server/mcp") {
      return json(200, {
        issuer: origin,
        authorization_endpoint: origin + "/authorize",
        token_endpoint: origin + "/token",
        registration_endpoint: origin + "/register",
        revocation_endpoint: origin + "/revoke",
        response_types_supported: ["code"],
        response_modes_supported: ["query"],
        grant_types_supported: ["authorization_code", "refresh_token"],
        code_challenge_methods_supported: ["S256"],
        token_endpoint_auth_methods_supported: ["none"],
        revocation_endpoint_auth_methods_supported: ["none"],
        scopes_supported: [SCOPE, "offline_access"],
        client_id_metadata_document_supported: true,
        authorization_response_iss_parameter_supported: true,
        service_documentation: "https://monocalendar.app/",
      });
    }
    if (path === "/mcp") {
      if (request.method !== "POST") return new Response(null, { status: 405, headers: { ...CORS, Allow: "POST" } });
      return mcp(request, env, origin);
    }
    if (path === "/link") return link(request, env, ip);
    if (path === "/authorize") {
      if (request.method === "GET") return authorizePage(request, env, origin, ip);
      if (request.method === "POST") return authorizeSubmit(request, env, origin, ip);
      return new Response(null, { status: 405, headers: { Allow: "GET, POST" } });
    }
    if (path === "/token" && request.method === "POST") return token(request, env);
    if (path === "/revoke" && request.method === "POST") return revoke(request, env);
    if (path === "/register" && request.method === "POST") return register(request, env, ip);
    if ((request.method === "GET" || request.method === "HEAD") && ICON_FILES[path]) {
      return new Response(null, { status: 301, headers: { Location: SITE + ICON_FILES[path], "Cache-Control": "public, max-age=86400" } });
    }
    if (path === "/" && (request.method === "GET" || request.method === "HEAD")) {
      return new Response(request.method === "HEAD" ? null : HOME, {
        status: 200,
        headers: {
          "Content-Type": "text/html; charset=utf-8",
          "Cache-Control": "public, max-age=3600",
          "Content-Security-Policy": "default-src 'none'; img-src 'self' " + SITE,
          "X-Content-Type-Options": "nosniff",
          "Referrer-Policy": "no-referrer",
        },
      });
    }
    return new Response("Not found", { status: 404, headers: { "Content-Type": "text/plain" } });
  },
};

// POST /mcp: Claude's requests, answered by the room the token belongs to.
async function mcp(request, env, origin) {
  // DNS rebinding can't reach a server on the internet, but the spec asks for the check: a
  // browser page may call from https (or a loopback page while testing), nothing else.
  const from = request.headers.get("Origin");
  if (from && !/^https:\/\/[^/]+$/.test(from) && !/^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(from)) {
    return json(403, rpcError(null, -32600, "Forbidden origin"));
  }
  const auth = request.headers.get("Authorization") || "";
  const m = BEARER.exec(auth.startsWith("Bearer ") ? auth.slice(7).trim() : "");
  const meta = `${origin}/.well-known/oauth-protected-resource/mcp`;
  if (!m) {
    return json(401, rpcError(null, -32001, "Unauthorized"), {
      "WWW-Authenticate": `Bearer resource_metadata="${meta}", scope="${SCOPE}"`,
    });
  }
  const text = await readText(request);
  if (text === null) return json(413, rpcError(null, -32600, "Request too large"));
  const headers = {
    version: request.headers.get("MCP-Protocol-Version"),
    method: request.headers.get("Mcp-Method"),
    name: request.headers.get("Mcp-Name"),
  };
  const out = await room(env, m[1]).mcp(m[2], text, headers);
  if (out.status === 401) {
    return json(401, rpcError(null, -32001, "Unauthorized"), {
      "WWW-Authenticate": `Bearer error="invalid_token", resource_metadata="${meta}", scope="${SCOPE}"`,
    });
  }
  return json(out.status, out.body);
}

// GET /link?acct=…: Mono's socket.
async function link(request, env, ip) {
  if ((request.headers.get("Upgrade") || "").toLowerCase() !== "websocket") {
    return new Response("Mono connects here.", { status: 426, headers: { "Content-Type": "text/plain" } });
  }
  const acct = new URL(request.url).searchParams.get("acct") || "";
  const protocols = (request.headers.get("Sec-WebSocket-Protocol") || "").split(",").map((s) => s.trim());
  const key = (protocols.find((p) => p.startsWith("key.")) || "").slice(4);
  if (!ACCT.test(acct) || !SECRET.test(key) || !protocols.includes(SUBPROTOCOL)) {
    return new Response("Bad request", { status: 400 });
  }
  if (!(await allowed(env, ip, "link"))) return new Response("Too many connections", { status: 429 });
  return room(env, acct).fetch(request);
}

// ---------------------------------------------------------------------------------------------
// OAuth

// The authorization request in `p` (query or form): { req } when it can go ahead, { page }
// when the client or its callback is wrong (shown, never redirected: RFC 6749 §4.1.2.1), or
// { redirect } with an error for the client.
async function checkRequest(env, origin, p) {
  const client = await findClient(env, p.get("client_id"));
  if (!client) return { page: "client" };
  let redirect = p.get("redirect_uri");
  if (!redirect && client.redirects.length === 1) redirect = client.redirects[0];
  if (!redirect || !callbackMatches(redirect, client.redirects)) return { page: "client" };
  const state = p.get("state");
  const fail = (error, description) => {
    const u = new URL(redirect);
    u.searchParams.set("error", error);
    if (description) u.searchParams.set("error_description", description);
    if (state !== null) u.searchParams.set("state", state);
    u.searchParams.set("iss", origin);
    return { redirect: u.toString() };
  };
  if (p.get("response_type") !== "code") return fail("unsupported_response_type");
  const challenge = p.get("code_challenge") || "";
  if (p.get("code_challenge_method") !== "S256" || !/^[A-Za-z0-9_-]{43}$/.test(challenge)) {
    return fail("invalid_request", "PKCE with S256 is required");
  }
  const resource = p.get("resource");
  if (resource !== null && ![origin, origin + "/", origin + "/mcp"].includes(resource)) {
    return fail("invalid_target");
  }
  return {
    req: {
      client,
      redirect,
      state,
      challenge,
      fields: ["response_type", "client_id", "redirect_uri", "state", "code_challenge", "code_challenge_method", "scope", "resource"]
        .filter((k) => p.get(k) !== null)
        .map((k) => [k, p.get(k)]),
    },
  };
}

async function authorizePage(request, env, origin, ip) {
  const lang = pickLang(request);
  if (!(await allowed(env, ip, "page"))) return page(lang, { error: "slow" }, 429);
  const c = await checkRequest(env, origin, new URL(request.url).searchParams);
  if (c.page) return page(lang, { broken: c.page });
  if (c.redirect) return redirectTo(c.redirect);
  return page(lang, { req: c.req });
}

async function authorizeSubmit(request, env, origin, ip) {
  const lang = pickLang(request);
  const text = await readText(request, 16 * 1024);
  const form = new URLSearchParams(text || "");
  const c = await checkRequest(env, origin, form);
  if (c.page) return page(lang, { broken: c.page }, 400);
  if (c.redirect) return redirectTo(c.redirect);
  if (!(await allowed(env, ip, "pair"))) return page(lang, { req: c.req, error: "slow" }, 429);
  const typed = (form.get("code") || "").toUpperCase().replace(/[^A-Z]/g, "");
  const acct = PAIR.test(typed) ? await directory(env).take(typed) : null;
  const code = acct
    ? await room(env, acct).authorize({ acct, client: c.req.client.id, name: c.req.client.name, redirect: c.req.redirect, challenge: c.req.challenge })
    : null;
  if (!code) return page(lang, { req: c.req, error: "wrong", typed: form.get("code") || "" }, 400);
  const u = new URL(c.req.redirect);
  u.searchParams.set("code", code);
  if (c.req.state !== null) u.searchParams.set("state", c.req.state);
  u.searchParams.set("iss", origin);
  return redirectTo(u.toString());
}

function redirectTo(location) {
  return new Response(null, { status: 303, headers: { Location: location, "Cache-Control": "no-store", "Referrer-Policy": "no-referrer" } });
}

// The token endpoint's parameters: a form (the standard), or JSON from a lenient client.
async function readParams(request) {
  const text = await readText(request, 16 * 1024);
  if (text === null) return null;
  if ((request.headers.get("Content-Type") || "").includes("application/json")) {
    try {
      const o = JSON.parse(text);
      const p = new URLSearchParams();
      for (const [k, v] of Object.entries(o || {})) if (typeof v === "string") p.set(k, v);
      return p;
    } catch {
      return null;
    }
  }
  return new URLSearchParams(text);
}

async function token(request, env) {
  const p = await readParams(request);
  if (!p) return oauthError(400, "invalid_request");
  const grant = p.get("grant_type");
  if (grant === "authorization_code") {
    const m = BEARER.exec(p.get("code") || "");
    if (!m) return oauthError(400, "invalid_grant");
    const out = await room(env, m[1]).redeem({
      acct: m[1],
      secret: m[2],
      client: p.get("client_id"),
      redirect: p.get("redirect_uri"),
      verifier: p.get("code_verifier"),
    });
    return out.error ? oauthError(400, out.error, out.description) : json(200, out);
  }
  if (grant === "refresh_token") {
    const m = BEARER.exec(p.get("refresh_token") || "");
    if (!m) return oauthError(400, "invalid_grant");
    const out = await room(env, m[1]).refresh({ acct: m[1], secret: m[2], client: p.get("client_id") });
    return out.error ? oauthError(400, out.error) : json(200, out);
  }
  return oauthError(400, "unsupported_grant_type");
}

// RFC 7009: always 200, whether or not the token was known.
async function revoke(request, env) {
  const p = await readParams(request);
  const m = BEARER.exec((p && p.get("token")) || "");
  if (m) await room(env, m[1]).revoke(m[2]);
  return json(200, {});
}

// Dynamic Client Registration (RFC 7591), for clients that don't use a metadata document.
async function register(request, env, ip) {
  if (!(await allowed(env, ip, "register"))) return oauthError(429, "invalid_request", "Too many registrations");
  let o;
  try {
    o = JSON.parse((await readText(request, 16 * 1024)) || "");
  } catch {
    return oauthError(400, "invalid_client_metadata");
  }
  const redirects = Array.isArray(o && o.redirect_uris) ? o.redirect_uris : [];
  if (!redirects.length || redirects.length > 10 || !redirects.every((r) => typeof r === "string" && callbackOk(r))) {
    return oauthError(400, "invalid_redirect_uri", "Only Claude's callback and loopback addresses can be used");
  }
  if (o.token_endpoint_auth_method && o.token_endpoint_auth_method !== "none") {
    return oauthError(400, "invalid_client_metadata", "Mono's clients are public: token_endpoint_auth_method none");
  }
  const id = "mono-" + b64url(crypto.getRandomValues(new Uint8Array(16)));
  const name = cleanName(o.client_name) || "Claude";
  await directory(env).register(id, { name, redirects });
  return json(201, {
    client_id: id,
    client_id_issued_at: Math.floor(Date.now() / 1000),
    client_name: name,
    redirect_uris: redirects,
    grant_types: ["authorization_code", "refresh_token"],
    response_types: ["code"],
    token_endpoint_auth_method: "none",
  });
}

// ---------------------------------------------------------------------------------------------
// MCP: the same JSON-RPC as `Mono --mcp` (src/mcp/server.rs), over HTTP and without sessions.
// The tools and their descriptions come from Mono itself, so they never drift apart.

// The answer to one message (null for notifications and responses). `room` gives tools(),
// names(), instructions(), app() and call(name, args).
async function rpc(m, room) {
  if (!m || typeof m !== "object" || Array.isArray(m)) return rpcError(null, -32600, "Invalid Request");
  const id = m.id === undefined || m.id === null ? null : m.id;
  if (typeof m.method !== "string") {
    const reply = "result" in m || "error" in m;
    return reply ? null : rpcError(id, -32600, "Invalid Request");
  }
  if (id === null) return null;
  const params = m.params && typeof m.params === "object" ? m.params : {};
  const meta = params._meta && typeof params._meta === "object" ? params._meta : null;
  const asked = meta && typeof meta[META_VERSION] === "string" ? meta[META_VERSION] : null;
  const modern = m.method === "server/discover" || (asked !== null && m.method !== "initialize");
  if (modern && asked !== null) {
    if (!MODERN.includes(asked)) {
      return rpcError(id, -32022, "Unsupported protocol version", { supported: VERSIONS, requested: asked });
    }
    if (m.method.startsWith("tools/") && !(META_CAPS in meta)) {
      return rpcError(id, -32602, "Invalid params: _meta must carry io.modelcontextprotocol/clientCapabilities");
    }
  }
  const info = { name: "mono", title: "Mono", version: room.app() || "connector", icons: ICONS, websiteUrl: SITE + "/" };
  let result;
  switch (m.method) {
    case "initialize": {
      const v = LEGACY.includes(params.protocolVersion) ? params.protocolVersion : LEGACY[0];
      result = {
        protocolVersion: v,
        capabilities: { tools: { listChanged: false } },
        serverInfo: info,
        instructions: room.instructions(),
      };
      break;
    }
    case "ping":
      result = {};
      break;
    case "server/discover":
      result = { supportedVersions: VERSIONS, capabilities: { tools: {} }, instructions: room.instructions() };
      break;
    case "tools/list":
      result = { tools: room.tools() };
      break;
    case "tools/call": {
      const name = params.name;
      if (typeof name !== "string") return rpcError(id, -32602, "Invalid params: name is missing");
      const args = params.arguments === undefined || params.arguments === null ? {} : params.arguments;
      if (typeof args !== "object" || Array.isArray(args)) {
        return rpcError(id, -32602, "Invalid params: arguments must be an object");
      }
      if (!room.names().includes(name)) return rpcError(id, -32602, `Unknown tool: ${name}`);
      const reply = await room.call(name, args);
      const ok = reply.ok === true;
      const text = ok
        ? JSON.stringify(reply.result === undefined ? {} : reply.result)
        : typeof reply.error === "string"
          ? reply.error
          : "Mono couldn't do that.";
      result = { content: [{ type: "text", text }], isError: !ok };
      break;
    }
    default:
      return rpcError(id, -32601, `Method not found: ${m.method}`);
  }
  if (modern) {
    result.resultType = "complete";
    result._meta = { [META_SERVER]: info };
  }
  return { jsonrpc: "2.0", id, result };
}

// One HTTP request's body: { status, body } (body null: 202, nothing to answer).
async function rpcBody(text, headers, room) {
  let m;
  try {
    m = JSON.parse(text);
  } catch {
    return { status: 400, body: rpcError(null, -32700, "Parse error") };
  }
  if (headers.version && !VERSIONS.includes(headers.version)) {
    return {
      status: 400,
      body: rpcError(m && m.id, -32022, "Unsupported protocol version", { supported: VERSIONS, requested: headers.version }),
    };
  }
  // The routing headers of 2026-07-28 must say what the body says.
  if (m && !Array.isArray(m) && typeof m === "object") {
    if (headers.method && headers.method !== m.method) {
      return { status: 400, body: rpcError(m.id, -32600, "Mcp-Method doesn't match the request") };
    }
    const name = m.params && m.params.name;
    if (headers.name && m.method === "tools/call" && headers.name !== name) {
      return { status: 400, body: rpcError(m.id, -32600, "Mcp-Name doesn't match the request") };
    }
  }
  if (Array.isArray(m)) {
    if (!m.length) return { status: 400, body: rpcError(null, -32600, "Invalid Request: empty batch") };
    const answers = (await Promise.all(m.map((x) => rpc(x, room)))).filter((a) => a !== null);
    return answers.length ? { status: 200, body: answers } : { status: 202, body: null };
  }
  const a = await rpc(m, room);
  return a === null ? { status: 202, body: null } : { status: 200, body: a };
}

// ---------------------------------------------------------------------------------------------
// Room: one linked Mono.
//
// Storage: "acct", "key" (SHA-256 of Mono's key), "meta" ({ app, device, tools, names,
// instructions, seen }), "pair" ({ code, exp }), "code:<hash>" (authorization codes) and
// "tok:<hash>" (tokens: { kind: "access" | "refresh", client, name, fam, exp, since, used }).
export class Room extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    // Calls waiting for Mono's answer: id → resolve.
    this.waiting = new Map();
    this.meta = null;
    // The web app's keepalive (a browser can't send protocol pings) is answered without
    // waking the room.
    if (typeof WebSocketRequestResponsePair !== "undefined") {
      ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
    }
  }

  async fetch(request) {
    const url = new URL(request.url);
    const acct = url.searchParams.get("acct") || "";
    const protocols = (request.headers.get("Sec-WebSocket-Protocol") || "").split(",").map((s) => s.trim());
    const key = (protocols.find((p) => p.startsWith("key.")) || "").slice(4);
    const ok = await this.admit(acct, key, request.headers.get("CF-Connecting-IP") || "");
    if (ok !== true) return new Response(ok, { status: ok === "Too many new links" ? 429 : 403 });
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    this.ctx.acceptWebSocket(server);
    this.adopt(server);
    return new Response(null, { status: 101, webSocket: client, headers: { "Sec-WebSocket-Protocol": SUBPROTOCOL } });
  }

  // May this key open the room? The first key a room hears is its key (a new Mono).
  async admit(acct, key, ip) {
    if (!ACCT.test(acct) || !SECRET.test(key)) return "Bad key";
    const hash = await hashHex(key);
    const known = await this.ctx.storage.get("key");
    if (known) return same(known, hash) ? true : "This link was reset";
    if (!(await allowed(this.env, ip, "room"))) return "Too many new links";
    await this.ctx.storage.put({ acct, key: hash, meta: { seen: Date.now() } });
    await this.keepAlarm();
    return true;
  }

  // The socket that just proved itself is Mono's; one before it (a connection that died
  // without closing) goes.
  adopt(ws) {
    for (const old of this.ctx.getWebSockets()) {
      if (old !== ws) {
        try {
          old.close(4000, "replaced");
        } catch {}
      }
    }
    ws.serializeAttachment({ since: Date.now() });
  }

  device() {
    return this.ctx.getWebSockets().find((ws) => ws.readyState === 1) || null;
  }

  async loadMeta() {
    if (!this.meta) this.meta = (await this.ctx.storage.get("meta")) || {};
    return this.meta;
  }

  async webSocketMessage(ws, message) {
    if (typeof message !== "string" || message === "ping") return;
    let m;
    try {
      m = JSON.parse(message);
    } catch {
      return;
    }
    if (m && m.reply && typeof m.reply.id === "string") {
      const done = this.waiting.get(m.reply.id);
      if (done) done(m.reply);
    } else if (m && m.hello && typeof m.hello === "object") {
      await this.hello(ws, m.hello);
    }
  }

  async webSocketClose(ws, code, reason) {
    try {
      ws.close(code, reason);
    } catch {}
    await this.seen();
  }

  async webSocketError() {
    await this.seen();
  }

  async seen() {
    const meta = await this.loadMeta();
    meta.seen = Date.now();
    if ((await this.ctx.storage.get("key")) !== undefined) await this.ctx.storage.put("meta", meta);
  }

  // What Mono says when it connects: its version, its tools, whether it wants a pairing code,
  // or that it is going away for good ("forget": the user turned the link off).
  async hello(ws, h) {
    if (h.forget === true) {
      await this.forget(ws);
      return;
    }
    const meta = await this.loadMeta();
    meta.seen = Date.now();
    if (typeof h.app === "string") meta.app = h.app.slice(0, 40);
    if (typeof h.device === "string") meta.device = h.device.slice(0, 40);
    if (typeof h.instructions === "string") meta.instructions = h.instructions.slice(0, 4000);
    if (Array.isArray(h.tools) && JSON.stringify(h.tools).length <= MAX_TOOLS) {
      meta.tools = h.tools.filter((t) => t && typeof t === "object" && typeof t.name === "string");
    }
    if (Array.isArray(h.names)) meta.names = h.names.filter((n) => typeof n === "string").slice(0, 100);
    await this.ctx.storage.put("meta", meta);
    // A code lives only while Mono shows it: a hello without "pair" ends it.
    let pair = null;
    if (h.pair === true || h.pair === "new") pair = await this.pairCode(h.pair === "new");
    else await this.dropPair();
    send(ws, { hi: { linked: await this.linked(), pair } });
  }

  async dropPair() {
    const p = await this.ctx.storage.get("pair");
    if (!p) return;
    await directory(this.env).drop(p.code, await this.ctx.storage.get("acct"));
    await this.ctx.storage.delete("pair");
  }

  // The pairing code Mono shows: the current one while it has more than a minute left, else
  // a new one.
  async pairCode(fresh) {
    const now = Date.now();
    const acct = await this.ctx.storage.get("acct");
    let p = await this.ctx.storage.get("pair");
    if (p && !fresh && p.exp - now > MIN) return p;
    const dir = directory(this.env);
    if (p) await dir.drop(p.code, acct);
    for (let i = 0; i < 5; i++) {
      const code = randomPair();
      const exp = now + PAIR_TTL;
      if (await dir.claim(code, acct, exp)) {
        p = { code, exp };
        await this.ctx.storage.put("pair", p);
        return p;
      }
    }
    return null;
  }

  // The clients that hold a live refresh token: [{ client: "Claude", since }], `since` the
  // latest link under that name (Mono spots a new link by it).
  async linked() {
    const now = Date.now();
    const by = new Map();
    for (const t of (await this.ctx.storage.list({ prefix: "tok:" })).values()) {
      if (t.kind !== "refresh" || t.exp <= now || t.used) continue;
      const since = by.get(t.name);
      if (since === undefined || t.since > since) by.set(t.name, t.since);
    }
    return [...by].map(([client, since]) => ({ client, since })).sort((a, b) => a.since - b.since);
  }

  // Mono shows who is linked; `joined`: the client that was linked just now.
  async tellLinked(joined) {
    const ws = this.device();
    if (ws) send(ws, joined ? { linked: await this.linked(), joined } : { linked: await this.linked() });
  }

  // The user typed this room's pairing code: an authorization code for the client.
  async authorize({ acct, client, name, redirect, challenge }) {
    if (!(await this.ctx.storage.get("key"))) return null;
    const secret = randomSecret();
    await this.ctx.storage.put("code:" + (await hashHex(secret)), {
      client,
      name,
      redirect,
      challenge,
      exp: Date.now() + CODE_TTL,
    });
    await this.ctx.storage.delete("pair");
    return acct + "." + secret;
  }

  async redeem({ acct, secret, client, redirect, verifier }) {
    const key = "code:" + (await hashHex(secret));
    const c = await this.ctx.storage.get(key);
    if (!c) return { error: "invalid_grant" };
    // Once only, whatever happens next.
    await this.ctx.storage.delete(key);
    if (c.exp <= Date.now()) return { error: "invalid_grant", description: "The code expired" };
    if (client !== null && client !== c.client) return { error: "invalid_grant" };
    if (redirect !== null && redirect !== c.redirect) return { error: "invalid_grant" };
    if (!(await pkceOk(verifier, c.challenge))) return { error: "invalid_grant", description: "PKCE check failed" };
    const out = await this.issue(acct, { client: c.client, name: c.name, fam: randomSecret().slice(0, 16), since: Date.now() });
    await this.tellLinked(c.name);
    return out;
  }

  async refresh({ acct, secret, client }) {
    const key = "tok:" + (await hashHex(secret));
    const t = await this.ctx.storage.get(key);
    const now = Date.now();
    if (!t || t.kind !== "refresh" || t.exp <= now) return { error: "invalid_grant" };
    if (client !== null && client !== t.client) return { error: "invalid_grant" };
    if (t.used && now - t.used > REFRESH_GRACE) {
      // An old refresh token came back after its successor was out: someone else may hold
      // it. The whole family goes.
      await this.dropFamily(t.fam);
      await this.tellLinked();
      return { error: "invalid_grant" };
    }
    if (!t.used) {
      t.used = now;
      t.exp = Math.min(t.exp, now + REFRESH_GRACE);
      await this.ctx.storage.put(key, t);
    }
    return this.issue(acct, { client: t.client, name: t.name, fam: t.fam, since: t.since });
  }

  async issue(acct, { client, name, fam, since }) {
    const now = Date.now();
    const access = randomSecret();
    const refresh = randomSecret();
    await this.ctx.storage.put({
      ["tok:" + (await hashHex(access))]: { kind: "access", client, name, fam, exp: now + ACCESS_TTL },
      ["tok:" + (await hashHex(refresh))]: { kind: "refresh", client, name, fam, since, exp: now + REFRESH_TTL },
    });
    await this.prune();
    await this.keepAlarm();
    return {
      access_token: acct + "." + access,
      token_type: "Bearer",
      expires_in: ACCESS_TTL / 1000,
      refresh_token: acct + "." + refresh,
      scope: SCOPE,
    };
  }

  async revoke(secret) {
    const t = await this.ctx.storage.get("tok:" + (await hashHex(secret)));
    if (!t) return;
    await this.dropFamily(t.fam);
    await this.tellLinked();
  }

  async dropFamily(fam) {
    const gone = [];
    for (const [k, t] of await this.ctx.storage.list({ prefix: "tok:" })) if (t.fam === fam) gone.push(k);
    if (gone.length) await this.ctx.storage.delete(gone);
  }

  // Expired codes and tokens go.
  async prune() {
    const now = Date.now();
    const gone = [];
    for (const prefix of ["tok:", "code:"]) {
      for (const [k, t] of await this.ctx.storage.list({ prefix })) if (t.exp <= now) gone.push(k);
    }
    for (let i = 0; i < gone.length; i += 128) await this.ctx.storage.delete(gone.slice(i, i + 128));
  }

  // Once a day: tidy up, and forget a room that is no longer used.
  async alarm() {
    await this.prune();
    const now = Date.now();
    const p = await this.ctx.storage.get("pair");
    if (p && p.exp <= now) await this.ctx.storage.delete("pair");
    const tokens = (await this.ctx.storage.list({ prefix: "tok:", limit: 1 })).size;
    const meta = await this.loadMeta();
    if (!tokens && !this.device() && now - (meta.seen || 0) > IDLE_ROOM) {
      await this.ctx.storage.deleteAlarm();
      await this.ctx.storage.deleteAll();
      this.meta = null;
      return;
    }
    await this.ctx.storage.setAlarm(now + DAY);
  }

  async keepAlarm() {
    if ((await this.ctx.storage.getAlarm()) === null) await this.ctx.storage.setAlarm(Date.now() + DAY);
  }

  // The user turned the link off in Mono: Claude's tokens, the code, everything goes.
  async forget(ws) {
    const p = await this.ctx.storage.get("pair");
    const acct = await this.ctx.storage.get("acct");
    if (p) await directory(this.env).drop(p.code, acct);
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
    this.meta = null;
    for (const w of this.ctx.getWebSockets()) {
      try {
        w.close(4100, "forgotten");
      } catch {}
    }
    if (ws) {
      try {
        ws.close(4100, "forgotten");
      } catch {}
    }
  }

  // POST /mcp with this room's token.
  async mcp(secret, text, headers) {
    const t = await this.ctx.storage.get("tok:" + (await hashHex(secret)));
    if (!t || t.kind !== "access" || t.exp <= Date.now()) return { status: 401 };
    const meta = await this.loadMeta();
    const self = this;
    return rpcBody(text, headers, {
      tools: () => meta.tools || [],
      names: () => meta.names || (meta.tools || []).map((x) => x.name),
      instructions: () => meta.instructions || INSTRUCTIONS,
      app: () => meta.app || "",
      call: (name, args) => self.call(name, args, t.name),
    });
  }

  // Hand a tool call to Mono and wait for its answer.
  async call(tool, args, client) {
    const ws = this.device();
    if (!ws) return { ok: false, error: NOT_OPEN };
    const id = crypto.randomUUID();
    let timer;
    const answer = new Promise((resolve) => {
      this.waiting.set(id, resolve);
      timer = setTimeout(() => resolve(null), CALL_WAIT);
    });
    try {
      ws.send(JSON.stringify({ call: { id, tool, args, client } }));
    } catch {
      this.waiting.delete(id);
      clearTimeout(timer);
      return { ok: false, error: NOT_OPEN };
    }
    const reply = await answer;
    this.waiting.delete(id);
    clearTimeout(timer);
    return reply || { ok: false, error: NO_ANSWER };
  }
}

function send(ws, msg) {
  try {
    ws.send(JSON.stringify(msg));
  } catch {}
}

// ---------------------------------------------------------------------------------------------
// Directory: pairing codes ("p:<code>" → { acct, exp }) and registered clients
// ("c:<id>" → { name, redirects, used }).
export class Directory extends DurableObject {
  async claim(code, acct, exp) {
    const p = await this.ctx.storage.get("p:" + code);
    if (p && p.exp > Date.now()) return false;
    await this.ctx.storage.put("p:" + code, { acct, exp });
    if ((await this.ctx.storage.getAlarm()) === null) await this.ctx.storage.setAlarm(exp + MIN);
    return true;
  }

  // The room a code belongs to; a code works once.
  async take(code) {
    const p = await this.ctx.storage.get("p:" + code);
    if (!p) return null;
    await this.ctx.storage.delete("p:" + code);
    return p.exp > Date.now() ? p.acct : null;
  }

  async drop(code, acct) {
    const p = await this.ctx.storage.get("p:" + code);
    if (p && p.acct === acct) await this.ctx.storage.delete("p:" + code);
  }

  async register(id, client) {
    await this.ctx.storage.put("c:" + id, { ...client, used: Date.now() });
    if ((await this.ctx.storage.getAlarm()) === null) await this.ctx.storage.setAlarm(Date.now() + DAY);
  }

  async client(id) {
    const c = await this.ctx.storage.get("c:" + id);
    if (!c) return null;
    // Noted once a day at most: a client in use is kept.
    if (Date.now() - c.used > DAY) await this.ctx.storage.put("c:" + id, { ...c, used: Date.now() });
    return c;
  }

  // Expired codes go; so do registered clients unused for half a year.
  async alarm() {
    const now = Date.now();
    const gone = [];
    let next = null;
    for (const [k, v] of await this.ctx.storage.list({ prefix: "p:" })) {
      if (v.exp <= now) gone.push(k);
      else next = Math.min(next ?? Infinity, v.exp + MIN);
    }
    let clients = 0;
    for (const [k, v] of await this.ctx.storage.list({ prefix: "c:" })) {
      if (now - v.used > 180 * DAY) gone.push(k);
      else clients++;
    }
    for (let i = 0; i < gone.length; i += 128) await this.ctx.storage.delete(gone.slice(i, i + 128));
    if (clients) next = Math.min(next ?? Infinity, now + DAY);
    if (next !== null) await this.ctx.storage.setAlarm(next);
  }
}

// ---------------------------------------------------------------------------------------------
// Limiter: counters per client address (the sync relay's).
export class Limiter extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.mem = new Map();
  }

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

  async alarm() {
    await this.ctx.storage.deleteAll();
  }
}

// ---------------------------------------------------------------------------------------------
// The page Claude opens: type the code from Mono.

const TEXTS = {
  en: {
    title: "Link Claude to Mono",
    lead: "{client} asks to use your Mono calendar: to see, add, change and delete events and to-dos when you ask it to.",
    how: "In Mono, open Settings → Data → AI assistants and press “Link Claude”. Type the code Mono shows:",
    label: "Code from Mono",
    link: "Link",
    back: "Then you’ll go back to {host}.",
    note: "Mono answers while it’s open on your computer — in the background is enough. You can unlink Claude in Mono at any time.",
    wrong: "That code didn’t work. Check it in Mono: each code works once, for 10 minutes.",
    slow: "Too many tries. Wait a few minutes, then try again.",
    broken: "This link can’t be used",
    broken_how: "Only Claude can be linked to Mono here. Start again in Claude.",
    privacy: "Privacy",
    terms: "Terms",
    tm: "Claude is a trademark of Anthropic, PBC. Mono is an independent app, not affiliated with Anthropic.",
  },
  ru: {
    title: "Подключение Claude к Mono",
    lead: "{client} просит доступ к календарю Mono: видеть, добавлять, менять и удалять события и задачи, когда вы об этом попросите.",
    how: "В Mono откройте Настройки → Данные → ИИ-ассистенты и нажмите «Подключить Claude». Введите код, который покажет Mono:",
    label: "Код из Mono",
    link: "Подключить",
    back: "После этого вы вернётесь на {host}.",
    note: "Mono отвечает, пока он открыт на вашем компьютере — достаточно в фоне. Отключить Claude можно в Mono в любой момент.",
    wrong: "Код не подошёл. Сверьте его с Mono: каждый код действует один раз и 10 минут.",
    slow: "Слишком много попыток. Подождите несколько минут и попробуйте снова.",
    broken: "Эту ссылку нельзя использовать",
    broken_how: "Здесь к Mono можно подключить только Claude. Начните заново в Claude.",
    privacy: "Конфиденциальность",
    terms: "Условия",
    tm: "Claude — товарный знак Anthropic, PBC. Mono — независимое приложение, не связанное с Anthropic.",
  },
  uk: {
    title: "Підключення Claude до Mono",
    lead: "{client} просить доступ до календаря Mono: бачити, додавати, змінювати й видаляти події та завдання, коли ви про це попросите.",
    how: "У Mono відкрийте Налаштування → Дані → ШІ-асистенти й натисніть «Підключити Claude». Введіть код, який покаже Mono:",
    label: "Код із Mono",
    link: "Підключити",
    back: "Після цього ви повернетеся на {host}.",
    note: "Mono відповідає, поки він відкритий на вашому комп’ютері — достатньо у фоні. Відключити Claude можна в Mono будь-коли.",
    wrong: "Код не підійшов. Звірте його з Mono: кожен код діє один раз і 10 хвилин.",
    slow: "Забагато спроб. Зачекайте кілька хвилин і спробуйте знову.",
    broken: "Це посилання не можна використати",
    broken_how: "Тут до Mono можна підключити лише Claude. Почніть заново в Claude.",
    privacy: "Конфіденційність",
    terms: "Умови",
    tm: "Claude — торговельна марка Anthropic, PBC. Mono — незалежний застосунок, не пов’язаний з Anthropic.",
  },
  de: {
    title: "Claude mit Mono verbinden",
    lead: "{client} möchte deinen Mono-Kalender nutzen: Termine und Aufgaben sehen, hinzufügen, ändern und löschen, wenn du darum bittest.",
    how: "Öffne in Mono Einstellungen → Daten → KI-Assistenten und klicke auf „Claude verbinden“. Gib den Code ein, den Mono zeigt:",
    label: "Code aus Mono",
    link: "Verbinden",
    back: "Danach geht es zurück zu {host}.",
    note: "Mono antwortet, solange es auf deinem Computer geöffnet ist – im Hintergrund genügt. Du kannst Claude jederzeit in Mono trennen.",
    wrong: "Dieser Code hat nicht gepasst. Prüfe ihn in Mono: Jeder Code gilt einmal und 10 Minuten lang.",
    slow: "Zu viele Versuche. Warte ein paar Minuten und versuche es dann erneut.",
    broken: "Dieser Link kann nicht verwendet werden",
    broken_how: "Hier lässt sich nur Claude mit Mono verbinden. Beginne in Claude von vorn.",
    privacy: "Datenschutz",
    terms: "Nutzungsbedingungen",
    tm: "Claude ist eine Marke von Anthropic, PBC. Mono ist eine unabhängige App und nicht mit Anthropic verbunden.",
  },
  fr: {
    title: "Relier Claude à Mono",
    lead: "{client} demande à utiliser votre calendrier Mono : voir, ajouter, modifier et supprimer des événements et des tâches quand vous le lui demandez.",
    how: "Dans Mono, ouvrez Réglages → Données → Assistants IA et appuyez sur « Relier Claude ». Saisissez le code affiché par Mono :",
    label: "Code de Mono",
    link: "Relier",
    back: "Vous reviendrez ensuite sur {host}.",
    note: "Mono répond tant qu’il est ouvert sur votre ordinateur — en arrière-plan suffit. Vous pouvez délier Claude dans Mono à tout moment.",
    wrong: "Ce code n’a pas fonctionné. Vérifiez-le dans Mono : chaque code ne sert qu’une fois, pendant 10 minutes.",
    slow: "Trop d’essais. Patientez quelques minutes, puis réessayez.",
    broken: "Ce lien ne peut pas être utilisé",
    broken_how: "Seul Claude peut être relié à Mono ici. Recommencez depuis Claude.",
    privacy: "Confidentialité",
    terms: "Conditions",
    tm: "Claude est une marque d’Anthropic, PBC. Mono est une app indépendante, sans lien avec Anthropic.",
  },
  es: {
    title: "Conectar Claude con Mono",
    lead: "{client} pide usar tu calendario de Mono: ver, añadir, cambiar y eliminar eventos y tareas cuando se lo pidas.",
    how: "En Mono, abre Ajustes → Datos → Asistentes de IA y pulsa «Conectar Claude». Escribe el código que muestra Mono:",
    label: "Código de Mono",
    link: "Conectar",
    back: "Después volverás a {host}.",
    note: "Mono responde mientras está abierto en tu ordenador; basta con que esté en segundo plano. Puedes desconectar Claude en Mono cuando quieras.",
    wrong: "Ese código no ha funcionado. Compruébalo en Mono: cada código sirve una vez y durante 10 minutos.",
    slow: "Demasiados intentos. Espera unos minutos y vuelve a intentarlo.",
    broken: "Este enlace no se puede usar",
    broken_how: "Aquí solo se puede conectar Claude con Mono. Empieza de nuevo en Claude.",
    privacy: "Privacidad",
    terms: "Términos",
    tm: "Claude es una marca de Anthropic, PBC. Mono es una app independiente, sin relación con Anthropic.",
  },
  nl: {
    title: "Claude koppelen aan Mono",
    lead: "{client} vraagt om je Mono-agenda te gebruiken: afspraken en taken bekijken, toevoegen, wijzigen en verwijderen wanneer je daarom vraagt.",
    how: "Open in Mono Instellingen → Gegevens → AI-assistenten en druk op ‘Claude koppelen’. Typ de code die Mono toont:",
    label: "Code uit Mono",
    link: "Koppelen",
    back: "Daarna ga je terug naar {host}.",
    note: "Mono antwoordt zolang het open is op je computer — op de achtergrond is genoeg. Je kunt Claude altijd ontkoppelen in Mono.",
    wrong: "Die code werkte niet. Controleer hem in Mono: elke code werkt één keer, 10 minuten lang.",
    slow: "Te veel pogingen. Wacht een paar minuten en probeer het opnieuw.",
    broken: "Deze link kan niet worden gebruikt",
    broken_how: "Hier kan alleen Claude aan Mono worden gekoppeld. Begin opnieuw in Claude.",
    privacy: "Privacy",
    terms: "Voorwaarden",
    tm: "Claude is een handelsmerk van Anthropic, PBC. Mono is een onafhankelijke app, niet verbonden aan Anthropic.",
  },
};

function pickLang(request) {
  const header = request.headers.get("Accept-Language") || "";
  for (const part of header.split(",")) {
    const tag = part.split(";")[0].trim().toLowerCase().slice(0, 2);
    if (TEXTS[tag]) return tag;
  }
  return "en";
}

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

// The calendar-page mark (as in Mono's icon).
// Mono's icon (assets/icon/mark.svg, the app's own).
const MARK = `<svg class="mark" width="52" height="52" viewBox="0 0 1024 1024" aria-hidden="true"><defs><linearGradient id="bm-g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#19191C"/><stop offset="1" stop-color="#0B0B0D"/></linearGradient><linearGradient id="bm-p" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#EEF0F4"/></linearGradient><linearGradient id="bm-h" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4C9BFF"/><stop offset="1" stop-color="#1570D1"/></linearGradient><linearGradient id="bm-f" gradientUnits="userSpaceOnUse" x1="684.0" y1="684.0" x2="531" y2="531"><stop offset="0" stop-color="#C3C7D0"/><stop offset="1" stop-color="#FAFBFC"/></linearGradient><linearGradient id="bm-a" gradientUnits="userSpaceOnUse" x1="436" y1="436" x2="920" y2="920"><stop offset="0" stop-color="#2E8BFF"/><stop offset="0.35" stop-color="#1570D1"/><stop offset="0.62" stop-color="#5E5CE6"/><stop offset="0.9" stop-color="#9B6BF2"/></linearGradient></defs><rect width="1024" height="1024" rx="230" fill="url(#bm-g)"/><path d="M 912 432 V 794 A 118 118 0 0 1 794 912 H 432 Z" fill="url(#bm-a)"/><path d="M 230 112 H 794 A 118 118 0 0 1 912 230 V 456 L 456 912 H 230 A 118 118 0 0 1 112 794 V 230 A 118 118 0 0 1 230 112 Z" fill="url(#bm-p)"/><path d="M 230 112 H 794 A 118 118 0 0 1 912 230 V 316 H 112 V 230 A 118 118 0 0 1 230 112 Z" fill="url(#bm-h)"/><path d="M 912 456 Q 720.5 450 531 531 Q 450 720.5 456 912 Z" fill="url(#bm-f)"/><rect x="3" y="3" width="1018" height="1018" rx="227" fill="none" stroke="rgba(255,255,255,.10)" stroke-width="6"/></svg>`;

// The website's legal pages (in Russian for ru and uk; English otherwise).
const site = (doc, lang) => `https://monocalendar.app/${doc}.html${lang === "ru" || lang === "uk" ? "?lang=ru" : ""}`;

function page(lang, { req, error, broken, typed }, status = 200) {
  const t = TEXTS[lang];
  let body;
  if (broken) {
    body = `<h1>${esc(t.broken)}</h1><p class="lead">${esc(t.broken_how)}</p>`;
  } else if (!req) {
    body = `<h1>${esc(t.title)}</h1><p class="err" role="alert">${esc(t[error] || t.slow)}</p>`;
  } else {
    const host = new URL(req.redirect).host;
    const hidden = req.fields.map(([k, v]) => `<input type="hidden" name="${esc(k)}" value="${esc(v)}">`).join("");
    body = `<h1>${esc(t.title)}</h1>
<p class="lead">${esc(t.lead).replace("{client}", `<b>${esc(req.client.name)}</b>`)}</p>
<form method="post" action="/authorize">${hidden}
<p class="how">${esc(t.how)}</p>
<label for="code">${esc(t.label)}</label>
<input id="code" name="code" value="${esc(typed || "")}" required autofocus autocomplete="one-time-code" autocapitalize="characters" autocorrect="off" spellcheck="false" maxlength="12" placeholder="BXKD-QRTM" aria-describedby="${error ? "err" : "note"}">
${error ? `<p class="err" id="err" role="alert">${esc(t[error])}</p>` : ""}
<button type="submit">${esc(t.link)}</button>
<p class="back">${esc(t.back).replace("{host}", `<b>${esc(host)}</b>`)}</p>
</form>
<p class="note" id="note">${esc(t.note)}</p>`;
  }
  const html = `<!doctype html>
<html lang="${lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="light dark">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<title>${esc(broken ? t.broken : t.title)} · Mono</title>
<style>
:root{--bg:#f6f5f2;--card:#fff;--ink:#1c1c1e;--soft:#6e6e73;--line:#e4e2dc;--accent:#1570d1;--err:#c0392b;--field:#fbfaf8}
@media (prefers-color-scheme:dark){:root{--bg:#121214;--card:#1c1c1f;--ink:#f2f2f4;--soft:#9a9aa1;--line:#2e2e33;--accent:#4c9bff;--err:#ff7b6b;--field:#161618}}
*{box-sizing:border-box}
.mark{display:block}
html,body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Inter,Roboto,"Helvetica Neue",Arial,sans-serif;-webkit-font-smoothing:antialiased}
main{max-width:440px;margin:0 auto;padding:max(48px,8vh) 20px 40px}
.card{background:var(--card);border:1px solid var(--line);border-radius:20px;padding:28px 26px 24px;box-shadow:0 1px 2px rgba(0,0,0,.04),0 12px 32px rgba(0,0,0,.06)}
h1{font-size:22px;line-height:1.25;margin:18px 0 10px;letter-spacing:-.01em}
.lead{margin:0 0 18px;color:var(--ink)}
.how{margin:0 0 14px;color:var(--soft);font-size:15px}
label{display:block;font-size:13px;font-weight:600;color:var(--soft);margin:0 0 6px}
#code{width:100%;font:600 24px/1.2 ui-monospace,"SF Mono",Menlo,Consolas,monospace;letter-spacing:.14em;text-transform:uppercase;text-align:center;padding:14px 12px;border:1.5px solid var(--line);border-radius:14px;background:var(--field);color:var(--ink);outline:none;transition:border-color .15s,box-shadow .15s}
#code::placeholder{color:var(--line)}
#code:focus{border-color:var(--accent);box-shadow:0 0 0 4px color-mix(in srgb,var(--accent) 18%,transparent)}
button{display:block;width:100%;margin:16px 0 0;padding:13px;border:0;border-radius:14px;background:var(--ink);color:var(--card);font-family:inherit;font-weight:600;font-size:16px;line-height:1.2;cursor:pointer;transition:transform .1s,opacity .15s}
button:hover{opacity:.9}button:active{transform:scale(.985)}
.err{color:var(--err);font-size:14px;margin:10px 0 0}
.back{color:var(--soft);font-size:13px;text-align:center;margin:12px 0 0}
.note{color:var(--soft);font-size:13px;margin:18px 6px 0;text-align:center}
footer{color:var(--soft);font-size:12px;text-align:center;margin:20px 10px 0}footer a{color:inherit}footer p{margin:6px 0 0;opacity:.85}
</style></head>
<body><main><div class="card">${MARK}
${body}
</div>
<footer><a href="${site("privacy", lang)}" target="_blank" rel="noopener noreferrer">${esc(t.privacy)}</a> · <a href="${site("terms", lang)}" target="_blank" rel="noopener noreferrer">${esc(t.terms)}</a>
<p>${esc(t.tm)}</p></footer></main></body></html>`;
  const form = ["'self'", ...CALLBACK_HOSTS.map((h) => "https://" + h), ...LOOPBACK.map((h) => `http://${h}:*`)].join(" ");
  return new Response(html, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      "Referrer-Policy": "no-referrer",
      "X-Content-Type-Options": "nosniff",
      "Content-Security-Policy": `default-src 'none'; style-src 'unsafe-inline'; img-src 'self' ${SITE}; form-action ${form}; frame-ancestors 'none'; base-uri 'none'`,
    },
  });
}
