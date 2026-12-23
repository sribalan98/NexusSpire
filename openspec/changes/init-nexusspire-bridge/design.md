# Design: NexusSpire Architecture

## Context
NexusSpire bridges **Antigravity Desktop** (MCP client) and any Chromium browser (Edge, Chrome, Brave) using a single Rust binary (`nexusspire-server`) and a lightweight Manifest V3 extension.

## Key Decisions
1. **Localhost WebSocket over Native Messaging (Phase 1)**
   - Avoids per-browser Windows Registry manifest registration (`Google\Chrome` vs `Microsoft\Edge`).
   - One unpacked extension works identically across Chromium browsers.
   - Native Messaging can be added later as an optional transport sharing the same JSON action protocol.
2. **Custom minimal JSON-RPC 2.0 loop over `stdio` in Rust**
   - Keeps compile time fast and avoids SDK churn while strictly separating `stdout` (protocol) from `stderr` (logs).
3. **Token auto-provisioning**
   - On first run, `nexusspire-server` creates a random UUIDv4 token in `%USERPROFILE%\.nexusspire\token` (overridable via `NEXUSSPIRE_TOKEN`).
   - Prevents unauthorized localhost web pages or processes from invoking browser actions.
4. **Split responsibilities**
   - Browser extension manages browser-sandboxed APIs (`tabs`, `tabGroups`, `bookmarks`, `downloads`, `management`, `privacy`).
   - Rust desktop server handles filesystem operations (`organize_local_files`) safely with `dry_run: true` by default.
5. **Windows toolchain note**
   - On this machine, `stable-x86_64-pc-windows-gnullvm` (with LLVM-MinGW) is available without installing Visual Studio Build Tools. Both `gnullvm` and `msvc` targets are supported.

## Future Evolution (Phase 2)
- Bookmark deduplication and rule-based folder sorting tools.
- Optional `chrome.contentSettings` read/write tools.
- Optional `notify` file-watcher mode for automatic download triage.
- Optional `chrome.scripting` / DOM tools gated behind explicit opt-in permissions.
