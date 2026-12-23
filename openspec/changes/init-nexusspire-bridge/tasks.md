# Tasks: Initialize NexusSpire Bridge

## 1. Project & OpenSpec Setup
- [x] 1.1 Create `F:\Development\Active-Projects\NexusSpire` project structure (`bridge-server/`, `extension/`, `README.md`).
- [x] 1.2 Initialize OpenSpec (`openspec/config.yaml`) and create change `init-nexusspire-bridge`.
- [x] 1.3 Author proposal, capability specs (`mcp-bridge`, `desktop-ui`, `browser-extension`, `local-file-organizer`), design, and tasks.

## 2. Rust Bridge Server (`bridge-server/`)
- [x] 2.1 Implement MCP `stdio` JSON-RPC 2.0 server (`initialize`, `tools/list`, `tools/call`, `ping`).
- [x] 2.2 Implement loopback-only (`127.0.0.1`) WebSocket server with token authentication handshake.
- [x] 2.3 Implement UUID request correlation with timeout handling and `organize_local_files` (dry-run default).
- [x] 2.4 Verify initial bridge compilation with `cargo +stable-x86_64-pc-windows-gnullvm check`.
- [x] 2.5 Add native `eframe`/`egui` dashboard UI (`src/ui.rs`), modularize `src/bridge.rs`, wire `--stdio` vs GUI mode in `src/main.rs`, and add one-click Local/Global Antigravity MCP injection.

## 3. Chromium MV3 Extension (`extension/`)
- [x] 3.1 Create `manifest.json` (MV3, Edge/Chrome compatible, zero missing icon references).
- [x] 3.2 Implement `service-worker.js` WebSocket client, `chrome.alarms` keepalive, and all 6 browser actions.
- [x] 3.3 Implement `popup.html` and `popup.js` for status display, port/token config, and reconnect trigger.

## 4. Verification & Integration
- [x] 4.1 Validate OpenSpec artifacts with `openspec validate --all`.
- [ ] 4.2 Load `extension/` unpacked in Edge or Chrome and connect using `%USERPROFILE%\.nexusspire\token`.
- [ ] 4.3 Register `nexusspire-server.exe` in Antigravity MCP config and test `bridge_status`, `list_tabs`, and `organize_local_files`.
