//! Things offered to the owner that wait for a yes: tasks a front desk came across, and achievements.

use super::db_err;
use super::store::{self, EntryKind, NewEntry};
use crate::models::{new_id, now_iso};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub id: String,
    pub space: String,
    pub title: String,
    pub body: String,
    pub sender: Option<String>,
    pub source_kind: Option<String>,
    pub created_at: String,
}

/// Offers a task. Nothing is added to the record's tasks until the owner says so.
pub fn suggest(conn: &Connection, space: &str, title: &str, body: &str, source_id: Option<&str>, desk_id: Option<&str>) -> Result<String, String> {
    let (space, title) = (space.trim(), title.trim());
    if title.is_empty() {
        return Err("Give the title: --title <title>.".to_string());
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO suggestions (id, space, title, body, source_id, desk_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, if space.is_empty() { "General" } else { space }, title, body.trim(), source_id, desk_id, now_iso()],
    )
    .map_err(db_err)?;
    Ok(id)
}

pub fn open_suggestions(conn: &Connection) -> Result<Vec<Suggestion>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT g.id, g.space, g.title, g.body, s.sender, s.kind, g.created_at FROM suggestions g LEFT JOIN sources s ON s.id = g.source_id
             WHERE g.state = 'open' ORDER BY g.created_at, g.rowid",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |r| Ok(Suggestion { id: r.get(0)?, space: r.get(1)?, title: r.get(2)?, body: r.get(3)?, sender: r.get(4)?, source_kind: r.get(5)?, created_at: r.get(6)? }))
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// The owner's answer. Adding makes the task, with the ask on it; the slug comes back.
pub fn decide_suggestion(conn: &Connection, id: &str, add: bool) -> Result<Option<String>, String> {
    let found = conn
        .query_row("SELECT space, title, body, source_id, desk_id FROM suggestions WHERE id = ?1 AND state = 'open'", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?))
        })
        .optional()
        .map_err(db_err)?;
    let Some((space, title, body, source_id, desk_id)) = found else { return Err("That suggestion is not waiting any more.".to_string()) };
    if !add {
        conn.execute("UPDATE suggestions SET state = 'dismissed' WHERE id = ?1", [id]).map_err(db_err)?;
        return Ok(None);
    }
    let rec = store::create_task(conn, &space, &title)?;
    let ask = if body.is_empty() { title.as_str() } else { body.as_str() };
    store::add_entry(conn, &NewEntry { task_id: &rec.task.id, kind: EntryKind::Ask, body: ask, why: None, replaces: None, source_id: source_id.as_deref(), answer_to: None, session_id: None })?;
    if let Some(desk) = desk_id.filter(|d| !d.is_empty()) {
        store::set_desk(conn, &rec.task.id, &desk)?;
    }
    conn.execute("UPDATE suggestions SET state = 'added', task_id = ?2 WHERE id = ?1", params![id, rec.task.id]).map_err(db_err)?;
    Ok(Some(rec.slug))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AchievementRow {
    pub id: String,
    pub task_id: Option<String>,
    pub title: String,
    pub background: String,
    pub value: String,
    pub happened_on: String,
    pub status: String,
}

/// Suggested and kept achievements, newest first.
pub fn list_achievements(conn: &Connection) -> Result<Vec<AchievementRow>, String> {
    let mut stmt = conn
        .prepare("SELECT id, task_id, title, background, value, happened_on, status FROM achievements WHERE status IN ('suggested', 'kept') ORDER BY happened_on DESC, rowid DESC")
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |r| Ok(AchievementRow { id: r.get(0)?, task_id: r.get(1)?, title: r.get(2)?, background: r.get(3)?, value: r.get(4)?, happened_on: r.get(5)?, status: r.get(6)? }))
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn waiting_achievements(conn: &Connection) -> Result<u32, String> {
    conn.query_row("SELECT count(*) FROM achievements WHERE status = 'suggested'", [], |r| r.get(0)).map_err(db_err)
}

/// Adds one by hand (kept at once) or edits one. Returns its id.
pub fn save_achievement(conn: &Connection, id: Option<&str>, title: &str, background: &str, value: &str, happened_on: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the achievement a title.".to_string());
    }
    if chrono::NaiveDate::parse_from_str(happened_on, "%Y-%m-%d").is_err() {
        return Err("Give the day as YYYY-MM-DD.".to_string());
    }
    match id {
        Some(id) => {
            let changed = conn
                .execute("UPDATE achievements SET title = ?2, background = ?3, value = ?4, happened_on = ?5 WHERE id = ?1 AND status != 'removed'", params![id, title, background.trim(), value.trim(), happened_on])
                .map_err(db_err)?;
            if changed == 0 { Err("That achievement is not there any more.".to_string()) } else { Ok(id.to_string()) }
        }
        None => {
            let id = new_id();
            conn.execute(
                "INSERT INTO achievements (id, task_id, title, background, value, happened_on, status) VALUES (?1, NULL, ?2, ?3, ?4, ?5, 'kept')",
                params![id, title, background.trim(), value.trim(), happened_on],
            )
            .map_err(db_err)?;
            Ok(id)
        }
    }
}

/// Keeps a suggestion, or removes one from the list.
pub fn decide_achievement(conn: &Connection, id: &str, keep: bool) -> Result<(), String> {
    let changed = conn.execute("UPDATE achievements SET status = ?2 WHERE id = ?1 AND status != 'removed'", params![id, if keep { "kept" } else { "removed" }]).map_err(db_err)?;
    if changed == 0 { Err("That achievement is not there any more.".to_string()) } else { Ok(()) }
}

#[cfg(test)]
#[path = "offers_tests.rs"]
mod tests;
