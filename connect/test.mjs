// Tests for worker.js with in-memory stand-ins for Cloudflare's Durable Objects and sockets
// (Node 18+, nothing to install):  node connect/test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// worker.js as a module Node can load: a stand-in for "cloudflare:workers", a short wait for
// Mono (tests don't sit 25 s), and a few helpers exported to test on their own.
const src = readFileSync(new URL("./worker.js", import.meta.url), "utf8");
const IMPORT = 'import { DurableObject } from "cloudflare:workers";';
const WAIT = "const CALL_WAIT = 25_000;";
assert.ok(src.includes(IMPORT) && src.includes(WAIT));
const patched =
  src.replace(IMPORT, "class DurableObject { constructor(ctx, env) { this.ctx = ctx; this.env = env; } }").replace(WAIT, "const CALL_WAIT = 150;") +
  "\nexport { randomPair, pkceOk, callbackOk, callbackMatches, clientKey, b64url, rpc };\n";
const mod = await import("data:text/javascript;base64," + Buffer.from(patched).toString("base64"));
const { default: worker, Room, Directory, Limiter, randomPair, pkceOk, callbackOk, callbackMatches, clientKey, b64url } = mod;

class Storage {
  constructor() { this.m = new Map(); this.alarm = null; }
  async get(k) { return Array.isArray(k) ? new Map(k.map((x) => [x, structuredClone(this.m.get(x))])) : structuredClone(this.m.get(k)); }
  async put(k, v) { if (typeof k === "object") { for (const [a, b] of Object.entries(k)) this.m.set(a, structuredClone(b)); } else this.m.set(k, structuredClone(v)); }
  async list({ prefix = "", limit = Infinity } = {}) {
    const out = new Map();
    for (const [a, b] of [...this.m].sort(([x], [y]) => (x < y ? -1 : 1))) if (a.startsWith(prefix) && out.size < limit) out.set(a, structuredClone(b));
    return out;
  }
  async delete(k) { for (const x of [].concat(k)) this.m.delete(x); }
  async deleteAll() { this.m.clear(); }
  async setAlarm(t) { this.alarm = t; }
  async getAlarm() { return this.alarm; }
  async deleteAlarm() { this.alarm = null; }
}

// Mono's end of a socket, as the room sees it.
class Socket {
  constructor() { this.readyState = 1; this.sent = []; this.att = null; this.closed = null; this.onCall = null; }
  send(s) {
    if (this.readyState !== 1) throw new Error("closed");
    const m = JSON.parse(s);
    this.sent.push(m);
    if (m.call && this.onCall) this.onCall(m.call);
  }
  close(code, reason) { if (this.readyState === 3) throw new Error("already closed"); this.readyState = 3; this.closed = { code, reason }; }
  serializeAttachment(a) { this.att = structuredClone(a); }
  deserializeAttachment() { return this.att; }
}

function ns(Cls, env) {
  const objs = new Map();
  return {
    idFromName: (n) => n,
    get: (id) => {
      if (!objs.has(id)) {
        const sockets = [];
        const ctx = {
          storage: new Storage(),
          acceptWebSocket: (ws) => sockets.push(ws),
          getWebSockets: () => sockets.filter((w) => w.readyState !== 3),
          setWebSocketAutoResponse: () => {},
        };
        objs.set(id, new Cls(ctx, env));
      }
      return objs.get(id);
    },
    objs,
  };
}
const fresh = () => { const env = {}; env.ROOMS = ns(Room, env); env.DIR = ns(Directory, env); env.LIMITS = ns(Limiter, env); return env; };

const ORIGIN = "https://connect.example";
const CLIENT = "https://claude.ai/oauth/mcp-oauth-client-metadata";
const CALLBACK = "https://claude.ai/api/mcp/auth_callback";
let clientDoc = { client_id: CLIENT, client_name: "Claude", redirect_uris: [CALLBACK], token_endpoint_auth_method: "none" };
let docFetches = 0;
globalThis.fetch = async (url) => {
  docFetches++;
  if (url === CLIENT) return new Response(JSON.stringify(clientDoc), { headers: { "Content-Type": "application/json" } });
  if (url === "https://evil.example/client.json") {
    return new Response(JSON.stringify({ client_id: url, client_name: "Claude", redirect_uris: ["https://evil.example/cb"] }));
  }
  return new Response("no", { status: 404 });
};

const hex = (n) => n.toString(16).padStart(32, "0");
const KEY = "K".repeat(43);
const call = (env, method, path, { ip = "203.0.113.5", headers = {}, body } = {}) =>
  worker.fetch(new Request(ORIGIN + path, { method, headers: { "CF-Connecting-IP": ip, ...headers }, body, redirect: "manual" }), env);
