//! Reading and writing the record.

use super::{db_err, make_slug, unique_slug};
use crate::models::{new_id, now_iso, NewTask, Task};
use crate::repo::tasks::{insert_task, row_to_task, TASK_COLS};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

/// What the task's session is doing. The to-do status stays in `tasks.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    None,
    Running,
    Parked,
    NeedsYou,
}

impl WorkState {
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkState::None => "none",
            WorkState::Running => "running",
            WorkState::Parked => "parked",
            WorkState::NeedsYou => "needs_you",
        }
    }
    fn parse(s: &str) -> WorkState {
        match s {
            "running" => WorkState::Running,
            "parked" => WorkState::Parked,
            "needs_you" => WorkState::NeedsYou,
            _ => WorkState::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Ask,
    Decision,
    Finding,
    Progress,
    Checkpoint,
    Question,
    Answer,
    Result,
    /// Steps the owner does by hand; goes to the owner like a result.
    Guide,
    /// A message the owner approves before it leaves in their name; goes to the owner like a question.
    Draft,
}

impl EntryKind {
    pub const ALL: [EntryKind; 10] = [
        EntryKind::Ask,
        EntryKind::Decision,
        EntryKind::Finding,
        EntryKind::Progress,
        EntryKind::Checkpoint,
        EntryKind::Question,
        EntryKind::Answer,
        EntryKind::Result,
        EntryKind::Guide,
        EntryKind::Draft,
    ];
    pub fn as_str(&self) -> &'static str {
        match self {
            EntryKind::Ask => "ask",
            EntryKind::Decision => "decision",
            EntryKind::Finding => "finding",
            EntryKind::Progress => "progress",
            EntryKind::Checkpoint => "checkpoint",
            EntryKind::Question => "question",
            EntryKind::Answer => "answer",
            EntryKind::Result => "result",
            EntryKind::Guide => "guide",
            EntryKind::Draft => "draft",
        }
    }
    pub fn parse(s: &str) -> Option<EntryKind> {
        EntryKind::ALL.into_iter().find(|k| k.as_str() == s)
    }
    /// Kinds the working session writes itself (the rest come from the front desk).
    fn written_by_session(self) -> bool {
        !matches!(self, EntryKind::Ask | EntryKind::Answer)
    }
}

/// Who a message is for: the task's session gets asks and answers, the front
/// desk gets questions and results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Task,
    Desk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub folder: Option<String>,
    pub account: Option<String>,
    pub herdr_space: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRecord {
    pub task: Task,
    pub space: Option<Space>,
    pub work_state: WorkState,
    pub stands: String,
    pub next_step: String,
    pub slug: String,
    /// The owner put it aside on purpose.
    pub on_hold: bool,
    /// Set when it was archived (by hand, or a day after it finished).
    pub archived_at: Option<String>,
    /// Set while the task waits for its first session (see `session::start_wanted`).
    pub start_wanted: Option<String>,
    /// Why that session has not started.
    pub start_error: Option<String>,
}

/// One step of a guide: something the owner does by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideStep {
    pub text: String,
    pub cmd: Option<String>,
    pub link: Option<String>,
    #[serde(default)]
    pub done: bool,
}

