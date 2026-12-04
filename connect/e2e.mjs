// End to end against a running connector (`npx wrangler dev` in connect/, or the real one):
//   node connect/e2e.mjs [http://127.0.0.1:8787]
// A stand-in Mono keeps the socket and answers calls; a stand-in Claude registers, links with
// the code "Mono" shows, and calls tools. Nothing here touches a real calendar.
import assert from "node:assert/strict";

const BASE = process.argv[2] || "http://127.0.0.1:8787";
const WS = BASE.replace(/^http/, "ws");
const b64url = (b) => Buffer.from(b).toString("base64url");
const rand = (n) => crypto.getRandomValues(new Uint8Array(n));
const acct = Buffer.from(rand(16)).toString("hex");
const key = b64url(rand(32));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log("·", ...a);
// Under `wrangler dev` the Worker sees its real address (the route's host); the requests still
// go to the local one.
const here = (u) => BASE + new URL(u).pathname + new URL(u).search;

// --- "Mono"
function openMono() {
  const ws = new WebSocket(`${WS}/link?acct=${acct}`, ["mono-link-1", "key." + key]);
  const inbox = [];
  let wake = null;
  ws.onmessage = (e) => {
    if (e.data === "pong") return inbox.push({ pong: true }), wake && wake();
    const m = JSON.parse(e.data);
    if (m.call) {
      const { id, tool, args, client } = m.call;
      const reply = tool === "create_event"
        ? { id, ok: true, result: { created: { id: 42, title: args.title || "?" } }, tasks: false }
        : { id, ok: true, result: { events: [], asked_by: client }, tasks: false };
      ws.send(JSON.stringify({ reply }));
    }
    inbox.push(m);
    if (wake) wake();
  };
  const next = async (pred, ms = 5000) => {
    const end = Date.now() + ms;
    for (;;) {
      const i = inbox.findIndex(pred);
      if (i >= 0) return inbox.splice(i, 1)[0];
      if (Date.now() > end) throw new Error("timed out waiting for Mono's message");
      await new Promise((r) => { wake = r; setTimeout(r, 100); });
    }
  };
  const opened = new Promise((res, rej) => { ws.onopen = res; ws.onerror = (e) => rej(new Error("socket error " + (e.message || ""))); });
  const closed = new Promise((res) => { ws.onclose = (e) => res({ code: e.code, reason: e.reason }); });
  return { ws, next, opened, closed };
}

const TOOLS = [
  { name: "list_events", description: "List events in a range", inputSchema: { type: "object", properties: { from: { type: "string" } } } },
  { name: "create_event", description: "Add an event", inputSchema: { type: "object", properties: { title: { type: "string" } }, required: ["title"] } },
];

const mono = openMono();
await mono.opened;
assert.equal(mono.ws.protocol, "mono-link-1");
log("Mono connected, subprotocol", mono.ws.protocol);
mono.ws.send(JSON.stringify({ hello: { app: "0.1.5-test", device: "e2e", tools: TOOLS, names: TOOLS.map((t) => t.name), instructions: "Test Mono.", pair: true } }));
const hi = await mono.next((m) => m.hi);
const code = hi.hi.pair.code;
log("Mono shows code", code.slice(0, 4) + "-" + code.slice(4));
mono.ws.send("ping");
await mono.next((m) => m.pong);
log("ping → pong");

// --- "Claude"
let r = await fetch(`${BASE}/mcp`, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" });
assert.equal(r.status, 401);
const prmUrl = /resource_metadata="([^"]+)"/.exec(r.headers.get("WWW-Authenticate"))[1];
const prm = await (await fetch(here(prmUrl))).json();
const as = await (await fetch(here(prm.authorization_servers[0] + "/.well-known/oauth-authorization-server"))).json();
log("discovered", prm.resource, "→", as.issuer);
const redirect = "http://localhost:53682/callback";
r = await fetch(here(as.registration_endpoint), { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ client_name: "Claude (e2e)", redirect_uris: [redirect], token_endpoint_auth_method: "none", grant_types: ["authorization_code", "refresh_token"], response_types: ["code"] }) });
assert.equal(r.status, 201);
const client = await r.json();
log("registered", client.client_id);
const verifier = b64url(rand(32));
const challenge = b64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))));
const params = { response_type: "code", client_id: client.client_id, redirect_uri: redirect, state: "xyz", code_challenge: challenge, code_challenge_method: "S256", scope: "calendar offline_access", resource: prm.resource };
r = await fetch(here(as.authorization_endpoint) + "?" + new URLSearchParams(params), { headers: { "Accept-Language": "ru" } });
const page = await r.text();
assert.equal(r.status, 200);
assert.match(page, /Подключение Claude к Mono/);
log("code page shown (ru)");
r = await fetch(here(as.authorization_endpoint), { method: "POST", redirect: "manual", headers: { "Content-Type": "application/x-www-form-urlencoded" }, body: new URLSearchParams({ ...params, code: code.toLowerCase() }) });
assert.equal(r.status, 303);
const back = new URL(r.headers.get("Location"));
assert.equal(back.searchParams.get("state"), "xyz");
r = await fetch(here(as.token_endpoint), { method: "POST", headers: { "Content-Type": "application/x-www-form-urlencoded" }, body: new URLSearchParams({ grant_type: "authorization_code", code: back.searchParams.get("code"), code_verifier: verifier, client_id: client.client_id, redirect_uri: redirect }) });
let tokens = await r.json();
assert.equal(r.status, 200, JSON.stringify(tokens));
log("tokens issued, expires_in", tokens.expires_in);
const linked = await mono.next((m) => m.linked);
assert.equal(linked.linked[0].client, "Claude (e2e)");
log("Mono heard: linked with", linked.linked[0].client);

