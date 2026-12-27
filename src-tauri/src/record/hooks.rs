//! What runs when a task session starts and stops, and digging in old sessions.

use super::brief::build_brief_for;
use super::session::NUDGE;
use super::store::{self, TaskRecord};
use crate::models::now_iso;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const TOOL_USE: &str = "\"type\":\"tool_use\"";
/// A turn with this many tool calls and nothing written to the record is asked to save first.
const TOOL_USES_BEFORE_CHECKPOINT: usize = 5;
const CHECKPOINT: &str = "Save a checkpoint first: `unpack stand` and `unpack note` (2-5 lines). Do not keep anything running in the background to wait for the owner; you are told when something arrives.";
/// Sent back once when a turn ends asking the owner in the terminal, where nobody reads it.
pub const ASKED_IN_TERMINAL: &str = "The owner does not see this terminal. Need an answer or a go-ahead? `unpack ask`. Finished? `unpack report`. Otherwise `unpack stand`.";
const SNIPPET_SIDE: usize = 150;
/// Only the end of a transcript is read to find what the turn said last.
const TAIL_BYTES: u64 = 64 * 1024;
const ASKING_WORDS: [&str; 6] = ["go ahead", "confirm", "approve", "shall i", "should i", "let me know"];

/// What 0.6.0 said when a busy turn had saved nothing; a session it opened is still asked in those words.
const CHECKPOINT_V1: &str = "Save a checkpoint first: `unpack stand` and `unpack note` (2-5 lines). Make sure `unpack wait` is running in the background.";

/// Start of a task session (also after a clear or a compaction): hands over the brief.
pub fn session_start(conn: &Connection, task_env: Option<&str>, stdin_json: &str) -> Result<String, String> {
    session_start_for(conn, task_env, stdin_json, false)
}

/// As `session_start`; `legacy` (a session opened by 0.6.0) gets the brief with the rules it was started with.
pub fn session_start_for(conn: &Connection, task_env: Option<&str>, stdin_json: &str, legacy: bool) -> Result<String, String> {
    let Some(reference) = task_env else { return Ok(String::new()) };
    let task = store::resolve_task(conn, reference)?;
    let input: Value = serde_json::from_str(stdin_json).unwrap_or(Value::Null);
    if let Some(session) = store::live_session(conn, &task.task.id)? {
        if let Some(claude_id) = input["session_id"].as_str() {
            store::set_session(conn, &session.id, "claude_session_id", Some(claude_id))?;
        }
        store::set_session(conn, &session.id, "last_active_at", Some(&now_iso()))?;
    }
    let brief = build_brief_for(conn, &task, legacy)?;
    // Every ask and answer is in the brief, so the waiter does not repeat them.
    store::take_undelivered(conn, store::Side::Task, std::slice::from_ref(&task.task.id))?;
    Ok(brief)
}

/// Tool calls in the transcript after `offset`, and the offset to continue from.
fn tool_uses_since(path: &str, offset: i64) -> (usize, i64) {
    let Ok(bytes) = std::fs::read(path) else { return (0, offset) };
    let from = usize::try_from(offset).ok().filter(|o| *o <= bytes.len()).unwrap_or(0);
    let count = String::from_utf8_lossy(&bytes[from..]).matches(TOOL_USE).count();
    (count, bytes.len() as i64)
}

/// End of a turn. `Some(json)` sends the session back to save a checkpoint.
pub fn stop(conn: &Connection, task_env: Option<&str>, stdin_json: &str) -> Result<Option<String>, String> {
    stop_for(conn, task_env, stdin_json, false)
}

/// As `stop`; `legacy` (a session opened by 0.6.0) is checked as 0.6.0 did: its old checkpoint words, and no check
/// for a turn that ended asking in the terminal (its rules never told it not to).
pub fn stop_for(conn: &Connection, task_env: Option<&str>, stdin_json: &str, legacy: bool) -> Result<Option<String>, String> {
    let Some(reference) = task_env else { return Ok(None) };
    let task = store::resolve_task(conn, reference)?;
    let Some(session) = store::live_session(conn, &task.task.id)? else { return Ok(None) };
    let input: Value = serde_json::from_str(stdin_json).unwrap_or(Value::Null);

    let transcript = input["transcript_path"].as_str().unwrap_or("");
    let (tool_uses, offset) = tool_uses_since(transcript, session.transcript_offset);
    let unsaved = match (&session.last_write_at, &session.last_stop_at) {
        (None, _) => true,
        (Some(written), Some(stopped)) => written < stopped,
        (Some(_), None) => false,
    };
    let now = now_iso();
    store::set_session(conn, &session.id, "last_active_at", Some(&now))?;
    store::set_session(conn, &session.id, "last_stop_at", Some(&now))?;
    store::set_transcript_offset(conn, &session.id, offset)?;

    if input["stop_hook_active"].as_bool().unwrap_or(false) {
        return Ok(None); // it was sent back once already this turn
    }
    let mut reasons = Vec::new();
    if tool_uses >= TOOL_USES_BEFORE_CHECKPOINT && unsaved {
        reasons.push(if legacy { CHECKPOINT_V1 } else { CHECKPOINT });
    }
    // Something arrived while it worked and no waiter is there to hand it over.
    let waiter_running = session.waiter_seen_at.as_deref().and_then(|w| chrono::DateTime::parse_from_rfc3339(w).ok()).is_some_and(|w| chrono::Utc::now().signed_duration_since(w) < chrono::Duration::seconds(10));
    if !waiter_running && !store::peek_undelivered(conn, store::Side::Task, std::slice::from_ref(&task.task.id))?.is_empty() {
        reasons.push(NUDGE);
    }
    // The turn ended asking the owner something in the terminal, and nothing reached the record.
    if !legacy && unsaved && store::waiting_for_owner(conn, Some(&task.task.id))?.is_empty() && last_assistant_text(transcript).is_some_and(|t| asks_in_terminal(&t)) {
        reasons.push(ASKED_IN_TERMINAL);
    }
    Ok((!reasons.is_empty()).then(|| json!({"decision": "block", "reason": reasons.join(" ")}).to_string()))
}

