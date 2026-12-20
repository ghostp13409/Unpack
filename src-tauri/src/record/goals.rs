//! Goals and achievements. A goal is a big piece of work (more than one task); a win is a small note from a task
//! session; an achievement is the review-ready story, usually of a whole goal.

use super::db_err;
use crate::models::{new_id, now_iso};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const GOAL_STATES: [&str; 4] = ["suggested", "active", "done", "dropped"];

/// How long a finished goal stays on the Achievements screen.
const DONE_SHOWN_DAYS: i64 = 90;

/// Today, as the owner's calendar has it.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn valid_day(day: &str) -> bool {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()
}

// ---- goals ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GoalTask {
    pub slug: String,
    pub title: String,
    pub status: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GoalRow {
    pub id: String,
    pub title: String,
    pub aim: String,
    pub state: String,
    pub started_on: String,
    pub finished_on: Option<String>,
    pub tasks: Vec<GoalTask>,
    /// Small notes from the sessions of its tasks.
    pub wins: u32,
    pub updated_at: String,
}

/// Offers or adds a goal. A goal with the same title that is not dropped is returned as it is. Returns its id.
pub fn add_goal(conn: &Connection, title: &str, aim: &str, started_on: &str, state: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the goal a title.".to_string());
    }
    if !GOAL_STATES.contains(&state) {
        return Err(format!("A goal is {}.", GOAL_STATES.join(", ")));
    }
    let started = if started_on.trim().is_empty() { today() } else { started_on.trim().to_string() };
    if !valid_day(&started) {
        return Err("Give the day as YYYY-MM-DD.".to_string());
    }
    let same: Option<String> = conn
        .query_row("SELECT id FROM goals WHERE title = ?1 COLLATE NOCASE AND state != 'dropped'", [title], |r| r.get(0))
        .optional()
        .map_err(db_err)?;
    if let Some(id) = same {
        return Ok(id);
    }
    let (id, now) = (new_id(), now_iso());
    let finished = (state == "done").then(today);
    conn.execute(
        "INSERT INTO goals (id, title, aim, state, started_on, finished_on, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, title, aim.trim(), state, started, finished, now],
    )
    .map_err(db_err)?;
    Ok(id)
}

/// The goal a command means: its id, or the exact title, or one title that holds the words.
pub fn find_goal(conn: &Connection, key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Give the goal: its id or a part of its title.".to_string());
    }
    let all: Vec<(String, String)> = conn
        .prepare("SELECT id, title FROM goals ORDER BY created_at, rowid")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(db_err)?;
    if let Some((id, _)) = all.iter().find(|(id, title)| id == key || title.eq_ignore_ascii_case(key)) {
        return Ok(id.clone());
    }
    let lower = key.to_lowercase();
    let hits: Vec<&(String, String)> = all.iter().filter(|(id, title)| id.starts_with(key) || title.to_lowercase().contains(&lower)).collect();
    match hits.as_slice() {
        [(id, _)] => Ok(id.clone()),
        [] => Err(format!("No goal matches {key:?}. See: unpack goal list --all")),
        many => Err(format!("More than one goal matches {key:?}: {}. Give more of the title.", many.iter().map(|(_, t)| format!("{t:?}")).collect::<Vec<_>>().join(", "))),
    }
}

fn touch_goal(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("UPDATE goals SET updated_at = ?2 WHERE id = ?1", params![id, now_iso()]).map(|_| ()).map_err(db_err)
}

/// Puts a task under a goal. Doing it twice changes nothing.
pub fn link_task(conn: &Connection, goal_id: &str, task_id: &str) -> Result<(), String> {
    let known: i64 = conn.query_row("SELECT count(*) FROM goals WHERE id = ?1", [goal_id], |r| r.get(0)).map_err(db_err)?;
    if known == 0 {
        return Err("That goal is not there any more.".to_string());
    }
    conn.execute("INSERT OR IGNORE INTO goal_tasks (goal_id, task_id) VALUES (?1, ?2)", params![goal_id, task_id]).map_err(db_err)?;
    touch_goal(conn, goal_id)
}

