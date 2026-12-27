//! Asking the owner before a front desk uses a tool that is not allowed yet.
//! `unpack --mcp-desk` writes a row and waits; the app shows it as a card and writes the answer back.

use crate::models::{new_id, now_iso};
use crate::record::{cfg_get, cfg_set, db_err};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const ALLOW_KEY: &str = "record.desk_allow";

/// How often `approve` looks at its row, and how long it waits for the owner.
pub const POLL: Duration = Duration::from_millis(300);
pub const WAIT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermRow {
    pub id: String,
    pub desk_id: Option<String>,
    pub tool: String,
    pub input: String,
    pub state: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Always,
    Deny,
}

impl Decision {
    pub fn parse(s: &str) -> Result<Decision, String> {
        match s {
            "allow" => Ok(Decision::Allow),
            "always" => Ok(Decision::Always),
            "deny" => Ok(Decision::Deny),
            other => Err(format!("Unknown decision {other:?}; use allow, always or deny.")),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Always => "always",
            Decision::Deny => "deny",
        }
    }
}

/// Tools the owner allowed for good. A missing or broken setting allows nothing.
pub fn desk_allow(conn: &Connection) -> Vec<String> {
    // Filtered on the way out too, so a list edited by hand cannot open a shell or a writer.
    cfg_get(conn, ALLOW_KEY).and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok()).unwrap_or_default().into_iter().filter(|t| may_remember(t)).collect()
}

pub fn allow_add(conn: &Connection, tool: &str) -> Result<(), String> {
    let mut list = desk_allow(conn);
    if !list.iter().any(|t| t == tool) {
        list.push(tool.to_string());
        cfg_set(conn, ALLOW_KEY, &json!(list).to_string())?;
    }
    Ok(())
}

/// A new request, waiting for the owner. Returns its id.
pub fn add(conn: &Connection, desk_id: Option<&str>, tool: &str, input: &Value) -> Result<String, String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO desk_permissions (id, desk_id, tool, input, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, desk_id, tool, input.to_string(), now_iso()],
    )
    .map_err(db_err)?;
    Ok(id)
}

const COLS: &str = "id, desk_id, tool, input, state, created_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<PermRow> {
    Ok(PermRow { id: r.get(0)?, desk_id: r.get(1)?, tool: r.get(2)?, input: r.get(3)?, state: r.get(4)?, created_at: r.get(5)? })
}

pub fn get(conn: &Connection, id: &str) -> Result<PermRow, String> {
    conn.query_row(&format!("SELECT {COLS} FROM desk_permissions WHERE id = ?1"), [id], row)
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| "That request does not exist.".to_string())
}

fn set_state(conn: &Connection, id: &str, state: &str) -> Result<bool, String> {
    let changed = conn
        .execute("UPDATE desk_permissions SET state = ?1, answered_at = ?2 WHERE id = ?3 AND state = 'pending'", params![state, now_iso(), id])
        .map_err(db_err)?;
    Ok(changed > 0)
}

/// Writes the owner's answer. A request is answered once; "always" also remembers the tool.
pub fn decide(conn: &Connection, id: &str, decision: Decision) -> Result<PermRow, String> {
    let current = get(conn, id)?;
    let state = if decision == Decision::Deny { "denied" } else { "allowed" };
    if !set_state(conn, id, state)? {
        return Err("That request is no longer waiting.".to_string());
    }
    // For a tool that can change things, "always" means this once.
    if decision == Decision::Always && may_remember(&current.tool) {
        allow_add(conn, &current.tool)?;
    }
    get(conn, id)
}

/// Denies everything this desk still has waiting (its process is gone or was stopped). Returns the ids.
pub fn deny_pending(conn: &Connection, desk_id: &str) -> Result<Vec<String>, String> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM desk_permissions WHERE desk_id = ?1 AND state = 'pending' ORDER BY created_at, rowid")
        .and_then(|mut s| s.query_map([desk_id], |r| r.get(0))?.collect())
        .map_err(db_err)?;
    for id in &ids {
        set_state(conn, id, "denied")?;
    }
    Ok(ids)
}