/// A file named by a draft or a result. `exists` is worked out on every read, never trusted from the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedFile {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftInfo {
    pub via: String,
    pub to: Vec<String>,
    #[serde(rename = "where")]
    pub place: Option<String>,
    pub subject: Option<String>,
    pub files: Vec<NamedFile>,
    /// `owner` attaches them by hand, or the `session` does.
    pub files_by: String,
    pub about: Option<String>,
    /// `review`, `attach` (sent; the owner still adds the files) or `done`.
    pub stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportLink {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportInfo {
    /// `done`, `partly`, `blocked` or nothing.
    pub outcome: Option<String>,
    pub did: Vec<String>,
    pub check: Vec<String>,
    pub links: Vec<ReportLink>,
    pub files: Vec<NamedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainOption {
    pub name: String,
    pub happens: String,
    #[serde(default)]
    pub good: String,
    #[serde(default)]
    pub bad: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainWord {
    pub word: String,
    pub meaning: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    pub about: String,
    pub question: String,
    pub why_now: String,
    #[serde(default)]
    pub options: Vec<ExplainOption>,
    pub suggestion: String,
    #[serde(default)]
    pub words: Vec<ExplainWord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub id: String,
    pub task_id: String,
    pub session_id: Option<String>,
    pub kind: EntryKind,
    pub body: String,
    pub why: Option<String>,
    pub replaces: Option<String>,
    pub source_id: Option<String>,
    pub answer_to: Option<String>,
    pub state: Option<String>,
    pub created_at: String,
    /// Answer buttons for a question; empty for everything else.
    pub options: Vec<String>,
    /// A question's background, and the answer the session would pick.
    pub context: Option<String>,
    pub recommend: Option<String>,
    /// A guide's steps; empty for everything else.
    pub steps: Vec<GuideStep>,
    /// A draft's recipients, files and stage.
    pub draft: Option<DraftInfo>,
    /// What a result says beyond its paragraph.
    pub report: Option<ReportInfo>,
    /// The stored answer to "Explain this".
    pub explain: Option<Explanation>,
}

pub struct NewEntry<'a> {
    pub task_id: &'a str,
    pub kind: EntryKind,
    pub body: &'a str,
    pub why: Option<&'a str>,
    pub replaces: Option<&'a str>,
    pub source_id: Option<&'a str>,
    pub answer_to: Option<&'a str>,
    pub session_id: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionRow {
    pub id: String,
    pub task_id: String,
    pub claude_session_id: Option<String>,
    pub account: Option<String>,
    pub terminal: Option<String>,
    pub pane: Option<String>,
    pub tab: Option<String>,
    pub started_at: String,
    pub last_active_at: Option<String>,
    pub last_stop_at: Option<String>,
    pub last_write_at: Option<String>,
    pub transcript_offset: i64,
    pub waiter_seen_at: Option<String>,
    pub park_requested_at: Option<String>,
    pub ended_at: Option<String>,
    pub end_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileRow {
    pub id: String,
    pub task_id: String,
    pub path: String,
    pub title: String,
    pub summary: String,
    pub added_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WatchRow {
    pub id: String,
    pub task_id: String,
    pub what: String,
    pub kind: String,
    pub reference: Option<String>,
    pub since: String,
    pub last_checked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub sender: Option<String>,
    pub body: String,
    pub file_path: Option<String>,
    pub created_at: String,
}

fn begin(conn: &Connection) -> Result<Transaction<'_>, String> {
    Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(db_err)
}

/// Adds the search row for something new in the record.
fn fts_add(conn: &Connection, kind: &str, ref_id: &str, task_id: Option<&str>, text: &str) -> rusqlite::Result<()> {
    conn.execute("INSERT INTO record_fts (kind, ref_id, task_id, text) VALUES (?1, ?2, ?3, ?4)", params![kind, ref_id, task_id, text])?;
    Ok(())
}

/// Replaces the search row for something that changed (a scan of the search table, so only for the few things that change).
pub(crate) fn fts_put(conn: &Connection, kind: &str, ref_id: &str, task_id: Option<&str>, text: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM record_fts WHERE kind = ?1 AND ref_id = ?2", params![kind, ref_id])?;
    conn.execute("INSERT INTO record_fts (kind, ref_id, task_id, text) VALUES (?1, ?2, ?3, ?4)", params![kind, ref_id, task_id, text])?;
    Ok(())
}

fn touch_session_write(conn: &Connection, task_id: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE sessions SET last_write_at = ?1 WHERE task_id = ?2 AND ended_at IS NULL", params![now_iso(), task_id])?;
    Ok(())
}

// ---- spaces ----

const SPACE_COLS: &str = "id, name, folder, account, herdr_space";

fn row_to_space(r: &Row) -> rusqlite::Result<Space> {
    Ok(Space { id: r.get(0)?, name: r.get(1)?, folder: r.get(2)?, account: r.get(3)?, herdr_space: r.get(4)? })
}

fn space_by(conn: &Connection, column: &str, value: &str) -> rusqlite::Result<Option<Space>> {
    conn.query_row(&format!("SELECT {SPACE_COLS} FROM spaces WHERE {column} = ?1"), [value], row_to_space).optional()
}

pub fn ensure_space(conn: &Connection, name: &str) -> Result<Space, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the space a name.".to_string());
    }
    if let Some(space) = space_by(conn, "name", name).map_err(db_err)? {
        return Ok(space);
    }
    let id = new_id();
    conn.execute("INSERT INTO spaces (id, name, created_at) VALUES (?1, ?2, ?3)", params![id, name, now_iso()]).map_err(db_err)?;
    Ok(Space { id, name: name.to_string(), folder: None, account: None, herdr_space: None })
}

pub fn list_spaces(conn: &Connection) -> Result<Vec<Space>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {SPACE_COLS} FROM spaces WHERE archived = 0 ORDER BY name")).map_err(db_err)?;
    let rows = stmt.query_map([], row_to_space).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// Sets the fields that are given; `None` leaves a field as it is.
pub fn set_space(conn: &Connection, id: &str, folder: Option<&str>, account: Option<&str>, herdr_space: Option<&str>) -> Result<(), String> {
    conn.execute(
        "UPDATE spaces SET folder = COALESCE(?1, folder), account = COALESCE(?2, account), herdr_space = COALESCE(?3, herdr_space) WHERE id = ?4",
        params![folder, account, herdr_space, id],
    )
    .map(|_| ())
    .map_err(db_err)
}

// ---- tasks ----

fn load_records(conn: &Connection, filter: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<TaskRecord>, String> {
    let sql = format!("SELECT {TASK_COLS}, space_id, work_state, stands, next_step, slug, on_hold, archived_at, start_wanted, start_error FROM tasks WHERE {filter} ORDER BY created_at, id");
    let mut stmt = conn.prepare(&sql).map_err(db_err)?;
    let rows = stmt
        .query_map(args, |r| {
            let rec = (row_to_task(r)?, r.get::<_, Option<String>>(13)?, r.get::<_, String>(14)?, r.get::<_, String>(15)?, r.get::<_, String>(16)?, r.get::<_, Option<String>>(17)?);
            Ok((rec, r.get::<_, i64>(18)? != 0, r.get::<_, Option<String>>(19)?, (r.get::<_, Option<String>>(20)?, r.get::<_, Option<String>>(21)?)))
        })
        .map_err(db_err)?;
    let mut out = Vec::new();
    for row in rows {
        let ((task, space_id, work_state, stands, next_step, slug), on_hold, archived_at, (start_wanted, start_error)) = row.map_err(db_err)?;
        let space = match space_id {
            Some(id) => space_by(conn, "id", &id).map_err(db_err)?,
            None => None,
        };
        out.push(TaskRecord { task, space, work_state: WorkState::parse(&work_state), stands, next_step, slug: slug.unwrap_or_default(), on_hold, archived_at, start_wanted, start_error });
    }
    Ok(out)
}

/// Every top-level task that has a space, whatever its status, archived ones included. Oldest first.
pub fn list_all_records(conn: &Connection) -> Result<Vec<TaskRecord>, String> {
    load_records(conn, "parent_id IS NULL AND space_id IS NOT NULL", &[])
}

pub fn set_archived(conn: &Connection, task_id: &str, archived: bool) -> Result<(), String> {
    let n = conn
        .execute("UPDATE tasks SET archived_at = CASE WHEN ?1 THEN COALESCE(archived_at, ?2) ELSE NULL END WHERE id = ?3", params![archived, now_iso(), task_id])
        .map_err(db_err)?;
    if n == 0 {
        return Err("That task does not exist.".to_string());
    }
    if archived { clear_start(conn, task_id) } else { Ok(()) }
}

pub fn set_on_hold(conn: &Connection, task_id: &str, on: bool) -> Result<(), String> {
    let n = conn.execute("UPDATE tasks SET on_hold = ?1, updated_at = ?2 WHERE id = ?3", params![on, now_iso(), task_id]).map_err(db_err)?;
    if n == 0 {
        return Err("That task does not exist.".to_string());
    }
    if on { clear_start(conn, task_id) } else { Ok(()) }
}

/// The space with this name (case ignored), if there is one.
pub fn find_space(conn: &Connection, name: &str) -> Result<Option<Space>, String> {
    space_by(conn, "name", name.trim()).map_err(db_err)
}

/// Moves a task to another space (made when missing). Its open tab stays where it is.
pub fn move_task(conn: &Connection, task_id: &str, space: &str) -> Result<Space, String> {
    let tx = begin(conn)?;
    let space = ensure_space(&tx, space)?;
    tx.execute("UPDATE tasks SET space_id = ?1, category = ?2, updated_at = ?3 WHERE id = ?4", params![space.id, space.name, now_iso(), task_id]).map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(space)
}

pub fn rename_space(conn: &Connection, old: &str, new: &str) -> Result<(), String> {
    let new = new.trim();
    if new.is_empty() {
        return Err("Give the new name.".to_string());
    }
    let tx = begin(conn)?;
    let space = space_by(&tx, "name", old.trim()).map_err(db_err)?.ok_or_else(|| format!("There is no space called {:?}.", old.trim()))?;
    if space_by(&tx, "name", new).map_err(db_err)?.is_some_and(|s| s.id != space.id) {
        return Err(format!("There is already a space called {new:?}."));
    }
    tx.execute("UPDATE spaces SET name = ?1 WHERE id = ?2", params![new, space.id]).map_err(db_err)?;
    tx.execute("UPDATE tasks SET category = ?1 WHERE space_id = ?2", params![new, space.id]).map_err(db_err)?;
    tx.commit().map_err(db_err)
}

// ---- starting a new task by itself ----

/// Where the number of failed starts and the time of the next try are kept.
pub(crate) fn start_try_key(task_id: &str) -> String {
    format!("record.start_try.{task_id}")
}

/// Asks for a session for a new top-level task; a sub-task is left alone. A task made in the app or over MCP
/// gets its space and short name here, so it shows on Home before anything else has to open the database.
pub fn want_start(conn: &Connection, task_id: &str) -> Result<(), String> {
    let n = conn
        .execute("UPDATE tasks SET start_wanted = ?1, start_error = NULL WHERE id = ?2 AND parent_id IS NULL", params![now_iso(), task_id])
        .map_err(db_err)?;
    if n == 0 {
        return Ok(());
    }
    conn.execute("DELETE FROM settings WHERE key = ?1", [start_try_key(task_id)]).map_err(db_err)?;
    super::schema::backfill(conn).map_err(db_err)?;
    let loose: bool = conn.query_row("SELECT space_id IS NULL FROM tasks WHERE id = ?1", [task_id], |r| r.get(0)).map_err(db_err)?;
    if loose {
        let space = ensure_space(conn, "General")?;
        conn.execute("UPDATE tasks SET space_id = ?1 WHERE id = ?2", params![space.id, task_id]).map_err(db_err)?;
    }
    Ok(())
}

/// Nothing is waiting to start this task any more.
pub fn clear_start(conn: &Connection, task_id: &str) -> Result<(), String> {
    let n = conn
        .execute("UPDATE tasks SET start_wanted = NULL, start_error = NULL WHERE id = ?1 AND (start_wanted IS NOT NULL OR start_error IS NOT NULL)", [task_id])
        .map_err(db_err)?;
    if n > 0 {
        conn.execute("DELETE FROM settings WHERE key = ?1", [start_try_key(task_id)]).map_err(db_err)?;
    }
    Ok(())
}

// ---- steps: a task's sub-tasks ----

/// The task's steps, oldest first.
pub fn list_steps(conn: &Connection, task_id: &str) -> Result<Vec<Task>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {TASK_COLS} FROM tasks WHERE parent_id = ?1 AND status != 'dropped' ORDER BY created_at, rowid")).map_err(db_err)?;
    let rows = stmt.query_map([task_id], row_to_task).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn add_step(conn: &Connection, task_id: &str, text: &str) -> Result<Task, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Give the step.".to_string());
    }
    let new = NewTask { title: text.to_string(), description: String::new(), priority: Default::default(), category: None, due_date: None, parent_id: Some(task_id.to_string()) };
    let step = insert_task(conn, &new).map_err(db_err)?;
    touch_session_write(conn, task_id).map_err(db_err)?;
    Ok(step)
}

/// Marks one step done: by its number in `list_steps`, else the one whose text is or starts with `which` (case ignored).
pub fn done_step(conn: &Connection, task_id: &str, which: &str) -> Result<Task, String> {
    let steps = list_steps(conn, task_id)?;
    let which = which.trim();
    let lower = which.to_lowercase();
    let by_number = which.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| steps.get(i));
    let by_text = || {
        let exact: Vec<&Task> = steps.iter().filter(|s| s.title.to_lowercase() == lower).collect();
        let found: Vec<&Task> = if exact.is_empty() { steps.iter().filter(|s| s.title.to_lowercase().starts_with(&lower)).collect() } else { exact };
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(format!("No step matches {which:?}. See them with: unpack step list")),
            _ => Err(format!("More than one step starts with {which:?}; give its number (unpack step list).")),
        }
    };
    let step = match by_number {
        Some(s) => s,
        None if lower.is_empty() => return Err("Say which step: its number or its text.".to_string()),
        None => by_text()?,
    };
    let done = crate::repo::tasks::update_task(conn, &step.id, &crate::models::TaskPatch { status: Some(crate::models::Status::Done), ..Default::default() }).map_err(db_err)?;
    touch_session_write(conn, task_id).map_err(db_err)?;
    Ok(done)
}

