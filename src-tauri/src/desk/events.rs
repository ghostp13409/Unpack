//! Turns one line of `claude --output-format stream-json` into the events the screen understands.
//! Pure: no process, no database. An unknown or odd line gives no events, never an error.

use serde_json::{json, Value};

/// Tool output longer than this is cut before it is stored or shown.
const TOOL_TEXT_MAX: usize = 20_000;

/// One event for the screen. `stored` events also go into `desk_events`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mapped {
    pub kind: &'static str,
    pub body: Value,
    pub stored: bool,
}

fn mapped(kind: &'static str, body: Value, stored: bool) -> Mapped {
    Mapped { kind, body, stored }
}

/// True for the line Claude Code prints once a run is up; from then on its conversation exists and can be resumed.
pub fn is_init(line: &str) -> bool {
    serde_json::from_str::<Value>(line.trim()).is_ok_and(|v| v["type"] == "system" && v["subtype"] == "init")
}

/// The events one output line stands for (usually none or one).
pub fn parse_line(line: &str) -> Vec<Mapped> {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return Vec::new() };
    // What a helper does inside the turn is not part of the conversation.
    if !v["parent_tool_use_id"].is_null() {
        return Vec::new();
    }
    match v["type"].as_str() {
        Some("stream_event") => delta(&v["event"]).into_iter().collect(),
        Some("assistant") => assistant(&v["message"]["content"]).into_iter().collect(),
        Some("user") => tool_results(&v["message"]["content"]),
        Some("result") => vec![result(&v)],
        _ => Vec::new(),
    }
}

fn delta(event: &Value) -> Option<Mapped> {
    if event["type"] != "content_block_delta" || event["delta"]["type"] != "text_delta" {
        return None;
    }
    Some(mapped("delta", json!({"text": event["delta"]["text"].as_str()?}), false))
}

fn assistant(content: &Value) -> Option<Mapped> {
    let blocks: Vec<Value> = content
        .as_array()?
        .iter()
        .filter_map(|b| match b["type"].as_str()? {
            "text" => Some(b["text"].as_str().filter(|t| !t.is_empty())?).map(|t| json!({"type": "text", "text": t})),
            "tool_use" => Some(json!({"type": "tool_use", "id": b["id"], "name": b["name"], "input": b["input"]})),
            _ => None,
        })
        .collect();
    (!blocks.is_empty()).then(|| mapped("assistant", json!({"content": blocks}), true))
}

fn tool_results(content: &Value) -> Vec<Mapped> {
    let Some(blocks) = content.as_array() else { return Vec::new() };
    blocks
        .iter()
        .filter(|b| b["type"] == "tool_result")
        .map(|b| {
            let text = match &b["content"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<String>(),
                _ => String::new(),
            };
            let text: String = text.chars().take(TOOL_TEXT_MAX).collect();
            mapped("tool_result", json!({"tool_use_id": b["tool_use_id"], "text": text, "is_error": b["is_error"].as_bool().unwrap_or(false)}), true)
        })
        .collect()
}

