use super::*;
use crate::db::open_memory;
use crate::record::store::*;
use serde_json::json;
use std::path::PathBuf;

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-hooks-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn transcript(dir: &std::path::Path, name: &str, tool_uses: usize) -> PathBuf {
    let path = dir.join(name);
    let mut text = String::from("{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"go\"}}\n");
    for i in 0..tool_uses {
        text.push_str(&format!("{{\"type\":\"assistant\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"t{i}\",\"name\":\"Bash\",\"input\":{{}}}}]}}}}\n"));
    }
    std::fs::write(&path, text).unwrap();
    path
}

fn task_with_session(conn: &rusqlite::Connection) -> (TaskRecord, String) {
    let t = create_task(conn, "Atlas", "Fix the importer").unwrap();
    let s = insert_session(conn, &t.task.id, "", "a", "t1", "p1", "tb1").unwrap();
    (t, s)
}

fn stop_input(path: &std::path::Path, active: bool) -> String {
    json!({"session_id": "c-1", "transcript_path": path, "stop_hook_active": active, "hook_event_name": "Stop"}).to_string()
}

#[test]
fn session_start_without_task_is_empty() {
    let conn = open_memory().unwrap();
    assert_eq!(session_start(&conn, None, "{}").unwrap(), "");
    assert_eq!(stop(&conn, None, "{}").unwrap(), None);
}

#[test]
fn session_start_records_session_id() {
    let conn = open_memory().unwrap();
    let (t, _) = task_with_session(&conn);
    let brief = session_start(&conn, Some(&t.task.id), &json!({"session_id": "c-77", "source": "startup"}).to_string()).unwrap();
    assert!(brief.contains("Fix the importer") && brief.contains("You are working one task"), "{brief}");
    let live = live_session(&conn, &t.task.id).unwrap().unwrap();
    assert_eq!(live.claude_session_id.as_deref(), Some("c-77"));
    assert!(live.last_active_at.is_some());
    assert!(session_start(&conn, Some(&t.task.id), "not json").unwrap().contains("Fix the importer"), "bad input still gives the brief");
}

#[test]
fn stop_blocks_once_after_tool_use_without_notes() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let path = transcript(&dir, "a.jsonl", 5);
    let block = stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap().expect("should block");
    let v: serde_json::Value = serde_json::from_str(&block).unwrap();
    assert_eq!(v["decision"], "block");
    assert!(v["reason"].as_str().unwrap().starts_with("Save a checkpoint first"));
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap(), None, "nothing new in the transcript");
    let live = live_session(&conn, &t.task.id).unwrap().unwrap();
    assert_eq!(live.transcript_offset as u64, std::fs::metadata(&path).unwrap().len());
    assert!(live.last_stop_at.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stop_passes_with_few_tool_uses() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let path = transcript(&dir, "a.jsonl", 4);
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stop_passes_when_note_written() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&transcript(&dir, "a.jsonl", 0), false)).unwrap(), None);
    set_stands(&conn, &t.task.id, "Half way", None).unwrap();
    let path = transcript(&dir, "b.jsonl", 9);
    conn.execute("UPDATE sessions SET transcript_offset = 0", []).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stop_passes_when_hook_active() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let path = transcript(&dir, "a.jsonl", 9);
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, true)).unwrap(), None);
    assert!(live_session(&conn, &t.task.id).unwrap().unwrap().last_stop_at.is_some(), "the stop is still stamped");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stop_survives_a_missing_transcript() {
    let conn = open_memory().unwrap();
    let (t, _) = task_with_session(&conn);
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(std::path::Path::new("Z:/nope/x.jsonl"), false)).unwrap(), None);
    assert_eq!(stop(&conn, Some(&t.task.id), "garbage").unwrap(), None);
}