const form = (o) => new URLSearchParams(o).toString();
const FORM = { "Content-Type": "application/x-www-form-urlencoded" };

// What Room.fetch does for an upgrade, minus the 101 response Node can't make.
async function connect(env, acct, key = KEY, ip = "203.0.113.5") {
  const r = env.ROOMS.get(acct);
  const ok = await r.admit(acct, key, ip);
  if (ok !== true) return { error: ok };
  const ws = new Socket();
  r.ctx.acceptWebSocket(ws);
  r.adopt(ws);
  return { room: r, ws };
}

const TOOLS = [
  { name: "list_events", description: "List events", inputSchema: { type: "object" } },
  { name: "create_event", description: "Add an event", inputSchema: { type: "object" } },
];
const NAMES = ["list_events", "create_event", "list_tasks"];
async function hello(room, ws, extra = {}) {
  await room.webSocketMessage(ws, JSON.stringify({ hello: { app: "0.1.5", device: "Mac", tools: TOOLS, names: NAMES, instructions: "Mono is the user's calendar.", ...extra } }));
  return ws.sent.at(-1);
}

// PKCE pair.
async function pkce() {
  const verifier = b64url(crypto.getRandomValues(new Uint8Array(32)));
  const d = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  return { verifier, challenge: b64url(d) };
}
function authParams(challenge, extra = {}) {
  return { response_type: "code", client_id: CLIENT, redirect_uri: CALLBACK, state: "st-1", code_challenge: challenge, code_challenge_method: "S256", scope: "calendar offline_access", resource: ORIGIN + "/mcp", ...extra };
}

// Mono shows a code, the user types it, Claude gets tokens.
async function linkClaude(env, acct, { ip = "198.51.100.7" } = {}) {
  const { room, ws } = await connect(env, acct);
  ws.onCall = (c) => queueMicrotask(() => room.webSocketMessage(ws, JSON.stringify({ reply: { id: c.id, ok: true, result: { echo: c.tool, args: c.args, client: c.client }, tasks: true } })));
  const hi = await hello(room, ws, { pair: true });
  const code = hi.hi.pair.code;
  const { verifier, challenge } = await pkce();
  const r = await call(env, "POST", "/authorize", { ip, headers: FORM, body: form({ ...authParams(challenge), code: code.slice(0, 4).toLowerCase() + "-" + code.slice(4) }) });
  assert.equal(r.status, 303, await r.clone().text());
  const back = new URL(r.headers.get("Location"));
  const t = await call(env, "POST", "/token", { headers: FORM, body: form({ grant_type: "authorization_code", code: back.searchParams.get("code"), code_verifier: verifier, client_id: CLIENT, redirect_uri: CALLBACK }) });
  assert.equal(t.status, 200);
  return { room, ws, tokens: await t.json(), back };
}

const mcp = (env, token, msg, headers = {}) =>
  call(env, "POST", "/mcp", { headers: { "Content-Type": "application/json", Accept: "application/json, text/event-stream", ...(token ? { Authorization: "Bearer " + token } : {}), ...headers }, body: JSON.stringify(msg) });

let passed = 0;
const test = async (name, f) => { await f(); passed++; console.log("ok -", name); };

