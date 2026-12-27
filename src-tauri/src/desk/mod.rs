//! The front desk inside the app: one long-lived `claude` process per chat.

pub mod commands;
pub mod events;
pub mod host;
pub mod launch;
pub mod listen;
pub mod mcp_desk;
pub mod permission;
pub mod poll;
pub mod schedules;
pub mod store;
pub mod terminal;

use serde_json::{json, Value};
use store::DeskEvent;
use tauri::{AppHandle, Emitter};

/// Sends an event to the screen.
pub fn emit_event(app: &AppHandle, ev: &DeskEvent) {
    let _ = app.emit("desk-event", store::for_screen(ev).as_ref());
}

/// Sends a `status` event (never stored).
pub fn emit_status(app: &AppHandle, desk_id: &str, state: &str, message: Option<&str>) {
    let mut body: Value = json!({"state": state});
    if let Some(m) = message {
        body["message"] = json!(m);
    }
    emit_event(app, &DeskEvent { desk_id: desk_id.to_string(), seq: 0, kind: "status".to_string(), body, created_at: crate::models::now_iso() });
}