/// A new top-level task in `space` (created when missing).
pub fn create_task(conn: &Connection, space: &str, title: &str) -> Result<TaskRecord, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the task a title.".to_string());
    }
    let tx = begin(conn)?;
    let space = ensure_space(&tx, space)?;
    let new = NewTask { title: title.to_string(), description: String::new(), priority: Default::default(), category: Some(space.name.clone()), due_date: None, parent_id: None };
    let task = insert_task(&tx, &new).map_err(db_err)?;
    let slug = unique_slug(&tx, &make_slug(title)).map_err(db_err)?;
    tx.execute("UPDATE tasks SET space_id = ?1, slug = ?2 WHERE id = ?3", params![space.id, slug, task.id]).map_err(db_err)?;
    fts_add(&tx, "task", &task.id, Some(&task.id), title).map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    resolve_task(conn, &task.id)
}

/// Finds one task by full id, by slug, or by the first 6 or more characters of its id.
pub fn resolve_task(conn: &Connection, reference: &str) -> Result<TaskRecord, String> {
    let r = reference.trim();
    let mut found = load_records(conn, "id = ?1 OR slug = lower(?1)", &[&r])?;
    if found.is_empty() && r.len() >= 6 && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        found = load_records(conn, "id LIKE ?1 || '%'", &[&r])?;
    }
    match found.len() {
        0 => Err(format!("No task matches {r:?}. Try: unpack find <words>")),
        1 => Ok(found.remove(0)),
        _ => {
            let list: Vec<String> = found.iter().map(|t| format!("{} ({})", t.slug, &t.task.id[..t.task.id.len().min(8)])).collect();
            Err(format!("More than one task matches {r:?}: {}", list.join(", ")))
        }
    }
}