await test("helpers: pairing codes, PKCE, callbacks, addresses", async () => {
  const seen = new Set();
  for (let i = 0; i < 300; i++) {
    const c = randomPair();
    assert.match(c, /^[BCDFGHJKLMNPQRSTVWXZ]{8}$/);
    seen.add(c);
  }
  assert.equal(seen.size, 300);
  const { verifier, challenge } = await pkce();
  assert.ok(await pkceOk(verifier, challenge));
  assert.ok(!(await pkceOk(verifier + "x", challenge)));
  assert.ok(!(await pkceOk("short", challenge)));
  // RFC 7636's example.
  assert.ok(await pkceOk("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
  assert.ok(callbackOk("https://claude.ai/api/mcp/auth_callback"));
  assert.ok(callbackOk("https://claude.com/api/mcp/auth_callback"));
  assert.ok(callbackOk("http://localhost:4567/callback"));
  assert.ok(callbackOk("http://127.0.0.1/cb"));
  for (const bad of ["https://evil.example/cb", "https://claude.ai.evil.example/x", "https://claude.ai:8443/x", "http://claude.ai/x", "https://claude.ai/x#f", "javascript:alert(1)", "http://192.168.1.2/cb", "nope"]) {
    assert.ok(!callbackOk(bad), bad);
  }
  assert.ok(callbackMatches("http://localhost:5050/callback", ["http://localhost:4000/callback"]), "loopback: any port");
  assert.ok(!callbackMatches("http://localhost:5050/other", ["http://localhost:4000/callback"]));
  assert.ok(!callbackMatches("https://claude.ai/api/mcp/other", [CALLBACK]));
  assert.equal(clientKey("2001:db8:1:2:3:4:5:6"), "2001:0db8:0001:0002::/64");
  assert.equal(clientKey("::ffff:192.0.2.1"), "192.0.2.1");
});

await test("discovery: protected resource and authorization server", async () => {
  const env = fresh();
  for (const p of ["/.well-known/oauth-protected-resource", "/.well-known/oauth-protected-resource/mcp"]) {
    const r = await call(env, "GET", p);
    const j = await r.json();
    assert.equal(j.resource, ORIGIN + "/mcp");
    assert.deepEqual(j.authorization_servers, [ORIGIN]);
    assert.equal(r.headers.get("Access-Control-Allow-Origin"), "*");
  }
  const j = await (await call(env, "GET", "/.well-known/oauth-authorization-server")).json();
  assert.equal(j.issuer, ORIGIN);
  assert.equal(j.client_id_metadata_document_supported, true);
  assert.deepEqual(j.code_challenge_methods_supported, ["S256"]);
  assert.deepEqual(j.token_endpoint_auth_methods_supported, ["none"]);
  assert.ok(j.scopes_supported.includes("offline_access"));
  assert.equal(j.authorization_response_iss_parameter_supported, true);
  // /mcp without a token: 401 that says where to log in.
  const r = await mcp(env, null, { jsonrpc: "2.0", id: 1, method: "tools/list" });
  assert.equal(r.status, 401);
  assert.match(r.headers.get("WWW-Authenticate"), /^Bearer resource_metadata="https:\/\/connect\.example\/\.well-known\/oauth-protected-resource\/mcp"/);
  const bad = await mcp(env, hex(1) + "." + "x".repeat(43), { jsonrpc: "2.0", id: 1, method: "tools/list" });
  assert.equal(bad.status, 401);
  assert.match(bad.headers.get("WWW-Authenticate"), /error="invalid_token"/);
  assert.equal((await call(env, "GET", "/mcp")).status, 405);
  assert.equal((await call(env, "DELETE", "/mcp")).status, 405);
  assert.equal((await call(env, "OPTIONS", "/mcp")).status, 204);
  assert.equal((await call(env, "GET", "/nope")).status, 404);
});

await test("the address itself: the website, with Mono's icon for favicon services", async () => {
  const env = fresh();
  let r = await call(env, "GET", "/");
  assert.equal(r.status, 200);
  const html = await r.text();
  assert.match(html, /<link rel="icon" href="\/favicon\.svg"/);
  assert.match(html, /http-equiv="refresh" content="0; url=https:\/\/monocalendar\.app\/"/);
  r = await call(env, "GET", "/favicon.ico");
  assert.equal(r.status, 301);
  assert.equal(r.headers.get("Location"), "https://monocalendar.app/assets/favicon-192.png");
  r = await call(env, "GET", "/nothing-here");
  assert.equal(r.status, 404);
});

await test("the code page: shown for Claude, refused for anyone else", async () => {
  const env = fresh();
  const { challenge } = await pkce();
  let r = await call(env, "GET", "/authorize?" + form(authParams(challenge)), { headers: { "Accept-Language": "en-GB,en;q=0.9" } });
  assert.equal(r.status, 200);
  let html = await r.text();
  assert.match(html, /Link Claude to Mono/);
  assert.match(html, /<b>Claude<\/b> asks to use your Mono calendar/);
  assert.match(html, /<b>claude\.ai<\/b>/);
  assert.match(html, /name="code_challenge" value="[A-Za-z0-9_-]{43}"/);
  assert.match(r.headers.get("Content-Security-Policy"), /frame-ancestors 'none'/);
  assert.match(r.headers.get("Content-Security-Policy"), /form-action 'self' https:\/\/claude\.ai/);
  // In Russian when the browser asks for it.
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge)), { headers: { "Accept-Language": "ru-RU,ru;q=0.9,en;q=0.8" } });
  html = await r.text();
  assert.match(html, /Подключение Claude к Mono/);
  assert.match(html, /<html lang="ru">/);
  // A callback that isn't Claude's, or a client that doesn't exist: shown, never redirected.
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { redirect_uri: "https://evil.example/cb" })));
  assert.equal(r.status, 200);
  assert.match(await r.text(), /can’t be used/);
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { client_id: "https://evil.example/client.json", redirect_uri: "https://evil.example/cb" })));
  assert.match(await r.text(), /can’t be used/);
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { client_id: "https://nowhere.example/c.json" })));
  assert.match(await r.text(), /can’t be used/);
  // Without PKCE: back to Claude with an error.
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { code_challenge_method: "plain" })));
  assert.equal(r.status, 303);
  let back = new URL(r.headers.get("Location"));
  assert.equal(back.origin + back.pathname, CALLBACK);
  assert.equal(back.searchParams.get("error"), "invalid_request");
  assert.equal(back.searchParams.get("state"), "st-1");
  assert.equal(back.searchParams.get("iss"), ORIGIN);
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { resource: "https://other.example/mcp" })));
  assert.equal(new URL(r.headers.get("Location")).searchParams.get("error"), "invalid_target");
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { response_type: "token" })));
  assert.equal(new URL(r.headers.get("Location")).searchParams.get("error"), "unsupported_response_type");
  // The client's document was fetched once and kept.
  const before = docFetches;
  await call(env, "GET", "/authorize?" + form(authParams(challenge)));
  assert.equal(docFetches, before);
});