/// Moves a goal to another state. Done sets the day it finished when there is none yet.
pub fn set_goal_state(conn: &Connection, id: &str, state: &str) -> Result<(), String> {
    if !GOAL_STATES.contains(&state) {
        return Err(format!("A goal is {}.", GOAL_STATES.join(", ")));
    }
    let changed = conn
        .execute(
            "UPDATE goals SET state = ?2, finished_on = CASE WHEN ?2 = 'done' AND coalesce(finished_on, '') = '' THEN ?3 ELSE finished_on END, updated_at = ?4 WHERE id = ?1",
            params![id, state, today(), now_iso()],
        )
        .map_err(db_err)?;
    if changed == 0 { Err("That goal is not there any more.".to_string()) } else { Ok(()) }
}

/// The owner's answer to an offered goal: keep makes it active, otherwise it is dropped.
pub fn decide_goal(conn: &Connection, id: &str, keep: bool) -> Result<(), String> {
    let waiting: i64 = conn.query_row("SELECT count(*) FROM goals WHERE id = ?1 AND state = 'suggested'", [id], |r| r.get(0)).map_err(db_err)?;
    if waiting == 0 {
        return Err("That goal is not waiting any more.".to_string());
    }
    set_goal_state(conn, id, if keep { "active" } else { "dropped" })
}

/// Suggested and active goals; with `include_closed`, done and dropped ones too. Oldest first.
pub fn list_goals(conn: &Connection, include_closed: bool) -> Result<Vec<GoalRow>, String> {
    let mut stmt = conn
        .prepare("SELECT id, title, aim, state, started_on, finished_on, updated_at FROM goals WHERE (?1 OR state IN ('suggested', 'active')) ORDER BY created_at, rowid")
        .map_err(db_err)?;
    let mut goals: Vec<GoalRow> = stmt
        .query_map([include_closed], |r| {
            Ok(GoalRow { id: r.get(0)?, title: r.get(1)?, aim: r.get(2)?, state: r.get(3)?, started_on: r.get(4)?, finished_on: r.get(5)?, tasks: Vec::new(), wins: 0, updated_at: r.get(6)? })
        })
        .map_err(db_err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db_err)?;
    let mut tasks = conn
        .prepare("SELECT coalesce(t.slug, t.id), t.title, t.status, t.updated_at FROM goal_tasks g JOIN tasks t ON t.id = g.task_id WHERE g.goal_id = ?1 ORDER BY t.created_at, t.rowid")
        .map_err(db_err)?;
    let mut wins = conn
        .prepare("SELECT count(*) FROM achievements WHERE status = 'win' AND task_id IN (SELECT task_id FROM goal_tasks WHERE goal_id = ?1)")
        .map_err(db_err)?;
    for g in &mut goals {
        g.tasks = tasks
            .query_map([&g.id], |r| Ok(GoalTask { slug: r.get(0)?, title: r.get(1)?, status: r.get(2)?, updated_at: r.get(3)? }))
            .map_err(db_err)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db_err)?;
        g.wins = wins.query_row([&g.id], |r| r.get(0)).map_err(db_err)?;
    }
    Ok(goals)
}

/// What the Achievements screen shows: suggested and active goals, and done ones from the last 90 days.
pub fn goals_page(conn: &Connection) -> Result<Vec<GoalRow>, String> {
    let cutoff = (chrono::Local::now() - chrono::Duration::days(DONE_SHOWN_DAYS)).format("%Y-%m-%d").to_string();
    Ok(list_goals(conn, true)?
        .into_iter()
        .filter(|g| match g.state.as_str() {
            "suggested" | "active" => true,
            "done" => g.finished_on.as_deref().is_none_or(|f| f >= cutoff.as_str()),
            _ => false,
        })
        .collect())
}

