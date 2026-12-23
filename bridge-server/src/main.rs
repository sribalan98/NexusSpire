#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// language: Rust, file: bridge-server/src/main.rs, target: Windows/Linux/macOS
// Dual-mode entry point for NexusSpire:
//   - Default: launches native egui dashboard UI (matching graphify-mcp)
//   - --stdio: runs headless MCP JSON-RPC 2.0 server for Antigravity Desktop

mod bridge;
mod ui;

use std::env;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--stdio") {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("nexusspire-server runtime error: {e}");
                process::exit(1);
            }
        };
        if let Err(e) = rt.block_on(bridge::run_stdio_server()) {
            eprintln!("nexusspire-server error: {e}");
            process::exit(1);
        }
        return;
    }

    if let Err(e) = ui::run_gui() {
        eprintln!("nexusspire-server UI error: {e}");
        process::exit(1);
    }
}
