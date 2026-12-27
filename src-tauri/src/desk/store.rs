//! Front desks and their stored events.

use crate::models::{new_id, now_iso};
use crate::record::{cfg_get, db_err};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskRow {
    pub id: String,
    pub name: String,
    pub account: String,
    pub claude_session_id: String,
    /// True once the first turn has finished; from then on the process is started with `--resume`.
    pub started: bool,
    pub created_at: String,
    pub last_used_at: String,
    /// The Herdr terminal the desk runs in while it is open there (`desk_terminal`); `None` while it chats in the app.
    pub terminal: Option<String>,
}

/// What the screen receives on `desk-event` and from `desk_history`. `seq` is 0 for events that are not stored.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeskEvent {
    pub desk_id: String,
    pub seq: i64,
    pub kind: String,
    pub body: Value,
    pub created_at: String,
}

const DESK_COLS: &str = "id, name, account, claude_session_id, started, created_at, last_used_at, terminal";

fn row_to_desk(r: &Row) -> rusqlite::Result<DeskRow> {
    Ok(DeskRow {
        id: r.get(0)?,
        name: r.get(1)?,
        account: r.get(2)?,
        claude_session_id: r.get(3)?,
        started: r.get::<_, i64>(4)? != 0,
        created_at: r.get(5)?,
        last_used_at: r.get(6)?,
        terminal: r.get(7)?,
    })
}

/// A new front desk. The name defaults to "Front desk N". The login: `account` as given (`""` is the plain `claude`
/// command); when it is not given at all, `record.account_default`.
pub fn create(conn: &Connection, name: Option<&str>, account: Option<&str>) -> Result<DeskRow, String> {
    let made: i64 = conn.query_row("SELECT count(*) FROM desks", [], |r| r.get(0)).map_err(db_err)?;
    let name = name.map(str::trim).filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| format!("Front desk {}", made + 1));
    let account = match account {
        Some(given) => given.trim().to_string(),
        None => cfg_get(conn, "record.account_default").unwrap_or_default(),
    };
    let (id, now) = (new_id(), now_iso());
    conn.execute(
        "INSERT INTO desks (id, name, account, claude_session_id, created_at, last_used_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, name, account, uuid::Uuid::new_v4().to_string(), now],
    )
    .map_err(db_err)?;
    get(conn, &id)
}

pub fn get(conn: &Connection, id: &str) -> Result<DeskRow, String> {
    conn.query_row(&format!("SELECT {DESK_COLS} FROM desks WHERE id = ?1"), [id], row_to_desk)
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| "That front desk does not exist.".to_string())
}

/// True when a result or question arrived in this chat after the owner last looked at it.
pub fn has_unseen(conn: &Connection, desk_id: &str) -> bool {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM desk_events e JOIN desks d ON d.id = e.desk_id WHERE e.desk_id = ?1 AND e.kind = 'update' AND e.id > d.seen_seq)",
        [desk_id],
        |r| r.get(0),
    )
    .unwrap_or(false)
}

/// The owner has this chat in front of them: everything in it so far counts as seen.
pub fn mark_seen(conn: &Connection, desk_id: &str) -> Result<(), String> {
    conn.execute("UPDATE desks SET seen_seq = (SELECT coalesce(max(id), 0) FROM desk_events WHERE desk_id = ?1) WHERE id = ?1", [desk_id]).map(|_| ()).map_err(db_err)
}

/// The desk, when it can still take a turn.
pub fn get_open(conn: &Connection, id: &str) -> Result<DeskRow, String> {
    let closed: Option<String> = conn.query_row("SELECT closed_at FROM desks WHERE id = ?1", [id], |r| r.get(0)).optional().map_err(db_err)?.flatten();
    if closed.is_some() {
        return Err("This front desk is closed.".to_string());
    }
    get(conn, id)
}

/// Open front desks, the one used last first.
pub fn list_open(conn: &Connection) -> Result<Vec<DeskRow>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {DESK_COLS} FROM desks WHERE closed_at IS NULL ORDER BY last_used_at DESC, rowid DESC")).map_err(db_err)?;
    let rows = stmt.query_map([], row_to_desk).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn rename(conn: &Connection, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the front desk a name.".to_string());
    }
    conn.execute("UPDATE desks SET name = ?1 WHERE id = ?2", params![name, id]).map(|_| ()).map_err(db_err)
}

