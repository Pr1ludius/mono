// Tests for worker.js with in-memory stand-ins for Cloudflare's Durable Objects (Node 18+,
// nothing to install):  node relay/test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// worker.js as a module Node can load: a stand-in for "cloudflare:workers", and its helpers
// exported so they can be tested on their own.
const src = readFileSync(new URL("./worker.js", import.meta.url), "utf8");
const IMPORT = 'import { DurableObject } from "cloudflare:workers";';
assert.ok(src.includes(IMPORT), "worker.js imports DurableObject");
const patched =
  src.replace(IMPORT, "class DurableObject { constructor(ctx, env) { this.ctx = ctx; this.env = env; } }") +
  "\nexport { hextets, clientKey, readCapped, MAX_BYTES };\n";
const { default: worker, SyncBox, Limiter, Budget, hextets, clientKey, readCapped, MAX_BYTES } = await import(
  "data:text/javascript;base64," + Buffer.from(patched).toString("base64")
);

class Storage {
  constructor() { this.m = new Map(); this.alarm = null; }
  async get(k) { return Array.isArray(k) ? new Map(k.map((x) => [x, this.m.get(x)])) : structuredClone(this.m.get(k)); }
  async put(k, v) { if (typeof k === "object") { for (const [a, b] of Object.entries(k)) this.m.set(a, structuredClone(b)); } else this.m.set(k, structuredClone(v)); }
  async list() { return new Map([...this.m].map(([a, b]) => [a, structuredClone(b)])); }
  async delete(k) { for (const x of [].concat(k)) this.m.delete(x); }
  async deleteAll() { this.m.clear(); this.alarm = null; }
  async setAlarm(t) { this.alarm = t; }
  async getAlarm() { return this.alarm; }
}
function ns(Cls, env) {
  const objs = new Map();
  return { idFromName: (n) => n, get: (id) => { if (!objs.has(id)) { const ctx = { storage: new Storage(), blockConcurrencyWhile: (f) => f() }; objs.set(id, new Cls(ctx, env)); } return objs.get(id); }, objs };
}
const fresh = () => { const env = {}; env.BOXES = ns(SyncBox, env); env.LIMITS = ns(Limiter, env); env.BUDGET = ns(Budget, env); return env; };
const base = "https://relay.example/v1/box/";
const tok = "A".repeat(43);
const boxId = (i) => i.toString(16).padStart(32, "0");
const call = (env, method, path, ip, headers = {}, body) =>
  worker.fetch(new Request(base + path, { method, headers: { "CF-Connecting-IP": ip, ...headers }, body, duplex: body instanceof ReadableStream ? "half" : undefined }), env);
const create = (env, id, ip, headers = {}) => call(env, "PUT", id, ip, { Authorization: "Bearer " + tok, "If-None-Match": "*", ...headers }, "m1.z");
let passed = 0;
const test = async (name, f) => { await f(); passed++; console.log("ok -", name); };

await test("clientKey: IPv4 as is, IPv6 by network", () => {
  assert.equal(clientKey("203.0.113.5", 64), "203.0.113.5");
  assert.equal(clientKey("unknown", 64), "unknown");
  assert.equal(clientKey("2001:db8:1234:5678:9abc:def0:1234:5678", 64), "2001:0db8:1234:5678::/64");
  assert.equal(clientKey("2001:DB8:1234:5678::1", 64), "2001:0db8:1234:5678::/64", "compressed, upper case");
  assert.equal(clientKey("2001:db8:1234:56ff::1", 56), "2001:0db8:1234:5600::/56");
  assert.equal(clientKey("2001:db8:1234:5601:1::1", 56), clientKey("2001:db8:1234:56fe::2", 56), "one /56");
  assert.notEqual(clientKey("2001:db8:1234:5601::1", 64), clientKey("2001:db8:1234:5602::1", 64), "two /64s");
  assert.equal(clientKey("2001:db8::", 56), "2001:0db8:0000:0000::/56");
  assert.equal(clientKey("::", 64), "0000:0000:0000:0000::/64");
  assert.equal(clientKey("fe80::1%en0", 64), "fe80:0000:0000:0000::/64", "zone id");
  assert.equal(clientKey("[2001:db8::1]", 64), "2001:0db8:0000:0000::/64", "brackets");
  assert.equal(clientKey("64:ff9b::192.0.2.1", 64), "0064:ff9b:0000:0000::/64");
  // IPv4-mapped: the IPv4 address, not one key (::ffff:0:0/64) for all of them.
  assert.equal(clientKey("::ffff:192.0.2.1", 56), "192.0.2.1");
  assert.equal(clientKey("::FFFF:c000:0201", 64), "192.0.2.1");
  // Not an address: left alone.
  for (const bad of ["1:2:3:4:5:6:7:8:9", "1::2::3", "12345::", "1:2:3:4:5:6:7::8", "::1.2.3.256", ":1", "1:", "g::1"]) {
    assert.equal(hextets(bad), null, bad);
    assert.equal(clientKey(bad, 64), bad, bad);
  }
  assert.deepEqual(hextets("1::"), ["0001", "0000", "0000", "0000", "0000", "0000", "0000", "0000"]);
  assert.deepEqual(hextets("::1"), ["0000", "0000", "0000", "0000", "0000", "0000", "0000", "0001"]);
});

