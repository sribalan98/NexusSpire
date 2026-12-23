// language: Rust, file: bridge-server/src/bridge.rs, target: Windows/Linux/macOS
// Core MCP (stdio JSON-RPC 2.0) <-> WebSocket (127.0.0.1) bridge for NexusSpire.

use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::tungstenite::protocol::Message;
use uuid::Uuid;

pub const DEFAULT_PORT: u16 = 47891;
const REQUEST_TIMEOUT_SECS: u64 = 15;

#[derive(Debug, Serialize, Deserialize)]
struct BridgeRequest {
    id: String,
    action: String,
    params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BridgeResponse {
    id: String,
    ok: bool,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    error: Option<String>,
}

pub struct SharedStatus {
    pub ws_listening: AtomicBool,
    pub extension_connected: AtomicBool,
    pub logs: StdMutex<Vec<String>>,
}

impl SharedStatus {
    pub fn new() -> Self {
        Self {
            ws_listening: AtomicBool::new(false),
            extension_connected: AtomicBool::new(false),
            logs: StdMutex::new(Vec::new()),
        }
    }

    pub fn log(&self, msg: impl Into<String>) {
        let line = msg.into();
        eprintln!("{line}");
        if let Ok(mut guard) = self.logs.lock() {
            guard.push(line);
            if guard.len() > 500 {
                let drain = guard.len() - 500;
                guard.drain(0..drain);
            }
        }
    }
}

pub struct BridgeState {
    pub tx: Option<mpsc::UnboundedSender<String>>,
    pub pending: HashMap<String, oneshot::Sender<BridgeResponse>>,
    pub token: String,
    pub port: u16,
    pub status: Arc<SharedStatus>,
}

impl BridgeState {
    pub fn new(token: String, port: u16, status: Arc<SharedStatus>) -> Self {
        Self {
            tx: None,
            pending: HashMap::new(),
            token,
            port,
            status,
        }
    }

    pub async fn call_extension(
        state: &Arc<Mutex<Self>>,
        action: &str,
        params: Value,
    ) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        let (resp_tx, resp_rx) = oneshot::channel();

        let payload = serde_json::to_string(&BridgeRequest {
            id: id.clone(),
            action: action.to_string(),
            params,
        })?;

        {
            let mut guard = state.lock().await;
            let tx = guard.tx.clone().ok_or_else(|| {
                anyhow!(
                    "Browser extension is not connected to ws://127.0.0.1:{}",
                    guard.port
                )
            })?;
            guard.pending.insert(id.clone(), resp_tx);
            if tx.send(payload).is_err() {
                guard.pending.remove(&id);
                guard.tx = None;
                guard
                    .status
                    .extension_connected
                    .store(false, Ordering::SeqCst);
                return Err(anyhow!("Failed to send message to browser extension"));
            }
        }

        let resp = tokio::time::timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS), resp_rx)
            .await
            .map_err(|_| anyhow!("Timed out waiting for browser extension response"))?
            .map_err(|_| anyhow!("Browser extension disconnected before responding"))?;

        if resp.ok {
            Ok(resp.data)
        } else {
            Err(anyhow!(
                "{}",
                resp.error
                    .unwrap_or_else(|| "Extension returned an error".into())
            ))
        }
    }
}

pub fn token_file_path() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".nexusspire").join("token")
}

pub fn load_or_create_token() -> Result<(String, PathBuf)> {
    if let Ok(env_token) = std::env::var("NEXUSSPIRE_TOKEN") {
        let trimmed = env_token.trim().to_string();
        if !trimmed.is_empty() {
            return Ok((trimmed, PathBuf::from("<env:NEXUSSPIRE_TOKEN>")));
        }
    }

    let path = token_file_path();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim().to_string();
        if !trimmed.is_empty() {
            return Ok((trimmed, path));
        }
    }

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let generated = Uuid::new_v4().to_string();
    std::fs::write(&path, &generated)?;
    Ok((generated, path))
}

pub fn regenerate_token() -> Result<(String, PathBuf)> {
    let path = token_file_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let generated = Uuid::new_v4().to_string();
    std::fs::write(&path, &generated)?;
    Ok((generated, path))
}