/// What the owner's buttons send; a front desk's rules say what to do with each.
pub const CHECK_FOR_UPDATES: &str = "Check for updates";
pub const LOOK_FOR_ACHIEVEMENTS: &str = "Look for achievements";
const NAME_CHARS: usize = 40;

fn is_default_name(name: &str) -> bool {
    name.strip_prefix("Front desk ").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A chat's name, from the first thing said in it.
pub fn auto_name(text: &str, today: chrono::NaiveDate) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let day = today.format("%-d %b");
    if line == CHECK_FOR_UPDATES {
        return format!("Updates, {day}");
    }
    if line == LOOK_FOR_ACHIEVEMENTS {
        return format!("Achievements, {day}");
    }
    if line.chars().count() <= NAME_CHARS {
        return if line.is_empty() { format!("Chat, {day}") } else { line };
    }
    let cut: String = line.chars().take(NAME_CHARS).collect();
    let cut = cut.rsplit_once(' ').map(|(head, _)| head.to_string()).unwrap_or(cut);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
}

pub fn close(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("UPDATE desks SET closed_at = ?1 WHERE id = ?2 AND closed_at IS NULL", params![now_iso(), id]).map(|_| ()).map_err(db_err)
}

pub fn touch(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("UPDATE desks SET last_used_at = ?1 WHERE id = ?2", params![now_iso(), id]).map(|_| ()).map_err(db_err)
}

/// Moves the desk to another login (`""` is the plain `claude` command). Its conversation id is left alone.
pub fn set_account(conn: &Connection, id: &str, account: &str) -> Result<(), String> {
    conn.execute("UPDATE desks SET account = ?1 WHERE id = ?2", params![account.trim(), id]).map(|_| ()).map_err(db_err)
}

/// Records the Herdr terminal the desk runs in, or clears it (`None`) when the desk is back in the app.
pub fn set_terminal(conn: &Connection, id: &str, terminal: Option<&str>) -> Result<(), String> {
    conn.execute("UPDATE desks SET terminal = ?1 WHERE id = ?2", params![terminal, id]).map(|_| ()).map_err(db_err)
}