#[test]
fn recall_finds_text_in_transcript() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, s) = task_with_session(&conn);
    set_session(&conn, &s, "claude_session_id", Some("c-42")).unwrap();
    let project = dir.join("projects").join("C--work-atlas");
    std::fs::create_dir_all(&project).unwrap();
    let long = "x".repeat(900);
    let lines = [
        json!({"type":"user","timestamp":"2026-01-05T10:00:00Z","message":{"role":"user","content":"Why does the importer drop the dashed rows?"}}),
        json!({"type":"assistant","timestamp":"2026-01-05T10:01:00Z","message":{"role":"assistant","content":[{"type":"text","text": format!("{long} The Importer splits on the dash, so dashed rows end up short. {long}")},{"type":"tool_use","id":"1","name":"Bash","input":{"command":"importer dashed rows in a command"}}]}}),
        json!({"type":"assistant","timestamp":"2026-01-05T10:02:00Z","message":{"role":"assistant","content":[{"type":"text","text":"Nothing about that here."}]}}),
    ];
    std::fs::write(project.join("c-42.jsonl"), lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
    std::fs::write(project.join("other.jsonl"), lines[0].to_string()).unwrap();

    let words = ["importer".to_string(), "DASHED".to_string()];
    let hits = recall(&conn, &t, &words, &[dir.join("projects"), dir.join("missing")], 5).unwrap();
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert!(hits[0].contains("assistant") && hits[0].contains("splits on the dash"), "newest first: {}", hits[0]);
    assert!(hits[0].chars().count() < 420, "a snippet, not the whole message");
    assert!(hits[1].contains("Why does the importer drop"));
    assert_eq!(recall(&conn, &t, &words, &[dir.join("projects")], 1).unwrap().len(), 1);
    assert!(recall(&conn, &t, &["zebra".to_string()], &[dir.join("projects")], 5).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stop_hands_over_a_pending_message() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, s) = task_with_session(&conn);
    let path = transcript(&dir, "a.jsonl", 0);
    let ask = NewEntry { task_id: &t.task.id, kind: EntryKind::Ask, body: "One more thing", why: None, replaces: None, source_id: None, answer_to: None, session_id: None };
    add_entry(&conn, &ask).unwrap();

    set_session(&conn, &s, "waiter_seen_at", Some(&crate::models::now_iso())).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap(), None, "a running waiter will hand it over");

    set_session(&conn, &s, "waiter_seen_at", Some("2026-01-01T00:00:00Z")).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, true)).unwrap(), None, "never twice in a row");
    let block = stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap().expect("should send it back");
    let v: serde_json::Value = serde_json::from_str(&block).unwrap();
    assert!(v["reason"].as_str().unwrap().contains("unpack wait --timeout 1"), "{block}");

    take_undelivered(&conn, Side::Task, std::slice::from_ref(&t.task.id)).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&path, false)).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

fn said(dir: &std::path::Path, name: &str, last_words: &str) -> PathBuf {
    let path = dir.join(name);
    let lines = [
        json!({"type": "user", "message": {"role": "user", "content": "Send the summary to Jordan"}}),
        json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "Drafting it."}, {"type": "tool_use", "id": "t1", "name": "Write", "input": {}}]}}),
        json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}}),
        json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": last_words}]}}),
    ];
    std::fs::write(&path, lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
    path
}