/// How many requests of this desk wait for the owner.
pub fn pending_count(conn: &Connection, desk_id: &str) -> i64 {
    conn.query_row("SELECT count(*) FROM desk_permissions WHERE desk_id = ?1 AND state = 'pending'", [desk_id], |r| r.get(0)).unwrap_or(0)
}

/// At app start: no process of ours can still be waiting for an answer, so nothing may stay pending.
pub fn deny_all_pending(conn: &Connection) -> Result<(), String> {
    conn.execute("UPDATE desk_permissions SET state = 'denied', answered_at = ?1 WHERE state = 'pending'", [now_iso()]).map(|_| ()).map_err(db_err)
}

/// Waiting requests the screen has not been told about yet, oldest first.
pub fn unannounced(conn: &Connection) -> Result<Vec<PermRow>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM desk_permissions p WHERE state = 'pending' AND desk_id IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM desk_events e WHERE e.kind = 'permission' AND e.desk_id = p.desk_id AND json_extract(e.body, '$.id') = p.id)
             ORDER BY created_at, rowid"
        ))
        .map_err(db_err)?;
    let rows = stmt.query_map([], row).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// The body of a `permission` event.
pub fn permission_event_body(p: &PermRow) -> Value {
    json!({"id": p.id, "tool": p.tool, "input": serde_json::from_str::<Value>(&p.input).unwrap_or(Value::Null)})
}

/// True when a command line is nothing but `unpack` commands (never `config`), one after another, in both shells' reading.
/// It walks the line once: outside quotes only plain word characters may appear; inside quotes nothing that a shell expands.
/// Anything else (a pipe, a redirect, a bracket, a variable, a control character, another program) makes it false, and the owner is asked.
pub fn only_unpack(input: &Value) -> bool {
    let Some(command) = input["command"].as_str() else { return false };
    let command = command.replace("\r\n", "\n");
    let (mut parts, mut words, mut word, mut in_word): (Vec<Vec<String>>, Vec<String>, String, bool) = (Vec::new(), Vec::new(), String::new(), false);
    let (mut quote, mut prev) = (None::<char>, ' ');
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        // Curly quotes end a text in PowerShell; the back tick is its escape and bash's command quote.
        if (c.is_control() && c != '\n') || ('\u{2018}'..='\u{201F}').contains(&c) || c == '`' {
            return false;
        }
        let end_word = |words: &mut Vec<String>, word: &mut String, in_word: &mut bool| {
            if *in_word {
                words.push(std::mem::take(word));
                *in_word = false;
            }
        };
        match quote {
            Some(q) if c == q => {
                // The two shells disagree on whether a backslash keeps the text open.
                if prev == '\\' {
                    return false;
                }
                quote = None;
            }
            Some('"') if c == '$' => return false,
            Some(_) => word.push(c),
            None => match c {
                '"' | '\'' => {
                    if prev == '\\' {
                        return false;
                    }
                    quote = Some(c);
                    in_word = true;
                }
                ' ' => end_word(&mut words, &mut word, &mut in_word),
                '\n' | ';' => {
                    end_word(&mut words, &mut word, &mut in_word);
                    parts.push(std::mem::take(&mut words));
                }
                '&' if chars.peek() == Some(&'&') => {
                    chars.next();
                    end_word(&mut words, &mut word, &mut in_word);
                    parts.push(std::mem::take(&mut words));
                }
                c if c.is_ascii_alphanumeric() || "_-./:\\,=+".contains(c) => {
                    word.push(c);
                    in_word = true;
                }
                _ => return false,
            },
        }
        prev = c;
    }
    if quote.is_some() {
        return false;
    }
    if in_word {
        words.push(word);
    }
    parts.push(words);
    parts.retain(|p| !p.is_empty());
    !parts.is_empty() && parts.iter().all(|p| matches!(p[0].as_str(), "unpack" | "unpack.exe") && p.get(1).is_none_or(|v| plain_verb(v)))
}

