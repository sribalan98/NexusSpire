## ADDED Requirements

### Requirement: Manifest V3 Cross-Browser Compatibility
The extension SHALL use Manifest V3 and standard `chrome.*` APIs so it loads unpacked without modification in Microsoft Edge, Google Chrome, and Brave.

#### Scenario: Unpacked installation
- **WHEN** a user loads `extension/` in Developer Mode on Edge or Chrome
- **THEN** the extension installs with zero missing icon errors and registers its service worker and popup UI.

### Requirement: Keepalive and Reconnection
The service worker SHALL maintain a `chrome.alarms` keepalive timer that sends `{"type":"ping"}` while connected and attempts to reconnect when disconnected.

#### Scenario: Service worker wakes after idle period
- **WHEN** the `nexusspire-keepalive` alarm fires and the socket is closed
- **THEN** the service worker re-reads saved `port` and `token` settings and initiates a new WebSocket connection.

### Requirement: Browser Organization Actions
The extension SHALL handle `list_tabs`, `list_bookmarks`, `organize_tabs_by_domain`, `list_downloads`, `list_extensions`, and `get_privacy_status` actions and return structured JSON responses (`{id, ok, data | error}`).

#### Scenario: Group tabs by domain
- **WHEN** the server sends `organize_tabs_by_domain` with `min_tabs: 2`
- **THEN** unpinned `http`/`https` tabs in the current window sharing a domain are grouped into labeled Chromium Tab Groups.

### Requirement: Popup Configuration UI
The extension popup SHALL display live connection status and let the user configure and persist the local port and auth token via `chrome.storage.local`.

#### Scenario: Save credentials and reconnect
- **WHEN** the user enters a port and token and clicks **Save & Connect**
- **THEN** the popup persists the values, triggers reconnection, and refreshes the status indicator.
