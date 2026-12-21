# Mono for AI assistants (MCP)

Mono has a built-in [MCP](https://modelcontextprotocol.io) server, so AI assistants —
Claude Desktop, Claude Code, Cursor and other MCP apps — can read your calendar and add or
change events when you ask them, the way the Google Calendar or Blender connectors work:

> “What do I have on Friday?”
> “Add the dentist on Tuesday at 15:00 for 45 minutes.”
> “Find an hour for the gym this week and put it in.”
> “Move tomorrow's lecture to 14:00 — only tomorrow's.”

It is in the desktop apps (macOS and Windows); the web app has nothing an assistant could
start.

## Turn it on

Mono → Settings → **Data** → **AI assistants** → **Allow AI assistants (MCP)**.

It is off until you turn it on. While it is off, every request from an assistant is refused
with a message that tells it where the switch is, and Mono is never started for an assistant.

## Connect an assistant

The server is Mono's own app binary started with `--mcp`:

| | |
|---|---|
| macOS | `/Applications/Mono.app/Contents/MacOS/Mono --mcp` |
| Windows | `"C:\Users\<you>\AppData\Local\Programs\Mono\Mono.exe" --mcp` (or wherever Mono.exe is) |

Settings → Data → AI assistants has buttons that copy the setup with **your** copy's real path,
so you don't have to type it.

On a Mac, move Mono to Applications first: a Mono opened straight from the download runs from
a temporary place, and the path would stop working.

### Claude Desktop

1. In Mono, click **Copy** next to *Claude Desktop*.
2. In Claude: Settings → Developer → **Edit Config**. That opens `claude_desktop_config.json`
   (macOS: `~/Library/Application Support/Claude/`, Windows: `%APPDATA%\Claude\`).
3. Paste. If the file already has an `"mcpServers"` block, add only the `"mono": { … }` part
   inside it.
4. Restart Claude. Mono's tools then show up in Claude's list of connectors and tools.

```json
{
  "mcpServers": {
    "mono": {
      "command": "/Applications/Mono.app/Contents/MacOS/Mono",
      "args": ["--mcp"]
    }
  }
}
```

### Claude Code

Click **Copy** next to *Claude Code* and run the command in a terminal:

```sh
claude mcp add mono -- "/Applications/Mono.app/Contents/MacOS/Mono" --mcp
```

(`claude mcp add --scope user …` makes it available in every project.)

### Cursor, and other MCP apps

Cursor reads the same block as Claude Desktop: put it in `~/.cursor/mcp.json` (every project)
or `.cursor/mcp.json` in a project. Any MCP client that can start a local (stdio) server works
the same way: the command is Mono's binary, the argument `--mcp`.

## What the assistant can do

| Tool | What it does |
|---|---|
| `list_calendars` | Your calendars: which can be changed, which is hidden, which new events go into. |
| `list_events` | Events in a range (repeating events expanded), optionally one calendar or matching words. |
| `search_events` | Find events by words in title, location or notes. |
| `get_event` | Everything about one event. |
| `create_event` | Add an event: title, start, end or length, all-day, calendar, location, notes, reminders, repeat. |
| `create_events` | Add up to 100 events in one go (a term's classes, a trip): all or nothing, one undo step. |
| `update_event` | Change an event — or just one occurrence of a repeating one. `shift_days` / `shift_minutes` move it as it is (a whole series too, e.g. from Mondays to Tuesdays). |
| `update_events` | Change up to 100 events (or single occurrences) in one go: all or nothing, one undo step. |
| `delete_event` | Delete an event (it stays in *Recently deleted* for 30 days) or one occurrence. |
| `delete_events` | Delete up to 100 events (or single occurrences) in one go: all or nothing, one undo step. |
| `find_free_time` | Open stretches in your working hours, like Mono's *Find free time*. |
| `today_summary` | What is still ahead today, like the morning summary. |
| `list_templates`, `create_from_template` | Your event templates, and an event made from one. |
| `list_tasks`, `create_task`, `create_tasks`, `complete_task`, `update_tasks`, `delete_tasks` | The to-do list — only while it is on (Settings → General → To-do list). The plural ones take up to 100 tasks, all or nothing, one undo step. |

Times are your local time in Mono's time zone (Settings → General → Time zone), written like
`2026-11-21T14:30`; all-day events use dates. Calendars you subscribed to by link, the public
holidays and calendars shared with you read-only can't be changed, and the assistant is told so.
When two calendars have the same name, the assistant is asked to name the one it means by its
id; Mono never renames your calendars for it.

**Reminders.** `reminders` are minutes before the start (`[10]`, `[1440, 30]`). `remind_at`
takes clock times instead: `"09:00"` is 9:00 on the event's day, `"2026-12-23T18:00"` a time
before it. An all-day event starts at midnight, so a reminder *on its own day* is
`remind_at: ["09:00"]` (or a negative minute count, `-540`); the editor offers the same
("On the day, 09:00"). Every answer that shows an event lists its reminders and when they go
off (`reminders`, `remind_at`). Mono 0.1.3 and older don't know reminders on an all-day event's
own day: on such a device they don't go off, and editing the event there drops them.

Every change shows in Mono at once, with a small note ("Added by assistant: Dentist") and
**Undo** — one undo step per request, also with ⌘Z / Ctrl+Z. Changes are saved and synced like
your own.

If Mono isn't running when an assistant asks, it starts in the background: no window, nothing
comes to the front. Click its Dock icon (or the menu bar item) to see it.

Settings → Data → AI assistants also shows which assistants are connected and when the last
request came.

## Claude on the web and on your phone (Connector for Claude)

Claude on claude.ai and in the Claude apps (on any device) can't start a program on your
computer, so for them Mono has a connector: a small server at `https://connect.monocalendar.app`
that passes Claude's requests to your running Mono and its answers back.

1. Mono → Settings → **Data** → **AI assistants** → **Connector for Claude** →
   **Link Claude**. Mono shows two short steps, the address and an 8-letter code
   (it works once, for 10 minutes).
2. In Claude: **Customize → Connectors** ([claude.ai/customize/connectors](https://claude.ai/customize/connectors);
   the desktop app may show it under Plugins; Mono's "Open Claude's connectors" opens it) →
   **Add** → **Add custom connector**. Name it Mono, paste `https://connect.monocalendar.app/mcp`,
   press Continue, keep the detected settings, press Add, then Connect.
3. On the Mono page that opens, type the code (a click on it in Mono copies it). Mono says
   "Claude is linked to Mono".

From then on, ask Claude anywhere and it works with this Mono — while Mono is open on the
computer (in the background is enough; when it isn't, Claude is told so). **Unlink** in the
same place deletes everything the connector keeps for your Mono. It is in the desktop apps.

How it works (code: `connect/worker.js`, `src/mcp/connect.rs`): Mono keeps one WebSocket to
the connector, quiet apart from a ping every 40 s; a call from Claude goes down it to the same
`bridge.rs` the local server uses, and the answer comes back. The connector stores no calendar
data — only hashes of Mono's key and Claude's tokens, Mono's tool list and a few times; the
details are in the Privacy Policy, §3. See `connect/README.md` for tests and deployment.

## Privacy

- Without the connector, everything stays on this computer. Mono answers only programs on
  this computer: the connection is to `127.0.0.1`, and only with a random key that Mono writes
  into its own data folder (`mcp.json`, readable by you alone). Mono itself sends nothing over
  the internet for this.
- With the connector (Link Claude), Claude's requests and Mono's answers pass through
  `connect.monocalendar.app` (HTTPS, in memory, not stored or logged). Its key is in
  `connector.json`, readable by you alone and never synced.
- The assistant you connect sees what it asks for — events, notes, locations — and what it does
  with that is up to the assistant (for Claude: Anthropic's terms). Turn the switch off any
  time; requests are refused from that moment on.
- Your MCP client may ask before each tool call; read-only tools are marked as such, so a
  client can let those through without asking.

## For developers

- `Mono --mcp` speaks MCP over stdio (JSON-RPC 2.0, one message per line). It serves both the
  per-request protocol of `2026-07-28` (with `server/discover`) and the `initialize` handshake of
  `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`. Logs go to stderr.
- It keeps no calendar of its own. Each call goes to the running Mono (`src/mcp/bridge.rs`),
  which applies it on the UI thread with the same code as a click: saved, synced, undoable.
  The `--mcp` process starts Mono when needed (macOS: `open -g … --args --background`;
  Windows: `Mono.exe --background`).
- A test copy with its own data folder: set `MONO_DATA_DIR` for both, e.g. in the client's
  `"env"`. The copy buttons include it when the running Mono has it.
- Code: `src/mcp/` (`server.rs` the protocol, `tools.rs` the tools and their tests, `link.rs`
  and `bridge.rs` the two ends of the local connection), `src/ui/assistants.rs` the settings,
  `connect.rs` the connector's end in Mono, and `connect/` the connector itself.
