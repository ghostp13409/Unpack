//! What the app looks at every two seconds: new things for each front desk, new permission
//! requests, whether the database changed, and (at most once a minute) a tidy-up of idle sessions.

use super::emit_event;
use super::launch::update_body;
use super::permission::{deny_all_pending, permission_event_body, unannounced, unclosed};
use super::store::{append_event, list_open, DeskEvent};
use crate::record::herdr::Herdr;
use crate::record::herdr_tui::pick_herdr;
use crate::record::store::{resolve_task, take_undelivered, EntryKind, Side};
use crate::record::{db_err, session};
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

const EVERY: std::time::Duration = std::time::Duration::from_secs(2);
/// Due schedules are looked for at most this often.
const SCHEDULES_EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// Starts the two-second look for as long as the app runs. It has its own connection, so it never holds the app's.
pub fn spawn(app: AppHandle, data_dir: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let conn = match crate::db::open(&data_dir.join("tasks.db")) {
            Ok(c) => c,
            Err(e) => return log::warn!("front desk poll: {e}"),
        };
        // No process of ours survives an app restart, so nothing can still be waiting for an answer.
        let _ = deny_all_pending(&conn);
        let shared = Arc::new(Mutex::new((conn, PollState { data_dir: Some(data_dir), ..Default::default() })));
        // Schedules run only while the app is open: an interval counts from here, and a daily time missed before this runs once.
        let app_start = Utc::now();
        let mut last_schedule_look: Option<std::time::Instant> = None;
        let mut last_listen_look: Option<std::time::Instant> = None;
        if let Ok(guard) = shared.lock()
            && let Err(e) = crate::record::listeners::offer_ready_made(&guard.0, app_start)
        {
            log::warn!("message watch: {e}");
        }
        loop {
            tokio::time::sleep(EVERY).await;
            let for_tick = shared.clone();
            let looked = tauri::async_runtime::spawn_blocking(move || {
                let mut guard = for_tick.lock().unwrap_or_else(|e| e.into_inner());
                let (conn, state) = &mut *guard;
                let herdr = pick_herdr(conn);
                tick(conn, herdr.as_ref(), Utc::now(), state)
            })
            .await;
            match looked {
                Ok(Ok(t)) => {
                    t.events.iter().for_each(|ev| emit_event(&app, ev));
                    if t.changed {
                        let _ = app.emit("record-changed", ());
                    }
                }
                Ok(Err(e)) => log::warn!("front desk poll: {e}"),
                Err(e) => log::warn!("front desk poll: {e}"),
            }
            if last_schedule_look.is_none_or(|at| at.elapsed() >= SCHEDULES_EVERY) {
                last_schedule_look = Some(std::time::Instant::now());
                run_due_schedules(&app, &shared, app_start).await;
            }
            // Message watch runs on its own task: a slow check never holds up this loop.
            if last_listen_look.is_none_or(|at| at.elapsed() >= super::listen::EVERY) {
                last_listen_look = Some(std::time::Instant::now());
                super::listen::look(&app);
            }
        }
    });
}

/// One small query on the poll's own connection for the schedules that are due, then each is sent in turn. A desk that is busy
/// or open in Herdr leaves its schedule due, so the next look tries again; a schedule is never queued twice.
async fn run_due_schedules(app: &AppHandle, shared: &Arc<Mutex<(Connection, PollState)>>, app_start: DateTime<Utc>) {
    let shared = shared.clone();
    let due = tauri::async_runtime::spawn_blocking(move || {
        let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        crate::record::schedules::due(&guard.0, Utc::now(), app_start)
    })
    .await;
    match due {
        Ok(Ok(ids)) => {
            for id in ids {
                match super::schedules::run_schedule(app, &id).await {
                    Ok(super::schedules::Outcome::Waiting(why)) => log::info!("schedule {id} waits: {why}"),
                    Ok(super::schedules::Outcome::Failed(why)) => log::warn!("schedule {id}: {why}"),
                    Ok(super::schedules::Outcome::Sent) => {}
                    Err(e) => log::warn!("schedule {id}: {e}"),
                }
            }
        }
        Ok(Err(e)) => log::warn!("schedules: {e}"),
        Err(e) => log::warn!("schedules: {e}"),
    }
}