pub fn waiting_goals(conn: &Connection) -> Result<u32, String> {
    conn.query_row("SELECT count(*) FROM goals WHERE state = 'suggested'", [], |r| r.get(0)).map_err(db_err)
}

// ---- wins ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WinRow {
    pub id: String,
    pub task_id: String,
    pub title: String,
    pub background: String,
    pub value: String,
    pub happened_on: String,
}

/// A small note from a task session: worth remembering, not shown as an achievement. Returns its id.
pub fn add_win(conn: &Connection, task_id: &str, text: &str, background: &str, value: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Say what was achieved.".to_string());
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO achievements (id, task_id, title, background, value, happened_on, status) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'win')",
        params![id, task_id, text, background.trim(), value.trim(), today()],
    )
    .map_err(db_err)?;
    Ok(id)
}

/// The wins of a goal's tasks, oldest first.
pub fn wins_for_goal(conn: &Connection, goal_id: &str) -> Result<Vec<WinRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, task_id, title, background, value, happened_on FROM achievements
             WHERE status = 'win' AND task_id IN (SELECT task_id FROM goal_tasks WHERE goal_id = ?1) ORDER BY happened_on, rowid",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([goal_id], |r| Ok(WinRow { id: r.get(0)?, task_id: r.get(1)?, title: r.get(2)?, background: r.get(3)?, value: r.get(4)?, happened_on: r.get(5)? }))
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

// ---- achievements ----

/// One number behind an achievement. `before` is the figure it started from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub label: String,
    pub value: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub before: Option<f64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceLink {
    pub title: String,
    pub url: String,
}

/// What the owner or a front desk writes. Only the title is needed; the day is today when left out.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AchievementInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub goal_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub did: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub helped: String,
    #[serde(default)]
    pub metrics: Vec<Metric>,
    #[serde(default)]
    pub links: Vec<EvidenceLink>,
    #[serde(default)]
    pub started_on: Option<String>,
    #[serde(default)]
    pub happened_on: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AchievementTask {
    pub slug: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AchievementRow {
    pub id: String,
    pub goal_id: Option<String>,
    pub goal_title: Option<String>,
    pub title: String,
    pub summary: String,
    pub background: String,
    pub did: String,
    pub value: String,
    pub helped: String,
    pub metrics: Vec<Metric>,
    pub links: Vec<EvidenceLink>,
    pub started_on: Option<String>,
    pub happened_on: String,
    pub status: String,
    pub tasks: Vec<AchievementTask>,
}

/// The input made ready to store: trimmed, dates checked, empty rows left out, the goal known.
fn tidy(conn: &Connection, input: &AchievementInput) -> Result<AchievementInput, String> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err("Give the achievement a title.".to_string());
    }
    let happened_on = if input.happened_on.trim().is_empty() { today() } else { input.happened_on.trim().to_string() };
    if !valid_day(&happened_on) {
        return Err("Give the day as YYYY-MM-DD.".to_string());
    }
    let started_on = input.started_on.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(String::from);
    if started_on.as_deref().is_some_and(|d| !valid_day(d)) {
        return Err("Give the start day as YYYY-MM-DD.".to_string());
    }
    let goal_id = input.goal_id.as_deref().map(str::trim).filter(|g| !g.is_empty()).map(String::from);
    if let Some(goal) = &goal_id {
        let known: i64 = conn.query_row("SELECT count(*) FROM goals WHERE id = ?1", [goal], |r| r.get(0)).map_err(db_err)?;
        if known == 0 {
            return Err("That goal is not there any more.".to_string());
        }
    }
    let metrics = input
        .metrics
        .iter()
        .filter(|m| !m.label.trim().is_empty())
        .map(|m| Metric { label: m.label.trim().to_string(), value: m.value, unit: m.unit.trim().to_string(), before: m.before, note: m.note.trim().to_string() })
        .collect();
    let links = input
        .links
        .iter()
        .filter(|l| !l.url.trim().is_empty())
        .map(|l| EvidenceLink { title: if l.title.trim().is_empty() { l.url.trim().to_string() } else { l.title.trim().to_string() }, url: l.url.trim().to_string() })
        .collect();
    Ok(AchievementInput {
        id: input.id.clone(),
        goal_id,
        title: title.to_string(),
        summary: input.summary.trim().to_string(),
        background: input.background.trim().to_string(),
        did: input.did.trim().to_string(),
        value: input.value.trim().to_string(),
        helped: input.helped.trim().to_string(),
        metrics,
        links,
        started_on,
        happened_on,
    })
}