#[test]
fn a_turn_that_ends_asking_in_the_terminal_is_sent_back_once() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let asking = said(&dir, "a.jsonl", "The draft is ready.\n\nShould I send it to Jordan now?");
    let block = stop(&conn, Some(&t.task.id), &stop_input(&asking, false)).unwrap().expect("should be sent back");
    let v: serde_json::Value = serde_json::from_str(&block).unwrap();
    assert_eq!(v["reason"], ASKED_IN_TERMINAL);
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&asking, true)).unwrap(), None, "never twice in a row");

    let plain = said(&dir, "b.jsonl", "Sent. The summary is in the channel.");
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&plain, false)).unwrap(), None);

    // It asked properly: there is an open question, so the terminal text does not matter.
    add_entry(&conn, &NewEntry { task_id: &t.task.id, kind: EntryKind::Question, body: "Send it?", why: None, replaces: None, source_id: None, answer_to: None, session_id: None }).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&asking, false)).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_turn_that_wrote_to_the_record_is_not_sent_back() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let asking = said(&dir, "a.jsonl", "Let me know if you want more.");
    stop(&conn, Some(&t.task.id), &stop_input(&transcript(&dir, "z.jsonl", 0), false)).unwrap();
    set_stands(&conn, &t.task.id, "Sent the summary", None).unwrap();
    assert_eq!(stop(&conn, Some(&t.task.id), &stop_input(&asking, false)).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_counts_as_asking_the_owner() {
    for text in ["Ready.\n\nShould I push it?", "Done. Shall I deploy?**", "Want me to go ahead and delete them.", "Please confirm the date.", "Let me know.", "Ok?\r\n\r\nWhich one do you want?"] {
        assert!(asks_in_terminal(text), "{text:?}");
    }
    for text in ["Done. The file is at C:/projects/atlas/notes.md.", "Was it fixed? Yes.\n\nIt is fixed now.", ""] {
        assert!(!asks_in_terminal(text), "{text:?}");
    }
}

#[test]
fn the_last_text_is_read_from_the_tail_of_a_long_transcript() {
    let dir = temp_dir();
    let path = dir.join("long.jsonl");
    let filler = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "x".repeat(1000)}]}}).to_string();
    let mut text = std::iter::repeat_n(filler.as_str(), 200).collect::<Vec<_>>().join("\n");
    text.push('\n');
    text.push_str(&json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Shall I go on?"}, {"type": "tool_use", "id": "t", "name": "Bash", "input": {}}]}}).to_string());
    std::fs::write(&path, &text).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() > 100_000);
    assert_eq!(last_assistant_text(path.to_str().unwrap()).as_deref(), Some("Shall I go on?"));
    let after = dir.join("after.jsonl");
    std::fs::write(&after, format!("{text}\n{}", json!({"type": "user", "message": {"content": "Yes go on"}}))).unwrap();
    assert_eq!(last_assistant_text(after.to_str().unwrap()), None, "the owner answered after it");
    assert_eq!(last_assistant_text("Z:/nope/x.jsonl"), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_the_brief_showed_is_not_handed_over_again() {
    let conn = open_memory().unwrap();
    let (t, _) = task_with_session(&conn);
    let ask = NewEntry { task_id: &t.task.id, kind: EntryKind::Ask, body: "Please look at this", why: None, replaces: None, source_id: None, answer_to: None, session_id: None };
    add_entry(&conn, &ask).unwrap();
    assert!(session_start(&conn, Some(&t.task.id), "{}").unwrap().contains("Please look at this"));
    assert!(take_undelivered(&conn, Side::Task, std::slice::from_ref(&t.task.id)).unwrap().is_empty(), "the session has read it in its brief");
}

// ---- a session opened by 0.6.0 keeps its own rules ----

#[test]
fn a_legacy_turn_that_ends_asking_in_the_terminal_is_left_alone() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let asking = said(&dir, "a.jsonl", "The draft is ready.\n\nShould I send it to Jordan now?");
    assert_eq!(stop_for(&conn, Some(&t.task.id), &stop_input(&asking, false), true).unwrap(), None, "its rules never told it not to ask here");
    let block = stop_for(&conn, Some(&t.task.id), &stop_input(&asking, false), false).unwrap().expect("a new session is sent back");
    assert!(block.contains("The owner does not see this terminal"), "{block}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_legacy_checkpoint_uses_the_old_words() {
    let (conn, dir) = (open_memory().unwrap(), temp_dir());
    let (t, _) = task_with_session(&conn);
    let reason = |legacy: bool, name: &str| {
        let path = transcript(&dir, name, 5);
        let block = stop_for(&conn, Some(&t.task.id), &stop_input(&path, false), legacy).unwrap().expect("should block");
        serde_json::from_str::<serde_json::Value>(&block).unwrap()["reason"].as_str().unwrap().to_string()
    };
    let old = reason(true, "a.jsonl");
    assert_eq!(old, CHECKPOINT_V1);
    assert!(old.contains("Make sure `unpack wait` is running in the background."));
    // The offset is per session; a longer transcript has new tool calls in it.
    let path = transcript(&dir, "b.jsonl", 12);
    let block = stop_for(&conn, Some(&t.task.id), &stop_input(&path, false), false).unwrap().expect("should block");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&block).unwrap()["reason"], CHECKPOINT);
    assert!(!CHECKPOINT.contains("Make sure `unpack wait` is running"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_legacy_session_start_gives_the_rules_it_was_started_with() {
    let conn = open_memory().unwrap();
    let (t, _) = task_with_session(&conn);
    let old = session_start_for(&conn, Some(&t.task.id), "{}", true).unwrap();
    assert!(old.ends_with(crate::record::brief::SESSION_RULES_V1), "{old}");
    assert!(old.contains("Keep `unpack wait` running in the background at all times."));
    let new = session_start_for(&conn, Some(&t.task.id), "{}", false).unwrap();
    assert!(new.contains("Do not keep anything running in the background") && !new.contains("Keep `unpack wait` running"), "{new}");
}