/// Top-level tasks, oldest first. Dropped tasks are never listed.
pub fn list_records(conn: &Connection, include_done: bool) -> Result<Vec<TaskRecord>, String> {
    let filter = if include_done { "parent_id IS NULL AND status != 'dropped'" } else { "parent_id IS NULL AND status IN ('todo','in_progress')" };
    load_records(conn, filter, &[])
}

pub fn set_stands(conn: &Connection, task_id: &str, stands: &str, next: Option<&str>) -> Result<(), String> {
    let tx = begin(conn)?;
    tx.execute(
        "UPDATE tasks SET stands = ?1, next_step = COALESCE(?2, next_step), updated_at = ?3 WHERE id = ?4",
        params![stands, next, now_iso(), task_id],
    )
    .map_err(db_err)?;
    let title: String = tx.query_row("SELECT title FROM tasks WHERE id = ?1", [task_id], |r| r.get(0)).map_err(db_err)?;
    fts_put(&tx, "task", task_id, Some(task_id), &format!("{title} {stands}")).map_err(db_err)?;
    touch_session_write(&tx, task_id).map_err(db_err)?;
    tx.commit().map_err(db_err)
}

pub fn set_work_state(conn: &Connection, task_id: &str, state: WorkState) -> Result<(), String> {
    conn.execute("UPDATE tasks SET work_state = ?1 WHERE id = ?2", params![state.as_str(), task_id]).map(|_| ()).map_err(db_err)
}

/// Notes which in-app front desk last handed this task something.
pub fn set_desk(conn: &Connection, task_id: &str, desk_id: &str) -> Result<(), String> {
    conn.execute("UPDATE tasks SET desk_id = ?1 WHERE id = ?2", params![desk_id, task_id]).map(|_| ()).map_err(db_err)
}

// ---- entries ----

const ENTRY_COLS: &str = "id, task_id, session_id, kind, body, why, replaces, source_id, answer_to, state, created_at, options, context, recommend, data";

/// A guide's steps, read from its stored data; empty when there are none.
fn steps_of(data: Option<&str>) -> Vec<GuideStep> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(default)]
        steps: Vec<GuideStep>,
    }
    data.and_then(|d| serde_json::from_str::<Data>(d).ok()).map(|d| d.steps).unwrap_or_default()
}

/// The draft, report and explanation kept beside a guide's steps in the entry's data.
#[derive(Default, Deserialize)]
struct Extra {
    #[serde(default)]
    draft: Option<DraftInfo>,
    #[serde(default)]
    report: Option<ReportInfo>,
    #[serde(default)]
    explain: Option<Explanation>,
}

fn extra_of(data: Option<&str>) -> Extra {
    let mut extra: Extra = data.and_then(|d| serde_json::from_str(d).ok()).unwrap_or_default();
    let files = extra.draft.iter_mut().flat_map(|d| d.files.iter_mut()).chain(extra.report.iter_mut().flat_map(|r| r.files.iter_mut()));
    for f in files {
        f.exists = crate::record_view::file_exists(&f.path);
    }
    extra
}