/// The last text the model wrote in the transcript, read from its last 64 KB. `None` when the owner spoke after it.
pub fn last_assistant_text(path: &str) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    // A tail that starts mid-line drops that first, broken line.
    let whole_lines = if from > 0 { text.split_once('\n').map(|(_, rest)| rest).unwrap_or("") } else { &text };
    for line in whole_lines.lines().rev() {
        let Ok(value) = serde_json::from_str::<Value>(line) else { continue };
        let content = &value["message"]["content"];
        match value["type"].as_str() {
            Some("assistant") => {
                let mut texts: Vec<&str> = content.as_array().into_iter().flatten().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect();
                if let Some(said) = texts.pop().filter(|s| !s.trim().is_empty()) {
                    return Some(said.to_string());
                }
            }
            // The owner typed something: what came before was a turn that is over.
            Some("user") if content.is_string() || content.as_array().is_some_and(|parts| parts.iter().any(|p| p["type"] == "text")) => return None,
            _ => {}
        }
    }
    None
}

/// True when a turn's last words ask the owner for something: its last paragraph ends with a question mark, or it asks for a go-ahead.
pub fn asks_in_terminal(text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    let last = text.rsplit("\n\n").map(str::trim).find(|p| !p.is_empty()).unwrap_or("");
    let last = last.trim_end_matches(['*', '_', '`', ')', '"', '\'', ' ']);
    let lower = text.to_lowercase();
    last.ends_with('?') || ASKING_WORDS.iter().any(|w| lower.contains(w))
}

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|p| find_file(&p, name, depth - 1))
}

/// The words a person typed or the model said in one transcript line (tool calls left out).
fn spoken(line: &Value) -> Option<(String, String)> {
    let role = line["type"].as_str().filter(|t| matches!(*t, "user" | "assistant"))?;
    let content = &line["message"]["content"];
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => return None,
    };
    (!text.trim().is_empty()).then(|| (role.to_string(), text))
}

fn snippet(text: &str, words: &[String]) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let lower: String = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    if !words.iter().all(|w| lower.contains(w.as_str())) {
        return None;
    }
    let at = lower[..lower.find(words[0].as_str())?].chars().count();
    let (from, to) = (at.saturating_sub(SNIPPET_SIDE), (at + SNIPPET_SIDE).min(chars.len()));
    let body: String = chars[from..to].iter().map(|c| if c.is_control() { ' ' } else { *c }).collect();
    Some(format!("{}{}{}", if from > 0 { "…" } else { "" }, body.trim(), if to < chars.len() { "…" } else { "" }))
}

/// Looks through the conversations of this task's sessions for text that has every word. Newest first.
pub fn recall(conn: &Connection, task: &TaskRecord, words: &[String], projects_dirs: &[PathBuf], limit: usize) -> Result<Vec<String>, String> {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).collect();
    let mut hits = Vec::new();
    if words.is_empty() {
        return Ok(hits);
    }
    for session in store::sessions_for_task(conn, &task.task.id)? {
        let Some(claude_id) = session.claude_session_id.filter(|c| !c.is_empty()) else { continue };
        let name = format!("{claude_id}.jsonl");
        let Some(path) = projects_dirs.iter().find_map(|d| find_file(d, &name, 2)) else { continue };
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for line in text.lines().rev() {
            let Ok(value) = serde_json::from_str::<Value>(line) else { continue };
            let Some((role, said)) = spoken(&value) else { continue };
            if let Some(found) = snippet(&said, &words) {
                let when = value["timestamp"].as_str().unwrap_or("");
                hits.push(format!("{} {role}: {found}", &when[..when.len().min(16)]));
                if hits.len() >= limit {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

/// Where Claude Code keeps conversations: every `.claude*` folder in the home folder, and `CLAUDE_CONFIG_DIR`.
/// The folder a Claude conversation ran in, read from its file. `claude --resume` only finds it from there.
pub fn conversation_cwd(file: &Path) -> Option<String> {
    use std::io::BufRead;
    let reader = std::io::BufReader::new(std::fs::File::open(file).ok()?);
    reader.lines().take(200).map_while(Result::ok).find_map(|line| serde_json::from_str::<Value>(&line).ok()?.get("cwd")?.as_str().map(String::from))
}

/// Where the conversation `claude_id` is kept, if it is on this machine.
pub fn conversation_file(claude_id: &str) -> Option<PathBuf> {
    let name = format!("{claude_id}.jsonl");
    projects_dirs().iter().find_map(|d| find_file(d, &name, 2))
}

pub fn projects_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("CLAUDE_CONFIG_DIR").map(|d| PathBuf::from(d).join("projects")).into_iter().collect();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) {
        let found = std::fs::read_dir(&home).into_iter().flatten().flatten().map(|e| e.path());
        dirs.extend(found.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".claude"))).map(|p| p.join("projects")));
    }
    dirs.retain(|d| d.is_dir());
    dirs
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;
