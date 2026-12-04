//! Round 17 — Mono for AI assistants: an MCP server (Model Context Protocol).
//!
//! `Mono --mcp` — the app's own binary, e.g. `/Applications/Mono.app/Contents/MacOS/Mono --mcp`
//! or `Mono.exe --mcp` — is a small MCP server on stdin / stdout that Claude Desktop, Claude
//! Code, Cursor and other MCP clients start. It opens no window, has no Dock icon and keeps no
//! calendar of its own: every call goes to the running Mono over a local connection, so the
//! app stays the one place the calendar is changed. A change made by an assistant saves, syncs,
//! shows at once and is one undo step, like a change made by hand, with a toast saying so. When
//! Mono isn't running it is started in the background (`--background`: no window, no focus).
//!
//! - [`server`] — the MCP side: JSON-RPC 2.0, one message per line, both protocol eras (the
//!   per-request `_meta` of 2026-07-28, and the `initialize` handshake of 2025-11-25 and before).
//! - [`link`] — the `--mcp` process's end of the local connection; starts Mono when needed.
//! - [`bridge`] — the app's end: listens on 127.0.0.1, answers only with the token from the
//!   data folder, runs each call on the UI thread.
//! - [`tools`] — what the tools do (pure logic over `Data`, tested).
//! - [`connect`] — Round 44: Claude in the browser and on the phone, through Mono's connector
//!   (connect.monocalendar.app, see connect/): an outgoing WebSocket whose calls run here
//!   like the local ones.
//!
//! Why localhost TCP with a token, not a Unix socket: one code path on macOS and Windows (so
//! the Mac tests exercise the Windows path too), and no 104-byte limit on the socket's path (a
//! data folder deep in a long path would break it). The token is 32 random bytes in
//! [`TOKEN_FILE`] in the data folder (readable by the user alone: 0600 on a Mac; %APPDATA% is
//! the user's own on Windows), so only the same user's programs can talk to Mono, and the app
//! drops any connection that doesn't bring it. Nothing listens beyond this computer.
//!
//! Off by default: Settings → Data → AI assistants → "Allow AI assistants (MCP)". While it is
//! off every call is refused with a message that says where to turn it on, and Mono is never
//! started for an assistant. Docs: docs/MCP.md.

pub mod bridge;
pub mod connect;
pub mod link;
pub mod server;
pub mod tools;

/// The token file in the data folder: `{"port": …, "token": "…", "pid": …}`, written by the
/// app each time it starts.
pub const TOKEN_FILE: &str = "mcp.json";

/// What every call hears while Settings → Data → AI assistants is off.
pub const OFF: &str = "AI assistants are turned off in Mono. The user can allow them in Mono → Settings → Data → AI assistants → “Allow AI assistants (MCP)”, then ask again.";

/// Started as an MCP server (`Mono --mcp`)?
pub fn requested() -> bool {
    std::env::args().skip(1).any(|a| a == "--mcp")
}

/// Started in the background for an assistant (`--background`): the main window stays hidden
/// until the user opens it (Dock icon, menu bar, starting Mono again), and never takes the
/// focus.
pub fn background_start() -> bool {
    std::env::args().skip(1).any(|a| a == "--background")
}

/// Run as the MCP server until the client closes stdin; returns the exit code.
pub fn run() -> i32 {
    server::run()
}