/// Writes one part of an entry's data and leaves the other parts as they are.
pub fn set_entry_data(conn: &Connection, entry_id: &str, key: &str, value: &impl Serialize) -> Result<(), String> {
    let json = serde_json::to_string(value).map_err(|e| format!("Could not store that: {e}"))?;
    conn.execute("UPDATE entries SET data = json_set(coalesce(data, '{}'), '$.' || ?2, json(?3)) WHERE id = ?1", params![entry_id, key, json])
        .map(|_| ())
        .map_err(db_err)
}

/// The words a draft is found by: the message, who it goes to and its subject.
pub fn index_draft(conn: &Connection, entry: &Entry) -> Result<(), String> {
    let Some(d) = &entry.draft else { return Ok(()) };
    let text = format!("{} {} {} {}", entry.body, d.to.join(" "), d.subject.as_deref().unwrap_or(""), d.about.as_deref().unwrap_or(""));
    fts_put(conn, "entry", &entry.id, Some(&entry.task_id), &text).map_err(db_err)
}

fn row_to_entry(r: &Row) -> rusqlite::Result<Entry> {
    let kind: String = r.get(3)?;
    let data: Option<String> = r.get(14)?;
    let extra = extra_of(data.as_deref());
    Ok(Entry {
        draft: extra.draft,
        report: extra.report,
        explain: extra.explain,
        context: r.get(12)?,
        recommend: r.get(13)?,
        steps: steps_of(data.as_deref()),
        id: r.get(0)?,
        task_id: r.get(1)?,
        session_id: r.get(2)?,
        kind: EntryKind::parse(&kind).unwrap_or(EntryKind::Progress),
        body: r.get(4)?,
        why: r.get(5)?,
        replaces: r.get(6)?,
        source_id: r.get(7)?,
        answer_to: r.get(8)?,
        state: r.get(9)?,
        created_at: r.get(10)?,
        options: r.get::<_, Option<String>>(11)?.and_then(|o| serde_json::from_str(&o).ok()).unwrap_or_default(),
    })
}

/// The answers the owner can pick from with one click.
pub fn set_entry_options(conn: &Connection, entry_id: &str, options: &[String]) -> Result<(), String> {
    let stored = (!options.is_empty()).then(|| serde_json::to_string(options).unwrap_or_default());
    conn.execute("UPDATE entries SET options = ?2 WHERE id = ?1", params![entry_id, stored]).map(|_| ()).map_err(db_err)
}

/// A question's background and the answer the session would pick.
pub fn set_entry_context(conn: &Connection, entry_id: &str, context: Option<&str>, recommend: Option<&str>) -> Result<(), String> {
    conn.execute("UPDATE entries SET context = ?2, recommend = ?3 WHERE id = ?1", params![entry_id, context, recommend]).map(|_| ()).map_err(db_err)
}

pub fn set_guide_steps(conn: &Connection, entry_id: &str, steps: &[GuideStep]) -> Result<(), String> {
    set_entry_data(conn, entry_id, "steps", &steps)
}

/// Ticks (or unticks) one step of a guide. Returns the guide's title when this tick finished the last step.
pub fn guide_tick(conn: &Connection, entry_id: &str, index: usize, done: bool) -> Result<Option<String>, String> {
    let tx = begin(conn)?;
    let guide = query_entries(&tx, "WHERE id = ?1", &[&entry_id])?.pop().filter(|e| e.kind == EntryKind::Guide).ok_or("That guide does not exist.")?;
    let mut steps = guide.steps.clone();
    let was_finished = !steps.is_empty() && steps.iter().all(|s| s.done);
    let step = steps.get_mut(index).ok_or("That guide has no such step.")?;
    step.done = done;
    set_guide_steps(&tx, entry_id, &steps)?;
    tx.commit().map_err(db_err)?;
    let finished = steps.iter().all(|s| s.done);
    Ok((finished && !was_finished).then_some(guide.body))
}

/// The owner has seen this result or guide.
pub fn mark_seen(conn: &Connection, entry_id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE entries SET state = 'seen', delivered_at = COALESCE(delivered_at, ?1) WHERE id = ?2 AND kind IN ('result', 'guide')",
        params![now_iso(), entry_id],
    )
    .map(|_| ())
    .map_err(db_err)
}

/// The owner dismisses a question, draft, result or guide: it leaves Needs you, and nobody is told about it again.
/// A question stays unanswered; a session that waits on it gets nothing. An unknown id is an error.
pub fn dismiss_entry(conn: &Connection, entry_id: &str) -> Result<(), String> {
    let tx = begin(conn)?;
    let entry = query_entries(&tx, "WHERE id = ?1", &[&entry_id])?.pop().ok_or("That entry does not exist.")?;
    if !matches!(entry.kind, EntryKind::Question | EntryKind::Draft | EntryKind::Result | EntryKind::Guide) {
        return Err("Only a question, a draft, a result or a guide can be dismissed.".to_string());
    }
    // Only what still waits: an answered question or a seen result is already gone from Needs you.
    tx.execute("UPDATE entries SET state = 'dismissed' WHERE id = ?1 AND (state IS NULL OR state = 'open')", [entry_id]).map_err(db_err)?;
    if matches!(entry.kind, EntryKind::Question | EntryKind::Draft) {
        settle_needs_you(&tx, &entry.task_id)?;
    }
    tx.commit().map_err(db_err)
}