const rpc = async (msg, headers = {}) => {
  const res = await fetch(here(prm.resource), { method: "POST", headers: { "Content-Type": "application/json", Accept: "application/json, text/event-stream", Authorization: "Bearer " + tokens.access_token, ...headers }, body: JSON.stringify(msg) });
  return { status: res.status, body: res.status === 202 ? null : await res.json() };
};
let a = await rpc({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "e2e", version: "1" } } });
assert.equal(a.body.result.serverInfo.version, "0.1.5-test");
assert.equal((await rpc({ jsonrpc: "2.0", method: "notifications/initialized" })).status, 202);
a = await rpc({ jsonrpc: "2.0", id: 2, method: "tools/list" }, { "MCP-Protocol-Version": "2025-11-25" });
assert.deepEqual(a.body.result.tools.map((t) => t.name), ["list_events", "create_event"]);
const t0 = Date.now();
a = await rpc({ jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "create_event", arguments: { title: "Dentist" } } }, { "MCP-Protocol-Version": "2025-11-25" });
assert.equal(a.body.result.isError, false);
assert.deepEqual(JSON.parse(a.body.result.content[0].text), { created: { id: 42, title: "Dentist" } });
log(`tools/call create_event answered by Mono in ${Date.now() - t0} ms`);
const meta = { "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} };
a = await rpc({ jsonrpc: "2.0", id: 4, method: "tools/call", params: { _meta: meta, name: "list_events", arguments: { from: "2026-12-04" } } }, { "Mcp-Method": "tools/call", "Mcp-Name": "list_events" });
assert.equal(a.body.result.resultType, "complete");
assert.equal(JSON.parse(a.body.result.content[0].text).asked_by, "Claude (e2e)");
log("modern tools/call ok");

// Several calls at once.
const many = await Promise.all([5, 6, 7, 8].map((id) => rpc({ jsonrpc: "2.0", id, method: "tools/call", params: { name: "list_events", arguments: {} } })));
assert.ok(many.every((x) => x.body.result.isError === false));
log("4 calls at once ok");

// Refresh.
r = await fetch(here(as.token_endpoint), { method: "POST", headers: { "Content-Type": "application/x-www-form-urlencoded" }, body: new URLSearchParams({ grant_type: "refresh_token", refresh_token: tokens.refresh_token, client_id: client.client_id }) });
tokens = await r.json();
assert.equal(r.status, 200);
assert.equal((await rpc({ jsonrpc: "2.0", id: 9, method: "ping" })).status, 200);
log("refreshed");

// Mono closes: Claude hears it isn't open.
mono.ws.close(1000, "quit");
await mono.closed;
await sleep(300);
a = await rpc({ jsonrpc: "2.0", id: 10, method: "tools/call", params: { name: "list_events", arguments: {} } });
assert.equal(a.body.result.isError, true);
assert.match(a.body.result.content[0].text, /isn't open/);
log("Mono closed → Claude told:", a.body.result.content[0].text.slice(0, 60) + "…");

// Mono comes back with a wrong key: refused.
const bad = new WebSocket(`${WS}/link?acct=${acct}`, ["mono-link-1", "key." + b64url(rand(32))]);
const badResult = await new Promise((res) => { bad.onopen = () => res("open"); bad.onerror = () => res("refused"); bad.onclose = () => res("refused"); });
assert.equal(badResult, "refused");
log("wrong key refused");

// Mono comes back for real, then turns the link off.
const again = openMono();
await again.opened;
again.ws.send(JSON.stringify({ hello: { app: "0.1.5-test", tools: TOOLS } }));
const hi2 = await again.next((m) => m.hi);
assert.equal(hi2.hi.linked.length, 1);
a = await rpc({ jsonrpc: "2.0", id: 11, method: "tools/call", params: { name: "list_events", arguments: {} } });
assert.equal(a.body.result.isError, false);
again.ws.send(JSON.stringify({ hello: { forget: true } }));
const bye = await again.closed;
assert.equal(bye.code, 4100);
assert.equal((await rpc({ jsonrpc: "2.0", id: 12, method: "ping" })).status, 401);
log("forgotten: socket closed 4100, Claude's token refused");
console.log("e2e: all good against", BASE);
process.exit(0);