pub async fn run_ws_server(
    state: Arc<Mutex<BridgeState>>,
    port: u16,
    stop_flag: Arc<AtomicBool>,
) -> Result<()> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("Failed to bind WebSocket server on {addr}"))?;

    let status = { state.lock().await.status.clone() };
    status.ws_listening.store(true, Ordering::SeqCst);
    status.log(format!("[ws] Listening on ws://{addr}"));

    loop {
        if stop_flag.load(Ordering::SeqCst) {
            break;
        }
        let accept_res = tokio::time::timeout(Duration::from_millis(250), listener.accept()).await;
        match accept_res {
            Ok(Ok((stream, peer))) => {
                let state_clone = Arc::clone(&state);
                let status_clone = Arc::clone(&status);
                tokio::spawn(async move {
                    if let Err(err) = handle_ws_connection(state_clone, stream, peer).await {
                        status_clone.log(format!("[ws] Connection closed ({peer}): {err}"));
                    }
                });
            }
            Ok(Err(err)) => {
                status.log(format!("[ws] Accept error: {err}"));
            }
            Err(_) => {
                // Periodic wakeup to check stop_flag
            }
        }
    }

    status.ws_listening.store(false, Ordering::SeqCst);
    status.extension_connected.store(false, Ordering::SeqCst);
    status.log("[ws] Bridge listener stopped.");
    Ok(())
}

