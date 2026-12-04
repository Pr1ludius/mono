// The real app end to end: a test copy of Mono (its own data folder) linked to a running
// connector, and a stand-in Claude that links with a code and changes the test calendar.
//   node connect/e2e-app.mjs <connector url> <test data dir>
// The test copy must be running with MONO_CONNECT_URL=<connector url> and MONO_DATA_DIR=<dir>,
// and <dir>/connector.json must hold its account (the script reads it). To get a pairing code
// without clicking in the copy, the script says hello with the copy's key itself: the copy's
// socket is replaced for a moment and comes back on its own (which is tested too).
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import path from "node:path";

const [BASE = "http://127.0.0.1:8787", DIR] = process.argv.slice(2);
const creds = JSON.parse(readFileSync(path.join(DIR, "connector.json"), "utf8"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log("·", ...a);
const b64url = (b) => Buffer.from(b).toString("base64url");
const here = (u) => BASE + new URL(u).pathname + new URL(u).search;

// 1. A code, as the copy would show it.
const ws = new WebSocket(`${BASE.replace(/^http/, "ws")}/link?acct=${creds.acct}`, ["mono-link-1", "key." + creds.key]);
const code = await new Promise((res, rej) => {
  ws.onopen = () => ws.send(JSON.stringify({ hello: { pair: "new" } }));
  ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.hi) res(m.hi.pair.code); };
  ws.onerror = () => rej(new Error("the connector refused the copy's key"));
});
log("code", code);
const replaced = new Promise((res) => { ws.onclose = (e) => res(e.code); });

// 2. Claude links.
const redirect = "http://localhost:53682/callback";
let r = await fetch(`${BASE}/register`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ client_name: "Claude", redirect_uris: [redirect], token_endpoint_auth_method: "none" }) });
const client = await r.json();
const verifier = b64url(crypto.getRandomValues(new Uint8Array(32)));
const challenge = b64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))));
const params = { response_type: "code", client_id: client.client_id, redirect_uri: redirect, state: "s", code_challenge: challenge, code_challenge_method: "S256" };
r = await fetch(`${BASE}/authorize`, { method: "POST", redirect: "manual", headers: { "Content-Type": "application/x-www-form-urlencoded" }, body: new URLSearchParams({ ...params, code }) });
assert.equal(r.status, 303);
const authCode = new URL(r.headers.get("Location")).searchParams.get("code");
r = await fetch(`${BASE}/token`, { method: "POST", headers: { "Content-Type": "application/x-www-form-urlencoded" }, body: new URLSearchParams({ grant_type: "authorization_code", code: authCode, code_verifier: verifier, client_id: client.client_id, redirect_uri: redirect }) });
const tokens = await r.json();
assert.equal(r.status, 200);
log("linked");

// 3. The copy takes its place back.
const closedWith = await Promise.race([replaced, sleep(8000).then(() => "still open")]);
log("stand-in socket closed:", closedWith, "(4000 = replaced by the copy)");
assert.equal(closedWith, 4000);

let id = 0;
const rpc = async (method, params) => {
  const res = await fetch(`${BASE}/mcp`, { method: "POST", headers: { "Content-Type": "application/json", Authorization: "Bearer " + tokens.access_token, "MCP-Protocol-Version": "2025-11-25" }, body: JSON.stringify({ jsonrpc: "2.0", id: ++id, method, params }) });
  return (await res.json()).result;
};
const tool = async (name, args = {}) => {
  const t0 = Date.now();
  const res = await rpc("tools/call", { name, arguments: args });
  const ms = Date.now() - t0;
  if (res.isError) return { error: res.content[0].text, ms };
  return { value: JSON.parse(res.content[0].text), ms };
};
const init = await rpc("initialize", { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "e2e", version: "1" } });
log("server", init.serverInfo.name, init.serverInfo.version);
assert.match(init.instructions, /answers while it is open there/);
const list = await rpc("tools/list", {});
log("tools:", list.tools.map((t) => t.name).join(", "));
assert.ok(list.tools.some((t) => t.name === "create_event"));

let c = await tool("list_calendars");
assert.ok(!c.error, c.error);
log(`list_calendars → ${c.value.calendars.length} calendars in ${c.ms} ms`);
const tomorrow = new Date(Date.now() + 86400_000).toISOString().slice(0, 10);
c = await tool("create_event", { title: "Connector test", start: `${tomorrow}T15:00`, end: `${tomorrow}T15:30` });
assert.ok(!c.error, c.error);
const evId = c.value.event?.id ?? c.value.id;
log(`create_event → id ${evId} in ${c.ms} ms`);
c = await tool("search_events", { query: "Connector test" });
assert.ok(JSON.stringify(c.value).includes("Connector test"));
log("search_events finds it");
await sleep(4000);
const saved = readFileSync(path.join(DIR, "data.json"), "utf8");
assert.ok(saved.includes("Connector test"), "saved in the copy's data file");
log("saved in the copy's data.json");
c = await tool("delete_event", { id: evId });
assert.ok(!c.error, c.error);
log("deleted again");
console.log("e2e-app: all good" + (existsSync(path.join(DIR, "connector.json")) ? "" : " (connector.json gone?)"));
process.exit(0);