fn insert_achievement(conn: &Connection, a: &AchievementInput, status: &str) -> Result<String, String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO achievements (id, task_id, goal_id, title, summary, background, did, value, helped, metrics, links, started_on, happened_on, status)
         VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            id,
            a.goal_id,
            a.title,
            a.summary,
            a.background,
            a.did,
            a.value,
            a.helped,
            serde_json::to_string(&a.metrics).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(&a.links).unwrap_or_else(|_| "[]".into()),
            a.started_on,
            a.happened_on,
            status
        ],
    )
    .map_err(db_err)?;
    Ok(id)
}

/// Writes an achievement a front desk drafted (`suggested`) or the owner brought in (`kept`). Returns its id.
pub fn draft_achievement(conn: &Connection, input: &AchievementInput, status: &str) -> Result<String, String> {
    if !matches!(status, "suggested" | "kept") {
        return Err("An achievement starts as suggested or kept.".to_string());
    }
    insert_achievement(conn, &tidy(conn, input)?, status)
}

/// Adds one by hand (kept at once), or, when `id` is given, edits that one. Returns its id.
pub fn save_achievement(conn: &Connection, input: &AchievementInput) -> Result<String, String> {
    let a = tidy(conn, input)?;
    let Some(id) = input.id.as_deref().filter(|i| !i.trim().is_empty()) else {
        return insert_achievement(conn, &a, "kept");
    };
    let changed = conn
        .execute(
            "UPDATE achievements SET goal_id = ?2, title = ?3, summary = ?4, background = ?5, did = ?6, value = ?7, helped = ?8, metrics = ?9, links = ?10, started_on = ?11, happened_on = ?12
             WHERE id = ?1 AND status IN ('suggested', 'kept')",
            params![
                id,
                a.goal_id,
                a.title,
                a.summary,
                a.background,
                a.did,
                a.value,
                a.helped,
                serde_json::to_string(&a.metrics).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(&a.links).unwrap_or_else(|_| "[]".into()),
                a.started_on,
                a.happened_on
            ],
        )
        .map_err(db_err)?;
    if changed == 0 { Err("That achievement is not there any more.".to_string()) } else { Ok(id.to_string()) }
}

/// Keeps a suggestion, or removes one from the list.
pub fn decide_achievement(conn: &Connection, id: &str, keep: bool) -> Result<(), String> {
    let changed = conn
        .execute("UPDATE achievements SET status = ?2 WHERE id = ?1 AND status IN ('suggested', 'kept')", params![id, if keep { "kept" } else { "removed" }])
        .map_err(db_err)?;
    if changed == 0 { Err("That achievement is not there any more.".to_string()) } else { Ok(()) }
}

/// Reads a list of achievements from JSON (an array, or one object) and stores them all, or none. Returns how many.
pub fn import_achievements(conn: &Connection, json_text: &str, status: &str) -> Result<usize, String> {
    let value: serde_json::Value = serde_json::from_str(json_text).map_err(|e| format!("That is not valid JSON: {e}"))?;
    let list = match value {
        serde_json::Value::Array(items) => items,
        object @ serde_json::Value::Object(_) => vec![object],
        _ => return Err("Expected a list of achievements.".to_string()),
    };
    let mut inputs = Vec::new();
    for (n, item) in list.into_iter().enumerate() {
        let mut input: AchievementInput = serde_json::from_value(item).map_err(|e| format!("Achievement {}: {e}", n + 1))?;
        input.id = None;
        inputs.push(input);
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate).map_err(db_err)?;
    for (n, input) in inputs.iter().enumerate() {
        draft_achievement(&tx, input, status).map_err(|e| format!("Achievement {}: {e}", n + 1))?;
    }
    tx.commit().map_err(db_err)?;
    Ok(inputs.len())
}

