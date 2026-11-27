# Mono sync relay

Mono syncs a calendar between your own devices (the Mac app, the web app on a phone…)
without accounts. The devices are paired with a QR code, and everything they upload is
encrypted on the device first. The relay is a small server that keeps one encrypted
"box" per group of paired devices. It can't read a calendar: all it ever sees is a random
box id, a write token and ciphertext. How the app side works is described at the top of
`src/sync.rs`.

There are two versions of the same relay (and tests for the first):

| File | Use |
|---|---|
| `worker.js` + `wrangler.toml` | The real one, on Cloudflare Workers (free plan). |
| `dev_relay.py` | For testing on your own computer. Python only, nothing to install. |
| `test.mjs` | Tests for `worker.js` (stand-ins for Cloudflare, Node only): `node relay/test.mjs`. |

## Put the relay online (Cloudflare, free)

You need about 15 minutes and no credit card.

1. **Create a Cloudflare account.** Go to <https://dash.cloudflare.com/sign-up> and sign up
   with your email. Confirm the email they send you.
2. **Install Node.js** (it comes with `npm`, which installs Cloudflare's tool). Download the
   "LTS" version from <https://nodejs.org> and install it like any other app.
3. **Install Wrangler**, Cloudflare's command-line tool. Open Terminal and type:
   ```sh
   npm install -g wrangler
   ```
   (If it says "permission denied", use `sudo npm install -g wrangler` and type your Mac
   password.)
4. **Log in.** In Terminal, go to this folder and log in:
   ```sh
   cd ~/Projects/Mono/relay
   wrangler login
   ```
   A browser window opens: click **Allow**.
5. **Deploy.**
   ```sh
   wrangler deploy
   ```
   The first time, Cloudflare may ask you to pick a `workers.dev` subdomain (any name you
   like, for example your name). At the end Wrangler prints the address of the relay, e.g.
   `https://mono-sync.yourname.workers.dev`.
6. **Check it.** Open that address in a browser: it should say `Mono sync relay`.
7. **Tell Mono about it.** Open `src/links.rs` and replace the placeholder:
   ```rust
   pub const SYNC_RELAY: &str = "https://mono-sync.yourname.workers.dev";
   ```
   (no slash at the end). Then publish Mono as
   [docs/RELEASING.md](../docs/RELEASING.md) describes: steps 3–5 the first time; later, see
   "Changing an address later" there (commit, push, and tag a new version after raising it in
   `Cargo.toml`). From now on "Turn on sync" uses your relay by default. Until then, anyone
   can still try sync by typing the relay's address under Settings → Data → Sync between
   devices → **Have your own sync server?** → **Your own sync server**.

To update the relay later, change `worker.js`, check it with `node relay/test.mjs` and run
`wrangler deploy` again. To see
what it is doing: `wrangler tail` (shows requests live; it never shows a calendar, because
it never has one).

### Why a Durable Object and not Workers KV

Each box is a [Durable Object](https://developers.cloudflare.com/durable-objects/): its
storage is strongly consistent and the requests to one box run one at a time. That is what
makes "replace the box only if nobody changed it since I read it" (`If-Match`) safe when
two devices sync at the same moment. Workers KV is *eventually* consistent: a write can
take a minute or more to be seen elsewhere, so two devices could overwrite each other's
changes. KV's free plan also allows only 1,000 writes a day. (Because of this there is no
`wrangler kv namespace create` step: Wrangler creates the Durable Object class by itself
from `wrangler.toml`.)

### Limits and costs

The free plan has 100,000 requests a day. A device asks the relay once a minute while
Mono is open and visible in front of you (and right after you change something), and most
of those answers are a tiny "nothing new" (`304`). Each request counts once for the Worker
and once for the Durable Object. Roughly: one person with a Mac and a phone, with Mono
open all day, makes a few thousand requests a day. If many people use your relay, Cloudflare's paid
plan ($5 a month) raises the limits a lot.

### Abuse limits

Anyone who finds the relay's address (it ships inside the public web app) can talk to it,
and there are no accounts. So that nobody can fill it up or use it as free file hosting,
`worker.js` sets these limits (the constants at the top of the file; `dev_relay.py` has the
same ones):

| Limit | Value | When it is reached |
|---|---|---|
| Size of one box (`MAX_BYTES`) | 2 MB | `413` (an upload without `Content-Length` is cut off as soon as it passes 2 MB). A calendar with tens of thousands of events still fits: it is compressed before it is encrypted. Keep `MAX_BODY` in `src/sync.rs` the same. |
| What a box may contain | `m1.` + base64url (what Mono uploads) | `400` |
| Write token | 43 base64url characters (what Mono derives) | `401` |
| Creating a box | only with `If-None-Match: *`; replacing one only with `If-Match` | `412` |
| New boxes per client address (`NEW_BOXES`) | 10 a day per IPv4 address, or per IPv6 `/56` network | `429` |
| Uploads per client address (`UPLOADS`) | 300 per 10 minutes per IPv4 address, or per IPv6 `/64` network | `429` |
| All boxes together (`SOFT_TOTAL`, `HARD_TOTAL`) | no new boxes above 3 GB, no growth above 4 GB (the free plan stores 5 GB) | `507` — people already syncing keep syncing |
| Unused boxes (`KEEP_MS`) | deleted 180 days after a device last synced with them (reads count, at most once a week) | gone; its devices still have the calendar and upload it again if they come back |

IPv6 clients are counted by network, not by address: one home connection gets a whole `/64`
at least (often a `/56`) and may use any of its addresses, so counting single addresses
would limit nothing. An IPv4-mapped address (`::ffff:a.b.c.d`) counts as the IPv4 address.

The per-address counters live in a small Durable Object per address or network (`Limiter`):
upload counts in memory, new-box counts in storage, deleted when their day is over. The total
lives in one more Durable Object (`Budget`). Each upload therefore costs one extra Durable
Object request, and a new box one more; reads cost nothing extra. Mono shows a refused
request as "The sync server has a problem right now (error 429) — Mono will try again soon"
(or error 507).

Addresses can be shared (a family or an office behind one router), so the limits are
generous. If someone hammers the relay with reads, the Worker can't stop the requests from
counting against the free plan's 100,000 a day; with your own domain in front of it you can
add one of Cloudflare's free rate-limiting rules (Security → WAF → Rate limiting rules).
With your own domain, also leave Network → Pseudo IPv4 off (or on "Add header"): with
"Overwrite headers" the Worker sees a made-up IPv4 address instead of the client's IPv6
one, and the per-network counting above no longer works.

**Cleaning up by hand.** All boxes look alike (random ids, ciphertext), so there is no way
to tell abuse from real use by looking. If the relay has to be emptied, delete the classes
with a `deleted_classes` migration in `wrangler.toml` and deploy: every paired device then
gets a "not found" and uploads its calendar again.

**Self-hosting.** Everything above also holds for your own copy. Mono only needs the four
requests of the API below, so any server that implements them (with the same ETag and
`If-Match` rules) works. Put its address under Settings → Data → Sync between devices → **Have your own sync
server?** → **Your own sync server**.

## Try it on your computer (no account)

```sh
python3 relay/dev_relay.py 8787            # keeps boxes in memory
python3 relay/dev_relay.py 8787 --file /tmp/boxes.json   # …or in a file
```

In Mono: Settings → Data → Sync between devices → **Have your own sync server?** →
**Your own sync server** → `http://127.0.0.1:8787`, then **Turn on sync**. To test with a phone on the same Wi-Fi,
start it with `--lan` and use `http://<your Mac's IP>:8787` (only for testing — there is no
TLS, and a web app served over `https://` can't talk to an `http://` relay).

## The API (for the curious)

```
GET  /v1/box/<32 hex chars>
     200 + body + ETag     the box
     304                   If-None-Match equals the current ETag (nothing new)
     404                   no such box (yet)

PUT  /v1/box/<32 hex chars>
     Authorization: Bearer <write token>
     If-Match: <etag>      replace the box, only if it is still this version (else 412)
     If-None-Match: *      create the box, only if it doesn't exist yet (else 412)
     200 + ETag            stored
     400                   not a Mono box (the body must be m1.<base64url>)
     401                   no (well-formed) token, or the box belongs to another one
     412                   someone wrote first: read again, merge, try again
     413                   over 2 MB
     429                   too many uploads / new boxes from this address (Retry-After)
     507                   the relay is full: no new boxes
```

ETags are compared weakly: `W/"…"` names the same version as `"…"`. (A CDN that compresses
answers weakens ETags on the way; the replies carry `Cache-Control: no-store, no-transform`
so Cloudflare doesn't, and the app strips a `W/` it gets anyway.) Boxes are served as
`application/octet-stream` with `X-Content-Type-Options: nosniff`.

CORS allows any origin (`GET, PUT, OPTIONS`; headers `Authorization, If-Match,
If-None-Match, Content-Type`; `ETag` is exposed), so the web app can talk to it from
any address. The first `PUT` to a box decides its write token (the relay keeps only its
SHA-256).

What the body contains is up to the app: `m1.` followed by base64url of a 12-byte nonce and
the AES-256-GCM ciphertext of the deflated JSON. The key, the box id and the write token are
derived (HKDF-SHA256) from a 32-byte secret that exists only on the paired devices and in
their QR code.
