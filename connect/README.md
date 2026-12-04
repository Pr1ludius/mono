# Mono's connector for Claude

Claude on claude.ai and in the Claude apps can't start a program on the user's computer, so
it can't use Mono's built-in MCP server (`Mono --mcp`). The connector bridges the two: a remote
MCP server that Claude adds as a custom connector (`https://connect.monocalendar.app/mcp`),
which passes each call to the user's running Mono over a WebSocket Mono keeps open, and the
answer back. The tools are Mono's own (`src/mcp/tools.rs`), run by the same `bridge.rs` as the
local server. How the user links it: [docs/MCP.md](../docs/MCP.md).

| File | What it is |
|---|---|
| `worker.js` | The connector: a Cloudflare Worker with SQLite Durable Objects (free plan). |
| `wrangler.toml` | Its settings: the Durable Objects and the address `connect.monocalendar.app`. |
| `test.mjs` | Unit tests with stand-ins for Cloudflare (Node only): `node connect/test.mjs`. |
| `e2e.mjs` | Against a running connector, with a stand-in Mono and a stand-in Claude. |
| `e2e-app.mjs` | Against a running connector and a real test copy of Mono (its own data folder). |

The app's side is `src/mcp/connect.rs` (the link thread) and the "Connector for Claude" row in
`src/ui/assistants.rs`.

## How it works

- **Mono** (desktop apps, after "Link Claude") makes a random account id and key, kept in
  `connector.json` in its data folder (readable by the user alone, never synced), and opens
  `wss://connect.monocalendar.app/link?acct=…` with the subprotocol `mono-link-1` and the key
  as a second one (`key.<key>`). The first key a room sees becomes its key (stored as SHA-256);
  any other is refused. The hello carries Mono's version, tool list and instructions, and asks
  for a pairing code while Settings shows one. A hello without `pair` ends the code.
- **The user** adds the connector in Claude. Claude finds the OAuth endpoints (RFC 9728
  protected-resource metadata → RFC 8414 authorization-server metadata), registers (a Client ID
  Metadata Document or RFC 7591 registration), and opens `/authorize`: a page that asks for the
  8-letter code Mono shows (single use, 10 minutes). Only callbacks on claude.ai, claude.com and
  loopback addresses are accepted. PKCE S256 is required.
- **Tokens**: access 1 hour, refresh 90 days, rotated on each use (a lost answer is forgiven for
  2 minutes; an old token used after that revokes the whole family). Only SHA-256 hashes are
  stored. RFC 7009 revocation at `/revoke`.
- **Calls**: Claude POSTs MCP (Streamable HTTP, JSON answers; both the 2026-07-28 per-request
  protocol and `initialize` of 2025-11-25 … 2024-11-05) to `/mcp`. `initialize` and
  `tools/list` are answered from what Mono's hello said; `tools/call` goes down the socket and
  waits up to 25 s. When Mono isn't connected, the call says so (ask the user to open Mono).
- **Unlink** in Mono sends `forget`: the room deletes everything and closes with 4100, and
  Claude's tokens stop working. A room with no tokens left and no connection for 30 days
  deletes itself (daily alarm).

## Privacy and energy

- Calendar content passes through the Worker's memory and is never stored or logged. Keep it
  that way: no `console.log` of requests or answers, and no `[observability]` (Workers Logs) in
  `wrangler.toml`. What it does store is listed in `legal/README.md` and Privacy Policy §3;
  change those documents when this changes.
- Mono's socket is quiet while idle: a 6-byte ping every 40 s (answered by Cloudflare without
  waking the Durable Object, `setWebSocketAutoResponse`), and the Durable Object hibernates.
  Mono's thread sleeps in a blocking read in between; measured with no CPU or wake-ups beyond
  a Mono without the connector.
- Limits per IP address (`LIMITS`): code page 60 / 10 min, code tries 12 / 10 min, registrations
  30 / hour, sockets 60 / 10 min, new rooms 10 / day.

## Test it

```bash
node connect/test.mjs
```

Locally, end to end:

```bash
cd connect && npx wrangler dev --port 8787
```

```bash
node connect/e2e.mjs http://127.0.0.1:8787
```

A real test copy of Mono talks to the local connector with `MONO_CONNECT_URL` (and its own
data folder, never the real one):

```bash
MONO_DATA_DIR=/tmp/mono-conn MONO_CONNECT_URL=http://127.0.0.1:8787 target/desktop/mono --background
```

Press Link Claude in that copy once (or copy a `connector.json` into its folder), then:

```bash
node connect/e2e-app.mjs http://127.0.0.1:8787 /tmp/mono-conn
```

An `update-test` build can show and photograph the settings row without clicks:
`MONO_TEST_WINDOW=1 MONO_TEST_SIZE=760x560 MONO_TEST_OPEN=mcp_conn MONO_TEST_SNAP=/tmp/snap`
(see `use_test_open` in `src/ui/settings.rs`).

## Put it online

The Cloudflare account that has the zone `monocalendar.app` (the same as `relay/` and `dl/`):

```bash
cd connect && npx wrangler deploy
```

Cloudflare creates `connect.monocalendar.app` with its certificate (`custom_domain` in
`wrangler.toml`); there is no `workers.dev` address. Check it: `https://connect.monocalendar.app/`
sends a browser on to the website (with Mono's icon for favicon services), and `/.well-known/oauth-protected-resource/mcp` answers JSON. Then
link a real Claude with a real Mono once. To update it later, change `worker.js`, run the tests
and deploy again; the Durable Objects keep their data.