async fn handle_ws_connection(
    state: Arc<Mutex<BridgeState>>,
    stream: TcpStream,
    peer: SocketAddr,
) -> Result<()> {
    let ws_stream = tokio_tungstenite::accept_async(stream).await?;
    let (mut ws_write, mut ws_read) = ws_stream.split();

    let (expected_token, status) = {
        let guard = state.lock().await;
        (guard.token.clone(), guard.status.clone())
    };

    let auth_msg = tokio::time::timeout(Duration::from_secs(5), ws_read.next())
        .await
        .map_err(|_| anyhow!("Auth handshake timed out"))?
        .ok_or_else(|| anyhow!("Closed before auth"))??;

    let auth_text = match auth_msg {
        Message::Text(t) => t.to_string(),
        _ => return Err(anyhow!("Expected text auth frame")),
    };
    let auth_json: Value = serde_json::from_str(&auth_text)?;
    let provided = auth_json.get("token").and_then(Value::as_str).unwrap_or("");
    if provided != expected_token {
        let _ = ws_write
            .send(Message::Text(
                json!({"type":"auth_error","error":"Invalid token"})
                    .to_string()
                    .into(),
            ))
            .await;
        return Err(anyhow!("Rejected unauthorized connection from {peer}"));
    }

    let auth_type = auth_json.get("type").and_then(Value::as_str).unwrap_or("auth");
    if auth_type == "relay_auth" {
        let _ = ws_write
            .send(Message::Text(json!({"type":"auth_ok"}).to_string().into()))
            .await;
        status.log(format!("[relay] MCP relay client authenticated from {peer}"));

        while let Some(frame) = ws_read.next().await {
            let Ok(Message::Text(text)) = frame else {
                continue;
            };
            let req: BridgeRequest = match serde_json::from_str(&text) {
                Ok(r) => r,
                Err(_) => continue,
            };

            let resp = if req.action == "bridge_status" {
                let guard = state.lock().await;
                BridgeResponse {
                    id: req.id,
                    ok: true,
                    data: json!({
                        "connected": guard.tx.is_some(),
                        "ws_url": format!("ws://127.0.0.1:{}", guard.port),
                        "mode": "relay"
                    }),
                    error: None,
                }
            } else {
                status.log(format!("[relay] Forwarding action: {}", req.action));
                match BridgeState::call_extension(&state, &req.action, req.params).await {
                    Ok(data) => BridgeResponse {
                        id: req.id,
                        ok: true,
                        data,
                        error: None,
                    },
                    Err(err) => BridgeResponse {
                        id: req.id,
                        ok: false,
                        data: Value::Null,
                        error: Some(err.to_string()),
                    },
                }
            };

            let out = serde_json::to_string(&resp)?;
            if ws_write.send(Message::Text(out.into())).await.is_err() {
                break;
            }
        }

        status.log(format!("[relay] MCP relay client disconnected ({peer})"));
        return Ok(());
    }

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    {
        let mut guard = state.lock().await;
        guard.tx = Some(tx);
    }
    status.extension_connected.store(true, Ordering::SeqCst);
    let _ = ws_write
        .send(Message::Text(json!({"type":"auth_ok"}).to_string().into()))
        .await;
    status.log(format!("[ext] Browser extension authenticated from {peer}"));

    let writer_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_write.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(frame) = ws_read.next().await {
        match frame {
            Ok(Message::Text(text)) => {
                let raw = text.to_string();
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    if val.get("type").and_then(Value::as_str) == Some("ping") {
                        continue;
                    }
                }
                if let Ok(resp) = serde_json::from_str::<BridgeResponse>(&raw) {
                    let mut guard = state.lock().await;
                    if let Some(waiter) = guard.pending.remove(&resp.id) {
                        let _ = waiter.send(resp);
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
            Ok(_) => {}
            Err(err) => {
                status.log(format!("[ws] Read error: {err}"));
                break;
            }
        }
    }

    writer_task.abort();
    {
        let mut guard = state.lock().await;
        guard.tx = None;
        guard.pending.clear();
    }
    status.extension_connected.store(false, Ordering::SeqCst);
    status.log(format!("[ext] Browser extension disconnected ({peer})"));
    Ok(())
}

fn category_for_extension(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "csv" | "xls" | "xlsx" | "ppt" | "pptx" => {
            "Documents"
        }
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" => "Videos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "Audio",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" => "Archives",
        "exe" | "msi" | "msix" | "dmg" | "deb" | "rpm" => "Installers",
        "rs" | "js" | "ts" | "py" | "json" | "toml" | "yaml" | "yml" | "html" | "css" | "sql" => {
            "Code"
        }
        _ => "Other",
    }
}

pub fn organize_local_files(dir_path: &str, dry_run: bool) -> Result<Value> {
    let root = Path::new(dir_path);
    if !root.is_dir() {
        return Err(anyhow!("Directory does not exist: {dir_path}"));
    }

    let mut actions = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let category = category_for_extension(ext);
        let dest_dir = root.join(category);
        let dest_path = dest_dir.join(&file_name);

        if !dry_run {
            std::fs::create_dir_all(&dest_dir)?;
            if !dest_path.exists() {
                std::fs::rename(&path, &dest_path)?;
            }
        }

        actions.push(json!({
            "file": file_name,
            "category": category,
            "destination": dest_path.to_string_lossy(),
            "moved": !dry_run && dest_path.exists()
        }));
    }

    Ok(json!({
        "directory": dir_path,
        "dry_run": dry_run,
        "count": actions.len(),
        "items": actions
    }))
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "bridge_status",
            "description": "Check whether the NexusSpire browser extension is connected and show the local WebSocket port.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_tabs",
            "description": "List all open tabs across browser windows.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "open_tab",
            "description": "Open a new browser tab at the specified URL.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "active": { "type": "boolean" }
                },
                "required": ["url"]
            }
        },
        {
            "name": "close_tabs",
            "description": "Close one or more browser tabs by ID.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabIds": { "type": "array", "items": { "type": "integer" } }
                },
                "required": ["tabIds"]
            }
        },
        {
            "name": "group_tabs",
            "description": "Create or update custom browser tab groups with title, color, collapsed state, and tabIds.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "groups": { "type": "array" }
                },
                "required": ["groups"]
            }
        },
        {
            "name": "ungroup_tabs",
            "description": "Remove one or more tabs from their tab groups.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tabIds": { "type": "array", "items": { "type": "integer" } }
                },
                "required": ["tabIds"]
            }
        },
        {
            "name": "organize_tabs_by_domain",
            "description": "Group open tabs in the current window by domain using Chromium Tab Groups.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "min_tabs": { "type": "integer", "description": "Minimum tabs from a domain to form a group (default: 2)." }
                }
            }
        },
        {
            "name": "list_bookmarks",
            "description": "Fetch the browser bookmark tree.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "bookmark_ops",
            "description": "Execute a batch of bookmark operations (create_folder, create, move, update, remove, remove_tree).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ops": { "type": "array", "description": "Ordered list of bookmark operations." }
                },
                "required": ["ops"]
            }
        },
        {
            "name": "list_downloads",
            "description": "List recent browser downloads with file paths and state.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Maximum download items to return (default: 30)." }
                }
            }
        },
        {
            "name": "search_history",
            "description": "Search browser history by query string.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            }
        },
        {
            "name": "list_extensions",
            "description": "List installed browser extensions and their enabled state.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "set_extension_enabled",
            "description": "Enable or disable an installed browser extension by ID.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "enabled": { "type": "boolean" }
                },
                "required": ["id", "enabled"]
            }
        },
        {
            "name": "get_privacy_status",
            "description": "Read readable chrome.privacy settings flags exposed to extensions.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "set_privacy_setting",
            "description": "Set an allowed chrome.privacy flag (e.g. autofillEnabled, thirdPartyCookiesAllowed, safeBrowsingEnabled).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "value": { "type": "boolean" }
                },
                "required": ["key", "value"]
            }
        },
        {
            "name": "get_content_setting",
            "description": "Read a site content setting (cookies, javascript, notifications, popups, camera, microphone, images, location).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": { "type": "string" },
                    "url": { "type": "string" }
                },
                "required": ["type"]
            }
        },
        {
            "name": "set_content_setting",
            "description": "Set a per-site content setting rule (allow, block, ask, session_only).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": { "type": "string" },
                    "pattern": { "type": "string" },
                    "setting": { "type": "string" }
                },
                "required": ["type", "pattern", "setting"]
            }
        },
        {
            "name": "organize_local_files",
            "description": "Sort files in a local folder (e.g. Downloads) into category subfolders. Defaults to dry_run=true for safety.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "directory": { "type": "string", "description": "Absolute path to the folder to organize." },
                    "dry_run": { "type": "boolean", "description": "If true, preview moves without modifying files (default: true)." }
                },
                "required": ["directory"]
            }
        }
    ])
}