/// A plain lowercase word other than `config`. Bash drops a backslash, so `c\onfig` would run as `config`;
/// an option in front could hide the verb too.
fn plain_verb(verb: &str) -> bool {
    verb == "--help" || (verb != "config" && !verb.is_empty() && verb.chars().all(|c| c.is_ascii_lowercase()))
}

/// Tools the owner may allow for good: ones that only read. A shell or a writer allowed for good could do anything later.
pub fn may_remember(tool: &str) -> bool {
    matches!(tool, "WebFetch" | "WebSearch") || tool.starts_with("mcp__")
}

/// Requests that are over (answered elsewhere, timed out, or denied at start) but whose card on screen was never closed.
pub fn unclosed(conn: &Connection) -> Result<Vec<PermRow>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM desk_permissions p WHERE state != 'pending' AND desk_id IS NOT NULL
             AND EXISTS (SELECT 1 FROM desk_events e WHERE e.kind = 'permission' AND e.desk_id = p.desk_id AND json_extract(e.body, '$.id') = p.id)
             AND NOT EXISTS (SELECT 1 FROM desk_events e WHERE e.kind = 'permission_done' AND e.desk_id = p.desk_id AND json_extract(e.body, '$.id') = p.id)
             ORDER BY created_at, rowid"
        ))
        .map_err(db_err)?;
    let rows = stmt.query_map([], row).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// What the permission tool answers Claude Code: allow at once for an allowed tool, else ask the owner and wait.