await test("readCapped: at most max bytes", async () => {
  const stream = (sizes) => new ReadableStream({ start(c) { for (const n of sizes) c.enqueue(new Uint8Array(n).fill(97)); c.close(); } });
  assert.equal((await readCapped(stream([10, 0, 5]), 15)).byteLength, 15);
  assert.equal(await readCapped(stream([10, 6]), 15), null);
  assert.equal((await readCapped(null, 15)).byteLength, 0);
  const got = await readCapped(new Request("https://x/", { method: "PUT", body: "m1.héllo" }).body, 100);
  assert.equal(new TextDecoder().decode(got), "m1.héllo");
});

await test("API: create, read, replace, ETags, sizes, expiry", async () => {
  const env = fresh();
  const ip = "203.0.113.5";
  const id = boxId(0xabc);
  const req = (method, headers, body) => call(env, method, id, ip, headers, body);
  let r = await req("GET"); assert.equal(r.status, 404);
  assert.equal(r.headers.get("Cache-Control"), "no-store, no-transform");
  r = await req("PUT", { Authorization: "Bearer short" }, "m1.abc"); assert.equal(r.status, 401, "malformed token");
  r = await req("PUT", { Authorization: "Bearer " + tok }, "m1.abc"); assert.equal(r.status, 412, "create needs If-None-Match: *");
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, "<html>"); assert.equal(r.status, 400, "not a Mono box");
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, "m1.abc"); assert.equal(r.status, 200);
  const e1 = r.headers.get("ETag"); assert.match(e1, /^"[0-9a-f]{32}"$/);
  r = await req("GET", { "If-None-Match": "W/" + e1 }); assert.equal(r.status, 304, "weak If-None-Match");
  r = await req("GET"); assert.equal(r.status, 200); assert.equal(await r.text(), "m1.abc"); assert.equal(r.headers.get("Content-Type"), "application/octet-stream");
  r = await req("PUT", { Authorization: "Bearer " + tok }, "m1.abd"); assert.equal(r.status, 412, "replace needs If-Match");
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-Match": "W/" + e1 }, "m1.abcd"); assert.equal(r.status, 200, "weak If-Match");
  const e2 = r.headers.get("ETag");
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-Match": e1 }, "m1.x"); assert.equal(r.status, 412, "stale");
  r = await req("PUT", { Authorization: "Bearer " + "B".repeat(43), "If-Match": e2 }, "m1.x"); assert.equal(r.status, 401, "other token");
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-Match": e2, "Content-Length": String(3 * 1024 * 1024) }, "m1.x"); assert.equal(r.status, 413);
  // A big body is kept in pieces; a smaller one after it leaves no stale piece behind.
  const big = "m1." + "a".repeat(1_900_000);
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-Match": e2 }, big); assert.equal(r.status, 200);
  const e3 = r.headers.get("ETag");
  r = await req("GET"); assert.equal((await r.text()).length, big.length);
  r = await req("PUT", { Authorization: "Bearer " + tok, "If-Match": e3 }, "m1.small"); assert.equal(r.status, 200);
  const sb = env.BOXES.objs.get(id);
  assert.deepEqual([...sb.ctx.storage.m.keys()].sort(), ["c0", "meta"]);
  const total = () => env.BUDGET.objs.get("total").ctx.storage.m.get("total");
  assert.equal(total(), "m1.small".length, "budget follows the box");
  // Expiry: the alarm deletes the box and gives its space back; a Limiter forgets its address.
  assert.ok(sb.ctx.storage.alarm > Date.now() + 179 * 86400000);
  await sb.alarm(); assert.equal(sb.ctx.storage.m.size, 0); assert.equal(total(), 0);
  const lim = env.LIMITS.objs.get("ip:" + ip); assert.ok(lim.ctx.storage.m.size > 0);
  await lim.alarm(); assert.equal(lim.ctx.storage.m.size, 0);
  r = await req("DELETE"); assert.equal(r.status, 405);
  r = await worker.fetch(new Request(base + id, { method: "OPTIONS" }), env); assert.equal(r.status, 204);
});