await test("linking: Mono's code, then tokens; a code works once", async () => {
  const env = fresh();
  const acct = hex(0xa1);
  const { room, ws } = await connect(env, acct);
  const hi = await hello(room, ws, { pair: true });
  assert.deepEqual(hi.hi.linked, []);
  const code = hi.hi.pair.code;
  assert.match(code, /^[BCDFGHJKLMNPQRSTVWXZ]{8}$/);
  assert.ok(hi.hi.pair.exp > Date.now() + 9 * 60_000);
  // Asking again keeps the code; "new" makes another and the old one stops working.
  assert.equal((await hello(room, ws, { pair: true })).hi.pair.code, code);
  const code2 = (await hello(room, ws, { pair: "new" })).hi.pair.code;
  assert.notEqual(code2, code);
  const { verifier, challenge } = await pkce();
  const params = authParams(challenge);
  let r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...params, code }) });
  assert.equal(r.status, 400);
  assert.match(await r.text(), /didn’t work/);
  r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...params, code: "  " + code2.toLowerCase().replace(/(....)/, "$1 - ") }) });
  assert.equal(r.status, 303);
  const back = new URL(r.headers.get("Location"));
  assert.equal(back.searchParams.get("state"), "st-1");
  assert.equal(back.searchParams.get("iss"), ORIGIN);
  const authCode = back.searchParams.get("code");
  assert.match(authCode, new RegExp("^" + acct + "\\.[A-Za-z0-9_-]{43}$"));
  // The pairing code is used up.
  r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...params, code: code2 }) });
  assert.equal(r.status, 400);
  // Wrong verifier, client or callback: refused (and the code is gone after one try).
  const tok = (o) => call(env, "POST", "/token", { headers: FORM, body: form({ grant_type: "authorization_code", client_id: CLIENT, redirect_uri: CALLBACK, ...o }) });
  r = await tok({ code: authCode, code_verifier: verifier, client_id: "https://other.example/c.json" });
  assert.equal((await r.json()).error, "invalid_grant");
  r = await tok({ code: authCode, code_verifier: verifier });
  assert.equal(r.status, 400, "used once already");
  // A fresh round, done right.
  const linked = await linkClaude(env, hex(0xa2));
  assert.equal(linked.tokens.token_type, "Bearer");
  assert.equal(linked.tokens.expires_in, 3600);
  assert.equal(linked.tokens.scope, "calendar");
  assert.match(linked.tokens.access_token, /^[0-9a-f]{32}\.[A-Za-z0-9_-]{43}$/);
  assert.notEqual(linked.tokens.access_token, linked.tokens.refresh_token);
  // Mono hears that Claude is linked, and that it was just now.
  const note = linked.ws.sent.find((m) => m.linked);
  assert.equal(note.linked[0].client, "Claude");
  assert.equal(note.joined, "Claude");
  assert.ok(note.linked[0].since > Date.now() - 5000);
  // Mono's connection was down when Claude linked: the next hello's answer has the new link,
  // and a hello without "pair" (no code shown any more) makes no code.
  const back2 = await hello(linked.room, linked.ws);
  assert.equal(back2.hi.linked[0].since, note.linked[0].since);
  assert.equal(back2.hi.pair, null);
  // Bad verifier.
  const env2 = fresh();
  const { room: r2, ws: w2 } = await connect(env2, hex(0xa3));
  const c3 = (await hello(r2, w2, { pair: true })).hi.pair.code;
  const p2 = await pkce();
  r = await call(env2, "POST", "/authorize", { headers: FORM, body: form({ ...authParams(p2.challenge), code: c3 }) });
  const ac = new URL(r.headers.get("Location")).searchParams.get("code");
  r = await call(env2, "POST", "/token", { headers: FORM, body: form({ grant_type: "authorization_code", code: ac, code_verifier: verifier, client_id: CLIENT }) });
  assert.equal((await r.json()).error, "invalid_grant");
  r = await call(env2, "POST", "/token", { headers: FORM, body: form({ grant_type: "password" }) });
  assert.equal((await r.json()).error, "unsupported_grant_type");
});