/// The tidy-up of idle sessions is tried this often from here (the sweep itself also rations itself).
const SWEEP_EVERY: i64 = 60;

#[derive(Default)]
pub struct PollState {
    last_version: Option<i64>,
    last_sweep: Option<DateTime<Utc>>,
    last_stamp: Option<String>,
    /// Where a new task's session is started from; `None` starts nothing.
    pub data_dir: Option<PathBuf>,
}

/// A short text that changes whenever something a screen shows from the record changes (tasks, entries, sessions, files, watches,
/// goals, achievements, dismissed cards).
pub fn record_stamp(conn: &Connection) -> String {
    conn.query_row(
        "SELECT (SELECT count(*) || ':' || coalesce(max(updated_at), '') || ':' || coalesce(sum(length(work_state) + length(stands) + length(next_step) + (status = 'done')), 0)
                    || ':' || coalesce(sum(archived_at IS NOT NULL), 0) || ':' || coalesce(sum(on_hold), 0)
                    || ':' || count(start_wanted) || ':' || coalesce(sum(length(start_error)), 0) FROM tasks)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(delivered_at IS NULL), 0) || ':' || coalesce(sum(state = 'open'), 0) || ':' || coalesce(sum(state = 'seen'), 0)
                    || ':' || coalesce(sum(length(data)), 0) || ':' || coalesce(sum(state = 'dismissed'), 0) FROM entries)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(ended_at IS NULL), 0) FROM sessions)
             || '|' || (SELECT count(*) FROM files) || '|' || (SELECT count(*) || ':' || coalesce(sum(state = 'open'), 0) FROM watches)
             || '|' || (SELECT count(*) FROM notes)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(state = 'open'), 0) FROM suggestions)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(status = 'suggested'), 0) || ':' || coalesce(sum(status = 'kept'), 0) || ':' || coalesce(sum(length(title) + length(background) + length(value)), 0) || ':' || coalesce(max(happened_on), '')
                    || ':' || coalesce(sum(status = 'win'), 0) || ':' || coalesce(sum(length(summary) + length(did) + length(helped) + length(metrics) + length(links) + length(coalesce(goal_id, '')) + length(coalesce(started_on, ''))), 0) FROM achievements)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(length(state)), 0) || ':' || coalesce(max(updated_at), '') || ':' || (SELECT count(*) FROM goal_tasks) FROM goals)
             || '|' || (SELECT count(*) || ':' || coalesce(max(value), '') FROM settings WHERE key LIKE 'record.dismissed_stuck.%')
             || '|' || (SELECT count(*) || ':' || coalesce(sum(state = 'suggested'), 0) || ':' || coalesce(sum(state = 'on'), 0) || ':' || coalesce(max(last_run_at), '') || ':' || coalesce(sum(length(title) + length(prompt)), 0) FROM schedules)
             || '|' || (SELECT count(*) || ':' || coalesce(sum(state = 'suggested'), 0) || ':' || coalesce(sum(state = 'on'), 0) || ':' || coalesce(max(last_check_at), '') || ':' || coalesce(sum(wakes), 0)
                    || ':' || coalesce(sum(length(title) + length(people) + length(words) + length(note) + length(coalesce(last_status, ''))), 0) || ':' || (SELECT count(*) FROM listener_pending) FROM listeners)
             || '|' || coalesce((SELECT value FROM settings WHERE key = 'record.last_checked'), '')",
        [],
        |r| r.get(0),
    )
    .unwrap_or_default()
}

pub struct Tick {
    /// Stored events to send to the screen.
    pub events: Vec<DeskEvent>,
    /// The database changed since the last look (by anyone), so the screens should reload.
    pub changed: bool,
}