async fn relay_via_owner(port: u16, token: &str, action: &str, params: Value) -> Result<Value> {
    let url = format!("ws://127.0.0.1:{port}");
    let (ws_stream, _) = tokio_tungstenite::connect_async(&url)
        .await
        .with_context(|| format!("Could not connect to NexusSpire bridge at {url}"))?;
    let (mut ws_write, mut ws_read) = ws_stream.split();

    ws_write
        .send(Message::Text(
            json!({"type":"relay_auth","token":token}).to_string().into(),
        ))
        .await?;

    let auth_resp = tokio::time::timeout(Duration::from_secs(5), ws_read.next())
        .await
        .map_err(|_| anyhow!("Relay auth timed out"))?
        .ok_or_else(|| anyhow!("Relay closed during auth"))??;
    let auth_json: Value = match auth_resp {
        Message::Text(t) => serde_json::from_str(&t)?,
        _ => return Err(anyhow!("Unexpected relay auth response")),
    };
    if auth_json.get("type").and_then(Value::as_str) != Some("auth_ok") {
        let msg = auth_json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Relay authentication rejected");
        return Err(anyhow!("{msg}"));
    }

    let req = BridgeRequest {
        id: Uuid::new_v4().to_string(),
        action: action.to_string(),
        params,
    };
    ws_write
        .send(Message::Text(serde_json::to_string(&req)?.into()))
        .await?;

    let resp_msg = tokio::time::timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS), ws_read.next())
        .await
        .map_err(|_| anyhow!("Timed out waiting for relay response"))?
        .ok_or_else(|| anyhow!("Relay disconnected before responding"))??;
    let resp: BridgeResponse = match resp_msg {
        Message::Text(t) => serde_json::from_str(&t)?,
        _ => return Err(anyhow!("Unexpected relay response frame")),
    };
    let _ = ws_write.send(Message::Close(None)).await;

    if resp.ok {
        Ok(resp.data)
    } else {
        Err(anyhow!(
            "{}",
            resp.error
                .unwrap_or_else(|| "Relay returned an error".into())
        ))
    }
}

