#!/usr/bin/env python3
"""Mono's sync relay for local testing — the same HTTP API and limits as worker.js, standard
library only.

    python3 relay/dev_relay.py [port] [--file boxes.json] [--lan]

Then enter http://127.0.0.1:<port> (default 8787) as the sync server in Mono
(Settings → Data → Sync between devices). --lan listens on all interfaces so a phone on the
same Wi-Fi can reach it (only for testing: there is no TLS). Without --file the boxes live in
memory and are gone when the server stops.

API (everything the relay ever sees is ciphertext, the box id and a write token):
  GET  /v1/box/<32 hex>   200 + body + ETag | 304 (If-None-Match matches) | 404
  PUT  /v1/box/<32 hex>   Authorization: Bearer <token>, If-Match: <etag> to replace the box,
                          If-None-Match: * to create it  →  200 + ETag | 400 | 401 | 412 |
                          413 | 429 (too many requests from this address) | 507 (relay full)

`python3 -m doctest relay/dev_relay.py` checks the examples below.
"""
import hashlib, hmac, ipaddress, json, os, re, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

DAY = 24 * 60 * 60
MAX_BYTES = 2 * 1024 * 1024        # per box (src/sync.rs MAX_BODY)
KEEP_SECS = 180 * DAY              # a box nobody synced with for this long is deleted
TOUCH_SECS = 7 * DAY               # reading pushes that back, at most once a week
NEW_BOXES = (10, DAY)              # per client address: new boxes per day…
UPLOADS = (300, 10 * 60)           # …and uploads per ten minutes
NEW_BOXES_V6 = 56                  # an IPv6 client is counted by its network (client_key):
UPLOADS_V6 = 64                    # new boxes per /56, uploads per /64
SOFT_TOTAL = 3_000_000_000         # no new boxes past this many bytes in all…
HARD_TOTAL = 4_000_000_000         # …and no growth at all past this
BOX = re.compile(r"^/v1/box/([0-9a-f]{32})$")
TOKEN = re.compile(r"^[A-Za-z0-9_-]{43}$")
BODY = re.compile(r"^m1\.[A-Za-z0-9_-]+$")
LOCK = threading.Lock()
# box id -> {"body": str, "etag": str, "token": sha256 hex of the write token, "used": unix time}
BOXES = {}
# (client address, kind) -> [window start, count]
COUNTS = {}
FILE = None


def save():
    if FILE:
        tmp = FILE + ".tmp"
        with open(tmp, "w") as f:
            json.dump(BOXES, f)
        os.replace(tmp, FILE)


def expire(now):
    """Forget boxes nobody synced with for KEEP_SECS, and finished rate-limit windows."""
    gone = [k for k, b in BOXES.items() if now - b.get("used", now) >= KEEP_SECS]
    for k in gone:
        del BOXES[k]
    for k in [k for k, (start, _) in COUNTS.items() if now - start >= DAY]:
        del COUNTS[k]
    return bool(gone)


def client_key(ip, v6bits):
    """What the per-address limits count for the client at `ip` (as worker.js clientKey): an
    IPv4 address as it is, an IPv6 address by its first `v6bits` bits, since whoever has one
    address of a network (a home gets a /64 at least, often a /56) can use them all. An
    IPv4-mapped address counts as that IPv4 address.

    >>> client_key("203.0.113.5", 64)
    '203.0.113.5'
    >>> client_key("2001:db8:1234:5678::1", 64) == client_key("2001:db8:1234:5678:ffff::2", 64)
    True
    >>> client_key("2001:db8:1234:56ff::1", 56)
    '2001:db8:1234:5600::/56'
    >>> client_key("::ffff:192.0.2.1", 64)
    '192.0.2.1'
    >>> client_key("not an address", 64)
    'not an address'
    """
    try:
        a = ipaddress.ip_address(ip.split("%")[0])
    except ValueError:
        return ip
    if a.version == 6 and a.ipv4_mapped:
        return str(a.ipv4_mapped)
    if a.version == 4:
        return str(a)
    return str(ipaddress.ip_network(f"{a}/{v6bits}", strict=False))


def take(ip, kind, limit, window, now):
    """One more `kind` request from `ip`, if fewer than `limit` happened in this window."""
    w = COUNTS.get((ip, kind))
    if not w or now - w[0] >= window:
        w = [now, 0]
    if w[1] >= limit:
        return False
    w[1] += 1
    COUNTS[(ip, kind)] = w
    return True


def bare(tag):
    """An ETag without the W/ a proxy may have added (the relay only makes strong ones)."""
    tag = (tag or "").strip()
    return tag[2:].strip() if tag[:2] in ("W/", "w/") else tag


def names(header, etag):
    """Does an If-Match / If-None-Match header (possibly a list) name this ETag?"""
    return any(t.strip() == "*" or bare(t) == etag for t in (header or "").split(","))