/// One look. Does the writes itself and returns what the screen should be told.
pub fn tick(conn: &Connection, herdr: &dyn Herdr, now: DateTime<Utc>, st: &mut PollState) -> Result<Tick, String> {
    let version: i64 = conn.query_row("PRAGMA data_version", [], |r| r.get(0)).map_err(db_err)?;
    let moved = st.last_version.is_some_and(|v| v != version);

    let mut events = desk_updates(conn)?;
    for p in unannounced(conn)? {
        if let Some(desk) = &p.desk_id {
            events.push(append_event(conn, desk, "permission", &permission_event_body(&p))?);
        }
    }
    // A request that timed out, or was denied when the app started, still has an open card: close it.
    for p in unclosed(conn)? {
        if let Some(desk) = &p.desk_id {
            let decision = if p.state == "allowed" { "allow" } else { "deny" };
            events.push(append_event(conn, desk, "permission_done", &serde_json::json!({"id": p.id, "decision": decision}))?);
        }
    }

    // New tasks that wait for a session, one per look, whether or not a front desk is open.
    let mut starting = false;
    if let Some(data_dir) = &st.data_dir
        && session::start_is_wanted(conn)
    {
        starting = true;
        if let Err(e) = session::start_wanted(conn, herdr, data_dir, now, 1) {
            log::warn!("starting a new task: {e}");
        }
    }

    let mut swept = false;
    if st.last_sweep.is_none_or(|at| now - at >= Duration::seconds(SWEEP_EVERY)) {
        st.last_sweep = Some(now);
        swept = session::sweep(conn, herdr, now, false).is_ok_and(|done| !done.is_empty());
    }
    // Read after our own writes, so they are not mistaken for someone else's next time.
    st.last_version = conn.query_row("PRAGMA data_version", [], |r| r.get(0)).ok();
    // A chat that is talking writes lines all the time; screens reload only when the record itself moved.
    let stamp = if moved || swept || starting || !events.is_empty() || st.last_stamp.is_none() { Some(record_stamp(conn)) } else { None };
    let changed = !events.is_empty() || swept || matches!((&stamp, &st.last_stamp), (Some(new), Some(old)) if new != old);
    if stamp.is_some() {
        st.last_stamp = stamp;
    }
    Ok(Tick { events, changed })
}