fn result(v: &Value) -> Mapped {
    // After an interrupt Claude Code ends the turn as an error with an `aborted_*` reason; for the owner that is just "stopped".
    let stopped = v["terminal_reason"].as_str().is_some_and(|r| r.starts_with("aborted"));
    let mut body = json!({"is_error": !stopped && v["is_error"].as_bool().unwrap_or(false), "duration_ms": v["duration_ms"].as_i64().unwrap_or(0)});
    if stopped {
        body["text"] = json!("Stopped.");
    } else if let Some(text) = v["result"].as_str().filter(|t| !t.is_empty()) {
        body["text"] = json!(text);
    }
    mapped("result", body, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_first_line_of_a_run_is_recognised() {
        assert!(is_init(r#"{"type":"system","subtype":"init","session_id":"s1","tools":[]}"#));
        assert!(!is_init(r#"{"type":"system","subtype":"hook_started","hook_id":"h"}"#));
        assert!(!is_init("not json"));
    }

    fn one(line: &str) -> Mapped {
        let mut all = parse_line(line);
        assert_eq!(all.len(), 1, "{line}");
        all.remove(0)
    }

    const DELTA: &str = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"rea"}},"session_id":"s1","parent_tool_use_id":null,"uuid":"u1"}"#;

    #[test]
    fn a_text_chunk_becomes_a_delta_that_is_not_stored() {
        let m = one(DELTA);
        assert_eq!((m.kind, m.stored), ("delta", false));
        assert_eq!(m.body, json!({"text": "rea"}));
    }

    #[test]
    fn other_stream_events_say_nothing() {
        for line in [
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m1","role":"assistant","content":[]}},"session_id":"s1","parent_tool_use_id":null}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}},"session_id":"s1"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"","estimated_tokens":50}},"session_id":"s1"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"abc"}},"session_id":"s1"}"#,
            r#"{"type":"stream_event","event":{"type":"message_stop"},"session_id":"s1"}"#,
        ] {
            assert!(parse_line(line).is_empty(), "{line}");
        }
    }

    #[test]
    fn a_finished_message_keeps_text_and_tool_calls_only() {
        let thinking = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"thinking","thinking":"","signature":"abc"}]},"parent_tool_use_id":null,"session_id":"s1"}"#;
        assert!(parse_line(thinking).is_empty(), "thinking is never shown");

        let text = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"ready"}],"usage":{"output_tokens":4}},"parent_tool_use_id":null,"session_id":"s1"}"#;
        let m = one(text);
        assert_eq!((m.kind, m.stored), ("assistant", true));
        assert_eq!(m.body, json!({"content": [{"type": "text", "text": "ready"}]}));

        let tool = r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"text","text":""},{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"unpack status"},"caller":{"type":"direct"}}]},"parent_tool_use_id":null,"session_id":"s1"}"#;
        assert_eq!(one(tool).body, json!({"content": [{"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": "unpack status"}}]}), "an empty text block is dropped, the extra fields too");
    }

    #[test]
    fn tool_results_pair_with_their_call_by_id() {
        let plain = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"Atlas\n  fix-it  [running]"}]},"parent_tool_use_id":null,"session_id":"s1"}"#;
        let m = one(plain);
        assert_eq!((m.kind, m.stored), ("tool_result", true));
        assert_eq!(m.body, json!({"tool_use_id": "toolu_1", "text": "Atlas\n  fix-it  [running]", "is_error": false}));

        let blocks = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_2","type":"tool_result","is_error":true,"content":[{"type":"text","text":"No task "},{"type":"text","text":"matches."}]}]},"parent_tool_use_id":null}"#;
        assert_eq!(one(blocks).body, json!({"tool_use_id": "toolu_2", "text": "No task matches.", "is_error": true}));

        let two = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"a","type":"tool_result","content":"x"},{"tool_use_id":"b","type":"tool_result","content":"y"}]}}"#;
        assert_eq!(parse_line(two).len(), 2);
    }

    #[test]
    fn long_tool_text_is_cut_at_20000_characters() {
        let long = "é".repeat(25_000);
        let line = json!({"type": "user", "message": {"role": "user", "content": [{"tool_use_id": "t", "type": "tool_result", "content": long}]}}).to_string();
        let text = one(&line).body["text"].as_str().unwrap().to_string();
        assert_eq!(text.chars().count(), 20_000);
    }

    #[test]
    fn an_owner_echo_without_tool_results_says_nothing() {
        assert!(parse_line(r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#).is_empty());
        assert!(parse_line(r#"{"type":"user","message":{"role":"user","content":"hello"}}"#).is_empty());
    }

    #[test]
    fn the_end_of_a_turn() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"ready","duration_ms":1162,"num_turns":1,"session_id":"s1"}"#;
        let m = one(ok);
        assert_eq!((m.kind, m.stored), ("result", true));
        assert_eq!(m.body, json!({"is_error": false, "text": "ready", "duration_ms": 1162}));

        let failed = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"duration_ms":40,"session_id":"s1"}"#;
        assert_eq!(one(failed).body, json!({"is_error": true, "duration_ms": 40}), "text is left out when there is none");
    }

    #[test]
    fn a_turn_the_owner_stopped_is_not_an_error() {
        // What Claude Code sends after an interrupt request.
        let stopped = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming","result":null,"duration_ms":18836,"session_id":"s1"}"#;
        assert_eq!(one(stopped).body, json!({"is_error": false, "text": "Stopped.", "duration_ms": 18836}));
        let tools = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","duration_ms":5}"#;
        assert_eq!(one(tools).body["text"], "Stopped.");
        let real_failure = r#"{"type":"result","subtype":"error_max_turns","is_error":true,"terminal_reason":"max_turns","duration_ms":9}"#;
        assert_eq!(one(real_failure).body["is_error"], true);
    }

    #[test]
    fn work_done_by_a_helper_inside_the_turn_is_not_shown() {
        let helper = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"inner"}]},"parent_tool_use_id":"toolu_9"}"#;
        assert!(parse_line(helper).is_empty());
        let inner_delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"x"}},"parent_tool_use_id":"toolu_9"}"#;
        assert!(parse_line(inner_delta).is_empty());
    }

    #[test]
    fn anything_else_is_skipped() {
        for line in [
            "",
            "   ",
            "not json at all",
            "[1,2]",
            r#"{"type":"system","subtype":"init","session_id":"s1","tools":[]}"#,
            r#"{"type":"system","subtype":"hook_started","hook_id":"h"}"#,
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}"#,
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"r1"}}"#,
            r#"{"type":"something_new","x":1}"#,
            r#"{"no_type":true}"#,
        ] {
            assert!(parse_line(line).is_empty(), "{line:?}");
        }
    }
}