class Handler(BaseHTTPRequestHandler):
    server_version = "MonoDevRelay/1"

    def reply(self, status, body=b"", headers=None):
        self.send_response(status)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET, PUT, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Authorization, If-Match, If-None-Match, Content-Type")
        self.send_header("Access-Control-Expose-Headers", "ETag")
        self.send_header("Access-Control-Max-Age", "86400")
        # no-transform: a proxy in front must not compress (and so weaken the ETag).
        self.send_header("Cache-Control", "no-store, no-transform")
        self.send_header("X-Content-Type-Options", "nosniff")
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        if status not in (204, 304):
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if body and status not in (204, 304):
            self.wfile.write(body)

    def do_OPTIONS(self):
        self.reply(204)

    def box(self):
        m = BOX.match(self.path.split("?")[0])
        if not m:
            self.reply(404, b"not found\n")
        return m and m.group(1)

    def do_GET(self):
        if self.path == "/":
            return self.reply(200, b"Mono sync relay (dev)\n", {"Content-Type": "text/plain; charset=utf-8"})
        box = self.box()
        if not box:
            return
        now = time.time()
        with LOCK:
            changed = expire(now)
            b = BOXES.get(box)
            if b and now - b.get("used", now) >= TOUCH_SECS:
                b["used"] = now
                changed = True
            if changed:
                save()
            b = dict(b) if b else None
        if not b:
            return self.reply(404, b"empty\n")
        if names(self.headers.get("If-None-Match"), b["etag"]):
            return self.reply(304, headers={"ETag": b["etag"]})
        self.reply(200, b["body"].encode(), {"ETag": b["etag"], "Content-Type": "application/octet-stream"})

    def do_PUT(self):
        box = self.box()
        if not box:
            return
        auth = self.headers.get("Authorization", "")
        token = auth[7:].strip() if auth.startswith("Bearer ") else ""
        if not TOKEN.match(token):
            return self.reply(401, b"missing token\n")
        try:
            length = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            length = -1
        if length < 0:
            # read(-1) would read until the client stops sending, however much that is.
            return self.reply(400, b"bad Content-Length\n")
        if length > MAX_BYTES:
            return self.reply(413, b"too big\n")
        ip = self.client_address[0]
        now = time.time()
        with LOCK:
            if not take(client_key(ip, UPLOADS_V6), "put", *UPLOADS, now):
                return self.reply(429, b"too many uploads, try again later\n", {"Retry-After": "600"})
        body = self.rfile.read(length).decode("utf-8", "replace")
        if not BODY.match(body):
            return self.reply(400, b"not a Mono box\n")
        token_hash = hashlib.sha256(token.encode()).hexdigest()
        etag = '"' + hashlib.sha256(body.encode()).hexdigest()[:32] + '"'
        if_match = self.headers.get("If-Match")
        if_none = (self.headers.get("If-None-Match") or "").strip()
        with LOCK:
            expire(now)
            cur = BOXES.get(box)
            if cur and not hmac.compare_digest(cur["token"], token_hash):
                return self.reply(401, b"wrong token\n")
            if if_none == "*" and cur:
                return self.reply(412, b"exists\n", {"ETag": cur["etag"]})
            if if_match and (not cur or not names(if_match, cur["etag"])):
                return self.reply(412, b"changed\n", {"ETag": cur["etag"]} if cur else {})
            if not cur and if_none != "*":
                return self.reply(412, b"a new box needs If-None-Match: *\n")
            if cur and not if_match:
                return self.reply(412, b"replacing a box needs If-Match\n", {"ETag": cur["etag"]})
            if not cur and not take(client_key(ip, NEW_BOXES_V6), "new", *NEW_BOXES, now):
                return self.reply(429, b"too many new boxes from this address, try again tomorrow\n", {"Retry-After": "86400"})
            total = sum(len(b["body"]) for b in BOXES.values())
            grown = total + len(body) - (len(cur["body"]) if cur else 0)
            if grown > total and (grown > HARD_TOTAL or (not cur and grown > SOFT_TOTAL)):
                return self.reply(507, b"the relay is full\n")
            BOXES[box] = {"body": body, "etag": etag, "token": token_hash, "used": now}
            save()
        self.reply(200, b"", {"ETag": etag})


def main():
    global FILE
    args = sys.argv[1:]
    port = next((int(a) for a in args if a.isdigit()), 8787)
    if "--file" in args:
        FILE = args[args.index("--file") + 1]
        if os.path.exists(FILE):
            with open(FILE) as f:
                BOXES.update(json.load(f))
    host = "0.0.0.0" if "--lan" in args else "127.0.0.1"
    print(f"Mono dev relay on http://{host}:{port}/ ({'file ' + FILE if FILE else 'in memory'})", flush=True)
    ThreadingHTTPServer((host, port), Handler).serve_forever()


if __name__ == "__main__":
    main()