/// Takes what is waiting for each open desk's tasks and stores it as `update` events.
fn desk_updates(conn: &Connection) -> Result<Vec<DeskEvent>, String> {
    let open: Vec<String> = list_open(conn)?.into_iter().map(|d| d.id).collect();
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let mut by_desk: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare("SELECT id, desk_id FROM tasks WHERE desk_id IS NOT NULL").map_err(db_err)?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(db_err)? {
        let (task, desk) = row.map_err(db_err)?;
        if open.contains(&desk) {
            by_desk.entry(desk).or_default().push(task);
        }
    }
    let mut events = Vec::new();
    for desk in &open {
        let Some(tasks) = by_desk.get(desk) else { continue };
        for e in take_undelivered(conn, Side::Desk, tasks)? {
            let rec = resolve_task(conn, &e.task_id)?;
            let kind = match e.kind {
                EntryKind::Question => "question",
                EntryKind::Draft => "draft",
                EntryKind::Guide => "guide",
                _ => "report",
            };
            let space = rec.space.map(|s| s.name).unwrap_or_default();
            let mut body = update_body(&rec.task.id, &rec.slug, &space, &rec.task.title, &e.id, kind, &e.body, &e.options);
            body["context"] = serde_json::json!(e.context);
            body["recommend"] = serde_json::json!(e.recommend);
            body["steps"] = serde_json::json!(e.steps);
            body["draft"] = serde_json::json!(e.draft);
            body["report"] = serde_json::json!(e.report);
            events.push(append_event(conn, desk, "update", &body)?);
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, open_memory};
    use crate::desk::permission::{add, decide, Decision};
    use crate::desk::store::{close, create, history};
    use crate::record::herdr::fake::FakeHerdr;
    use crate::record::store::{add_entry, create_task, set_desk, EntryKind, NewEntry};
    use chrono::Duration;
    use serde_json::json;

    fn entry<'a>(task_id: &'a str, kind: EntryKind, body: &'a str) -> NewEntry<'a> {
        NewEntry { task_id, kind, body, why: None, replaces: None, source_id: None, answer_to: None, session_id: None }
    }

    fn tick_now(conn: &Connection, st: &mut PollState) -> Tick {
        tick(conn, &FakeHerdr::default(), Utc::now(), st).unwrap()
    }

    #[test]
    fn results_and_questions_for_a_desks_tasks_become_update_events() {
        let conn = open_memory().unwrap();
        let (d1, d2) = (create(&conn, None, None).unwrap(), create(&conn, None, None).unwrap());
        let a = create_task(&conn, "Platform", "Fix the importer").unwrap();
        let b = create_task(&conn, "Observability", "Alert rules").unwrap();
        set_desk(&conn, &a.task.id, &d1.id).unwrap();
        set_desk(&conn, &b.task.id, &d2.id).unwrap();
        let q = add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
        add_entry(&conn, &entry(&b.task.id, EntryKind::Result, "Rules are live.")).unwrap();
        add_entry(&conn, &entry(&b.task.id, EntryKind::Progress, "not for the desk")).unwrap();

        let mut st = PollState::default();
        let t = tick_now(&conn, &mut st);
        assert_eq!(t.events.len(), 2);
        let for_d1 = t.events.iter().find(|e| e.desk_id == d1.id).unwrap();
        assert_eq!(for_d1.kind, "update");
        assert!(for_d1.seq > 0);
        assert_eq!(
            for_d1.body,
            json!({"task_id": a.task.id, "slug": "fix-the-importer", "space": "Platform", "title": "Fix the importer", "entry_id": q.id, "entry_kind": "question", "body": "Keep bad rows?", "options": [], "context": null, "recommend": null, "steps": [], "draft": null, "report": null})
        );
        let for_d2 = t.events.iter().find(|e| e.desk_id == d2.id).unwrap();
        assert_eq!((for_d2.body["entry_kind"].as_str(), for_d2.body["body"].as_str(), for_d2.body["space"].as_str()), (Some("report"), Some("Rules are live."), Some("Observability")));
        assert_eq!(history(&conn, &d1.id).unwrap().len(), 1, "stored for the chat history");
        assert!(t.changed, "taking an item changes what Home shows");

        let again = tick_now(&conn, &mut st);
        assert!(again.events.is_empty(), "each item is handed out once");
        assert!(!again.changed);
    }

    #[test]
    fn a_guide_and_a_question_carry_their_extra_parts() {
        use crate::record::store::{set_entry_context, set_guide_steps, GuideStep};
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        let a = create_task(&conn, "Observability", "Alert rules").unwrap();
        set_desk(&conn, &a.task.id, &d.id).unwrap();
        let q = add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Turn them on now?")).unwrap();
        set_entry_context(&conn, &q.id, Some("Jordan asked for Friday."), Some("Yes")).unwrap();
        let g = add_entry(&conn, &entry(&a.task.id, EntryKind::Guide, "Turn on the alerts")).unwrap();
        let steps = vec![GuideStep { text: "Sign in".into(), cmd: None, link: Some("https://example.org".into()), done: false }, GuideStep { text: "Run the check".into(), cmd: Some("beacon check".into()), link: None, done: false }];
        set_guide_steps(&conn, &g.id, &steps).unwrap();

        let t = tick_now(&conn, &mut PollState::default());
        let by = |id: &str| t.events.iter().find(|e| e.body["entry_id"] == id).unwrap().body.clone();
        let (question, guide) = (by(&q.id), by(&g.id));
        assert_eq!((question["context"].as_str(), question["recommend"].as_str()), (Some("Jordan asked for Friday."), Some("Yes")));
        assert_eq!(guide["entry_kind"], "guide");
        assert_eq!(guide["steps"], json!([{"text": "Sign in", "cmd": null, "link": "https://example.org", "done": false}, {"text": "Run the check", "cmd": "beacon check", "link": null, "done": false}]));
        let home = crate::record_view::record_home_with(&conn, Ok(Vec::new()), Utc::now()).unwrap();
        assert!(home.needs_you.iter().any(|n| n.entry_id == q.id), "an open question stays on Home after the desk was told");
        assert!(home.needs_you.iter().any(|n| n.entry_id == g.id), "steps for the owner stay under Needs you until they are ticked, also after a desk showed them");
    }

    #[test]
    fn with_its_desk_closed_a_question_and_a_guide_stay_on_home() {
        let conn = open_memory().unwrap();
        let gone = create(&conn, None, None).unwrap();
        let a = create_task(&conn, "Observability", "Alert rules").unwrap();
        set_desk(&conn, &a.task.id, &gone.id).unwrap();
        close(&conn, &gone.id).unwrap();
        let q = add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Turn them on now?")).unwrap();
        let g = add_entry(&conn, &entry(&a.task.id, EntryKind::Guide, "Turn on the alerts")).unwrap();
        assert!(tick_now(&conn, &mut PollState::default()).events.is_empty());
        let home = crate::record_view::record_home_with(&conn, Ok(Vec::new()), Utc::now()).unwrap();
        let kinds: Vec<(&str, &str)> = home.needs_you.iter().map(|n| (n.entry_id.as_str(), n.kind.as_str())).collect();
        assert!(kinds.contains(&(q.id.as_str(), "question")) && kinds.contains(&(g.id.as_str(), "guide")), "{kinds:?}");
    }

    #[test]
    fn tasks_without_an_open_desk_are_left_alone() {
        let conn = open_memory().unwrap();
        let gone = create(&conn, None, None).unwrap();
        let loose = create_task(&conn, "Platform", "No desk").unwrap();
        let orphan = create_task(&conn, "Platform", "Closed desk").unwrap();
        set_desk(&conn, &orphan.task.id, &gone.id).unwrap();
        close(&conn, &gone.id).unwrap();
        add_entry(&conn, &entry(&loose.task.id, EntryKind::Result, "Done.")).unwrap();
        add_entry(&conn, &entry(&orphan.task.id, EntryKind::Result, "Done too.")).unwrap();
        let t = tick_now(&conn, &mut PollState::default());
        assert!(t.events.is_empty());
        let waiting = crate::record::store::peek_undelivered(&conn, crate::record::store::Side::Desk, &[]).unwrap();
        assert_eq!(waiting.len(), 2, "left for a terminal front desk and for Home");
    }

    #[test]
    fn what_the_desk_itself_wrote_is_not_an_update() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        let a = create_task(&conn, "Platform", "Fix the importer").unwrap();
        set_desk(&conn, &a.task.id, &d.id).unwrap();
        add_entry(&conn, &entry(&a.task.id, EntryKind::Ask, "Check the date column")).unwrap();
        assert!(tick_now(&conn, &mut PollState::default()).events.is_empty());
    }

    #[test]
    fn new_permission_requests_become_events_once() {
        let conn = open_memory().unwrap();
        let d = create(&conn, None, None).unwrap();
        let id = add(&conn, Some(&d.id), "Edit", &json!({"file_path": "C:/projects/Atlas/a.md"})).unwrap();
        let done = add(&conn, Some(&d.id), "Write", &json!({})).unwrap();
        decide(&conn, &done, Decision::Deny).unwrap();
        let mut st = PollState::default();
        let t = tick_now(&conn, &mut st);
        assert_eq!(t.events.len(), 1);
        assert_eq!((t.events[0].kind.as_str(), t.events[0].desk_id.as_str()), ("permission", d.id.as_str()));
        assert_eq!(t.events[0].body, json!({"id": id, "tool": "Edit", "input": {"file_path": "C:/projects/Atlas/a.md"}}));
        assert!(tick_now(&conn, &mut st).events.is_empty());
    }

    #[test]
    fn a_change_made_by_someone_else_is_noticed() {
        let dir = std::env::temp_dir().join(format!("unpack-poll-{}", uuid::Uuid::new_v4()));
        let path = dir.join("tasks.db");
        let mine = open(&path).unwrap();
        let theirs = open(&path).unwrap();
        let mut st = PollState::default();
        assert!(!tick_now(&mine, &mut st).changed, "the first look has nothing to compare with");
        assert!(!tick_now(&mine, &mut st).changed);
        create_task(&theirs, "Platform", "From a terminal").unwrap();
        assert!(tick_now(&mine, &mut st).changed);
        assert!(!tick_now(&mine, &mut st).changed, "told once");
        drop((mine, theirs));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_task_that_waits_for_its_session_is_started_with_no_desk_open() {
        use crate::record::store::{live_session, want_start};
        let dir = std::env::temp_dir().join(format!("unpack-poll-start-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let conn = open_memory().unwrap();
        crate::record::cfg_set(&conn, "record.default_folder", &dir.to_string_lossy()).unwrap();
        let (herdr, mut st) = (FakeHerdr::default(), PollState { data_dir: Some(dir.clone()), ..Default::default() });
        let (a, b) = (create_task(&conn, "Atlas", "Fix the importer").unwrap(), create_task(&conn, "Atlas", "Alert rules").unwrap());
        tick(&conn, &herdr, Utc::now(), &mut st).unwrap();
        assert!(live_session(&conn, &a.task.id).unwrap().is_none(), "a task nobody asked to start stays as it is");
        want_start(&conn, &a.task.id).unwrap();
        want_start(&conn, &b.task.id).unwrap();
        assert!(tick(&conn, &herdr, Utc::now(), &mut st).unwrap().changed);
        assert!(live_session(&conn, &a.task.id).unwrap().is_some());
        assert!(live_session(&conn, &b.task.id).unwrap().is_none(), "one per look");
        tick(&conn, &herdr, Utc::now(), &mut st).unwrap();
        assert!(live_session(&conn, &b.task.id).unwrap().is_some());
        assert!(!crate::record::session::start_is_wanted(&conn));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_tidy_up_runs_at_most_once_a_minute() {
        let conn = open_memory().unwrap();
        let herdr = FakeHerdr::default();
        let mut st = PollState::default();
        let t0 = Utc::now();
        let swept = |conn: &Connection| crate::record::cfg_get(conn, "record.last_sweep_at").is_some();
        tick(&conn, &herdr, t0, &mut st).unwrap();
        assert!(swept(&conn), "the first tick tidies up");
        conn.execute("DELETE FROM settings WHERE key = 'record.last_sweep_at'", []).unwrap();
        tick(&conn, &herdr, t0 + Duration::seconds(30), &mut st).unwrap();
        assert!(!swept(&conn), "too soon");
        tick(&conn, &herdr, t0 + Duration::seconds(61), &mut st).unwrap();
        assert!(swept(&conn));
    }

    #[test]
    fn a_tidy_up_that_cannot_reach_herdr_is_not_an_error() {
        let conn = open_memory().unwrap();
        let herdr = FakeHerdr::default();
        herdr.down.set(true);
        assert!(tick(&conn, &herdr, Utc::now(), &mut PollState::default()).is_ok());
    }
}

#[cfg(test)]
mod stamp_tests {
    use super::*;
    use crate::db::open_memory;
    use crate::record::store::{add_entry, create_task, set_stands, EntryKind, NewEntry};

    #[test]
    fn the_record_stamp_moves_with_the_record_and_not_with_chat_lines() {
        let conn = open_memory().unwrap();
        let t = create_task(&conn, "Atlas", "Fix the importer").unwrap();
        let first = record_stamp(&conn);
        let desk = crate::desk::store::create(&conn, None, None).unwrap();
        append_event(&conn, &desk.id, "assistant", &serde_json::json!({"content": []})).unwrap();
        assert_eq!(record_stamp(&conn), first, "a chat line is not a change to the record");
        add_entry(&conn, &NewEntry { task_id: &t.task.id, kind: EntryKind::Result, body: "Done", why: None, replaces: None, source_id: None, answer_to: None, session_id: None }).unwrap();
        let second = record_stamp(&conn);
        assert_ne!(second, first);
        set_stands(&conn, &t.task.id, "Half way", None).unwrap();
        let third = record_stamp(&conn);
        assert_ne!(third, second);
        let offer = crate::record::offers::suggest(&conn, "Atlas", "Rotate the keys", "Seen in a channel", None, None).unwrap();
        let fourth = record_stamp(&conn);
        assert_ne!(fourth, third, "a suggestion is something Home shows");
        crate::record::offers::decide_suggestion(&conn, &offer, false).unwrap();
        let fifth = record_stamp(&conn);
        assert_ne!(fifth, fourth);
        let a = crate::record::goals::draft_achievement(&conn, &crate::record::goals::AchievementInput { title: "Importer done".into(), ..Default::default() }, "suggested").unwrap();
        let sixth = record_stamp(&conn);
        assert_ne!(sixth, fifth);
        crate::record::goals::decide_achievement(&conn, &a, true).unwrap();
        let seventh = record_stamp(&conn);
        assert_ne!(seventh, sixth);
        crate::record::cfg_set(&conn, "record.last_checked", "2026-01-01T10:00:00Z").unwrap();
        let eighth = record_stamp(&conn);
        assert_ne!(eighth, seventh);
        let c = crate::record::schedules::check("Morning check", "Check for updates.", "every", Some(60), None, &[]).unwrap();
        let s = crate::record::schedules::suggest(&conn, None, &c).unwrap();
        let ninth = record_stamp(&conn);
        assert_ne!(ninth, eighth, "a suggested schedule is something Home shows");
        crate::record::schedules::decide(&conn, &s, true, Utc::now()).unwrap();
        let tenth = record_stamp(&conn);
        assert_ne!(tenth, ninth);
        crate::record::schedules::mark_run(&conn, &s, Utc::now() + Duration::minutes(61), "sent").unwrap();
        let eleventh = record_stamp(&conn);
        assert_ne!(eleventh, tenth, "a run is a change");

        // Goals, what an achievement says beyond its title, a dismissed card.
        let goal = crate::record::goals::add_goal(&conn, "Atlas move", "", "2026-02-01", "suggested").unwrap();
        let twelfth = record_stamp(&conn);
        assert_ne!(twelfth, eleventh, "a suggested goal is something Home shows");
        crate::record::goals::decide_goal(&conn, &goal, true).unwrap();
        let thirteenth = record_stamp(&conn);
        assert_ne!(thirteenth, twelfth);
        crate::record::goals::link_task(&conn, &goal, &t.task.id).unwrap();
        let fourteenth = record_stamp(&conn);
        assert_ne!(fourteenth, thirteenth, "a task joining a goal is a change");
        conn.execute("UPDATE achievements SET did = 'Moved the pages', metrics = '[{\"label\":\"Hours\",\"value\":1,\"unit\":\"h\",\"before\":null,\"note\":\"\"}]' WHERE id = ?1", [&a]).unwrap();
        let fifteenth = record_stamp(&conn);
        assert_ne!(fifteenth, fourteenth, "the story's other fields are a change");
        let q = add_entry(&conn, &NewEntry { task_id: &t.task.id, kind: EntryKind::Question, body: "Keep bad rows?", why: None, replaces: None, source_id: None, answer_to: None, session_id: None }).unwrap();
        let sixteenth = record_stamp(&conn);
        conn.execute("UPDATE entries SET state = 'dismissed' WHERE id = ?1", [&q.id]).unwrap();
        let seventeenth = record_stamp(&conn);
        assert_ne!(seventeenth, sixteenth, "dismissing a card is a change");
        crate::record::cfg_set(&conn, &format!("record.dismissed_stuck.{}", t.task.id), "2026-01-01T10:00:00Z").unwrap();
        let eighteenth = record_stamp(&conn);
        assert_ne!(eighteenth, seventeenth, "dismissing a stuck card is a change");
        crate::record::cfg_set(&conn, &format!("record.dismissed_stuck.{}", t.task.id), "2026-01-02T10:00:00Z").unwrap();
        assert_ne!(record_stamp(&conn), eighteenth);
    }
}