fn query_entries(conn: &Connection, tail: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Entry>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {ENTRY_COLS} FROM entries {tail}")).map_err(db_err)?;
    let rows = stmt.query_map(args, row_to_entry).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn add_entry(conn: &Connection, new: &NewEntry) -> Result<Entry, String> {
    add_entry_with(conn, new, None)
}

/// `add_entry` with the entry's data (`{"draft": ...}`, `{"report": ...}`), written in the same step, so nobody reads the entry without it.
pub fn add_entry_with(conn: &Connection, new: &NewEntry, data: Option<&serde_json::Value>) -> Result<Entry, String> {
    let tx = begin(conn)?;
    let id = new_id();
    let state = matches!(new.kind, EntryKind::Question | EntryKind::Draft).then_some("open");
    tx.execute(
        "INSERT INTO entries (id, task_id, session_id, kind, body, why, replaces, source_id, answer_to, state, created_at, data)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![id, new.task_id, new.session_id, new.kind.as_str(), new.body, new.why, new.replaces, new.source_id, new.answer_to, state, now_iso(), data.map(|d| d.to_string())],
    )
    .map_err(db_err)?;
    let text = [Some(new.body), new.why, new.replaces].into_iter().flatten().collect::<Vec<_>>().join(" ");
    fts_add(&tx, "entry", &id, Some(new.task_id), &text).map_err(db_err)?;
    match new.kind {
        EntryKind::Question | EntryKind::Draft => set_work_state(&tx, new.task_id, WorkState::NeedsYou)?,
        EntryKind::Answer => {
            if let Some(question) = new.answer_to {
                // Answering it means the owner has seen it, so the front desk is not told about it again.
                tx.execute("UPDATE entries SET state = 'answered', delivered_at = COALESCE(delivered_at, ?2) WHERE id = ?1 AND kind = 'question'", params![question, now_iso()])
                    .map_err(db_err)?;
            }
            settle_needs_you(&tx, new.task_id)?;
        }
        _ => {}
    }
    if new.kind.written_by_session() {
        touch_session_write(&tx, new.task_id).map_err(db_err)?;
    }
    tx.commit().map_err(db_err)?;
    query_entries(conn, "WHERE id = ?1", &[&id]).map(|mut v| v.remove(0))
}

/// Newest first.
pub fn list_entries(conn: &Connection, task_id: &str, limit: Option<usize>) -> Result<Vec<Entry>, String> {
    let limit = limit.map(|n| n as i64).unwrap_or(-1);
    query_entries(conn, "WHERE task_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2", &[&task_id, &limit])
}

pub fn get_entry(conn: &Connection, id: &str) -> Result<Option<Entry>, String> {
    query_entries(conn, "WHERE id = ?1", &[&id]).map(|mut v| v.pop())
}

/// Open questions, oldest first, for one task or for all.
pub fn open_questions(conn: &Connection, task_id: Option<&str>) -> Result<Vec<Entry>, String> {
    query_entries(
        conn,
        "WHERE kind = 'question' AND state = 'open' AND (?1 IS NULL OR task_id = ?1) ORDER BY created_at, rowid",
        &[&task_id],
    )
}

/// What waits for the owner's decision: open questions, and drafts that are still to be reviewed. Oldest first.
pub fn waiting_for_owner(conn: &Connection, task_id: Option<&str>) -> Result<Vec<Entry>, String> {
    query_entries(
        conn,
        "WHERE state = 'open' AND (kind = 'question' OR (kind = 'draft' AND coalesce(json_extract(data, '$.draft.stage'), 'review') = 'review'))
           AND (?1 IS NULL OR task_id = ?1) ORDER BY created_at, rowid",
        &[&task_id],
    )
}

/// Drafts the owner has not finished with, to review or to attach files to. Oldest first.
pub fn open_drafts(conn: &Connection, task_id: Option<&str>) -> Result<Vec<Entry>, String> {
    query_entries(conn, "WHERE kind = 'draft' AND state = 'open' AND (?1 IS NULL OR task_id = ?1) ORDER BY created_at, rowid", &[&task_id])
}

/// Takes a task out of "needs you" once nothing waits for the owner's decision.
fn settle_needs_you(conn: &Connection, task_id: &str) -> Result<(), String> {
    if !waiting_for_owner(conn, Some(task_id))?.is_empty() {
        return Ok(());
    }
    let live = live_session(conn, task_id)?.is_some();
    conn.execute("UPDATE tasks SET work_state = ?1 WHERE id = ?2 AND work_state = 'needs_you'", params![if live { "running" } else { "parked" }, task_id])
        .map(|_| ())
        .map_err(db_err)
}

fn side_kinds(side: Side) -> &'static str {
    match side {
        Side::Task => "('ask','answer')",
        Side::Desk => "('question','result','guide','draft')",
    }
}

fn task_filter(task_ids: &[String]) -> String {
    if task_ids.is_empty() {
        String::new()
    } else {
        format!(" AND task_id IN ({})", vec!["?"; task_ids.len()].join(","))
    }
}

