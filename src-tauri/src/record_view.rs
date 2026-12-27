//! What the screens read from the record (Home, a task's page, files) and the few things they do to it.
//! Every function takes a connection; the Tauri commands at the bottom only lock and call.

use crate::cli::{self, Ctx};
use crate::models::{Status, Task};
use crate::record::goals::{self, AchievementInput, AchievementRow, GoalRow};
use crate::record::herdr::{HSpace, Herdr};
use crate::record::offers::{self, Suggestion};
use crate::record::search::RichHit;
use crate::record::session;
use crate::record::store::{self, DraftInfo, Entry, EntryKind, Explanation, FileRow, GuideStep, ReportInfo, SessionRow, TaskRecord, WatchRow, WorkState};
use crate::repo::tasks;
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

fn db_err(e: rusqlite::Error) -> String {
    format!("Database error: {e}")
}

// ---- Home ----

#[derive(Debug, Clone, Serialize)]
pub struct Home {
    pub needs_you: Vec<NeedsYou>,
    pub spaces: Vec<HomeSpace>,
    pub herdr_up: bool,
    /// When "Check for updates" was last sent.
    pub last_checked: Option<String>,
    /// Tasks offered to the owner that wait for a yes.
    pub suggestions: Vec<Suggestion>,
    pub achievements_waiting: u32,
    /// How many tasks are in each life, archived ones included.
    pub counts: LifeCounts,
    pub archived: u32,
    /// Schedules a front desk offered that wait for a yes.
    pub schedule_suggestions: Vec<crate::record::schedules::Schedule>,
    /// Message watches offered that wait for a yes.
    pub listener_suggestions: Vec<crate::record::listeners::Listener>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NeedsYou {
    /// `question`, `draft`, `result`, `guide`, or `session` (the task's session waits in its terminal).
    pub kind: String,
    /// `session:<task id>` for a session.
    pub entry_id: String,
    pub task_id: String,
    pub slug: String,
    pub space: String,
    pub title: String,
    pub body: String,
    pub created_at: String,
    pub options: Vec<String>,
    pub context: Option<String>,
    pub recommend: Option<String>,
    pub steps: Vec<GuideStep>,
    pub draft: Option<DraftInfo>,
    pub report: Option<ReportInfo>,
    /// "Explain this" has a stored answer.
    pub explained: bool,
}

/// What the owner reads on a card when a session waits for a key press in its terminal.
pub const STUCK_TEXT: &str = "The session is waiting for you in its terminal.";

/// Where a task is in its life. The first rule that fits wins (see `life_of`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    Active,
    Waiting,
    OnHold,
    Done,
    Abandoned,
    Dropped,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LifeCounts {
    pub active: u32,
    pub waiting: u32,
    pub on_hold: u32,
    pub done: u32,
    pub abandoned: u32,
    pub dropped: u32,
}

impl LifeCounts {
    fn add(&mut self, life: Life) {
        let n = match life {
            Life::Active => &mut self.active,
            Life::Waiting => &mut self.waiting,
            Life::OnHold => &mut self.on_hold,
            Life::Done => &mut self.done,
            Life::Abandoned => &mut self.abandoned,
            Life::Dropped => &mut self.dropped,
        };
        *n += 1;
    }
}

const DEFAULT_ABANDONED_DAYS: i64 = 7;

/// A task's life. `waiting`: an open question, a session stuck in its terminal, or an open watch.
/// `last_worked_at`: the newest of the task's own change, its newest entry and its newest session activity.
pub fn life_of(status: Status, on_hold: bool, waiting: bool, live_session: bool, last_worked_at: &str, now: DateTime<Utc>, abandoned_days: i64) -> Life {
    let recent = DateTime::parse_from_rfc3339(last_worked_at).is_ok_and(|t| now - t.with_timezone(&Utc) < Duration::days(abandoned_days));
    match status {
        Status::Done => Life::Done,
        Status::Dropped => Life::Dropped,
        _ if on_hold => Life::OnHold,
        _ if waiting => Life::Waiting,
        _ if live_session || recent => Life::Active,
        _ => Life::Abandoned,
    }
}

/// What the record says about every task at once, read in a few queries, for Home, All work and the front desks.
pub(crate) struct Facts {
    pub live: HashMap<String, SessionRow>,
    /// What Herdr says each live session is doing; empty when Herdr is down.
    pub session: HashMap<String, &'static str>,
    pub questions: Vec<Entry>,
    asked: HashMap<String, usize>,
    watching: HashMap<String, Vec<String>>,
    newest_entry: HashMap<String, String>,
    newest_session: HashMap<String, String>,
    last_result: HashMap<String, String>,
    steps: HashMap<String, (u32, u32)>,
    abandoned_days: i64,
    now: DateTime<Utc>,
}

fn pairs(conn: &Connection, sql: &str) -> Result<HashMap<String, String>, String> {
    let mut stmt = conn.prepare(sql).map_err(db_err)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))).map_err(db_err)?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, v) = row.map_err(db_err)?;
        if let Some(v) = v {
            out.insert(k, v);
        }
    }
    Ok(out)
}

/// What each live session is doing (`working`, `idle`, `blocked`, `starting`), by task id, from Herdr's list.
pub fn session_states(live: &[SessionRow], herdr_spaces: &[HSpace], now: DateTime<Utc>) -> HashMap<String, &'static str> {
    live.iter().filter_map(|s| session::live_state(herdr_spaces, s, now).map(|state| (s.task_id.clone(), state))).collect()
}

