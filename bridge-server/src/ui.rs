// language: Rust, file: bridge-server/src/ui.rs, target: Windows/Linux/macOS
// Native egui/eframe dashboard for NexusSpire with universal multi-AI MCP injection
// (Antigravity, Claude Code, OpenAI Codex, Cursor, Claude Desktop, and custom MCP clients).

use crate::bridge::{
    load_or_create_token, regenerate_token, run_ws_server, BridgeState, SharedStatus, DEFAULT_PORT,
};
use eframe::egui;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tokio::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiTarget {
    AntigravityLocal,
    AntigravityGlobal,
    ClaudeCode,
    Codex,
    Cursor,
    ClaudeDesktop,
}

impl AiTarget {
    const ALL: [AiTarget; 6] = [
        AiTarget::AntigravityLocal,
        AiTarget::AntigravityGlobal,
        AiTarget::ClaudeCode,
        AiTarget::Codex,
        AiTarget::Cursor,
        AiTarget::ClaudeDesktop,
    ];

    fn label(self) -> &'static str {
        match self {
            AiTarget::AntigravityLocal => "Antigravity Local",
            AiTarget::AntigravityGlobal => "Antigravity Global",
            AiTarget::ClaudeCode => "Claude Code",
            AiTarget::Codex => "Codex CLI",
            AiTarget::Cursor => "Cursor",
            AiTarget::ClaudeDesktop => "Claude Desktop",
        }
    }

    fn short_label(self) -> &'static str {
        match self {
            AiTarget::AntigravityLocal => "AG Local",
            AiTarget::AntigravityGlobal => "AG Global",
            AiTarget::ClaudeCode => "Claude Code",
            AiTarget::Codex => "Codex",
            AiTarget::Cursor => "Cursor",
            AiTarget::ClaudeDesktop => "Claude Desk",
        }
    }

    fn is_toml(self) -> bool {
        matches!(self, AiTarget::Codex)
    }

    fn config_path(self) -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        let base = PathBuf::from(home);
        Some(match self {
            AiTarget::AntigravityLocal => base.join(".gemini").join("antigravity").join("mcp_config.json"),
            AiTarget::AntigravityGlobal => base.join(".gemini").join("config").join("mcp_config.json"),
            AiTarget::ClaudeCode => base.join(".claude.json"),
            AiTarget::Codex => base.join(".codex").join("config.toml"),
            AiTarget::Cursor => base.join(".cursor").join("mcp.json"),
            AiTarget::ClaudeDesktop => {
                if let Some(appdata) = std::env::var_os("APPDATA") {
                    PathBuf::from(appdata).join("Claude").join("claude_desktop_config.json")
                } else {
                    base.join("Library").join("Application Support").join("Claude").join("claude_desktop_config.json")
                }
            }
        })
    }
}

fn current_exe_str() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "nexusspire-server.exe".into())
}

fn is_target_injected(target: AiTarget) -> bool {
    let Some(path) = target.config_path() else {
        return false;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    if target.is_toml() {
        return raw.lines().any(|l| l.trim() == "[mcp_servers.nexusspire]");
    }
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    val.get("mcpServers")
        .and_then(|s| s.get("nexusspire"))
        .is_some()
}

fn remove_codex_section(raw: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "[mcp_servers.nexusspire]" || trimmed == "[mcp_servers.nexusspire.env]" {
            skipping = true;
            continue;
        }
        if skipping && trimmed.starts_with('[') && trimmed.ends_with(']') {
            skipping = false;
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut joined = out.join("\n");
    while joined.ends_with("\n\n\n") {
        joined.pop();
    }
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn set_codex_injection(path: &PathBuf, inject: bool, port: u16) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    let raw = if path.exists() {
        fs::read_to_string(path).map_err(|e| format!("Failed to read config.toml: {e}"))?
    } else {
        String::new()
    };

    let mut cleaned = remove_codex_section(&raw);
    if inject {
        let exe = current_exe_str().replace('\\', "\\\\");
        if !cleaned.is_empty() && !cleaned.ends_with('\n') {
            cleaned.push('\n');
        }
        cleaned.push_str(&format!(
            "\n[mcp_servers.nexusspire]\ncommand = \"{exe}\"\nargs = [\"--stdio\"]\n\n[mcp_servers.nexusspire.env]\nNEXUSSPIRE_PORT = \"{port}\"\n"
        ));
    }
    fs::write(path, cleaned).map_err(|e| format!("Failed to write config.toml: {e}"))?;
    Ok(())
}

fn set_target_injection(target: AiTarget, inject: bool, port: u16) -> Result<PathBuf, String> {
    let path = target.config_path().ok_or("Could not resolve home directory")?;
    if target.is_toml() {
        set_codex_injection(&path, inject, port)?;
        return Ok(path);
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }

    let mut root: Value = if path.exists() {
        let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read config: {e}"))?;
        if raw.trim().is_empty() {
            json!({ "mcpServers": {} })
        } else {
            serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))?
        }
    } else {
        json!({ "mcpServers": {} })
    };

    let obj = root
        .as_object_mut()
        .ok_or("Config root must be a JSON object")?;
    if !obj.contains_key("mcpServers") {
        obj.insert("mcpServers".to_string(), json!({}));
    }
    let servers = obj
        .get_mut("mcpServers")
        .and_then(|v| v.as_object_mut())
        .ok_or("mcpServers must be a JSON object")?;

    if inject {
        servers.insert(
            "nexusspire".to_string(),
            json!({
                "command": current_exe_str(),
                "args": ["--stdio"],
                "env": {
                    "NEXUSSPIRE_PORT": port.to_string()
                }
            }),
        );
    } else {
        servers.remove("nexusspire");
    }

    let formatted =
        serde_json::to_string_pretty(&root).map_err(|e| format!("Failed to serialize: {e}"))?;
    fs::write(&path, formatted).map_err(|e| format!("Failed to write config: {e}"))?;
    Ok(path)
}