/// The open desks that are in a terminal: (desk id, terminal id).
pub fn in_terminals(conn: &Connection) -> Result<Vec<(String, String)>, String> {
    let mut stmt = conn.prepare("SELECT id, terminal FROM desks WHERE closed_at IS NULL AND terminal IS NOT NULL AND terminal != ''").map_err(db_err)?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn mark_started(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("UPDATE desks SET started = 1 WHERE id = ?1", [id]).map(|_| ()).map_err(db_err)
}

/// Stores an event and returns it with its `seq`.
pub fn append_event(conn: &Connection, desk_id: &str, kind: &str, body: &Value) -> Result<DeskEvent, String> {
    let created_at = now_iso();
    conn.execute("INSERT INTO desk_events (desk_id, kind, body, created_at) VALUES (?1, ?2, ?3, ?4)", params![desk_id, kind, body.to_string(), created_at]).map_err(db_err)?;
    Ok(DeskEvent { desk_id: desk_id.to_string(), seq: conn.last_insert_rowid(), kind: kind.to_string(), body: body.clone(), created_at })
}

fn row_to_event(r: &Row) -> rusqlite::Result<DeskEvent> {
    let body: String = r.get(3)?;
    Ok(DeskEvent { seq: r.get(0)?, desk_id: r.get(1)?, kind: r.get(2)?, body: serde_json::from_str(&body).unwrap_or(Value::Null), created_at: r.get(4)? })
}

/// Stored events, oldest first.
pub fn history(conn: &Connection, desk_id: &str) -> Result<Vec<DeskEvent>, String> {
    let mut stmt = conn.prepare("SELECT id, desk_id, kind, body, created_at FROM desk_events WHERE desk_id = ?1 ORDER BY id").map_err(db_err)?;
    let rows = stmt.query_map([desk_id], row_to_event).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// How many events one page of a chat has, how far it may be stretched back, and how much of a tool's output goes to the screen.
pub const PAGE_EVENTS: usize = 150;
pub const PAGE_MAX: usize = 400;
const TOOL_SHOWN: usize = 2000;

/// The newest events with `seq` below `before` (all when `None`), oldest first, and whether there are older ones.
/// The page is stretched back to the nearest owner turn or update, so it never starts in the middle of an answer.
pub fn history_page(conn: &Connection, desk_id: &str, before: Option<i64>, limit: Option<u32>) -> Result<(Vec<DeskEvent>, bool), String> {
    let limit = limit.map(|n| n as usize).unwrap_or(PAGE_EVENTS).clamp(1, PAGE_MAX);
    let mut stmt = conn
        .prepare("SELECT id, desk_id, kind, body, created_at FROM desk_events WHERE desk_id = ?1 AND (?2 IS NULL OR id < ?2) ORDER BY id DESC")
        .map_err(db_err)?;
    let mut page: Vec<DeskEvent> = Vec::new();
    let mut more = false;
    for row in stmt.query_map(params![desk_id, before], row_to_event).map_err(db_err)? {
        let starts_well = page.last().is_some_and(|e| matches!(e.kind.as_str(), "user" | "update"));
        if page.len() >= PAGE_MAX || (page.len() >= limit && starts_well) {
            more = true;
            break;
        }
        page.push(row.map_err(db_err)?);
    }
    page.reverse();
    Ok((page, more))
}

pub fn event(conn: &Connection, seq: i64) -> Result<DeskEvent, String> {
    conn.query_row("SELECT id, desk_id, kind, body, created_at FROM desk_events WHERE id = ?1", [seq], row_to_event)
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| "That line is not there.".to_string())
}

/// An event as the screen gets it: long tool output is cut and marked `cut`; the stored row keeps all of it.
pub fn for_screen(ev: &DeskEvent) -> std::borrow::Cow<'_, DeskEvent> {
    if ev.kind == "tool_result"
        && let Some(text) = ev.body["text"].as_str()
        && let Some((end, _)) = text.char_indices().nth(TOOL_SHOWN)
    {
        let mut short = ev.clone();
        short.body["text"] = Value::from(&text[..end]);
        short.body["cut"] = Value::from(true);
        return std::borrow::Cow::Owned(short);
    }
    std::borrow::Cow::Borrowed(ev)
}

/// The `update` events stored since the owner last wrote to this desk, oldest first.
pub fn updates_since_last_user_turn(conn: &Connection, desk_id: &str) -> Result<Vec<DeskEvent>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, desk_id, kind, body, created_at FROM desk_events
             WHERE desk_id = ?1 AND kind = 'update' AND id > COALESCE((SELECT max(id) FROM desk_events WHERE desk_id = ?1 AND kind = 'user'), 0)
             ORDER BY id",
        )
        .map_err(db_err)?;
    let rows = stmt.query_map([desk_id], row_to_event).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// Stores the owner's turn and returns it with the updates that have come in since the last one, in one step,
/// so an update arriving at the same moment lands either in this turn's note or in the next one, never in neither.
pub fn begin_user_turn(conn: &Connection, desk_id: &str, text: &str) -> Result<(DeskEvent, Vec<DeskEvent>), String> {
    begin_turn(conn, desk_id, text, None, false)
}

/// `begin_user_turn`, for a turn that may come from a schedule (`scheduled` is its title; the chat marks the turn).
/// A scheduled turn does not name the chat.
pub fn begin_turn(conn: &Connection, desk_id: &str, text: &str, scheduled: Option<&str>, listener: bool) -> Result<(DeskEvent, Vec<DeskEvent>), String> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate).map_err(db_err)?;
    let updates = updates_since_last_user_turn(&tx, desk_id)?;
    let first: bool = tx.query_row("SELECT count(*) = 0 FROM desk_events WHERE desk_id = ?1 AND kind = 'user'", [desk_id], |r| r.get(0)).map_err(db_err)?;
    if first && scheduled.is_none() && is_default_name(&get(&tx, desk_id)?.name) {
        rename(&tx, desk_id, &auto_name(text, chrono::Local::now().date_naive()))?;
    }
    if text.trim() == CHECK_FOR_UPDATES {
        crate::record::cfg_set(&tx, "record.last_checked", &now_iso())?;
    }
    let mut body = match scheduled {
        Some(title) => serde_json::json!({"text": text, "scheduled": title}),
        None => serde_json::json!({"text": text}),
    };
    if listener {
        body["listener"] = serde_json::json!(true);
    }
    let event = append_event(&tx, desk_id, "user", &body)?;
    touch(&tx, desk_id)?;
    tx.commit().map_err(db_err)?;
    Ok((event, updates))
}