const ACHIEVEMENT_COLS: &str = "a.id, a.goal_id, g.title, a.title, a.summary, a.background, a.did, a.value, a.helped, a.metrics, a.links, a.started_on, a.happened_on, a.status, a.task_id";

fn read_achievement(conn: &Connection, r: &rusqlite::Row) -> rusqlite::Result<AchievementRow> {
    let (goal_id, task_id): (Option<String>, Option<String>) = (r.get(1)?, r.get(14)?);
    let metrics: String = r.get(9)?;
    let links: String = r.get(10)?;
    // The tasks it came from: its goal's tasks, and its own task when it has one.
    let mut tasks: Vec<AchievementTask> = Vec::new();
    if let Some(goal) = &goal_id
        && let Ok(mut s) = conn.prepare("SELECT coalesce(t.slug, t.id), t.title FROM goal_tasks g JOIN tasks t ON t.id = g.task_id WHERE g.goal_id = ?1 ORDER BY t.created_at, t.rowid")
        && let Ok(rows) = s.query_map([goal], |r| Ok(AchievementTask { slug: r.get(0)?, title: r.get(1)? }))
    {
        tasks.extend(rows.flatten());
    }
    if let Some(task) = &task_id
        && let Ok(own) = conn.query_row("SELECT coalesce(slug, id), title FROM tasks WHERE id = ?1", [task], |r| Ok(AchievementTask { slug: r.get(0)?, title: r.get(1)? }))
        && !tasks.contains(&own)
    {
        tasks.push(own);
    }

    Ok(AchievementRow {
        id: r.get(0)?,
        goal_id,
        goal_title: r.get(2)?,
        title: r.get(3)?,
        summary: r.get(4)?,
        background: r.get(5)?,
        did: r.get(6)?,
        value: r.get(7)?,
        helped: r.get(8)?,
        metrics: serde_json::from_str(&metrics).unwrap_or_default(),
        links: serde_json::from_str(&links).unwrap_or_default(),
        started_on: r.get(11)?,
        happened_on: r.get(12)?,
        status: r.get(13)?,
        tasks,
    })
}

/// Suggested and kept achievements, newest first.
pub fn list_achievements(conn: &Connection) -> Result<Vec<AchievementRow>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {ACHIEVEMENT_COLS} FROM achievements a LEFT JOIN goals g ON g.id = a.goal_id WHERE a.status IN ('suggested', 'kept') ORDER BY a.happened_on DESC, a.rowid DESC"
        ))
        .map_err(db_err)?;
    let rows = stmt.query_map([], |r| read_achievement(conn, r)).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// One suggested or kept achievement.
pub fn get_achievement(conn: &Connection, id: &str) -> Result<AchievementRow, String> {
    conn.query_row(
        &format!("SELECT {ACHIEVEMENT_COLS} FROM achievements a LEFT JOIN goals g ON g.id = a.goal_id WHERE a.id = ?1 AND a.status IN ('suggested', 'kept')"),
        [id],
        |r| read_achievement(conn, r),
    )
    .optional()
    .map_err(db_err)?
    .ok_or_else(|| "That achievement is not there any more.".to_string())
}

pub fn waiting_achievements(conn: &Connection) -> Result<u32, String> {
    conn.query_row("SELECT count(*) FROM achievements WHERE status = 'suggested'", [], |r| r.get(0)).map_err(db_err)
}

/// What Home counts as waiting on the owner: suggested achievements and suggested goals.
pub fn waiting(conn: &Connection) -> Result<u32, String> {
    Ok(waiting_achievements(conn)? + waiting_goals(conn)?)
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod tests;