fn generic_mcp_snippet(port: u16) -> String {
    serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "nexusspire": {
                "command": current_exe_str(),
                "args": ["--stdio"],
                "env": {
                    "NEXUSSPIRE_PORT": port.to_string()
                }
            }
        }
    }))
    .unwrap_or_default()
}

fn extension_dir_guess() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(candidate) = exe
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .map(|p| p.join("extension"))
        {
            if candidate.is_dir() {
                return candidate;
            }
        }
        if let Some(same_dir) = exe.parent().map(|p| p.join("extension")) {
            if same_dir.is_dir() {
                return same_dir;
            }
        }
    }
    PathBuf::from(r"F:\Development\Active-Projects\NexusSpire\extension")
}

pub struct NexusSpireApp {
    port_input: String,
    port: u16,
    token: String,
    token_source: String,
    show_token: bool,
    status: Arc<SharedStatus>,
    stop_flag: Option<Arc<AtomicBool>>,
    injected: [bool; 6],
    status_note: String,
}

impl NexusSpireApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let status = Arc::new(SharedStatus::new());
        let (token, src) = match load_or_create_token() {
            Ok((t, p)) => (t, p.display().to_string()),
            Err(e) => {
                status.log(format!("[error] Failed to load/create token: {e}"));
                (String::new(), "<error>".to_string())
            }
        };
        let injected = AiTarget::ALL.map(is_target_injected);
        status.log(
            "[init] NexusSpire v0.2.0 ready. Attach to Antigravity, Claude Code, Codex, Cursor, Claude Desktop, or copy generic MCP JSON.",
        );
        Self {
            port_input: DEFAULT_PORT.to_string(),
            port: DEFAULT_PORT,
            token,
            token_source: src,
            show_token: false,
            status,
            stop_flag: None,
            injected,
            status_note: String::new(),
        }
    }

    fn start_bridge(&mut self) {
        if self.status.ws_listening.load(Ordering::SeqCst) {
            return;
        }
        let parsed: u16 = match self.port_input.trim().parse() {
            Ok(p) if p > 0 => p,
            _ => {
                self.status_note = "Invalid port number.".into();
                self.status.log("[error] Invalid WebSocket port number.");
                return;
            }
        };
        self.port = parsed;
        let stop_flag = Arc::new(AtomicBool::new(false));
        self.stop_flag = Some(Arc::clone(&stop_flag));

        let status = Arc::clone(&self.status);
        let token = self.token.clone();
        let port = self.port;

        thread::spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    status.log(format!("[error] Tokio runtime failed: {e}"));
                    return;
                }
            };
            rt.block_on(async move {
                let state = Arc::new(Mutex::new(BridgeState::new(token, port, status.clone())));
                if let Err(e) = run_ws_server(state, port, stop_flag).await {
                    status.log(format!("[error] Bridge stopped: {e}"));
                }
            });
        });
        self.status_note = format!("Bridge starting on 127.0.0.1:{parsed}...");
    }

    fn stop_bridge(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
            self.status_note = "Stopping bridge...".into();
        }
    }

    fn toggle_target(&mut self, idx: usize) {
        let target = AiTarget::ALL[idx];
        let inject = !self.injected[idx];
        let label = target.label();
        match set_target_injection(target, inject, self.port) {
            Ok(path) => {
                self.injected[idx] = inject;
                if inject {
                    self.status_note = format!("{label} injected!");
                    self.status
                        .log(format!("[mcp] Injected 'nexusspire' ({label}) into {}", path.display()));
                } else {
                    self.status_note = format!("{label} removed.");
                    self.status
                        .log(format!("[mcp] Removed 'nexusspire' ({label}) from {}", path.display()));
                }
            }
            Err(e) => {
                self.status_note = format!("{label} update failed.");
                self.status.log(format!("[error] {label} update failed: {e}"));
            }
        }
    }

    fn open_extension_folder(&mut self) {
        let dir = extension_dir_guess();
        let res = if cfg!(target_os = "windows") {
            Command::new("explorer").arg(&dir).spawn()
        } else if cfg!(target_os = "macos") {
            Command::new("open").arg(&dir).spawn()
        } else {
            Command::new("xdg-open").arg(&dir).spawn()
        };
        match res {
            Ok(_) => self
                .status
                .log(format!("[ui] Opened extension folder: {}", dir.display())),
            Err(e) => self
                .status
                .log(format!("[error] Could not open {}: {e}", dir.display())),
        }
    }
}

