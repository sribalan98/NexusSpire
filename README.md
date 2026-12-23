# NexusSpire

> Universal **Rust MCP bridge + native `eframe`/`egui` dashboard** connecting **any MCP-compatible AI agent** (Antigravity, Claude Code, OpenAI Codex CLI, Cursor, Claude Desktop, or custom agents) to Chromium browsers (Microsoft Edge, Google Chrome, Brave) via a Manifest V3 extension.

---

## Architecture

```
Any MCP AI Agent (Antigravity / Claude Code / Codex / Cursor / Custom)
                        │
             (MCP stdio JSON-RPC 2.0)
                        ▼
             nexusspire-server.exe (Rust)
                        │
         ┌──────────────┴──────────────┐
         │                             │
  Direct WebSocket              Automatic Relay
 (when GUI closed)           (when GUI owns port)
         │                             │
         ▼                             ▼
ws://127.0.0.1:47891  ◄── NexusSpire Dashboard (egui)
(token-authenticated)
         │
         ▼
NexusSpire Bridge v0.2.0 (Chrome / Edge / Brave MV3)
```

- **Universal MCP Server** — speaks standard MCP JSON-RPC 2.0 (`2024-11-05`) over `stdio`. Works with **Antigravity, Claude Code, Codex CLI, Cursor, Claude Desktop, Cline, Windsurf, and custom MCP clients**.
- **One-Click Multi-AI Injection** — built right into the desktop dashboard UI, plus a **Copy Generic MCP JSON** button for any custom AI client.
- **Automatic Local Relay** — if the GUI dashboard already owns `127.0.0.1:47891`, any AI client's `--stdio` process automatically authenticates via `relay_auth` and forwards calls through the GUI with live `[relay]` logs.
- **Zero-Update Live Control** — once loaded in Edge/Chrome, all 18 tools run dynamically over WebSocket without reloading the extension.
- **OpenSpec-managed** — full proposal, delta specs, design, and task tracking live under `openspec/`.

---

## Universal AI Client Setup

Launch `nexusspire-server.exe` and click the toggle for any client you use — or configure manually:

| AI Client | Config Path | Format |
|---|---|---|
| **Antigravity Local** | `%USERPROFILE%\.gemini\antigravity\mcp_config.json` | JSON (`mcpServers`) |
| **Antigravity Global** | `%USERPROFILE%\.gemini\config\mcp_config.json` | JSON (`mcpServers`) |
| **Claude Code** | `%USERPROFILE%\.claude.json` | JSON (`mcpServers`) |
| **OpenAI Codex CLI** | `%USERPROFILE%\.codex\config.toml` | TOML (`[mcp_servers.nexusspire]`) |
| **Cursor** | `%USERPROFILE%\.cursor\mcp.json` | JSON (`mcpServers`) |
| **Claude Desktop** | `%APPDATA%\Claude\claude_desktop_config.json` | JSON (`mcpServers`) |

### Manual JSON Snippet (Claude Code / Cursor / Antigravity / Custom AI)
```json
{
  "mcpServers": {
    "nexusspire": {
      "command": "F:\\Development\\Active-Projects\\NexusSpire\\bridge-server\\target\\release\\nexusspire-server.exe",
      "args": ["--stdio"],
      "env": {
        "NEXUSSPIRE_PORT": "47891"
      }
    }
  }
}
```

### Manual TOML Snippet (OpenAI Codex CLI — `~/.codex/config.toml`)
```toml
[mcp_servers.nexusspire]
command = "F:\\Development\\Active-Projects\\NexusSpire\\bridge-server\\target\\release\\nexusspire-server.exe"
args = ["--stdio"]

[mcp_servers.nexusspire.env]
NEXUSSPIRE_PORT = "47891"
```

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

## Quick Start

### 1. Download or Build
Download `nexusspire-server.exe` and `NexusSpire-extension-v0.2.0.zip` from the latest **GitHub Release**, or build from source:

```powershell
cd bridge-server
# Using MSVC:
cargo build --release
# Or using LLVM-MinGW (gnullvm):
cargo +stable-x86_64-pc-windows-gnullvm build --release
```

### 2. Inject Into Your AI Client(s)
1. Launch `nexusspire-server.exe`.
2. Toggle **AG Local**, **AG Global**, **Claude Code**, **Codex**, **Cursor**, or **Claude Desk** (or click **Copy Generic MCP JSON**).
3. Click **Start Bridge** and **Copy Token**.

### 3. Load the Browser Extension
1. Open `edge://extensions` or `chrome://extensions`.
2. Enable **Developer mode** → **Load unpacked** → select `extension/`.
3. Click the **NexusSpire Bridge** popup, paste the token, keep port **`47891`**, and click **Save & Connect**.

---

## Security Notes
- WebSocket binds strictly to **`127.0.0.1`**.
- Both browser extension (`auth`) and local `--stdio` relay (`relay_auth`) must authenticate within 5 seconds using the auto-generated UUID token at `%USERPROFILE%\.nexusspire\token` (or `NEXUSSPIRE_TOKEN`).
- `stdout` carries pure JSON-RPC 2.0 frames in `--stdio` mode; diagnostics go strictly to `stderr`.
- Personal bookmark backups (`backups/`) and token files are excluded via `.gitignore`.
