//! `unpack --mcp-desk`: a tiny MCP server with one tool, `approve`, that Claude Code calls
//! (through `--permission-prompt-tool`) before it uses a tool that is not allowed yet.

use super::permission::{approve, POLL, WAIT};
use crate::mcp::{negotiate_version, rpc_error, rpc_result, serve_lines, tool_text};
use crate::{db, headless};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::time::Duration;

pub struct DeskMcp {
    conn: Connection,
    desk_id: Option<String>,
    poll: Duration,
    wait: Duration,
}

fn tool_definition() -> Value {
    json!({
        "name": "approve",
        "title": "Ask the owner",
        "description": "Asks the owner whether a tool may be used. Answers allow or deny.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "tool_name": {"type": "string", "description": "The tool that wants to run."},
                "input": {"type": "object", "description": "What it wants to run with."}
            },
            "required": ["tool_name", "input"]
        }
    })
}

impl DeskMcp {
    pub fn new(conn: Connection, desk_id: Option<String>, poll: Duration, wait: Duration) -> DeskMcp {
        DeskMcp { conn, desk_id, poll, wait }
    }

    /// Handles one message. Notifications and stray replies get no answer.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let (method, id) = (msg.get("method").and_then(Value::as_str)?, msg.get("id").cloned()?);
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        Some(match method {
            "initialize" => rpc_result(
                id,
                json!({"protocolVersion": negotiate_version(&params), "capabilities": {"tools": {"listChanged": false}}, "serverInfo": {"name": "unpack-desk", "version": env!("CARGO_PKG_VERSION")}}),
            ),
            "ping" => rpc_result(id, json!({})),
            "tools/list" => rpc_result(id, json!({"tools": [tool_definition()]})),
            "tools/call" if params["name"] == "approve" => {
                let args = &params["arguments"];
                let Some(tool) = args["tool_name"].as_str() else {
                    return Some(rpc_result(id, tool_text(&json!("Give tool_name."), true)));
                };
                let input = if args["input"].is_null() { json!({}) } else { args["input"].clone() };
                let answer = approve(&self.conn, self.desk_id.as_deref(), tool, &input, self.poll, self.wait);
                rpc_result(id, tool_text(&Value::String(answer.to_string()), false))
            }
            "tools/call" => rpc_error(id, -32602, &format!("Unknown tool: {}", params["name"].as_str().unwrap_or_default())),
            other => rpc_error(id, -32601, &format!("Method not found: {other}")),
        })
    }
}

/// Serves on stdin/stdout until Claude Code hangs up.
pub fn serve_stdio() -> i32 {
    let dir = headless::data_dir();
    let conn = match db::open(&dir.join("tasks.db")) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Database error: {e}");
            return 1;
        }
    };
    let desk = std::env::var("UNPACK_DESK").ok().filter(|v| !v.trim().is_empty());
    let server = DeskMcp::new(conn, desk, POLL, WAIT);
    match serve_lines(std::io::stdin().lock(), std::io::stdout().lock(), |m| server.handle(m)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("MCP transport error: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::desk::permission::{allow_add, unannounced};

    fn server(allow: &[&str]) -> DeskMcp {
        let conn = open_memory().unwrap();
        for t in allow {
            allow_add(&conn, t).unwrap();
        }
        DeskMcp::new(conn, Some("d1".into()), Duration::from_millis(5), Duration::from_millis(40))
    }

    fn call(s: &DeskMcp, msg: Value) -> Value {
        s.handle(&msg).expect("a reply")
    }

    #[test]
    fn it_introduces_itself_and_lists_one_tool() {
        let s = server(&[]);
        let init = call(&s, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["id"], 1);
        let list = call(&s, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "approve");
        assert_eq!(tools[0]["inputSchema"]["required"], json!(["tool_name", "input"]));
        assert_eq!(call(&s, json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}))["result"], json!({}));
        assert!(s.handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        assert_eq!(call(&s, json!({"jsonrpc": "2.0", "id": 4, "method": "nope"}))["error"]["code"], -32601);
    }

    #[test]
    fn an_allowed_tool_is_approved_as_text_json() {
        let s = server(&["WebFetch"]);
        let r = call(&s, json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "approve", "arguments": {"tool_name": "WebFetch", "input": {"url": "https://example.org"}}}}));
        assert_eq!(r["result"]["isError"], false);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), json!({"behavior": "allow", "updatedInput": {"url": "https://example.org"}}));
    }

    #[test]
    fn a_tool_that_is_not_allowed_is_asked_about_and_times_out_as_no() {
        let s = server(&[]);
        let r = call(&s, json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "approve", "arguments": {"tool_name": "Edit", "input": {}}}}));
        let answer: Value = serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(answer["behavior"], "deny");
        let asked: i64 = s.conn.query_row("SELECT count(*) FROM desk_permissions WHERE desk_id = 'd1' AND tool = 'Edit'", [], |r| r.get(0)).unwrap();
        assert_eq!(asked, 1);
        assert!(unannounced(&s.conn).unwrap().is_empty(), "the answered request is not pending any more");
    }

    #[test]
    fn bad_calls_are_errors_not_crashes() {
        let s = server(&[]);
        let no_name = call(&s, json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "approve", "arguments": {}}}));
        assert_eq!(no_name["result"]["isError"], true);
        let other = call(&s, json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "other"}}));
        assert_eq!(other["error"]["code"], -32602);
    }

    #[test]
    fn it_serves_lines() {
        let s = server(&["Read"]);
        let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\nnot json\n";
        let mut out = Vec::new();
        serve_lines(std::io::Cursor::new(input), &mut out, |m| s.handle(m)).unwrap();
        let lines: Vec<&str> = std::str::from_utf8(&out).unwrap().lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("-32700"));
    }
}
