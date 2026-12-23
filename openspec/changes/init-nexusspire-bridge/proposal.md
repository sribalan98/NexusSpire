# Proposal: Initialize NexusSpire Browser-to-Desktop Bridge

## Why
Antigravity Desktop cannot directly inspect or organize a user's live Chromium browser state (tabs, tab groups, bookmarks, downloads, extensions, and permitted privacy flags) or pair those actions with local desktop file organization. Building a local Rust MCP server paired with a Manifest V3 extension creates a lightweight, cross-browser bridge that works across Microsoft Edge, Google Chrome, and Brave without cloud relays or runtime dependencies.

## What Changes
- Establish a **dual-mode Rust MCP bridge & dashboard** (`bridge-server/`):
  - Default launch opens a native `eframe`/`egui` dark dashboard UI (matching `graphify-mcp`) with Start/Stop bridge controls, live extension connection indicator, auth token copy/reveal, live activity log, and one-click **Inject Local** / **Inject Global** toggles for Antigravity (`mcp_config.json`).
  - `--stdio` launch runs headlessly for Antigravity Desktop over `stdio` (JSON-RPC 2.0) and exposes a token-authenticated WebSocket server on `ws://127.0.0.1:47891`.
- Establish a **Chromium Manifest V3 extension** (`extension/`) providing a background service worker client, keepalive/reconnect alarms, and a popup UI for port/token configuration.
- Expose initial browser and desktop MCP tools:
  - `bridge_status`, `list_tabs`, `list_bookmarks`, `organize_tabs_by_domain`, `list_downloads`, `list_extensions`, `get_privacy_status`, and `organize_local_files` (with `dry_run: true` default).
- Document architecture, Chromium MV3 limitations, build instructions (`gnullvm` and MSVC), and Antigravity MCP registration in `README.md`.

## Impact
- **New capabilities:**
  - `mcp-bridge` — local MCP stdio server + localhost WebSocket relay with token authentication.
  - `desktop-ui` — native `eframe`/`egui` dashboard matching `graphify-mcp` with one-click Antigravity MCP injection.
  - `browser-extension` — MV3 service worker and popup UI supporting Edge, Chrome, and Brave.
  - `local-file-organizer` — safe, dry-run-first file categorization for Downloads and local directories.
- **Non-goals (explicit Chromium boundaries):**
  - Modifying arbitrary `chrome://settings` or `edge://settings` preferences outside `chrome.privacy` / `chrome.contentSettings`.
  - Unrestricted filesystem access from inside the browser extension.
  - Native Messaging host registration (deferred until needed as an optional Phase 2 transport).