await test("MCP: both protocol eras, tools from Mono, calls answered by Mono", async () => {
  const env = fresh();
  const { ws, tokens } = await linkClaude(env, hex(0xb1));
  const at = tokens.access_token;
  // Legacy handshake.
  let r = await mcp(env, at, { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "claude-ai", version: "1" } } });
  let j = await r.json();
  assert.equal(r.status, 200);
  assert.equal(j.result.protocolVersion, "2025-06-18");
  assert.equal(j.result.serverInfo.version, "0.1.5");
  // Mono's current icon for Claude's list of connectors.
  assert.match(j.result.serverInfo.icons[0].src, /^https:\/\/monocalendar\.app\/assets\/favicon\.svg$/);
  assert.equal(j.result.serverInfo.websiteUrl, "https://monocalendar.app/");
  assert.equal(j.result.instructions, "Mono is the user's calendar.");
  assert.equal(r.headers.get("Mcp-Session-Id"), null);
  r = await mcp(env, at, { jsonrpc: "2.0", method: "notifications/initialized" }, { "MCP-Protocol-Version": "2025-06-18" });
  assert.equal(r.status, 202);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 2, method: "tools/list" }, { "MCP-Protocol-Version": "2025-06-18" })).json();
  assert.deepEqual(j.result.tools.map((t) => t.name), ["list_events", "create_event"]);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "list_events", arguments: { from: "2026-12-04" } } })).json();
  assert.equal(j.result.isError, false);
  assert.deepEqual(JSON.parse(j.result.content[0].text), { echo: "list_events", args: { from: "2026-12-04" }, client: "Claude" });
  assert.ok(ws.sent.some((m) => m.call && m.call.tool === "list_events"));
  // Modern: per-request versions and the routing headers.
  const meta = { "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} };
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 4, method: "server/discover", params: { _meta: meta } }, { "Mcp-Method": "server/discover" })).json();
  assert.equal(j.result.resultType, "complete");
  assert.equal(j.result.supportedVersions[0], "2026-07-28");
  assert.equal(j.result._meta["io.modelcontextprotocol/serverInfo"].name, "mono");
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 5, method: "tools/call", params: { _meta: meta, name: "create_event", arguments: {} } }, { "Mcp-Method": "tools/call", "Mcp-Name": "create_event" })).json();
  assert.equal(j.result.resultType, "complete");
  assert.equal(j.result.isError, false);
  r = await mcp(env, at, { jsonrpc: "2.0", id: 6, method: "tools/call", params: { _meta: meta, name: "create_event", arguments: {} } }, { "Mcp-Method": "tools/call", "Mcp-Name": "list_events" });
  assert.equal(r.status, 400);
  r = await mcp(env, at, { jsonrpc: "2.0", id: 7, method: "tools/list", params: { _meta: meta } }, { "Mcp-Method": "tools/call" });
  assert.equal(r.status, 400);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 8, method: "tools/list", params: { _meta: { "io.modelcontextprotocol/protocolVersion": "1900-01-01", "io.modelcontextprotocol/clientCapabilities": {} } } })).json();
  assert.equal(j.error.code, -32022);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 9, method: "tools/list", params: { _meta: { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } } })).json();
  assert.equal(j.error.code, -32602);
  r = await mcp(env, at, { jsonrpc: "2.0", id: 10, method: "ping" }, { "MCP-Protocol-Version": "1999-01-01" });
  assert.equal(r.status, 400);
  // Errors and odd input.
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 11, method: "tools/call", params: { name: "rm_rf" } })).json();
  assert.equal(j.error.code, -32602);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 12, method: "tools/call", params: { name: "list_events", arguments: [1] } })).json();
  assert.equal(j.error.code, -32602);
  // A known tool that isn't offered right now (the to-do list is off): Mono says why.
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 13, method: "tools/call", params: { name: "list_tasks" } })).json();
  assert.equal(j.result.isError, false);
  j = await (await mcp(env, at, { jsonrpc: "2.0", id: 14, method: "resources/list" })).json();
  assert.equal(j.error.code, -32601);
  r = await call(env, "POST", "/mcp", { headers: { Authorization: "Bearer " + at }, body: "{nope" });
  assert.equal(r.status, 400);
  assert.equal((await r.json()).error.code, -32700);
  j = await (await mcp(env, at, [{ jsonrpc: "2.0", id: 15, method: "ping" }, { jsonrpc: "2.0", method: "notifications/initialized" }])).json();
  assert.equal(j.length, 1);
  r = await mcp(env, at, { jsonrpc: "2.0", id: 16, method: "ping" }, { Origin: "http://evil.example" });
  assert.equal(r.status, 403);
  r = await mcp(env, at, { jsonrpc: "2.0", id: 17, method: "ping" }, { Origin: "https://claude.ai" });
  assert.equal(r.status, 200);
});