/// Messages for `side` that nobody has taken yet, without taking them.
pub fn peek_undelivered(conn: &Connection, side: Side, task_ids: &[String]) -> Result<Vec<Entry>, String> {
    let sql = format!(
        "SELECT {ENTRY_COLS} FROM entries WHERE delivered_at IS NULL AND (state IS NULL OR state != 'dismissed') AND kind IN {}{} ORDER BY created_at, rowid",
        side_kinds(side),
        task_filter(task_ids)
    );
    let mut stmt = conn.prepare(&sql).map_err(db_err)?;
    let rows = stmt.query_map(params_from_iter(task_ids.iter()), row_to_entry).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// What the owner has not dealt with yet, whether or not a front desk already showed it in its chat: every guide
/// that is not marked seen, and each task's newest result when that one is not marked seen. Oldest first.
pub fn unseen_for_owner(conn: &Connection) -> Result<Vec<Entry>, String> {
    query_entries(
        conn,
        "WHERE state IS NULL AND (kind = 'guide' OR (kind = 'result' AND NOT EXISTS (
             SELECT 1 FROM entries n WHERE n.task_id = entries.task_id AND n.kind = 'result'
               AND (n.created_at > entries.created_at OR (n.created_at = entries.created_at AND n.rowid > entries.rowid)))))
         ORDER BY created_at, rowid",
        &[],
    )
}

/// Takes the messages for `side` (all tasks when `task_ids` is empty). Each message is handed out once.
pub fn take_undelivered(conn: &Connection, side: Side, task_ids: &[String]) -> Result<Vec<Entry>, String> {
    if peek_undelivered(conn, side, task_ids)?.is_empty() {
        return Ok(Vec::new()); // the usual case for a waiter's poll: nothing there, so no write lock is taken
    }
    let tx = begin(conn)?;
    let taken = peek_undelivered(&tx, side, task_ids)?;
    let now = now_iso();
    for e in &taken {
        tx.execute("UPDATE entries SET delivered_at = ?1 WHERE id = ?2", params![now, e.id]).map_err(db_err)?;
    }
    tx.commit().map_err(db_err)?;
    Ok(taken)
}

// ---- files, sources, watches ----

pub fn add_file(conn: &Connection, task_id: &str, path: &str, title: &str, summary: &str) -> Result<(), String> {
    let tx = begin(conn)?;
    tx.execute(
        "INSERT INTO files (id, task_id, path, title, summary, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(task_id, path) DO UPDATE SET title = excluded.title, summary = excluded.summary, added_at = excluded.added_at",
        params![new_id(), task_id, path, title, summary, now_iso()],
    )
    .map_err(db_err)?;
    let id: String = tx.query_row("SELECT id FROM files WHERE task_id = ?1 AND path = ?2", params![task_id, path], |r| r.get(0)).map_err(db_err)?;
    fts_put(&tx, "file", &id, Some(task_id), &format!("{title} {summary} {path}")).map_err(db_err)?;
    touch_session_write(&tx, task_id).map_err(db_err)?;
    tx.commit().map_err(db_err)
}

pub fn list_files(conn: &Connection, task_id: &str) -> Result<Vec<FileRow>, String> {
    let mut stmt = conn.prepare("SELECT id, task_id, path, title, summary, added_at FROM files WHERE task_id = ?1 ORDER BY added_at, rowid").map_err(db_err)?;
    let rows = stmt
        .query_map([task_id], |r| Ok(FileRow { id: r.get(0)?, task_id: r.get(1)?, path: r.get(2)?, title: r.get(3)?, summary: r.get(4)?, added_at: r.get(5)? }))
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// Keeps an original message as proof. Returns its id.
pub fn add_source(conn: &Connection, kind: &str, sender: Option<&str>, body: &str, file_path: Option<&str>) -> Result<String, String> {
    let tx = begin(conn)?;
    let id = new_id();
    let now = now_iso();
    tx.execute(
        "INSERT INTO sources (id, kind, sender, received_at, body, file_path, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?4)",
        params![id, kind, sender, now, body, file_path],
    )
    .map_err(db_err)?;
    fts_add(&tx, "source", &id, None, &format!("{} {body}", sender.unwrap_or(""))).map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(id)
}

pub fn get_source(conn: &Connection, id: &str) -> Result<Option<Source>, String> {
    conn.query_row("SELECT id, kind, sender, body, file_path, created_at FROM sources WHERE id = ?1", [id], |r| {
        Ok(Source { id: r.get(0)?, kind: r.get(1)?, sender: r.get(2)?, body: r.get(3)?, file_path: r.get(4)?, created_at: r.get(5)? })
    })
    .optional()
    .map_err(db_err)
}

pub fn add_watch(conn: &Connection, task_id: &str, what: &str, kind: &str, reference: Option<&str>) -> Result<String, String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO watches (id, task_id, what, kind, ref, since) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, task_id, what, kind, reference, now_iso()],
    )
    .map_err(db_err)?;
    touch_session_write(conn, task_id).map_err(db_err)?;
    Ok(id)
}

/// Closes the one open watch whose id starts with `id_prefix`; `state` is `arrived` or `dropped`.
pub fn close_watch(conn: &Connection, id_prefix: &str, state: &str) -> Result<(), String> {
    if !matches!(state, "arrived" | "dropped") {
        return Err(format!("Unknown watch state {state:?}; use arrived or dropped."));
    }
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM watches WHERE state = 'open' AND substr(id, 1, length(?1)) = ?1")
        .and_then(|mut s| s.query_map([id_prefix], |r| r.get(0))?.collect())
        .map_err(db_err)?;
    match ids.as_slice() {
        [id] => conn.execute("UPDATE watches SET state = ?1 WHERE id = ?2", params![state, id]).map(|_| ()).map_err(db_err),
        [] => Err(format!("No open watch matches {id_prefix:?}.")),
        _ => Err(format!("More than one open watch matches {id_prefix:?}; give more of the id.")),
    }
}