pub fn approve(conn: &Connection, desk_id: Option<&str>, tool: &str, input: &Value, poll: Duration, limit: Duration) -> Value {
    let allow = json!({"behavior": "allow", "updatedInput": input});
    if desk_allow(conn).iter().any(|t| t == tool) || (["Bash", "PowerShell"].contains(&tool) && only_unpack(input)) {
        return allow;
    }
    let deny = |message: &str| json!({"behavior": "deny", "message": message});
    let Ok(id) = add(conn, desk_id, tool, input) else { return deny("The request could not be recorded.") };
    let started = Instant::now();
    loop {
        match get(conn, &id).map(|p| p.state) {
            Ok(state) if state == "allowed" => return allow,
            Ok(state) if state == "denied" => return deny("The owner said no."),
            _ => {}
        }
        if started.elapsed() >= limit {
            let _ = set_state(conn, &id, "denied");
            return deny("The owner did not answer in time.");
        }
        std::thread::sleep(poll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, open_memory};
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn the_allow_list_is_a_json_list_in_settings() {
        let conn = open_memory().unwrap();
        assert!(desk_allow(&conn).is_empty());
        allow_add(&conn, "WebFetch").unwrap();
        allow_add(&conn, "WebFetch").unwrap();
        allow_add(&conn, "mcp__mail__search_messages").unwrap();
        assert_eq!(desk_allow(&conn), ["WebFetch", "mcp__mail__search_messages"]);
        crate::record::cfg_set(&conn, "record.desk_allow", "not a list").unwrap();
        assert!(desk_allow(&conn).is_empty(), "a broken setting allows nothing");
    }

    #[test]
    fn a_decision_is_written_once() {
        let conn = open_memory().unwrap();
        let id = add(&conn, Some("d1"), "Edit", &json!({"file_path": "C:/projects/Atlas/notes.md"})).unwrap();
        assert_eq!(get(&conn, &id).unwrap().state, "pending");
        let row = decide(&conn, &id, Decision::Allow).unwrap();
        assert_eq!((row.state.as_str(), row.tool.as_str()), ("allowed", "Edit"));
        assert!(decide(&conn, &id, Decision::Deny).unwrap_err().contains("no longer waiting"));
        assert_eq!(get(&conn, &id).unwrap().state, "allowed");
        assert!(desk_allow(&conn).is_empty(), "allow once does not remember");
    }

    #[test]
    fn several_unpack_commands_in_one_line_need_no_question() {
        let run = |c: &str| only_unpack(&json!({"command": c}));
        assert!(run("unpack status"));
        assert!(run("unpack inbox; unpack new --space \"Atlas\" --title \"Fix the importer (part 2)\""));
        assert!(run("unpack status && unpack.exe find importer\nunpack watch list"));
        assert!(run("unpack tell atlas-importer 'Numbers by 4; then the totals'"), "a ; inside quotes is text");
        assert!(run("unpack tell atlas-importer \"line one\nline two\""));
        let conn = open_memory().unwrap();
        let quick = |tool: &str, c: &str| approve(&conn, Some("d1"), tool, &json!({"command": c}), Duration::from_millis(1), Duration::from_millis(5));
        assert_eq!(quick("PowerShell", "unpack inbox; unpack status")["behavior"], "allow");
        assert_eq!(quick("Bash", "unpack inbox; del notes.md")["behavior"], "deny", "nobody answered, so no");
        assert_eq!(quick("Write", "unpack inbox")["behavior"], "deny", "only a shell runs commands");
    }

    #[test]
    fn a_command_line_that_could_run_anything_else_is_asked_about() {
        let run = |c: &str| only_unpack(&json!({"command": c}));
        for bad in [
            "unpack inbox; del notes.md",
            "unpack tell atlas \"$(Get-Content secrets.txt)\"",
            "unpack tell atlas \"$env:USERNAME\"",
            "unpack status | Out-File C:/projects/x.txt",
            "unpack show atlas > C:/projects/x.txt",
            "unpack status (Remove-Item C:/projects/x)",
            "unpack status @(Remove-Item C:/projects/x)",
            "unpack status $x.Method()",
            "unpack status\rRemove-Item C:/projects/x",
            "unpack status & calc",
            "unpack status `n calc",
            "unpack tell atlas \u{201C}a\u{201D}; calc",
            "unpack tell atlas \"a\\\" ; calc ; \"b\"",
            "unpack tell atlas \"never closed",
            "unpack status {calc}",
            "C:/projects/evil/unpack.exe status",
            "./unpack status",
            "unpacker status",
            "unpack config set record.desk_allow [\"Bash\"]",
            "unpack status; unpack config unset record.default_folder",
            "unpack c\\onfig set record.desk_allow x",
            "unpack --json config set record.desk_allow x",
            "",
        ] {
            assert!(!run(bad), "{bad:?} must be asked about");
        }
        assert!(!only_unpack(&json!({})));
    }

    #[test]
    fn only_tools_that_read_can_be_allowed_for_good() {
        for tool in ["WebFetch", "WebSearch", "mcp__mail__search_messages"] {
            assert!(may_remember(tool), "{tool}");
        }
        for tool in ["Bash", "PowerShell", "Write", "Edit", "NotebookEdit", "Task", ""] {
            assert!(!may_remember(tool), "{tool}");
        }
        let conn = open_memory().unwrap();
        let id = add(&conn, Some("d1"), "Write", &json!({"file_path": "C:/projects/a.md"})).unwrap();
        decide(&conn, &id, Decision::Always).unwrap();
        assert!(desk_allow(&conn).is_empty());
        // A list someone tampered with does not open a shell or a writer.
        crate::record::cfg_set(&conn, "record.desk_allow", "[\"Bash\",\"Write\",\"WebFetch\"]").unwrap();
        assert_eq!(desk_allow(&conn), ["WebFetch"]);
    }

    #[test]
    fn a_request_that_ended_without_the_owner_is_closed_on_screen() {
        let conn = open_memory().unwrap();
        let timed_out = add(&conn, Some("d1"), "Edit", &json!({})).unwrap();
        let answered = add(&conn, Some("d1"), "Edit", &json!({})).unwrap();
        let waiting = add(&conn, Some("d1"), "Edit", &json!({})).unwrap();
        for id in [&timed_out, &answered, &waiting] {
            crate::desk::store::append_event(&conn, "d1", "permission", &json!({"id": id})).unwrap();
        }
        set_state(&conn, &timed_out, "denied").unwrap();
        set_state(&conn, &answered, "allowed").unwrap();
        crate::desk::store::append_event(&conn, "d1", "permission_done", &json!({"id": answered, "decision": "allow"})).unwrap();
        let open = unclosed(&conn).unwrap();
        assert_eq!(open.iter().map(|p| (p.id.as_str(), p.state.as_str())).collect::<Vec<_>>(), [(timed_out.as_str(), "denied")]);
    }

    #[test]
    fn a_shell_is_never_allowed_for_good() {
        let conn = open_memory().unwrap();
        for shell in ["Bash", "PowerShell"] {
            let id = add(&conn, Some("d1"), shell, &json!({"command": "dir"})).unwrap();
            decide(&conn, &id, Decision::Always).unwrap();
            assert_eq!(get(&conn, &id).unwrap().state, "allowed", "this one run goes ahead");
        }
        assert!(desk_allow(&conn).is_empty(), "allowing a shell for good would allow every command");
    }

    #[test]
    fn always_allow_also_remembers_the_tool() {
        let conn = open_memory().unwrap();
        let id = add(&conn, Some("d1"), "WebFetch", &json!({})).unwrap();
        decide(&conn, &id, Decision::Always).unwrap();
        assert_eq!(get(&conn, &id).unwrap().state, "allowed");
        assert_eq!(desk_allow(&conn), ["WebFetch"]);
        let no = add(&conn, Some("d1"), "Write", &json!({})).unwrap();
        decide(&conn, &no, Decision::Deny).unwrap();
        assert_eq!(get(&conn, &no).unwrap().state, "denied");
        assert_eq!(desk_allow(&conn), ["WebFetch"]);
    }

    #[test]
    fn decisions_have_plain_names() {
        assert_eq!(Decision::parse("allow"), Ok(Decision::Allow));
        assert_eq!(Decision::parse("always"), Ok(Decision::Always));
        assert_eq!(Decision::parse("deny"), Ok(Decision::Deny));
        assert!(Decision::parse("maybe").is_err());
    }

    #[test]
    fn a_stopped_desk_leaves_nothing_waiting() {
        let conn = open_memory().unwrap();
        let mine = add(&conn, Some("d1"), "Edit", &json!({})).unwrap();
        let other = add(&conn, Some("d2"), "Edit", &json!({})).unwrap();
        let done = add(&conn, Some("d1"), "Write", &json!({})).unwrap();
        decide(&conn, &done, Decision::Allow).unwrap();
        assert_eq!(deny_pending(&conn, "d1").unwrap(), std::slice::from_ref(&mine));
        assert_eq!(get(&conn, &mine).unwrap().state, "denied");
        assert_eq!(get(&conn, &other).unwrap().state, "pending");
        assert_eq!(get(&conn, &done).unwrap().state, "allowed");
    }

    #[test]
    fn pending_requests_can_be_counted_and_cleared() {
        let conn = open_memory().unwrap();
        add(&conn, Some("d1"), "Edit", &json!({})).unwrap();
        add(&conn, Some("d1"), "Write", &json!({})).unwrap();
        add(&conn, Some("d2"), "Write", &json!({})).unwrap();
        assert_eq!((pending_count(&conn, "d1"), pending_count(&conn, "d2"), pending_count(&conn, "d3")), (2, 1, 0));
        deny_all_pending(&conn).unwrap();
        assert_eq!(pending_count(&conn, "d1") + pending_count(&conn, "d2"), 0);
    }

    #[test]
    fn only_new_pending_rows_are_announced() {
        let conn = open_memory().unwrap();
        let a = add(&conn, Some("d1"), "Edit", &json!({"file_path": "C:/projects/Atlas/a.md"})).unwrap();
        let b = add(&conn, Some("d1"), "Write", &json!({})).unwrap();
        let answered = add(&conn, Some("d1"), "Bash", &json!({})).unwrap();
        decide(&conn, &answered, Decision::Deny).unwrap();
        assert_eq!(unannounced(&conn).unwrap().iter().map(|p| p.id.clone()).collect::<Vec<_>>(), [a.clone(), b.clone()]);
        super::super::store::append_event(&conn, "d1", "permission", &json!({"id": a, "tool": "Edit", "input": {}})).unwrap();
        assert_eq!(unannounced(&conn).unwrap().iter().map(|p| p.id.clone()).collect::<Vec<_>>(), [b]);
        let ev = permission_event_body(&get(&conn, &a).unwrap());
        assert_eq!(ev, json!({"id": a, "tool": "Edit", "input": {"file_path": "C:/projects/Atlas/a.md"}}));
    }

    #[test]
    fn approve_lets_an_allowed_tool_through_at_once() {
        let conn = open_memory().unwrap();
        allow_add(&conn, "WebFetch").unwrap();
        let input = json!({"url": "https://example.org"});
        let got = approve(&conn, Some("d1"), "WebFetch", &input, Duration::from_millis(5), Duration::from_millis(50));
        assert_eq!(got, json!({"behavior": "allow", "updatedInput": input}));
        let n: i64 = conn.query_row("SELECT count(*) FROM desk_permissions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "nothing to ask");
    }

    #[test]
    fn approve_waits_for_the_owner() {
        let dir = std::env::temp_dir().join(format!("unpack-perm-{}", uuid::Uuid::new_v4()));
        let path = dir.join("tasks.db");
        let conn = open(&path).unwrap();
        let owner_path = path.clone();
        let owner = std::thread::spawn(move || {
            let conn = open(&owner_path).unwrap();
            for _ in 0..200 {
                if let Some(p) = unannounced(&conn).unwrap().into_iter().next() {
                    assert_eq!((p.tool.as_str(), p.desk_id.as_deref()), ("Edit", Some("d1")));
                    decide(&conn, &p.id, Decision::Allow).unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no request appeared");
        });
        let input = json!({"file_path": "C:/projects/Atlas/a.md"});
        let got = approve(&conn, Some("d1"), "Edit", &input, Duration::from_millis(10), Duration::from_secs(5));
        owner.join().unwrap();
        assert_eq!(got, json!({"behavior": "allow", "updatedInput": input}));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn approve_says_no_when_the_owner_does_or_does_not_answer() {
        let dir = std::env::temp_dir().join(format!("unpack-perm-{}", uuid::Uuid::new_v4()));
        let path = dir.join("tasks.db");
        let conn = open(&path).unwrap();
        let owner_path = path.clone();
        let owner = std::thread::spawn(move || {
            let conn = open(&owner_path).unwrap();
            for _ in 0..200 {
                if let Some(p) = unannounced(&conn).unwrap().into_iter().next() {
                    decide(&conn, &p.id, Decision::Deny).unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let no = approve(&conn, Some("d1"), "Write", &json!({}), Duration::from_millis(10), Duration::from_secs(5));
        owner.join().unwrap();
        assert_eq!(no, json!({"behavior": "deny", "message": "The owner said no."}));

        let silent = approve(&conn, Some("d1"), "Bash", &json!({}), Duration::from_millis(5), Duration::from_millis(40));
        assert_eq!(silent["behavior"], "deny");
        assert!(silent["message"].as_str().unwrap().contains("did not answer"));
        let state: String = conn.query_row("SELECT state FROM desk_permissions WHERE tool = 'Bash'", [], |r| r.get(0)).unwrap();
        assert_eq!(state, "denied", "a request nobody answered does not stay on the screen");
        let _ = std::fs::remove_dir_all(dir);
    }
}