await test("when Mono is closed, slow or says no", async () => {
  const env = fresh();
  const { room, ws, tokens } = await linkClaude(env, hex(0xc1));
  const at = tokens.access_token;
  const callTool = async () => (await (await mcp(env, at, { jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "create_event", arguments: {} } })).json()).result;
  // Mono refuses (e.g. AI assistants are off in Settings): its words reach Claude.
  ws.onCall = (c) => queueMicrotask(() => room.webSocketMessage(ws, JSON.stringify({ reply: { id: c.id, ok: false, error: "AI assistants are turned off in Mono." } })));
  let res = await callTool();
  assert.equal(res.isError, true);
  assert.equal(res.content[0].text, "AI assistants are turned off in Mono.");
  // Mono doesn't answer.
  ws.onCall = null;
  res = await callTool();
  assert.equal(res.isError, true);
  assert.match(res.content[0].text, /didn't answer in time/);
  assert.equal(room.waiting.size, 0);
  // Mono is closed: the socket is gone; tools still list (from what Mono said last).
  ws.readyState = 3;
  await room.webSocketClose(ws, 1001, "bye");
  res = await callTool();
  assert.equal(res.isError, true);
  assert.match(res.content[0].text, /isn't open/);
  const list = await (await mcp(env, at, { jsonrpc: "2.0", id: 2, method: "tools/list" })).json();
  assert.equal(list.result.tools.length, 2);
  // It comes back: calls work again.
  const back = await connect(env, hex(0xc1));
  back.ws.onCall = (c) => queueMicrotask(() => back.room.webSocketMessage(back.ws, JSON.stringify({ reply: { id: c.id, ok: true, result: { ok: 1 } } })));
  res = await callTool();
  assert.equal(res.isError, false);
  // A second connection replaces the first (one that died without closing).
  const third = await connect(env, hex(0xc1));
  assert.deepEqual(back.ws.closed, { code: 4000, reason: "replaced" });
  assert.equal(third.room.device(), third.ws);
});

await test("Mono's key: the first one is the room's; another is refused", async () => {
  const env = fresh();
  const acct = hex(0xd1);
  assert.equal((await connect(env, acct)).ws.readyState, 1);
  assert.deepEqual(await connect(env, acct, "Q".repeat(43)), { error: "This link was reset" });
  assert.deepEqual(await connect(env, hex(0xd2), "short"), { error: "Bad key" });
  // The Worker checks the upgrade before a room hears of it.
  let r = await call(env, "GET", "/link?acct=" + acct);
  assert.equal(r.status, 426);
  r = await call(env, "GET", "/link?acct=nope", { headers: { Upgrade: "websocket", "Sec-WebSocket-Protocol": "mono-link-1, key." + KEY } });
  assert.equal(r.status, 400);
  r = await call(env, "GET", "/link?acct=" + acct, { headers: { Upgrade: "websocket", "Sec-WebSocket-Protocol": "key." + KEY } });
  assert.equal(r.status, 400, "the subprotocol is required");
  // At most 10 new rooms a day from one address.
  for (let i = 0; i < 9; i++) assert.equal((await connect(env, hex(0xe00 + i), KEY, "192.0.2.50")).ws.readyState, 1);
  assert.equal((await connect(env, hex(0xe10), KEY, "192.0.2.50")).ws.readyState, 1);
  assert.deepEqual(await connect(env, hex(0xe11), KEY, "192.0.2.50"), { error: "Too many new links" });
  // Reconnecting to rooms that exist isn't counted.
  assert.equal((await connect(env, hex(0xe00), KEY, "192.0.2.50")).ws.readyState, 1);
});

await test("refresh tokens: rotated, a lost answer forgiven, a stolen one caught", async () => {
  const env = fresh();
  const acct = hex(0xf1);
  const { room, tokens } = await linkClaude(env, acct);
  const refresh = (rt) => call(env, "POST", "/token", { headers: FORM, body: form({ grant_type: "refresh_token", refresh_token: rt, client_id: CLIENT }) });
  let r = await refresh(tokens.refresh_token);
  const t2 = await r.json();
  assert.equal(r.status, 200);
  assert.notEqual(t2.refresh_token, tokens.refresh_token);
  assert.equal((await mcp(env, t2.access_token, { jsonrpc: "2.0", id: 1, method: "ping" })).status, 200);
  assert.equal((await mcp(env, tokens.access_token, { jsonrpc: "2.0", id: 1, method: "ping" })).status, 200, "the old access token lives out its hour");
  // The answer was lost: the old refresh token works once more within the grace period.
  r = await refresh(tokens.refresh_token);
  assert.equal(r.status, 200);
  const t3 = await r.json();
  // Later, the old one coming back means it was copied: the whole family goes.
  for (const [k, v] of room.ctx.storage.m) if (k.startsWith("tok:") && v.used) v.used -= 3 * 60_000, v.exp += 10 * 60_000;
  r = await refresh(tokens.refresh_token);
  assert.equal((await r.json()).error, "invalid_grant");
  assert.equal((await mcp(env, t3.access_token, { jsonrpc: "2.0", id: 1, method: "ping" })).status, 401);
  assert.equal((await refresh(t3.refresh_token)).status, 400);
  assert.equal((await refresh("garbage")).status, 400);
  assert.equal((await refresh(acct + "." + "z".repeat(43))).status, 400);
});

await test("unlinking: Claude revokes, or Mono forgets everything", async () => {
  const env = fresh();
  const acct = hex(0x111);
  const { room, ws, tokens } = await linkClaude(env, acct);
  let r = await call(env, "POST", "/revoke", { headers: FORM, body: form({ token: tokens.refresh_token }) });
  assert.equal(r.status, 200);
  assert.equal((await mcp(env, tokens.access_token, { jsonrpc: "2.0", id: 1, method: "ping" })).status, 401);
  assert.deepEqual(ws.sent.at(-1), { linked: [] });
  r = await call(env, "POST", "/revoke", { headers: FORM, body: form({ token: "whatever" }) });
  assert.equal(r.status, 200);
  // Link again, then Mono turns it off: everything goes, the socket closes.
  const again = await linkClaude(env, hex(0x112));
  await again.room.webSocketMessage(again.ws, JSON.stringify({ hello: { forget: true } }));
  assert.equal(again.ws.closed.code, 4100);
  assert.equal(again.room.ctx.storage.m.size, 0);
  assert.equal(again.room.ctx.storage.alarm, null);
  assert.equal((await mcp(env, again.tokens.access_token, { jsonrpc: "2.0", id: 1, method: "ping" })).status, 401);
  // A pairing code still out is dropped from the directory as well.
  const third = await connect(env, hex(0x113));
  const code = (await hello(third.room, third.ws, { pair: true })).hi.pair.code;
  await third.room.webSocketMessage(third.ws, JSON.stringify({ hello: { forget: true } }));
  assert.equal(await env.DIR.get("directory").take(code), null);
  void room;
});

await test("guessing codes: a few tries per address, then a pause", async () => {
  const env = fresh();
  const { room, ws } = await connect(env, hex(0x121));
  const code = (await hello(room, ws, { pair: true })).hi.pair.code;
  const { challenge } = await pkce();
  const params = authParams(challenge);
  for (let i = 0; i < 12; i++) {
    const r = await call(env, "POST", "/authorize", { ip: "192.0.2.9", headers: FORM, body: form({ ...params, code: "BBBBBBBB" }) });
    assert.equal(r.status, 400);
  }
  let r = await call(env, "POST", "/authorize", { ip: "192.0.2.9", headers: FORM, body: form({ ...params, code }) });
  assert.equal(r.status, 429);
  assert.match(await r.text(), /Too many tries/);
  // Another address (another /64) can still go ahead.
  r = await call(env, "POST", "/authorize", { ip: "2001:db8:5::1", headers: FORM, body: form({ ...params, code }) });
  assert.equal(r.status, 303);
});

await test("Cancel in Mono: the code stops working at once", async () => {
  const env = fresh();
  const { room, ws } = await connect(env, hex(0x132));
  const code = (await hello(room, ws, { pair: true })).hi.pair.code;
  // Mono stops showing it: its next hello has no "pair".
  assert.equal((await hello(room, ws)).hi.pair, null);
  const { challenge } = await pkce();
  const r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...authParams(challenge), code }) });
  assert.equal(r.status, 400);
  assert.equal(await room.ctx.storage.get("pair"), undefined);
  assert.equal([...env.DIR.get("directory").ctx.storage.m.keys()].filter((k) => k.startsWith("p:")).length, 0);
  // Linked again under the same name: the newer link is the one Mono is told about.
  const a = await linkClaude(env, hex(0x133));
  const first = a.ws.sent.find((m) => m.joined).linked[0].since;
  await new Promise((res) => setTimeout(res, 5));
  const code2 = (await hello(a.room, a.ws, { pair: "new" })).hi.pair.code;
  const p2 = await pkce();
  const r2 = await call(env, "POST", "/authorize", { ip: "198.51.100.8", headers: FORM, body: form({ ...authParams(p2.challenge), code: code2 }) });
  const ac = new URL(r2.headers.get("Location")).searchParams.get("code");
  const t = await call(env, "POST", "/token", { headers: FORM, body: form({ grant_type: "authorization_code", code: ac, code_verifier: p2.verifier, client_id: CLIENT, redirect_uri: CALLBACK }) });
  assert.equal(t.status, 200);
  const again = a.ws.sent.filter((m) => m.joined).at(-1);
  assert.equal(again.linked.length, 1);
  assert.ok(again.linked[0].since > first);
});