impl Facts {
    pub fn read(conn: &Connection, herdr_spaces: &[HSpace], now: DateTime<Utc>) -> Result<Facts, String> {
        let live_rows = store::live_sessions(conn)?;
        let session = session_states(&live_rows, herdr_spaces, now);
        let live: HashMap<String, SessionRow> = live_rows.into_iter().map(|s| (s.task_id.clone(), s)).collect();
        // A draft waits for the owner like a question does.
        let mut questions = store::open_questions(conn, None)?;
        questions.extend(store::open_drafts(conn, None)?);
        let mut asked: HashMap<String, usize> = HashMap::new();
        for q in &questions {
            *asked.entry(q.task_id.clone()).or_default() += 1;
        }
        let mut watching: HashMap<String, Vec<String>> = HashMap::new();
        for w in store::list_watches(conn, None)? {
            watching.entry(w.task_id).or_default().push(w.what);
        }
        let mut steps = HashMap::new();
        let mut stmt = conn
            .prepare("SELECT parent_id, sum(status = 'done'), count(*) FROM tasks WHERE parent_id IS NOT NULL AND status != 'dropped' GROUP BY parent_id")
            .map_err(db_err)?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?, r.get::<_, u32>(2)?))).map_err(db_err)? {
            let (parent, done, total) = row.map_err(db_err)?;
            steps.insert(parent, (done, total));
        }
        Ok(Facts {
            live,
            session,
            questions,
            asked,
            watching,
            newest_entry: pairs(conn, "SELECT task_id, max(created_at) FROM entries GROUP BY task_id")?,
            newest_session: pairs(conn, "SELECT task_id, max(COALESCE(last_active_at, started_at)) FROM sessions GROUP BY task_id")?,
            // The newest result per task: rows come oldest first, so the last one kept wins.
            last_result: pairs(conn, "SELECT task_id, body FROM entries WHERE kind = 'result' ORDER BY created_at, rowid")?,
            steps,
            abandoned_days: crate::record::cfg_get(conn, "record.abandoned_days").and_then(|d| d.trim().parse().ok()).filter(|d| *d > 0).unwrap_or(DEFAULT_ABANDONED_DAYS),
            now,
        })
    }

    pub fn blocked(&self, task_id: &str) -> bool {
        self.session.get(task_id) == Some(&"blocked")
    }

    pub fn last_worked_at(&self, rec: &TaskRecord) -> String {
        let id = &rec.task.id;
        [Some(&rec.task.updated_at), self.newest_entry.get(id), self.newest_session.get(id)].into_iter().flatten().max().cloned().unwrap_or_default()
    }

    pub fn life(&self, rec: &TaskRecord) -> Life {
        let id = &rec.task.id;
        let waiting = self.asked.contains_key(id) || self.blocked(id) || self.watching.contains_key(id);
        life_of(rec.task.status, rec.on_hold, waiting, self.live.contains_key(id), &self.last_worked_at(rec), self.now, self.abandoned_days)
    }
}

/// A line cut short for a card.
fn clip(text: &str, max: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max { one_line } else { format!("{}…", one_line.chars().take(max).collect::<String>().trim_end()) }
}

const LINE_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct HomeSpace {
    pub id: String,
    pub name: String,
    pub tasks: Vec<HomeTask>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeTask {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub status: Status,
    pub work_state: WorkState,
    pub stands: Option<String>,
    pub next_step: Option<String>,
    pub updated_at: String,
    pub session: Option<&'static str>,
    pub waiting_on: Vec<String>,
    pub open_questions: usize,
    pub life: Life,
    pub on_hold: bool,
    /// Its session waits for a key press in its terminal.
    pub blocked: bool,
    /// The latest result, cut short.
    pub last_result: Option<String>,
    pub steps_done: u32,
    pub steps_total: u32,
    /// Its first session has been asked for and is not up yet.
    pub starting: bool,
    pub start_error: Option<String>,
}

/// Done tasks stay on Home this long.
const DONE_SHOWN_DAYS: i64 = 7;

fn non_empty(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_string())
}

fn recently_done(task: &Task, now: DateTime<Utc>) -> bool {
    let when = task.completed_at.as_deref().unwrap_or(&task.updated_at);
    DateTime::parse_from_rfc3339(when).is_ok_and(|t| now - t.with_timezone(&Utc) < Duration::days(DONE_SHOWN_DAYS))
}

/// When a session's stuck card dates from: its last stop.
fn stuck_since(live: &SessionRow) -> String {
    live.last_stop_at.clone().or(live.last_active_at.clone()).unwrap_or(live.started_at.clone())
}

fn dismissed_stuck_key(task_id: &str) -> String {
    format!("record.dismissed_stuck.{task_id}")
}

/// The owner dismissed this stuck card, and the session has not stopped again since.
fn stuck_dismissed(conn: &Connection, task_id: &str, live: &SessionRow) -> bool {
    crate::record::cfg_get(conn, &dismissed_stuck_key(task_id)).is_some_and(|v| v == stuck_since(live))
}

