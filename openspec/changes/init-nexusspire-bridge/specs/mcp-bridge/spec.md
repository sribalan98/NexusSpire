## ADDED Requirements

### Requirement: MCP Stdio Protocol Compliance
The Rust server (`nexusspire-server`) SHALL implement MCP JSON-RPC 2.0 over `stdio`, handling `initialize`, `notifications/initialized`, `tools/list`, `tools/call`, and `ping`, and SHALL write all diagnostic logs exclusively to `stderr`.

#### Scenario: Antigravity initializes server
- **WHEN** an MCP client sends an `initialize` request over `stdin`
- **THEN** the server responds on `stdout` with protocol version `2024-11-05`, `tools` capability, and `nexusspire-server` metadata without emitting non-JSON text to `stdout`.

### Requirement: Loopback-Only Token-Authenticated WebSocket Bridge
The server SHALL bind its WebSocket listener strictly to `127.0.0.1` (default port `47891`, configurable via `NEXUSSPIRE_PORT`) and SHALL reject any connection that fails to send a valid auth token within 5 seconds.

#### Scenario: Valid extension handshake
- **WHEN** the extension connects and sends `{"type":"auth","token":"<matching-token>"}`
- **THEN** the server responds with `{"type":"auth_ok"}` and registers the connection for relayed tool requests.

#### Scenario: Invalid token rejected
- **WHEN** a client sends an incorrect or missing token
- **THEN** the server responds with `{"type":"auth_error"}` and closes the socket.

### Requirement: Tool Relay with Timeout Protection
The server SHALL correlate each relayed browser action by UUID and return an MCP error result if the extension is disconnected or does not reply within 15 seconds.

#### Scenario: Extension offline during tool call
- **WHEN** a client calls `list_tabs` while no extension is connected
- **THEN** the server returns `isError: true` with a clear disconnected message instead of hanging.