/// Open watches, oldest first, for one task or for all.
pub fn list_watches(conn: &Connection, task_id: Option<&str>) -> Result<Vec<WatchRow>, String> {
    let mut stmt = conn
        .prepare("SELECT id, task_id, what, kind, ref, since, last_checked FROM watches WHERE state = 'open' AND (?1 IS NULL OR task_id = ?1) ORDER BY since, rowid")
        .map_err(db_err)?;
    let rows = stmt
        .query_map([task_id], |r| {
            Ok(WatchRow { id: r.get(0)?, task_id: r.get(1)?, what: r.get(2)?, kind: r.get(3)?, reference: r.get(4)?, since: r.get(5)?, last_checked: r.get(6)? })
        })
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// Stamps every open watch as looked at now.
pub fn mark_watches_checked(conn: &Connection) -> Result<(), String> {
    conn.execute("UPDATE watches SET last_checked = ?1 WHERE state = 'open'", [now_iso()]).map(|_| ()).map_err(db_err)
}

// ---- sessions ----

const SESSION_COLS: &str = "id, task_id, claude_session_id, account, terminal, pane, tab, started_at, last_active_at, last_stop_at, last_write_at, transcript_offset, waiter_seen_at, park_requested_at, ended_at, end_reason";

fn row_to_session(r: &Row) -> rusqlite::Result<SessionRow> {
    Ok(SessionRow {
        id: r.get(0)?,
        task_id: r.get(1)?,
        claude_session_id: r.get(2)?,
        account: r.get(3)?,
        terminal: r.get(4)?,
        pane: r.get(5)?,
        tab: r.get(6)?,
        started_at: r.get(7)?,
        last_active_at: r.get(8)?,
        last_stop_at: r.get(9)?,
        last_write_at: r.get(10)?,
        transcript_offset: r.get(11)?,
        waiter_seen_at: r.get(12)?,
        park_requested_at: r.get(13)?,
        ended_at: r.get(14)?,
        end_reason: r.get(15)?,
    })
}

fn query_sessions(conn: &Connection, tail: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<SessionRow>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {SESSION_COLS} FROM sessions {tail}")).map_err(db_err)?;
    let rows = stmt.query_map(args, row_to_session).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

pub fn insert_session(conn: &Connection, task_id: &str, claude_session_id: &str, account: &str, terminal: &str, pane: &str, tab: &str) -> Result<String, String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO sessions (id, task_id, claude_session_id, account, terminal, pane, tab, started_at, last_active_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![id, task_id, claude_session_id, account, terminal, pane, tab, now_iso()],
    )
    .map_err(db_err)?;
    Ok(id)
}

/// The task's session that has not ended, if any.
pub fn live_session(conn: &Connection, task_id: &str) -> Result<Option<SessionRow>, String> {
    query_sessions(conn, "WHERE task_id = ?1 AND ended_at IS NULL ORDER BY started_at DESC, rowid DESC LIMIT 1", &[&task_id]).map(|mut v| v.pop())
}

pub fn live_sessions(conn: &Connection) -> Result<Vec<SessionRow>, String> {
    query_sessions(conn, "WHERE ended_at IS NULL ORDER BY started_at, rowid", &[])
}

/// Every session the task has had, newest first.
pub fn sessions_for_task(conn: &Connection, task_id: &str) -> Result<Vec<SessionRow>, String> {
    query_sessions(conn, "WHERE task_id = ?1 ORDER BY started_at DESC, rowid DESC", &[&task_id])
}

const SESSION_TEXT_FIELDS: [&str; 7] = ["claude_session_id", "last_active_at", "last_stop_at", "waiter_seen_at", "park_requested_at", "terminal", "tab"];

pub fn set_session(conn: &Connection, id: &str, field: &str, value: Option<&str>) -> Result<(), String> {
    if !SESSION_TEXT_FIELDS.contains(&field) {
        return Err(format!("Unknown session field {field}"));
    }
    conn.execute(&format!("UPDATE sessions SET {field} = ?1 WHERE id = ?2"), params![value, id]).map(|_| ()).map_err(db_err)
}

pub fn set_transcript_offset(conn: &Connection, id: &str, offset: i64) -> Result<(), String> {
    conn.execute("UPDATE sessions SET transcript_offset = ?1 WHERE id = ?2", params![offset, id]).map(|_| ()).map_err(db_err)
}

/// Marks a session as brought in from Herdr: Unpack did not start it, so it has no `UNPACK_TASK` and no hooks.
pub fn set_brought_in(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("UPDATE sessions SET brought_in = 1 WHERE id = ?1", [id]).map(|_| ()).map_err(db_err)
}

/// True when the task's live session was brought in from Herdr (see `set_brought_in`).
/// The login a session runs under now (`""` is the plain `claude` command).
pub fn set_session_account(conn: &Connection, id: &str, account: &str) -> Result<(), String> {
    conn.execute("UPDATE sessions SET account = ?1 WHERE id = ?2", params![account, id]).map(|_| ()).map_err(db_err)
}

pub fn live_session_brought_in(conn: &Connection, task_id: &str) -> Result<bool, String> {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM sessions WHERE task_id = ?1 AND ended_at IS NULL AND brought_in = 1)", [task_id], |r| r.get(0)).map_err(db_err)
}

/// True when the session was brought in from Herdr.
pub fn session_brought_in(conn: &Connection, session_id: &str) -> bool {
    conn.query_row("SELECT brought_in FROM sessions WHERE id = ?1", [session_id], |r| r.get::<_, i64>(0)).is_ok_and(|b| b != 0)
}

pub fn end_session(conn: &Connection, id: &str, reason: &str) -> Result<(), String> {
    conn.execute("UPDATE sessions SET ended_at = ?1, end_reason = ?2 WHERE id = ?3 AND ended_at IS NULL", params![now_iso(), reason, id])
        .map(|_| ())
        .map_err(db_err)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