/// Dismisses Needs you cards: questions, results and guides by entry id, a stuck session by `session:<task id>`.
/// An id that is not there is ignored.
pub fn needs_dismiss(conn: &Connection, entry_ids: &[String]) -> Result<(), String> {
    for id in entry_ids {
        if let Some(task_id) = id.strip_prefix("session:") {
            if let Some(live) = store::live_session(conn, task_id)? {
                crate::record::cfg_set(conn, &dismissed_stuck_key(task_id), &stuck_since(&live))?;
            }
        } else if store::get_entry(conn, id)?.is_some() {
            match store::dismiss_entry(conn, id) {
                Ok(()) => {}
                // An answer or a note is not a card; leave it be.
                Err(e) if e.starts_with("Only a question") => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

/// Asks Herdr once, then builds Home.
pub fn record_home(conn: &Connection, herdr: &dyn Herdr, now: DateTime<Utc>) -> Result<Home, String> {
    record_home_with(conn, herdr.list(), now)
}

/// Home from a Herdr list already in hand (`Err` means Herdr is not running).
pub fn record_home_with(conn: &Connection, herdr_spaces: Result<Vec<HSpace>, String>, now: DateTime<Utc>) -> Result<Home, String> {
    let herdr_up = herdr_spaces.is_ok();
    let herdr_spaces = herdr_spaces.unwrap_or_default();
    let mut facts = Facts::read(conn, &herdr_spaces, now)?;

    let mut spaces: Vec<HomeSpace> = Vec::new();
    let (mut counts, mut archived) = (LifeCounts::default(), 0);
    let mut stuck: Vec<NeedsYou> = Vec::new();
    for rec in store::list_all_records(conn)? {
        let life = facts.life(&rec);
        counts.add(life);
        if rec.archived_at.is_some() {
            archived += 1;
            continue;
        }
        let Some(space) = &rec.space else { continue };
        let id = rec.task.id.clone();
        let blocked = facts.blocked(&id);
        if blocked && let Some(live) = facts.live.get(&id) && !stuck_dismissed(conn, &id, live) {
            stuck.push(NeedsYou {
                kind: "session".to_string(),
                entry_id: format!("session:{id}"),
                task_id: id.clone(),
                slug: rec.slug.clone(),
                space: space.name.clone(),
                title: rec.task.title.clone(),
                body: STUCK_TEXT.to_string(),
                created_at: stuck_since(live),
                options: Vec::new(),
                context: None,
                recommend: None,
                steps: Vec::new(),
                draft: None,
                report: None,
                explained: false,
            });
        }
        let shown = matches!(rec.task.status, Status::Todo | Status::InProgress) || (rec.task.status == Status::Done && recently_done(&rec.task, now));
        if !shown {
            continue;
        }
        let (steps_done, steps_total) = facts.steps.get(&id).copied().unwrap_or((0, 0));
        let task = HomeTask {
            slug: rec.slug.clone(),
            title: rec.task.title.clone(),
            status: rec.task.status,
            work_state: rec.work_state,
            stands: non_empty(&rec.stands),
            next_step: non_empty(&rec.next_step),
            updated_at: rec.task.updated_at.clone(),
            session: if herdr_up { facts.session.get(&id).copied() } else { None },
            waiting_on: facts.watching.remove(&id).unwrap_or_default(),
            open_questions: facts.asked.get(&id).copied().unwrap_or(0),
            life,
            on_hold: rec.on_hold,
            blocked,
            last_result: facts.last_result.get(&id).map(|r| clip(r, LINE_CHARS)),
            steps_done,
            steps_total,
            starting: rec.start_wanted.is_some() && !facts.live.contains_key(&id),
            start_error: rec.start_error.clone(),
            id,
        };
        match spaces.iter_mut().find(|s| s.id == space.id) {
            Some(existing) => existing.tasks.push(task),
            None => spaces.push(HomeSpace { id: space.id.clone(), name: space.name.clone(), tasks: vec![task] }),
        }
    }
    spaces.sort_by_key(|s| s.name.to_lowercase());

    // Not only what no front desk has taken yet: a result or a checklist shown in a chat still waits for the owner here.
    let results = store::unseen_for_owner(conn)?.into_iter();
    let mut needs_you = stuck;
    for e in facts.questions.iter().cloned().chain(results) {
        let Ok(rec) = store::resolve_task(conn, &e.task_id) else { continue };
        needs_you.push(NeedsYou {
            kind: match e.kind {
                EntryKind::Question => "question",
                EntryKind::Draft => "draft",
                EntryKind::Guide => "guide",
                _ => "result",
            }
            .to_string(),
            entry_id: e.id,
            task_id: rec.task.id.clone(),
            slug: rec.slug.clone(),
            space: rec.space.map(|s| s.name).unwrap_or_default(),
            title: rec.task.title,
            body: e.body,
            created_at: e.created_at,
            options: e.options,
            context: e.context,
            recommend: e.recommend,
            steps: e.steps,
            draft: e.draft,
            report: e.report,
            explained: e.explain.is_some(),
        });
    }
    needs_you.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(Home {
        needs_you,
        spaces,
        herdr_up,
        last_checked: crate::record::cfg_get(conn, "record.last_checked"),
        suggestions: offers::open_suggestions(conn)?,
        achievements_waiting: goals::waiting(conn)?,
        counts,
        archived,
        schedule_suggestions: crate::record::schedules::suggestions(conn)?,
        listener_suggestions: crate::desk::listen::with_free(crate::record::listeners::list(conn)?.into_iter().filter(|l| l.state == "suggested").collect()),
    })
}

/// One row of the All work page.
#[derive(Debug, Clone, Serialize)]
pub struct OverviewTask {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub space: String,
    pub life: Life,
    pub archived: bool,
    pub stands: Option<String>,
    pub last_worked_at: String,
    pub created_at: String,
    pub starting: bool,
    pub start_error: Option<String>,
}

/// Every top-level task that has a space, archived ones included, last worked on first.
pub fn record_overview(conn: &Connection, herdr_spaces: &[HSpace], now: DateTime<Utc>) -> Result<Vec<OverviewTask>, String> {
    let facts = Facts::read(conn, herdr_spaces, now)?;
    let mut out: Vec<OverviewTask> = store::list_all_records(conn)?
        .into_iter()
        .map(|rec| OverviewTask {
            starting: rec.start_wanted.is_some() && !facts.live.contains_key(&rec.task.id),
            start_error: rec.start_error.clone(),
            life: facts.life(&rec),
            last_worked_at: facts.last_worked_at(&rec),
            archived: rec.archived_at.is_some(),
            stands: non_empty(&rec.stands),
            space: rec.space.map(|s| s.name).unwrap_or_default(),
            id: rec.task.id,
            slug: rec.slug,
            title: rec.task.title,
            created_at: rec.task.created_at,
        })
        .collect();
    out.sort_by(|a, b| b.last_worked_at.cmp(&a.last_worked_at));
    Ok(out)
}

/// Keeps Herdr's window list for a few seconds, so Home can be asked for often without asking Herdr each time.
pub struct ListCache(Mutex<Option<(Instant, Vec<HSpace>)>>);

const LIST_KEPT: std::time::Duration = std::time::Duration::from_secs(3);

impl Default for ListCache {
    fn default() -> Self {
        ListCache::new()
    }
}

impl ListCache {
    pub const fn new() -> ListCache {
        ListCache(Mutex::new(None))
    }

    /// The kept list when it is fresh, else whatever `fetch` returns (a failure is not kept).
    pub fn get_at(&self, now: Instant, fetch: impl FnOnce() -> Result<Vec<HSpace>, String>) -> Result<Vec<HSpace>, String> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, list)) = kept.as_ref()
            && now.saturating_duration_since(*at) < LIST_KEPT
        {
            return Ok(list.clone());
        }
        let list = fetch()?;
        *kept = Some((now, list.clone()));
        Ok(list)
    }
}

// ---- a task's page ----

#[derive(Debug, Clone, Serialize)]
pub struct TaskPage {
    pub task: Task,
    pub slug: String,
    pub space: Option<String>,
    pub work_state: WorkState,
    pub stands: Option<String>,
    pub next_step: Option<String>,
    pub question: Option<RecordEntry>,
    pub entries: Vec<RecordEntry>,
    pub files: Vec<RecordFile>,
    pub watches: Vec<Watch>,
    pub sessions: Vec<SessionInfo>,
    pub subtasks: Vec<Task>,
    pub life: Life,
    pub on_hold: bool,
    pub archived: bool,
    pub blocked: bool,
    /// 1-3 short lines for Simple: the latest result, else the latest progress, newest first.
    pub summary: Vec<String>,
    /// The draft to review, or the sent one whose files are still to be attached.
    pub draft: Option<RecordEntry>,
    pub starting: bool,
    pub start_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordEntry {
    pub id: String,
    pub kind: String,
    pub body: String,
    pub why: Option<String>,
    pub replaces: Option<String>,
    /// The text of the entry that was replaced, when `replaces` names one.
    pub replaced_body: Option<String>,
    pub source: Option<RecordSource>,
    pub answer_to: Option<String>,
    pub answered: bool,
    pub from_session: bool,
    pub created_at: String,
    pub options: Vec<String>,
    pub context: Option<String>,
    pub recommend: Option<String>,
    pub steps: Vec<GuideStep>,
    pub draft: Option<DraftInfo>,
    pub report: Option<ReportInfo>,
    pub explain: Option<Explanation>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordSource {
    pub id: String,
    pub kind: String,
    pub sender: Option<String>,
    pub received_at: Option<String>,
    pub body: String,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordFile {
    pub id: String,
    pub path: String,
    pub title: String,
    pub summary: String,
    pub created_at: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Watch {
    pub id: String,
    pub what: String,
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    pub since: String,
    pub last_checked: Option<String>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub account: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub end_reason: Option<String>,
    pub live: bool,
    /// An ended session whose conversation can be opened again.
    pub can_resume: bool,
}

fn record_entry(conn: &Connection, e: Entry) -> Result<RecordEntry, String> {
    let source = match &e.source_id {
        Some(id) => store::get_source(conn, id)?.map(|s| RecordSource { id: s.id, kind: s.kind, sender: s.sender, received_at: Some(s.created_at), body: s.body, file_path: s.file_path }),
        None => None,
    };
    // `--replaces` is usually free text; only an entry id has a body to show.
    let replaced_body = match &e.replaces {
        Some(r) => store::get_entry(conn, r)?.map(|old| old.body),
        None => None,
    };
    Ok(RecordEntry {
        answered: matches!(e.kind, EntryKind::Question | EntryKind::Draft) && e.state.as_deref() == Some("answered"),
        from_session: e.session_id.is_some(),
        id: e.id,
        kind: e.kind.as_str().to_string(),
        body: e.body,
        why: e.why,
        replaces: e.replaces,
        replaced_body,
        source,
        answer_to: e.answer_to,
        created_at: e.created_at,
        options: e.options,
        context: e.context,
        recommend: e.recommend,
        steps: e.steps,
        draft: e.draft,
        report: e.report,
        explain: e.explain,
    })
}

const SUMMARY_LINES: usize = 3;

/// What Simple shows as "What was done": the latest result, else the latest progress lines, newest first.
fn summary_of(newest_first: &[Entry]) -> Vec<String> {
    if let Some(result) = newest_first.iter().find(|e| e.kind == EntryKind::Result) {
        return vec![clip(&result.body, LINE_CHARS)];
    }
    newest_first.iter().filter(|e| e.kind == EntryKind::Progress).take(SUMMARY_LINES).map(|e| clip(&e.body, LINE_CHARS)).collect()
}

fn record_file(f: FileRow) -> RecordFile {
    RecordFile { exists: file_exists(&f.path), id: f.id, path: f.path, title: f.title, summary: f.summary, created_at: f.added_at }
}

fn watch(w: WatchRow) -> Watch {
    Watch { id: w.id, what: w.what, kind: w.kind, reference: w.reference, since: w.since, last_checked: w.last_checked, state: "open".to_string() }
}

/// Everything the task page shows. `id` is a task id or slug. Nothing is known about its terminal.
pub fn record_task(conn: &Connection, id: &str) -> Result<TaskPage, String> {
    record_task_with(conn, id, &[], Utc::now())
}

/// The task page, with Herdr's list (empty when Herdr is down) to tell whether its session is stuck.
pub fn record_task_with(conn: &Connection, id: &str, herdr_spaces: &[HSpace], now: DateTime<Utc>) -> Result<TaskPage, String> {
    let rec: TaskRecord = store::resolve_task(conn, id)?;
    let task_id = rec.task.id.clone();
    let mut entries = store::list_entries(conn, &task_id, None)?;
    let summary = summary_of(&entries);
    let facts = Facts::read(conn, herdr_spaces, now)?;
    let (life, blocked) = (facts.life(&rec), facts.blocked(&task_id));
    entries.reverse(); // oldest first
    let entries = entries.into_iter().map(|e| record_entry(conn, e)).collect::<Result<Vec<_>, _>>()?;
    let question = match store::open_questions(conn, Some(&task_id))?.into_iter().next() {
        Some(q) => Some(record_entry(conn, q)?),
        None => None,
    };
    let draft = match store::open_drafts(conn, Some(&task_id))?.into_iter().next() {
        Some(d) => Some(record_entry(conn, d)?),
        None => None,
    };
    let starting = rec.start_wanted.is_some() && !facts.live.contains_key(&task_id);
    let subtasks = tasks::list_tasks(conn, true).map_err(db_err)?.into_iter().filter(|t| t.parent_id.as_deref() == Some(task_id.as_str())).collect();
    Ok(TaskPage {
        slug: rec.slug,
        space: rec.space.map(|s| s.name),
        work_state: rec.work_state,
        stands: non_empty(&rec.stands),
        next_step: non_empty(&rec.next_step),
        question,
        entries,
        files: store::list_files(conn, &task_id)?.into_iter().map(record_file).collect(),
        watches: store::list_watches(conn, Some(&task_id))?.into_iter().map(watch).collect(),
        sessions: store::sessions_for_task(conn, &task_id)?
            .into_iter()
            .map(|s| SessionInfo {
                live: s.ended_at.is_none(),
                can_resume: s.ended_at.is_some() && s.claude_session_id.as_deref().is_some_and(|c| !c.is_empty()),
                id: s.id,
                account: s.account.unwrap_or_default(),
                started_at: s.started_at,
                ended_at: s.ended_at,
                end_reason: s.end_reason,
            })
            .collect(),
        subtasks,
        life,
        on_hold: rec.on_hold,
        archived: rec.archived_at.is_some(),
        blocked,
        summary,
        draft,
        starting,
        start_error: rec.start_error,
        task: rec.task,
    })
}

// ---- acting ----

fn app_ctx<'a>(conn: &'a Connection, herdr: &'a dyn Herdr, data_dir: &Path) -> Ctx<'a> {
    Ctx { conn, herdr, task_env: None, desk_env: None, rules_env: None, data_dir: data_dir.to_path_buf(), cwd: data_dir.to_path_buf(), stdin: None }
}

/// The same as `unpack answer <question> <text>`: records the answer and hands it to the task's session.
pub fn record_answer(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, question_id: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Write the answer first.".to_string());
    }
    let open = store::get_entry(conn, question_id)?.is_some_and(|q| q.kind == EntryKind::Question && q.state.as_deref() == Some("open"));
    if !open {
        return Err("That question is not open any more.".to_string());
    }
    cli::answer_question(&app_ctx(conn, herdr, data_dir), question_id, || Ok(text.to_string())).map(|_| ())
}

/// The owner's decision on a draft: `send`, `self`, `change`, `skip`, or `attached` once the files are added by hand.
/// Everything but `attached` is recorded as an answer and handed to the task's session, as for a question.
pub fn draft_decide(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, entry_id: &str, action: &str, text: Option<&str>) -> Result<(), String> {
    const GONE: &str = "That draft is not waiting any more.";
    let entry = store::get_entry(conn, entry_id)?.filter(|e| e.kind == EntryKind::Draft && e.state.as_deref() == Some("open")).ok_or(GONE)?;
    let mut info = entry.draft.clone().ok_or(GONE)?;
    let (from, mut body) = (info.stage.clone(), entry.body.clone());
    let answer = match action {
        "attached" if from == "attach" => None,
        _ if from != "review" => return Err("That draft has been decided already.".to_string()),
        "send" => Some(match text.map(|t| t.replace("\r\n", "\n").trim().to_string()) {
            Some(t) if t.is_empty() => return Err("The message is empty.".to_string()),
            Some(t) if t != body => {
                body = t;
                format!("Send this version instead, exactly as written:\n\n{body}")
            }
            _ => "Send it as written.".to_string(),
        }),
        "self" => Some("I sent it myself. Do not send it.".to_string()),
        "change" => {
            let change = text.map(str::trim).filter(|t| !t.is_empty()).ok_or("Write what to change first.")?;
            Some(format!("Do not send it yet. Change this: {change}"))
        }
        "skip" => Some("Do not send it.".to_string()),
        "attached" => return Err("Send the draft first.".to_string()),
        other => return Err(format!("Unknown action {other:?}; use send, self, change, skip or attached.")),
    };
    let attach = action == "send" && info.files_by == "owner" && !info.files.is_empty();
    info.stage = if attach { "attach" } else { "done" }.to_string();
    let stored = serde_json::to_string(&info).map_err(|e| format!("Could not store that: {e}"))?;
    // One statement that only moves a draft still at the stage just read, so two clicks cannot decide it twice.
    let moved = conn
        .execute(
            "UPDATE entries SET body = ?2, state = ?3, data = json_set(data, '$.draft', json(?4)), delivered_at = coalesce(delivered_at, ?6)
             WHERE id = ?1 AND state = 'open' AND json_extract(data, '$.draft.stage') = ?5",
            rusqlite::params![entry_id, body, if attach { "open" } else { "answered" }, stored, from, crate::models::now_iso()],
        )
        .map_err(db_err)?;
    if moved == 0 {
        return Err(GONE.to_string());
    }
    let Some(answer) = answer else { return Ok(()) };
    if body != entry.body
        && let Some(edited) = store::get_entry(conn, entry_id)?
    {
        store::index_draft(conn, &edited)?;
    }
    store::add_entry(
        conn,
        &store::NewEntry { task_id: &entry.task_id, kind: EntryKind::Answer, body: &answer, why: None, replaces: None, source_id: None, answer_to: Some(entry_id), session_id: None },
    )?;
    let rec = store::resolve_task(conn, &entry.task_id)?;
    cli::hand_over(&app_ctx(conn, herdr, data_dir), &rec);
    Ok(())
}

/// Marks a result or a guide as seen, so Home and the front desk list stop showing it.
pub fn record_seen(conn: &Connection, entry_id: &str) -> Result<(), String> {
    match store::get_entry(conn, entry_id)? {
        Some(e) if matches!(e.kind, EntryKind::Result | EntryKind::Guide) => store::mark_seen(conn, entry_id),
        Some(_) => Err("Only a result can be marked as seen; a question is answered.".to_string()),
        None => Err("That entry does not exist.".to_string()),
    }
}

/// Records something from the owner for the task and hands it to its session, as `unpack tell` does. Says what was done.
fn tell(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, rec: &TaskRecord, text: &str) -> Result<String, String> {
    store::add_entry(conn, &store::NewEntry { task_id: &rec.task.id, kind: EntryKind::Ask, body: text, why: None, replaces: None, source_id: None, answer_to: None, session_id: None })?;
    Ok(match session::deliver(conn, herdr, rec, data_dir, Utc::now()) {
        Ok(how) => how.to_string(),
        Err(e) => format!("kept for when its session opens ({e})"),
    })
}

/// The owner's message straight to a task. Returns what was done: "nudged", "opened", ...
pub fn record_tell(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, task_id: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Write the message first.".to_string());
    }
    let rec = store::resolve_task(conn, task_id)?;
    tell(conn, herdr, data_dir, &rec, text)
}

pub fn record_archive(conn: &Connection, task_id: &str, archived: bool) -> Result<(), String> {
    store::set_archived(conn, &store::resolve_task(conn, task_id)?.task.id, archived)
}

/// Holding a task parks its session when that session is idle.
pub fn record_hold(conn: &Connection, herdr: &dyn Herdr, task_id: &str, on: bool) -> Result<(), String> {
    session::hold(conn, herdr, &store::resolve_task(conn, task_id)?, on).map(|_| ())
}

/// Ticks a step of a guide. When the last one is ticked, the task is told the owner finished.
pub fn guide_tick(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, entry_id: &str, index: usize, done: bool) -> Result<(), String> {
    let Some(title) = store::guide_tick(conn, entry_id, index, done)? else { return Ok(()) };
    store::mark_seen(conn, entry_id)?; // every step is ticked: it no longer waits for the owner
    let task_id = store::get_entry(conn, entry_id)?.map(|e| e.task_id).ok_or("That guide does not exist.")?;
    let rec = store::resolve_task(conn, &task_id)?;
    tell(conn, herdr, data_dir, &rec, &format!("The owner finished the steps in \"{title}\".")).map(|_| ())
}

/// The task's live session and what Herdr says it is doing now (asked fresh, never from a kept list).
fn live_terminal(conn: &Connection, herdr: &dyn Herdr, task_id: &str) -> Result<(String, Option<&'static str>), String> {
    let rec = store::resolve_task(conn, task_id)?;
    let live = store::live_session(conn, &rec.task.id)?.ok_or("This task has no open session.")?;
    let terminal = live.terminal.clone().filter(|t| !t.is_empty()).ok_or("Its session is still starting.")?;
    let state = session::live_state(&herdr.list()?, &live, Utc::now());
    Ok((terminal, state))
}

/// The last lines on the screen of the task's session.
pub fn session_screen(conn: &Connection, herdr: &dyn Herdr, task_id: &str) -> Result<String, String> {
    let (terminal, state) = live_terminal(conn, herdr, task_id)?;
    if state.is_none() {
        return Err("Its terminal is gone.".to_string());
    }
    herdr.read(&terminal)
}

/// Answers a session that waits in its terminal: `yes` (Enter), `no` (Esc), `type` (the owner's words), or `focus` (show its tab).
/// Yes and No are pressed only while it waits for a key, so a stray click never presses Enter in a working session.
pub fn session_reply(conn: &Connection, herdr: &dyn Herdr, task_id: &str, how: &str, text: Option<&str>) -> Result<(), String> {
    let (terminal, state) = live_terminal(conn, herdr, task_id)?;
    let Some(state) = state else { return Err("Its terminal is gone.".to_string()) };
    match how {
        "yes" | "no" => {
            if state != "blocked" {
                return Err("The session is not waiting for a key press now, so nothing was pressed.".to_string());
            }
            herdr.keys(&terminal, &[if how == "yes" { "enter" } else { "esc" }])
        }
        "type" => {
            let text = text.map(str::trim).filter(|t| !t.is_empty()).ok_or("Write the reply first.")?;
            if !matches!(state, "blocked" | "idle") {
                return Err("The session is working. Wait until it stops, or send a message to the task.".to_string());
            }
            herdr.send(&terminal, text)
        }
        "focus" => herdr.focus(&terminal),
        other => Err(format!("Unknown reply {other:?}; use yes, no, type or focus.")),
    }
}

/// `open`, `park`, `done` or `drop` for a task's session. Returns the line `unpack` would print.
pub fn record_session(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, task_id: &str, action: &str, session_id: Option<&str>) -> Result<String, String> {
    let ctx = app_ctx(conn, herdr, data_dir);
    let run = |args: &[&str]| {
        let out = cli::run(&ctx, &args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        if out.code == 0 { Ok(out.text) } else { Err(out.text) }
    };
    match action {
        "open" => run(&["open", task_id]),
        "resume" => run(&["open", task_id, "--resume", session_id.ok_or("Say which earlier conversation to open.")?]),
        "park" => run(&["park", task_id]),
        "drop" => run(&["close", task_id, "--dropped"]),
        // The owner decides a task is done; nobody has to have reported on it.
        "done" => {
            let rec = store::resolve_task(conn, task_id)?;
            session::finish(conn, herdr, &rec, false, data_dir).map(|w| cli::closed_text(&w))
        }
        other => Err(format!("Unknown action {other:?}; use open, resume, park, done or drop.")),
    }
}

// ---- logins ----

/// Moves the task's open session to another login (see `record::switch`). Returns one plain line.
pub fn task_switch_account(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, task_id: &str, account: &str) -> Result<String, String> {
    crate::record::switch::switch_account(conn, herdr, data_dir, task_id, account, Utc::now())
}

/// Moves every idle session on another login to `account`, one after the other. One line each.
pub fn sessions_switch_all(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, account: &str) -> Result<Vec<String>, String> {
    crate::record::switch::switch_all(conn, herdr, data_dir, account, Utc::now(), &crate::record::switch::Sleeper)
}

// ---- search and achievements ----

pub fn record_search(conn: &Connection, query: &str, kinds: &[String], limit: usize) -> Result<Vec<RichHit>, String> {
    crate::record::search::search_rich(conn, query, kinds, limit.clamp(1, 200))
}

/// What the Achievements screen shows: goals (suggested, active, done lately) and achievements (suggested, kept).
#[derive(Debug, Clone, Serialize)]
pub struct AchievementsPage {
    pub goals: Vec<GoalRow>,
    pub achievements: Vec<AchievementRow>,
}

pub fn achievements(conn: &Connection) -> Result<AchievementsPage, String> {
    Ok(AchievementsPage { goals: goals::goals_page(conn)?, achievements: goals::list_achievements(conn)? })
}

// ---- files ----

/// True for a path on another machine (`\\\\host\\share` or `//host/share`). Touching one sends the owner's Windows sign-in to that machine.
pub fn is_network_path(path: &str) -> bool {
    let p = path.trim();
    p.starts_with("\\\\") || p.starts_with("//")
}

/// Whether a file is there, without ever reaching out to a network share.
pub fn file_exists(path: &str) -> bool {
    !is_network_path(path) && Path::new(path).exists()
}

// ---- the commands the screen calls ----

pub mod cmd {
    use super::*;
    use crate::commands::{lock_db, AppState};
    use crate::record::explain;
    use crate::record::herdr_tui::pick_herdr;
    use tauri::State;

    type CmdResult<T> = Result<T, String>;

    /// Herdr's list, kept for a few seconds and shared by Home, the task page, All work and the front desk list.
    pub(crate) static HERDR_LIST: ListCache = ListCache::new();

    /// Herdr's list can take a while when it hangs, so it is fetched off the async threads and before the database is locked.
    pub(crate) async fn herdr_list(state: &State<'_, AppState>) -> CmdResult<Result<Vec<HSpace>, String>> {
        let herdr = pick_herdr(&*lock_db(&state.db)?);
        tauri::async_runtime::spawn_blocking(move || HERDR_LIST.get_at(Instant::now(), || herdr.list())).await.map_err(|e| e.to_string())
    }

    #[tauri::command]
    pub async fn record_home(state: State<'_, AppState>) -> CmdResult<Home> {
        let spaces = herdr_list(&state).await?;
        record_home_with(&*lock_db(&state.db)?, spaces, Utc::now())
    }

    #[tauri::command]
    pub async fn record_task(state: State<'_, AppState>, id: String) -> CmdResult<TaskPage> {
        let spaces = herdr_list(&state).await?.unwrap_or_default();
        super::record_task_with(&*lock_db(&state.db)?, &id, &spaces, Utc::now())
    }

    #[tauri::command]
    pub async fn record_overview(state: State<'_, AppState>) -> CmdResult<Vec<OverviewTask>> {
        let spaces = herdr_list(&state).await?.unwrap_or_default();
        super::record_overview(&*lock_db(&state.db)?, &spaces, Utc::now())
    }

    #[tauri::command]
    pub fn record_archive(state: State<'_, AppState>, task_id: String, archived: bool) -> CmdResult<()> {
        super::record_archive(&*lock_db(&state.db)?, &task_id, archived)
    }

    /// Runs `work` with its own connection off the async threads, so talking to Herdr never holds the app's lock.
    async fn with_herdr<T: Send + 'static>(state: &State<'_, AppState>, work: impl FnOnce(&Connection, &Path) -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
        let data_dir = state.data_dir.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let conn = crate::db::open(&data_dir.join("tasks.db")).map_err(db_err)?;
            work(&conn, &data_dir)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[tauri::command]
    pub async fn record_tell(state: State<'_, AppState>, task_id: String, text: String) -> CmdResult<String> {
        with_herdr(&state, move |conn, data_dir| super::record_tell(conn, pick_herdr(conn).as_ref(), data_dir, &task_id, &text)).await
    }

    #[tauri::command]
    pub async fn record_hold(state: State<'_, AppState>, task_id: String, on: bool) -> CmdResult<()> {
        with_herdr(&state, move |conn, _| super::record_hold(conn, pick_herdr(conn).as_ref(), &task_id, on)).await
    }

    /// Moves a task's open session to another login. Takes up to a few minutes, so it never holds the app's lock.
    #[tauri::command]
    pub async fn task_switch_account(state: State<'_, AppState>, task_id: String, account: String) -> CmdResult<String> {
        with_herdr(&state, move |conn, data_dir| super::task_switch_account(conn, pick_herdr(conn).as_ref(), data_dir, &task_id, &account)).await
    }

    /// Moves every idle session that is on another login to `account`; one line each.
    #[tauri::command]
    pub async fn sessions_switch_all(state: State<'_, AppState>, account: String) -> CmdResult<Vec<String>> {
        with_herdr(&state, move |conn, data_dir| super::sessions_switch_all(conn, pick_herdr(conn).as_ref(), data_dir, &account)).await
    }

    #[tauri::command]
    pub async fn guide_tick(state: State<'_, AppState>, entry_id: String, index: usize, done: bool) -> CmdResult<()> {
        with_herdr(&state, move |conn, data_dir| super::guide_tick(conn, pick_herdr(conn).as_ref(), data_dir, &entry_id, index, done)).await
    }

    #[tauri::command]
    pub async fn session_screen(state: State<'_, AppState>, task_id: String) -> CmdResult<String> {
        with_herdr(&state, move |conn, _| super::session_screen(conn, pick_herdr(conn).as_ref(), &task_id)).await
    }

    #[tauri::command]
    pub async fn session_reply(state: State<'_, AppState>, task_id: String, how: String, text: Option<String>) -> CmdResult<()> {
        with_herdr(&state, move |conn, _| super::session_reply(conn, pick_herdr(conn).as_ref(), &task_id, &how, text.as_deref())).await
    }

    #[tauri::command]
    pub async fn record_answer(state: State<'_, AppState>, question_id: String, text: String) -> CmdResult<()> {
        let data_dir = state.data_dir.clone();
        let path = data_dir.join("tasks.db");
        // A fresh connection, so the slow hand-over to the session does not hold the app's lock.
        tauri::async_runtime::spawn_blocking(move || {
            let conn = crate::db::open(&path).map_err(db_err)?;
            super::record_answer(&conn, pick_herdr(&conn).as_ref(), &data_dir, &question_id, &text)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[tauri::command]
    pub async fn draft_decide(state: State<'_, AppState>, entry_id: String, action: String, text: Option<String>) -> CmdResult<()> {
        with_herdr(&state, move |conn, data_dir| super::draft_decide(conn, pick_herdr(conn).as_ref(), data_dir, &entry_id, &action, text.as_deref())).await
    }

    /// One short Claude call that explains a question or a draft, stored with the entry. The database is not locked while it runs.
    #[tauri::command]
    pub async fn question_explain(state: State<'_, AppState>, entry_id: String, again: bool) -> CmdResult<Explanation> {
        let prepared = explain::prepare(&*lock_db(&state.db)?, &entry_id, again)?;
        let request = match prepared {
            explain::Prepared::Stored(found) => return Ok(found),
            explain::Prepared::Ask(request) => request,
        };
        let found = explain::ask(&request, &state.data_dir).await?;
        explain::keep(&*lock_db(&state.db)?, &entry_id, &found)?;
        Ok(found)
    }

    #[tauri::command]
    pub fn record_seen(state: State<'_, AppState>, entry_id: String) -> CmdResult<()> {
        super::record_seen(&*lock_db(&state.db)?, &entry_id)
    }

    /// Dismisses Needs you cards (one or many). Unknown ids are ignored.
    #[tauri::command]
    pub fn needs_dismiss(state: State<'_, AppState>, entry_ids: Vec<String>) -> CmdResult<()> {
        super::needs_dismiss(&*lock_db(&state.db)?, &entry_ids)
    }

    #[tauri::command]
    pub fn record_search(state: State<'_, AppState>, query: String, kinds: Vec<String>, limit: usize) -> CmdResult<Vec<RichHit>> {
        super::record_search(&*lock_db(&state.db)?, &query, &kinds, limit)
    }

    #[tauri::command]
    pub fn achievements_list(state: State<'_, AppState>) -> CmdResult<AchievementsPage> {
        super::achievements(&*lock_db(&state.db)?)
    }

    /// `input.id` empty adds a new achievement (kept at once); otherwise it edits that one.
    #[tauri::command]
    pub fn achievement_save(state: State<'_, AppState>, input: AchievementInput) -> CmdResult<AchievementRow> {
        let conn = lock_db(&state.db)?;
        let id = goals::save_achievement(&conn, &input)?;
        goals::get_achievement(&conn, &id)
    }

    #[tauri::command]
    pub fn achievement_decide(state: State<'_, AppState>, id: String, keep: bool) -> CmdResult<()> {
        goals::decide_achievement(&*lock_db(&state.db)?, &id, keep)
    }

    /// A suggested goal becomes active (keep) or dropped.
    #[tauri::command]
    pub fn goal_decide(state: State<'_, AppState>, id: String, keep: bool) -> CmdResult<()> {
        goals::decide_goal(&*lock_db(&state.db)?, &id, keep)
    }

    #[tauri::command]
    pub fn goal_set_state(app: State<'_, AppState>, id: String, state: String) -> CmdResult<()> {
        // The screen sends the goal's new state as `state`, so the app handle has another name.
        goals::set_goal_state(&*lock_db(&app.db)?, &id, &state)
    }

    #[tauri::command]
    pub fn suggestion_decide(state: State<'_, AppState>, id: String, add: bool) -> CmdResult<Option<String>> {
        offers::decide_suggestion(&*lock_db(&state.db)?, &id, add)
    }

    #[tauri::command]
    pub async fn record_session(state: State<'_, AppState>, task_id: String, action: String, session_id: Option<String>) -> CmdResult<String> {
        let data_dir = state.data_dir.clone();
        let path = data_dir.join("tasks.db");
        tauri::async_runtime::spawn_blocking(move || {
            let conn = crate::db::open(&path).map_err(db_err)?;
            super::record_session(&conn, pick_herdr(&conn).as_ref(), &data_dir, &task_id, &action, session_id.as_deref())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// `task_id` lets a path that is not full be looked for in that task's folders (see `files::task_folders`).
    #[tauri::command]
    pub async fn read_file(state: State<'_, AppState>, path: String, task_id: Option<String>) -> CmdResult<crate::files::FileView> {
        let relative = !std::path::Path::new(path.trim()).is_absolute();
        let search = match (&task_id, relative) {
            (Some(id), true) => crate::files::task_folders(&*lock_db(&state.db)?, id),
            _ => Vec::new(),
        };
        tauri::async_runtime::spawn_blocking(move || crate::files::read_file(&path, &search)).await.map_err(|e| e.to_string())?
    }
}

#[cfg(test)]
#[path = "record_view_tests.rs"]
mod tests;