await test("limits per IPv4 address; relay full", async () => {
  const env = fresh();
  let made = 0, refused = 0;
  for (let i = 0; i < 12; i++) {
    const r = await create(env, boxId(i), "203.0.113.5");
    if (r.status === 200) made++; else if (r.status === 429) refused++;
  }
  assert.deepEqual([made, refused], [10, 2]);
  assert.equal((await create(env, boxId(100), "198.51.100.7")).status, 200, "another address may");
  assert.equal((await create(env, boxId(101), "::ffff:203.0.113.5")).status, 429, "IPv4-mapped is the same address");
  // The address is the one Cloudflare saw, not one the client claims.
  assert.equal((await create(env, boxId(102), "203.0.113.5", { "X-Mono-Client": "192.0.2.200" })).status, 429);
  let limited = false;
  for (let i = 0; i < 400 && !limited; i++) {
    const r = await call(env, "PUT", boxId(0), "203.0.113.5", { Authorization: "Bearer " + tok, "If-Match": '"x"' }, "m1.z");
    limited = r.status === 429;
  }
  assert.ok(limited, "uploads rate-limited");
  env.BUDGET.objs.get("total").ctx.storage.m.set("total", 3_000_000_000);
  assert.equal((await create(env, boxId(103), "192.0.2.9")).status, 507, "no new boxes past SOFT_TOTAL");
});

await test("limits per IPv6 network: new boxes per /56, uploads per /64", async () => {
  const env = fresh();
  // One /64, a new address for every request (what privacy addresses do anyway).
  let made = 0;
  for (let i = 0; i < 50; i++) if ((await create(env, boxId(1000 + i), `2001:db8:1234:5678::${(i + 1).toString(16)}`)).status === 200) made++;
  assert.equal(made, 10, "10 new boxes a day, not one per address");
  // Other /64s of the same /56 share that count…
  assert.equal((await create(env, boxId(2000), "2001:db8:1234:56ab::1")).status, 429);
  // …another /56 doesn't.
  assert.equal((await create(env, boxId(2001), "2001:db8:1234:5700::1")).status, 200);
  // Uploads: 300 per /64 in ten minutes, whatever address in it they come from.
  const id = boxId(1000);
  let ok = 0, limited = 0;
  for (let i = 0; i < 320; i++) {
    const ip = `2001:db8:1234:5678:${(i + 1).toString(16)}::9`;
    const r = await call(env, "PUT", id, ip, { Authorization: "Bearer " + tok, "If-Match": '"stale"' }, "m1.z");
    if (r.status === 412) ok++; else if (r.status === 429) limited++;
  }
  assert.ok(ok < 300 && limited >= 20, `ok ${ok} limited ${limited}`);
  // A neighbouring /64 (another household under the same ISP /56) still uploads.
  const r = await call(env, "PUT", id, "2001:db8:1234:5679::1", { Authorization: "Bearer " + tok, "If-Match": '"stale"' }, "m1.z");
  assert.equal(r.status, 412);
  assert.ok(env.LIMITS.objs.has("ip:2001:0db8:1234:5678::/64") && env.LIMITS.objs.has("ip:2001:0db8:1234:5600::/56"));
  assert.ok(![...env.LIMITS.objs.keys()].some((k) => k.includes("::9") || k.includes("::1")), "no full IPv6 address is a key");
});

await test("an upload without Content-Length is cut off at MAX_BYTES", async () => {
  const env = fresh();
  const sb = env.BOXES.get(boxId(9));
  let asked = 0;
  const handle = sb.fetch.bind(sb);
  sb.fetch = (req) => { asked++; return handle(req); };
  const piece = new TextEncoder().encode("m1." + "a".repeat(64 * 1024 - 3));
  let pulled = 0;
  const huge = new ReadableStream({
    pull(c) {
      if (pulled >= 20 * 1024 * 1024) return c.close();
      c.enqueue(piece);
      pulled += piece.length;
    },
  });
  let r = await call(env, "PUT", boxId(9), "203.0.113.10", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, huge);
  assert.equal(r.status, 413);
  assert.ok(pulled <= MAX_BYTES + 4 * piece.length, `read ${pulled} bytes before refusing`);
  assert.equal(asked, 0, "the box was never asked");
  // A well-sized upload sent the same way still works (no Content-Length is not an error).
  const ok = new ReadableStream({ start(c) { c.enqueue(new TextEncoder().encode("m1.ab")); c.enqueue(new TextEncoder().encode("cd")); c.close(); } });
  r = await call(env, "PUT", boxId(9), "203.0.113.10", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, ok);
  assert.equal(r.status, 200);
  r = await call(env, "GET", boxId(9), "203.0.113.10");
  assert.equal(await r.text(), "m1.abcd");
  // Exactly MAX_BYTES fits.
  const max = "m1." + "b".repeat(MAX_BYTES - 3);
  r = await call(env, "PUT", boxId(10), "203.0.113.10", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, max);
  assert.equal(r.status, 200);
  r = await call(env, "PUT", boxId(11), "203.0.113.10", { Authorization: "Bearer " + tok, "If-None-Match": "*" }, max + "b");
  assert.equal(r.status, 413);
});

console.log(`relay tests: ${passed} passed`);
