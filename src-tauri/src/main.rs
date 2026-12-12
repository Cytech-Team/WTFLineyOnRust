//! Rust shell for the exact Liney React UI.
//!
//! The webview loads the existing Liney production bundle. A small JS bridge
//! maps `window.lineyDesktop` to Tauri commands so the UI source stays
//! unchanged while the engine is replaced by Rust (line-rs) incrementally.

use serde_json::{json, Value};
use tauri::Emitter;

#[tauri::command]
fn engine_start(app: tauri::AppHandle) -> Result<Value, String> {
    // The Electron engine announces readiness; the UI uses this to show the
    // protocol version before authentication.
    let _ = app.emit(
        "liney:engine:event",
        json!({ "type": "engine.ready", "linejsVersion": "line-rs 0.1.0", "system": "Tauri" }),
    );
    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn engine_stop() -> Result<(), String> {
    Ok(())
}

#[tauri::command]
fn engine_request(method: String, _params: Option<Value>, _timeout: Option<u64>) -> Result<Value, String> {
    match method.as_str() {
        "ping" => Ok(json!({ "pong": true })),
        "system.info" => Ok(json!({ "name": liney_core::APP_NAME, "appId": liney_core::APP_ID, "system": "Tauri" })),
        "auth.reconnect" => Ok(json!({ "authenticated": false, "hasCredential": false })),
        "chats.list" | "friends.list" | "openchat.list" | "chat.bots" | "chat.official_accounts"
        | "call.history" | "history.clear" => Ok(json!([])),
        "chat.local_flags" => Ok(json!({ "hidden": [], "muted": [] })),
        "sync.status" => Ok(json!({ "phase": "idle", "visible": false })),
        "call.status" => Ok(json!({
            "enabled": false,
            "audio": false,
            "reason": "calls are not implemented in the Rust port yet"
        })),
        "call.devices" => Ok(json!({ "inputs": [], "outputs": [], "cameras": [] })),
        "profile.get" => Ok(json!({})),
        other => Err(format!("not implemented in the Rust scaffold: {other}")),
    }
}

#[tauri::command]
fn desktop_command(command: String, _args: Option<Value>) -> Result<Value, String> {
    match command.as_str() {
        "updater_state" | "check_for_updates" => Ok(json!({
            "status": "unconfigured",
            "channel": "stable",
            "version": env!("CARGO_PKG_VERSION"),
            "packageKind": "appimage",
            "error": "Updates are not wired in the Rust port yet"
        })),
        "set_close_to_tray" => Ok(json!({ "enabled": false })),
        "set_autostart" => Ok(json!({ "enabled": false })),
        _ => Ok(json!({})),
    }
}

#[tauri::command]
fn set_window_title(window: tauri::Window, title: String) {
    let _ = window.set_title(&title);
}

#[tauri::command]
fn report_error(message: String, stack: String) {
    use std::io::Write;
    let line = format!("{message}\n{stack}\n---\n");
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/wtf-liney-js-errors.log")
        .and_then(|mut file| file.write_all(line.as_bytes()));
    tracing::error!(target: "wtf_liney::webview", %message, %stack);
}

#[tauri::command]
fn open_dialog(_options: Option<Value>) -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
fn window_command(_cmd: String, _label: String, _options: Option<Value>) -> Result<bool, String> {
    Ok(false)
}

#[tauri::command]
fn desktop_emit(_label: String, _name: String, _payload: Option<Value>) -> Result<bool, String> {
    Ok(true)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wtf_liney=debug".into()),
        )
        .init();

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            engine_start,
            engine_stop,
            engine_request,
            desktop_command,
            open_dialog,
            window_command,
            desktop_emit,
            report_error,
            set_window_title
        ])
        .run(tauri::generate_context!())
        .expect("error while running WTF Liney");
}
