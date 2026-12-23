## ADDED Requirements

### Requirement: Dual-Mode Binary Launch
The `nexusspire-server` binary SHALL launch a native desktop dashboard UI (`eframe`/`egui`) by default when started without `--stdio`, and SHALL run headless MCP JSON-RPC 2.0 over `stdio` when invoked with `--stdio`.

#### Scenario: Double-click desktop launch
- **WHEN** the user launches `nexusspire-server.exe` without `--stdio`
- **THEN** the native NexusSpire dashboard window opens showing live bridge status, auth token controls, Antigravity MCP injection toggles, and a live activity log.

#### Scenario: Antigravity stdio launch
- **WHEN** Antigravity launches `nexusspire-server.exe --stdio`
- **THEN** the process runs headlessly with no GUI window and speaks pure MCP JSON-RPC 2.0 on `stdout`.

### Requirement: One-Click Antigravity MCP Injection
The dashboard UI SHALL provide independent **Local** (`~/.gemini/antigravity/mcp_config.json`) and **Global** (`~/.gemini/config/mcp_config.json`) inject/remove buttons that register or unregister the `nexusspire` server entry pointing to the current executable with `["--stdio"]`.

#### Scenario: Inject Global MCP entry
- **WHEN** the user clicks **Inject Global**
- **THEN** the server writes `"nexusspire": { "command": "<exe>", "args": ["--stdio"], "env": { "NEXUSSPIRE_PORT": "<port>" } }` into `~/.gemini/config/mcp_config.json` and updates the badge to `Global: INJECTED`.

### Requirement: Token & Extension Status Visibility
The dashboard UI SHALL display whether the local WebSocket bridge is listening, whether the Chromium extension is connected, and provide a masked/revealable view plus copy button for the auth token (`~/.nexusspire/token`).

#### Scenario: User copies token for extension popup
- **WHEN** the user clicks **Copy Token**
- **THEN** the active auth token is copied to the system clipboard and logged in the activity panel.