impl eframe::App for NexusSpireApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        let ws_up = self.status.ws_listening.load(Ordering::SeqCst);
        let ext_up = self.status.extension_connected.load(Ordering::SeqCst);

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("NexusSpire v0.2.0");
                ui.separator();

                let (ws_label, ws_color) = if ws_up {
                    (
                        format!("WS: 127.0.0.1:{}", self.port),
                        egui::Color32::from_rgb(70, 210, 120),
                    )
                } else {
                    ("WS: STOPPED".into(), egui::Color32::from_rgb(220, 90, 90))
                };
                ui.colored_label(ws_color, egui::RichText::new(ws_label).strong());

                ui.separator();
                let (ext_label, ext_color) = if ext_up {
                    ("Browser: CONNECTED", egui::Color32::from_rgb(70, 210, 120))
                } else {
                    ("Browser: OFFLINE", egui::Color32::from_rgb(160, 170, 185))
                };
                ui.colored_label(ext_color, egui::RichText::new(ext_label).strong());
            });
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.group(|ui| {
                ui.label(egui::RichText::new("Bridge Control").strong());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Port:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.port_input)
                            .desired_width(72.0)
                            .interactive(!ws_up),
                    );
                    if ws_up {
                        if ui.button("Stop Bridge").clicked() {
                            self.stop_bridge();
                        }
                    } else if ui.button("Start Bridge").clicked() {
                        self.start_bridge();
                    }
                    ui.separator();
                    if ui.button("Open Extension Folder").clicked() {
                        self.open_extension_folder();
                    }
                    if ui.button("Copy Generic MCP JSON").clicked() {
                        ctx.copy_text(generic_mcp_snippet(self.port));
                        self.status_note = "Generic MCP JSON copied!".into();
                        self.status.log("[ui] Copied generic MCP JSON snippet for custom AI clients.");
                    }
                });
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.label(egui::RichText::new("Universal AI Client MCP Injection").strong());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (idx, target) in AiTarget::ALL.iter().enumerate() {
                        let active = self.injected[idx];
                        let text = if active {
                            format!("✓ {} (ON)", target.short_label())
                        } else {
                            format!("+ {}", target.short_label())
                        };
                        let btn = egui::Button::new(text).fill(if active {
                            egui::Color32::from_rgb(28, 92, 54)
                        } else {
                            ui.visuals().widgets.inactive.bg_fill
                        });
                        if ui.add(btn).clicked() {
                            self.toggle_target(idx);
                        }
                    }
                });
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.label(egui::RichText::new("Extension Auth Token").strong());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let display = if self.show_token {
                        self.token.clone()
                    } else {
                        "•".repeat(self.token.len().min(32))
                    };
                    ui.monospace(display);

                    if ui
                        .button(if self.show_token { "Hide" } else { "Reveal" })
                        .clicked()
                    {
                        self.show_token = !self.show_token;
                    }
                    if ui.button("Copy Token").clicked() {
                        ctx.copy_text(self.token.clone());
                        self.status_note = "Token copied to clipboard.".into();
                        self.status.log("[ui] Auth token copied to clipboard.");
                    }
                    if ui.button("Regenerate").clicked() {
                        match regenerate_token() {
                            Ok((next, path)) => {
                                self.token = next;
                                self.token_source = path.display().to_string();
                                self.status_note = "Token regenerated (restart bridge to apply).".into();
                                self.status.log(format!(
                                    "[auth] Regenerated token at {}. Restart bridge & update extension popup.",
                                    path.display()
                                ));
                            }
                            Err(e) => {
                                self.status.log(format!("[error] Token regenerate failed: {e}"));
                            }
                        }
                    }
                });
                ui.weak(format!("Source: {}", self.token_source));
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Live Activity Log").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Clear").clicked() {
                            if let Ok(mut logs) = self.status.logs.lock() {
                                logs.clear();
                            }
                        }
                        if !self.status_note.is_empty() {
                            ui.weak(&self.status_note);
                        }
                    });
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt("nexusspire_log_scroll")
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if let Ok(logs) = self.status.logs.lock() {
                            for line in logs.iter() {
                                ui.monospace(line);
                            }
                        }
                    });
            });
        });
    }
}

pub fn run_gui() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([880.0, 560.0])
            .with_min_inner_size([680.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "NexusSpire",
        options,
        Box::new(|cc| Ok(Box::new(NexusSpireApp::new(cc)))),
    )
    .map_err(|e| format!("GUI error: {e}"))
}