/// A task this desk handed off that is worth a look right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeskTask {
    pub task_id: String,
    pub slug: String,
    pub title: String,
    pub space: String,
    /// `needs_you` (an open question, or its session is stuck), `result` (a result or guide not seen yet), `running`.
    pub state: &'static str,
    /// The open question, or the unseen result or guide.
    pub entry_id: Option<String>,
}

/// The tasks this desk handed off that are worth a look: needs you first, then new results, then running.
/// `session` is what Herdr says each task's live session is doing. An idle session with nothing new is left out.
pub fn desk_tasks(conn: &Connection, desk_id: &str, session: &std::collections::HashMap<String, &'static str>) -> Result<Vec<DeskTask>, String> {
    let mine: Vec<String> = conn
        .prepare("SELECT id FROM tasks WHERE desk_id = ?1")
        .and_then(|mut s| s.query_map([desk_id], |r| r.get(0))?.collect())
        .map_err(db_err)?;
    if mine.is_empty() {
        return Ok(Vec::new());
    }
    let tasks = crate::record::store::list_all_records(conn)?
        .into_iter()
        .filter(|r| mine.contains(&r.task.id) && r.archived_at.is_none() && r.task.status != crate::models::Status::Dropped);
    let mut out = Vec::new();
    for rec in tasks {
        let id = &rec.task.id;
        let question = crate::record::store::waiting_for_owner(conn, Some(id))?.into_iter().next().map(|q| q.id);
        // Only the newest result or guide counts; an older one the owner skipped is not news any more.
        let unseen: Option<String> = conn
            .query_row("SELECT id, state FROM entries WHERE task_id = ?1 AND kind IN ('result', 'guide') ORDER BY created_at DESC, rowid DESC LIMIT 1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .optional()
            .map_err(db_err)?
            .filter(|(_, state)| state.is_none())
            .map(|(entry, _)| entry);
        let (state, entry_id) = match (question, session.get(id).copied(), unseen) {
            (Some(q), _, _) => ("needs_you", Some(q)),
            (None, Some("blocked"), _) => ("needs_you", None),
            (None, _, Some(r)) => ("result", Some(r)),
            (None, Some("working" | "starting"), None) => ("running", None),
            _ => continue,
        };
        out.push(DeskTask { task_id: id.clone(), slug: rec.slug.clone(), title: rec.task.title.clone(), space: rec.space.map(|s| s.name).unwrap_or_default(), state, entry_id });
    }
    let rank = |s: &str| match s {
        "needs_you" => 0,
        "result" => 1,
        _ => 2,
    };
    out.sort_by_key(|t| rank(t.state));
    Ok(out)
}

const PREVIEW_CHARS: usize = 80;

/// The last thing said in the chat, one line, for the list.
pub fn preview(conn: &Connection, desk_id: &str) -> String {
    let last = conn
        .query_row("SELECT kind, body FROM desk_events WHERE desk_id = ?1 AND kind IN ('user', 'assistant') ORDER BY id DESC LIMIT 1", [desk_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .optional()
        .ok()
        .flatten();
    let Some((kind, body)) = last else { return String::new() };
    let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let text = if kind == "user" {
        body["text"].as_str().unwrap_or_default().to_string()
    } else {
        body["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join(" ")
    };
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= PREVIEW_CHARS { one_line } else { format!("{}…", one_line.chars().take(PREVIEW_CHARS).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use serde_json::json;

    #[test]
    fn a_closed_desk_takes_no_more_turns() {
        let conn = open_memory().unwrap();
        let desk = create(&conn, None, None).unwrap();
        assert!(get_open(&conn, &desk.id).is_ok());
        close(&conn, &desk.id).unwrap();
        assert_eq!(get_open(&conn, &desk.id).unwrap_err(), "This front desk is closed.");
        assert!(get(&conn, &desk.id).is_ok(), "its history can still be read");
    }

    #[test]
    fn the_account_can_be_changed_and_the_conversation_stays() {
        let conn = open_memory().unwrap();
        let desk = create(&conn, None, Some("a")).unwrap();
        set_account(&conn, &desk.id, " b ").unwrap();
        let after = get(&conn, &desk.id).unwrap();
        assert_eq!((after.account.as_str(), after.claude_session_id.as_str()), ("b", desk.claude_session_id.as_str()));
    }

    #[test]
    fn create_names_and_numbers_desks() {
        let conn = open_memory().unwrap();
        let first = create(&conn, None, None).unwrap();
        let second = create(&conn, Some("  Platform  "), Some("two")).unwrap();
        let third = create(&conn, Some("   "), None).unwrap();
        assert_eq!((first.name.as_str(), first.account.as_str(), first.started), ("Front desk 1", "", false));
        assert_eq!((second.name.as_str(), second.account.as_str()), ("Platform", "two"));
        assert_eq!(third.name, "Front desk 3");
        assert!(uuid::Uuid::parse_str(&first.claude_session_id).is_ok(), "claude needs a UUID for --session-id");
        assert_ne!(first.claude_session_id, second.claude_session_id);
    }

    #[test]
    fn the_account_falls_back_to_the_default_setting() {
        let conn = open_memory().unwrap();
        crate::record::cfg_set(&conn, "record.account_default", "one").unwrap();
        assert_eq!(create(&conn, None, None).unwrap().account, "one");
        assert_eq!(create(&conn, None, Some("two")).unwrap().account, "two");
        assert_eq!(create(&conn, None, Some("")).unwrap().account, "", "an empty login is the plain claude command, not the default");
    }

    #[test]
    fn open_desks_come_newest_use_first_and_closed_ones_leave() {
        let conn = open_memory().unwrap();
        let a = create(&conn, Some("A"), None).unwrap();
        let b = create(&conn, Some("B"), None).unwrap();
        let c = create(&conn, Some("C"), None).unwrap();
        conn.execute("UPDATE desks SET last_used_at = '2026-01-01T00:00:00Z' WHERE id = ?1", [&a.id]).unwrap();
        conn.execute("UPDATE desks SET last_used_at = '2026-01-03T00:00:00Z' WHERE id = ?1", [&b.id]).unwrap();
        conn.execute("UPDATE desks SET last_used_at = '2026-01-02T00:00:00Z' WHERE id = ?1", [&c.id]).unwrap();
        let names = |conn: &Connection| list_open(conn).unwrap().into_iter().map(|d| d.name).collect::<Vec<_>>();
        assert_eq!(names(&conn), ["B", "C", "A"]);
        close(&conn, &b.id).unwrap();
        assert_eq!(names(&conn), ["C", "A"]);
        touch(&conn, &a.id).unwrap();
        assert_eq!(names(&conn), ["A", "C"]);
    }

    #[test]
    fn rename_start_and_unknown_desk() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        rename(&conn, &d.id, "Observability").unwrap();
        assert!(rename(&conn, &d.id, "  ").is_err());
        mark_started(&conn, &d.id).unwrap();
        let got = get(&conn, &d.id).unwrap();
        assert_eq!((got.name.as_str(), got.started), ("Observability", true));
        assert!(get(&conn, "nope").unwrap_err().contains("does not exist"));
    }

    #[test]
    fn events_are_stored_in_order_per_desk() {
        let conn = open_memory().unwrap();
        let (a, b) = (create(&conn, None, None).unwrap(), create(&conn, None, None).unwrap());
        let e1 = append_event(&conn, &a.id, "user", &json!({"text": "hello"})).unwrap();
        append_event(&conn, &b.id, "user", &json!({"text": "other"})).unwrap();
        let e3 = append_event(&conn, &a.id, "result", &json!({"is_error": false, "duration_ms": 12})).unwrap();
        assert!(e1.seq > 0 && e3.seq > e1.seq);
        let h = history(&conn, &a.id).unwrap();
        assert_eq!(h.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["user", "result"]);
        assert_eq!(h[0].body, json!({"text": "hello"}));
        assert_eq!(h[0].seq, e1.seq);
        assert_eq!(history(&conn, "nobody").unwrap(), []);
    }

    #[test]
    fn updates_since_the_last_owner_turn() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        append_event(&conn, &d.id, "update", &json!({"body": "before"})).unwrap();
        assert_eq!(updates_since_last_user_turn(&conn, &d.id).unwrap().len(), 1, "no owner turn yet: everything counts");
        append_event(&conn, &d.id, "user", &json!({"text": "hi"})).unwrap();
        assert!(updates_since_last_user_turn(&conn, &d.id).unwrap().is_empty());
        append_event(&conn, &d.id, "update", &json!({"body": "one"})).unwrap();
        append_event(&conn, &d.id, "assistant", &json!({"content": []})).unwrap();
        append_event(&conn, &d.id, "update", &json!({"body": "two"})).unwrap();
        let got: Vec<Value> = updates_since_last_user_turn(&conn, &d.id).unwrap().into_iter().map(|e| e.body["body"].clone()).collect();
        assert_eq!(got, [json!("one"), json!("two")]);
    }

    #[test]
    fn an_owner_turn_takes_the_pending_updates_with_it() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        append_event(&conn, &d.id, "update", &json!({"body": "one"})).unwrap();
        let (turn, updates) = begin_user_turn(&conn, &d.id, "hello").unwrap();
        assert_eq!((turn.kind.as_str(), &turn.body), ("user", &json!({"text": "hello"})));
        assert!(turn.seq > 0);
        assert_eq!(updates.len(), 1);
        let (_, none) = begin_user_turn(&conn, &d.id, "again").unwrap();
        assert!(none.is_empty(), "each update goes into one turn only");
    }

    #[test]
    fn preview_is_the_last_line_said() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        assert_eq!(preview(&conn, &d.id), "");
        append_event(&conn, &d.id, "user", &json!({"text": "What is open\nin Atlas?"})).unwrap();
        assert_eq!(preview(&conn, &d.id), "What is open in Atlas?");
        append_event(&conn, &d.id, "assistant", &json!({"content": [{"type": "tool_use", "id": "t", "name": "Bash", "input": {}}, {"type": "text", "text": "Two tasks."}]})).unwrap();
        append_event(&conn, &d.id, "tool_result", &json!({"tool_use_id": "t", "text": "ignored", "is_error": false})).unwrap();
        assert_eq!(preview(&conn, &d.id), "Two tasks.");
        append_event(&conn, &d.id, "user", &json!({"text": "x".repeat(200)})).unwrap();
        assert_eq!(preview(&conn, &d.id).chars().count(), 81);
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;
    use crate::db::open_memory;
    use serde_json::json;

    fn add(conn: &Connection, desk: &str, kind: &str) -> i64 {
        append_event(conn, desk, kind, &json!({})).unwrap().seq
    }

    #[test]
    fn a_page_starts_at_a_turn_and_says_when_there_is_more() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap().id;
        let first = add(&conn, &d, "user");
        for _ in 0..5 {
            add(&conn, &d, "assistant");
        }
        let second = add(&conn, &d, "update");
        for _ in 0..3 {
            add(&conn, &d, "assistant");
        }
        let (page, more) = history_page(&conn, &d, None, Some(2)).unwrap();
        assert_eq!((page.len(), page[0].seq, more), (4, second, true), "stretched back to the update");
        assert!(page.windows(2).all(|w| w[0].seq < w[1].seq), "oldest first");
        let (older, more) = history_page(&conn, &d, Some(second), Some(2)).unwrap();
        assert_eq!((older.len(), older[0].seq, more), (6, first, false));
        assert_eq!(history_page(&conn, &d, None, None).unwrap().0.len(), 10);
        assert_eq!(history_page(&conn, &d, Some(first), None).unwrap(), (Vec::new(), false));
    }

    #[test]
    fn a_page_is_never_longer_than_the_cap() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap().id;
        add(&conn, &d, "user");
        for _ in 0..PAGE_MAX + 20 {
            add(&conn, &d, "assistant");
        }
        let (page, more) = history_page(&conn, &d, None, Some(100_000)).unwrap();
        assert_eq!((page.len(), more), (PAGE_MAX, true));
    }

    #[test]
    fn long_tool_output_is_cut_for_the_screen_only() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap().id;
        let long = append_event(&conn, &d, "tool_result", &json!({"tool_use_id": "t", "text": "é".repeat(2001), "is_error": false})).unwrap();
        let shown = for_screen(&long);
        assert_eq!((shown.body["text"].as_str().unwrap().chars().count(), shown.body["cut"].as_bool()), (2000, Some(true)));
        assert_eq!(event(&conn, long.seq).unwrap().body, long.body, "the stored line keeps it all");
        let exact = append_event(&conn, &d, "tool_result", &json!({"text": "x".repeat(2000)})).unwrap();
        assert!(for_screen(&exact).body.get("cut").is_none());
    }
}

