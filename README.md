# NexusSpire

> Dual-mode **Rust MCP bridge + native `eframe`/`egui` dashboard** connecting **Antigravity Desktop** to Chromium browsers (Microsoft Edge, Google Chrome, Brave) via a Manifest V3 extension.

---

## Architecture

```
Antigravity Desktop ──(MCP stdio JSON-RPC 2.0)──► nexusspire-server.exe (Rust)
                                                        │
                                          ┌─────────────┴─────────────┐
                                          │                           │
                                 Direct WebSocket              Automatic Relay
                                (when GUI closed)           (when GUI owns port)
                                          │                           │
                                          ▼                           ▼
                                 ws://127.0.0.1:47891  ◄── NexusSpire Dashboard (egui)
                                 (token-authenticated)
                                          │
                                          ▼
                              NexusSpire Bridge v0.2.0
                               (Chrome / Edge MV3)
```

- **Single binary (`nexusspire-server.exe`)** — runs either as a **native desktop dashboard** (default) or **headless MCP `stdio` server** (`--stdio`).
- **Automatic Local Relay** — if the GUI dashboard is already listening on `127.0.0.1:47891`, Antigravity's `--stdio` process automatically authenticates with `relay_auth` and forwards every tool call through the GUI (with live `[relay]` logs in the dashboard).
- **Zero-update Live Control** — once loaded in Edge/Chrome, all 18 tools run dynamically over WebSocket without reloading the extension.
- **OpenSpec-managed** — full proposal, delta specs, design, and task tracking live under `openspec/`.

---

## Tools Included (18 Total)

| Category | Tools |
|---|---|
| **System & Status** | `bridge_status`, `organize_local_files` *(dry-run default)* |
| **Tabs & Groups** | `list_tabs`, `open_tab`, `close_tabs`, `group_tabs` *(custom title, color, collapsed)*, `ungroup_tabs`, `organize_tabs_by_domain` |
| **Bookmarks** | `list_bookmarks`, `bookmark_ops` *(create folder, create, move, update, remove, remove_tree)* |
| **Downloads & History** | `list_downloads`, `search_history` |
| **Extensions** | `list_extensions`, `set_extension_enabled` |
| **Privacy & Permissions** | `get_privacy_status`, `set_privacy_setting`, `get_content_setting`, `set_content_setting` |

*(Chromium strictly blocks internal `chrome://settings` and `edge://settings` pages; only the documented `chrome.privacy` and `chrome.contentSettings` APIs are writable from extensions.)*

---

## Dashboard Features

- Live status badges: **`WS: LISTENING/STOPPED`**, **`Browser: CONNECTED/OFFLINE`**, **`Local: INJECTED/OFF`**, **`Global: INJECTED/OFF`**
- **Start / Stop Bridge** + configurable loopback port (default `47891`)
- One-click **Inject Local MCP** (`~/.gemini/antigravity/mcp_config.json`) & **Inject Global MCP** (`~/.gemini/config/mcp_config.json`)
- Auth token **Reveal / Copy Token / Regenerate** (`%USERPROFILE%\.nexusspire\token`)
- **Open Extension Folder** button & **Live Activity Log**

---

## Quick Start

### 1. Download or Build
Download `nexusspire-server.exe` from the latest **GitHub Release**, or build from source:

```powershell
cd bridge-server
# Using MSVC:
cargo build --release
# Or using LLVM-MinGW (gnullvm):
cargo +stable-x86_64-pc-windows-gnullvm build --release
```

### 2. Attach to Antigravity
1. Launch `nexusspire-server.exe`.
2. Click **Inject Global MCP** (or **Inject Local MCP**).
3. Click **Start Bridge** and **Copy Token**.

### 3. Load the Browser Extension
1. Open `edge://extensions` or `chrome://extensions`.
2. Enable **Developer mode** → **Load unpacked** → select `extension/`.
3. Click the **NexusSpire Bridge** popup, paste the token, keep port **`47891`**, and click **Save & Connect**.

### 4. Refresh Antigravity MCP
Refresh/reload **`nexusspire`** in Antigravity's MCP settings so all 18 tools load cleanly.

---

## Security Notes
- WebSocket binds strictly to **`127.0.0.1`**.
- Every connection (both browser extension and local `--stdio` relay) must pass a token handshake within 5 seconds using the auto-generated UUID token at `%USERPROFILE%\.nexusspire\token` (or `NEXUSSPIRE_TOKEN`).
- `stdout` carries pure JSON-RPC 2.0 frames in `--stdio` mode; diagnostics go strictly to `stderr`.
- Personal bookmark backups (`backups/`) and token files are excluded via `.gitignore`.