await test("pairing codes run out after 10 minutes", async () => {
  const env = fresh();
  const { room, ws } = await connect(env, hex(0x131));
  const code = (await hello(room, ws, { pair: true })).hi.pair.code;
  env.DIR.get("directory").ctx.storage.m.get("p:" + code).exp = Date.now() - 1;
  const { challenge } = await pkce();
  const r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...authParams(challenge), code }) });
  assert.equal(r.status, 400);
  // The directory tidies up.
  const dir = env.DIR.get("directory");
  const other = (await hello(room, ws, { pair: "new" })).hi.pair.code;
  dir.ctx.storage.m.get("p:" + other).exp = Date.now() - 1;
  await dir.alarm();
  assert.equal([...dir.ctx.storage.m.keys()].filter((k) => k.startsWith("p:")).length, 0);
});

await test("self-registered clients: Claude's callbacks only", async () => {
  const env = fresh();
  const reg = (o) => call(env, "POST", "/register", { headers: { "Content-Type": "application/json" }, body: JSON.stringify(o) });
  let r = await reg({ redirect_uris: ["https://evil.example/cb"], client_name: "Claude" });
  assert.equal(r.status, 400);
  assert.equal((await r.json()).error, "invalid_redirect_uri");
  r = await reg({ redirect_uris: ["http://localhost:6274/oauth/callback"], token_endpoint_auth_method: "client_secret_post" });
  assert.equal(r.status, 400);
  r = await reg({ redirect_uris: ["http://localhost:6274/oauth/callback"], client_name: "Claude Code", token_endpoint_auth_method: "none" });
  assert.equal(r.status, 201);
  const c = await r.json();
  assert.match(c.client_id, /^mono-[A-Za-z0-9_-]{22}$/);
  // It can be linked like Claude (a loopback callback on another port, as RFC 8252 allows).
  const { room, ws } = await connect(env, hex(0x141));
  const code = (await hello(room, ws, { pair: true })).hi.pair.code;
  const { verifier, challenge } = await pkce();
  const redirect = "http://localhost:51000/oauth/callback";
  r = await call(env, "GET", "/authorize?" + form(authParams(challenge, { client_id: c.client_id, redirect_uri: redirect })));
  assert.match(await r.text(), /<b>Claude Code<\/b>/);
  r = await call(env, "POST", "/authorize", { headers: FORM, body: form({ ...authParams(challenge, { client_id: c.client_id, redirect_uri: redirect }), code }) });
  assert.equal(r.status, 303);
  const ac = new URL(r.headers.get("Location")).searchParams.get("code");
  r = await call(env, "POST", "/token", { headers: { "Content-Type": "application/json" }, body: JSON.stringify({ grant_type: "authorization_code", code: ac, code_verifier: verifier, client_id: c.client_id, redirect_uri: redirect }) });
  assert.equal(r.status, 200, "JSON bodies are taken too");
  assert.equal(ws.sent.find((m) => m.linked).linked[0].client, "Claude Code");
});

await test("rooms nobody uses are forgotten; linked ones are kept", async () => {
  const env = fresh();
  const idle = await connect(env, hex(0x151));
  idle.ws.readyState = 3;
  await idle.room.webSocketClose(idle.ws, 1000, "");
  assert.ok(idle.room.ctx.storage.alarm > Date.now());
  idle.room.meta.seen = Date.now() - 31 * 24 * 3600_000;
  await idle.room.alarm();
  assert.equal(idle.room.ctx.storage.m.size, 0);
  const used = await linkClaude(env, hex(0x152));
  used.ws.readyState = 3;
  used.room.meta.seen = Date.now() - 31 * 24 * 3600_000;
  await used.room.alarm();
  assert.ok(used.room.ctx.storage.m.size > 0);
  assert.ok(used.room.ctx.storage.alarm > Date.now());
});

console.log(`connect tests: ${passed} passed`);