async fn handle_tool_call(state: &Arc<Mutex<BridgeState>>, name: &str, args: Value) -> Result<Value> {
    let (is_direct, is_listening, port, token) = {
        let guard = state.lock().await;
        (
            guard.tx.is_some(),
            guard.status.ws_listening.load(Ordering::SeqCst),
            guard.port,
            guard.token.clone(),
        )
    };

    match name {
        "bridge_status" => {
            if is_direct {
                Ok(json!({
                    "connected": true,
                    "ws_url": format!("ws://127.0.0.1:{port}"),
                    "mode": "direct"
                }))
            } else if !is_listening {
                match relay_via_owner(port, &token, "bridge_status", json!({})).await {
                    Ok(v) => Ok(v),
                    Err(_) => Ok(json!({
                        "connected": false,
                        "ws_url": format!("ws://127.0.0.1:{port}"),
                        "mode": "relay_unavailable"
                    })),
                }
            } else {
                Ok(json!({
                    "connected": false,
                    "ws_url": format!("ws://127.0.0.1:{port}"),
                    "mode": "direct"
                }))
            }
        }
        "list_tabs"
        | "open_tab"
        | "close_tabs"
        | "group_tabs"
        | "ungroup_tabs"
        | "organize_tabs_by_domain"
        | "list_bookmarks"
        | "bookmark_ops"
        | "list_downloads"
        | "search_history"
        | "list_extensions"
        | "set_extension_enabled"
        | "get_privacy_status"
        | "set_privacy_setting"
        | "get_content_setting"
        | "set_content_setting" => {
            if is_direct || is_listening {
                BridgeState::call_extension(state, name, args).await
            } else {
                relay_via_owner(port, &token, name, args).await
            }
        }
        "organize_local_files" => {
            let dir = args
                .get("directory")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("Missing required parameter: directory"))?;
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(true);
            organize_local_files(dir, dry_run)
        }
        other => Err(anyhow!("Unknown tool: {other}")),
    }
}

async fn send_jsonrpc(stdout: &mut tokio::io::Stdout, payload: Value) -> Result<()> {
    let mut line = serde_json::to_string(&payload)?;
    line.push('\n');
    stdout.write_all(line.as_bytes()).await?;
    stdout.flush().await?;
    Ok(())
}

pub async fn run_stdio_server() -> Result<()> {
    let port: u16 = std::env::var("NEXUSSPIRE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_PORT);

    let (token, token_source) = load_or_create_token()?;
    let status = Arc::new(SharedStatus::new());
    status.log(format!(
        "[nexusspire] Auth token loaded from: {}",
        token_source.display()
    ));

    let state = Arc::new(Mutex::new(BridgeState::new(token, port, status.clone())));
    let ws_state = Arc::clone(&state);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let ws_stop = Arc::clone(&stop_flag);
    tokio::spawn(async move {
        if let Err(err) = run_ws_server(ws_state, port, ws_stop).await {
            status.log(format!("[nexusspire] WebSocket server error: {err}"));
        }
    });

    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("[nexusspire] Invalid JSON-RPC input: {err}");
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "initialize" => {
                if let Some(id) = id {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": "2024-11-05",
                            "capabilities": { "tools": {} },
                            "serverInfo": {
                                "name": "nexusspire-server",
                                "version": env!("CARGO_PKG_VERSION")
                            }
                        }
                    });
                    send_jsonrpc(&mut stdout, resp).await?;
                }
            }
            "notifications/initialized" => {}
            "tools/list" => {
                if let Some(id) = id {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "tools": tool_definitions() }
                    });
                    send_jsonrpc(&mut stdout, resp).await?;
                }
            }
            "tools/call" => {
                if let Some(id) = id {
                    let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                    let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                    let result = handle_tool_call(&state, tool_name, tool_args).await;
                    let resp = match result {
                        Ok(data) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&data).unwrap_or_default()
                                }],
                                "isError": false
                            }
                        }),
                        Err(err) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{
                                    "type": "text",
                                    "text": format!("Error: {err}")
                                }],
                                "isError": true
                            }
                        }),
                    };
                    send_jsonrpc(&mut stdout, resp).await?;
                }
            }
            "ping" => {
                if let Some(id) = id {
                    send_jsonrpc(&mut stdout, json!({"jsonrpc": "2.0", "id": id, "result": {}}))
                        .await?;
                }
            }
            _ => {
                if let Some(id) = id {
                    send_jsonrpc(
                        &mut stdout,
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32601, "message": format!("Method not found: {method}") }
                        }),
                    )
                    .await?;
                }
            }
        }
    }

    stop_flag.store(true, Ordering::SeqCst);
    Ok(())
}