#[cfg(test)]
mod seen_tests {
    use super::*;
    use crate::db::open_memory;
    use serde_json::json;

    #[test]
    fn an_update_is_unseen_until_the_owner_opens_the_desk() {
        let conn = open_memory().unwrap();
        let desk = create(&conn, None, None).unwrap();
        append_event(&conn, &desk.id, "assistant", &json!({"content": []})).unwrap();
        assert!(!has_unseen(&conn, &desk.id), "the desk's own answers are not news");
        append_event(&conn, &desk.id, "update", &json!({"body": "Done"})).unwrap();
        assert!(has_unseen(&conn, &desk.id));
        mark_seen(&conn, &desk.id).unwrap();
        assert!(!has_unseen(&conn, &desk.id));
        append_event(&conn, &desk.id, "update", &json!({"body": "More"})).unwrap();
        assert!(has_unseen(&conn, &desk.id));
    }
}

#[cfg(test)]
mod naming_tests {
    use super::*;
    use crate::db::open_memory;
    use crate::record::cfg_get;

    #[test]
    fn a_desk_is_named_from_its_first_message() {
        let conn = open_memory().unwrap();
        let desk = create(&conn, None, None).unwrap();
        begin_user_turn(&conn, &desk.id, "  Alex Morgan asks about the\nAtlas importer dates and wants an answer today please  ").unwrap();
        assert_eq!(get(&conn, &desk.id).unwrap().name, "Alex Morgan asks about the");
        begin_user_turn(&conn, &desk.id, "Something else entirely").unwrap();
        assert_eq!(get(&conn, &desk.id).unwrap().name, "Alex Morgan asks about the", "only the first message names it");

        let long = create(&conn, None, None).unwrap();
        begin_user_turn(&conn, &long.id, "Please look into why the nightly Beacon pricing export keeps failing on Mondays").unwrap();
        let name = get(&conn, &long.id).unwrap().name;
        assert!(name.chars().count() <= 41 && name.ends_with('…') && name.starts_with("Please look into why the nightly"), "{name}");

        let named = create(&conn, Some("Platform"), None).unwrap();
        begin_user_turn(&conn, &named.id, "Hello there").unwrap();
        assert_eq!(get(&conn, &named.id).unwrap().name, "Platform", "a name the owner gave stays");
    }

    #[test]
    fn checking_for_updates_is_remembered() {
        let conn = open_memory().unwrap();
        let desk = create(&conn, None, None).unwrap();
        assert!(cfg_get(&conn, "record.last_checked").is_none());
        begin_user_turn(&conn, &desk.id, "Check for updates").unwrap();
        assert!(cfg_get(&conn, "record.last_checked").is_some_and(|t| t.ends_with('Z')));
        assert!(get(&conn, &desk.id).unwrap().name.starts_with("Updates, "), "{}", get(&conn, &desk.id).unwrap().name);
    }
}
