use super::*;
use crate::db::open_memory;
use crate::record::cfg_set;
use crate::record::herdr::fake::FakeHerdr;
use crate::record::herdr::{HSpace, HTab, HTerm};
use crate::record::store::{add_entry, add_file, add_source, add_watch, create_task, insert_session, list_entries, resolve_task, set_stands, EntryKind, NewEntry, TaskRecord};
use chrono::Utc;
use rusqlite::Connection;
use std::cell::Cell;
use std::path::PathBuf;

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-view-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn task(conn: &Connection, space: &str, title: &str) -> TaskRecord {
    create_task(conn, space, title).unwrap()
}

fn entry<'a>(task_id: &'a str, kind: EntryKind, body: &'a str) -> NewEntry<'a> {
    NewEntry { task_id, kind, body, why: None, replaces: None, source_id: None, answer_to: None, session_id: None }
}

fn home(conn: &Connection) -> Home {
    record_home(conn, &FakeHerdr::default(), Utc::now()).unwrap()
}

fn names<'a>(h: &'a Home, space: &str) -> Vec<&'a str> {
    h.spaces.iter().find(|s| s.name == space).map(|s| s.tasks.iter().map(|t| t.title.as_str()).collect()).unwrap_or_default()
}

fn set_status(conn: &Connection, id: &str, status: &str, completed_at: Option<&str>) {
    conn.execute("UPDATE tasks SET status = ?1, completed_at = ?2 WHERE id = ?3", rusqlite::params![status, completed_at, id]).unwrap();
}

// ---- Home ----

#[test]
fn home_groups_top_level_tasks_by_space() {
    let conn = open_memory().unwrap();
    let a = task(&conn, "Platform", "Fix the importer");
    task(&conn, "Observability", "Alert rules");
    task(&conn, "Platform", "Move pricing page");
    set_stands(&conn, &a.task.id, "Half way", Some("Finish the rest")).unwrap();
    add_watch(&conn, &a.task.id, "Sam to reply about the date column", "person_reply", None).unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();

    let h = home(&conn);
    assert_eq!(h.spaces.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Observability", "Platform"], "spaces by name");
    let mut platform = names(&h, "Platform");
    platform.sort();
    assert_eq!(platform, ["Fix the importer", "Move pricing page"]);
    let t = h.spaces[1].tasks.iter().find(|t| t.title == "Fix the importer").unwrap();
    assert_eq!((t.slug.as_str(), t.stands.as_deref(), t.next_step.as_deref()), ("fix-the-importer", Some("Half way"), Some("Finish the rest")));
    assert_eq!(t.work_state, crate::record::store::WorkState::NeedsYou);
    assert_eq!((t.open_questions, t.waiting_on.as_slice()), (1, ["Sam to reply about the date column".to_string()].as_slice()));
    let other = h.spaces[1].tasks.iter().find(|t| t.title == "Move pricing page").unwrap();
    assert_eq!((other.stands.clone(), other.next_step.clone(), other.open_questions, other.session), (None, None, 0, None), "blank means none");
}

#[test]
fn home_leaves_out_what_does_not_belong() {
    let conn = open_memory().unwrap();
    let parent = task(&conn, "Platform", "Parent");
    conn.execute(
        "INSERT INTO tasks (id, title, status, priority, parent_id, created_at, updated_at) VALUES ('child', 'A step', 'todo', 'medium', ?1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [&parent.task.id],
    )
    .unwrap();
    conn.execute("INSERT INTO tasks (id, title, status, priority, created_at, updated_at) VALUES ('loose', 'No space', 'todo', 'medium', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')", []).unwrap();
    let dropped = task(&conn, "Platform", "Dropped one");
    set_status(&conn, &dropped.task.id, "dropped", None);
    let old = task(&conn, "Platform", "Done long ago");
    set_status(&conn, &old.task.id, "done", Some("2020-01-01T00:00:00Z"));
    let recent = task(&conn, "Platform", "Done today");
    set_status(&conn, &recent.task.id, "done", Some(&crate::models::now_iso()));
    let parked = task(&conn, "Platform", "Waiting");
    crate::record::store::set_work_state(&conn, &parked.task.id, crate::record::store::WorkState::Parked).unwrap();

    let h = home(&conn);
    let mut shown = names(&h, "Platform");
    shown.sort();
    assert_eq!(shown, ["Done today", "Parent", "Waiting"], "sub-tasks, dropped, no space and old done tasks are not listed; parked and recently done are");
    let done = h.spaces[0].tasks.iter().find(|t| t.title == "Done today").unwrap();
    assert_eq!(done.status, crate::models::Status::Done);
}

#[test]
fn a_result_or_guide_a_front_desk_already_showed_still_waits_for_the_owner() {
    use crate::record::store::{set_guide_steps, take_undelivered, GuideStep, Side};
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Observability", "Alert rules");
    add_entry(&conn, &entry(&rec.task.id, EntryKind::Result, "First rules are live.")).unwrap();
    let newest = add_entry(&conn, &entry(&rec.task.id, EntryKind::Result, "All rules are live.")).unwrap();
    let g = add_entry(&conn, &entry(&rec.task.id, EntryKind::Guide, "Turn on the alerts")).unwrap();
    set_guide_steps(&conn, &g.id, &[GuideStep { text: "Sign in".into(), cmd: None, link: None, done: false }]).unwrap();
    assert_eq!(take_undelivered(&conn, Side::Desk, &[]).unwrap().len(), 3, "a front desk takes all three into its chat");

    let ids: Vec<String> = home(&conn).needs_you.into_iter().map(|n| n.entry_id).collect();
    assert_eq!(ids, vec![newest.id.clone(), g.id.clone()], "the newest result of the task and the guide; the older result is not repeated");

    guide_tick(&conn, &h, &dir, &g.id, 0, true).unwrap();
    record_seen(&conn, &newest.id).unwrap();
    assert!(home(&conn).needs_you.is_empty(), "a finished guide and a seen result no longer wait");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn needs_you_has_open_questions_and_unseen_results() {
    let conn = open_memory().unwrap();
    let a = task(&conn, "Platform", "Fix the importer");
    let b = task(&conn, "Observability", "Alert rules");
    let q = add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
    let r = add_entry(&conn, &entry(&b.task.id, EntryKind::Result, "Rules are live.")).unwrap();
    add_entry(&conn, &entry(&b.task.id, EntryKind::Progress, "not for the owner")).unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Ask, "not for the owner either")).unwrap();

    let h = home(&conn);
    assert_eq!(h.needs_you.len(), 2);
    let (first, second) = (&h.needs_you[0], &h.needs_you[1]);
    assert_eq!((first.kind.as_str(), first.entry_id.as_str(), first.slug.as_str(), first.space.as_str(), first.title.as_str(), first.body.as_str()), ("question", q.id.as_str(), "fix-the-importer", "Platform", "Fix the importer", "Keep bad rows?"));
    assert_eq!((second.kind.as_str(), second.entry_id.as_str(), second.task_id.as_str()), ("result", r.id.as_str(), b.task.id.as_str()));

    record_seen(&conn, &r.id).unwrap();
    assert_eq!(home(&conn).needs_you.len(), 1);
    assert!(record_seen(&conn, &q.id).unwrap_err().contains("result"), "a question is answered, not dismissed");
    assert!(record_seen(&conn, "nope").is_err());
}

fn terminal(id: &str, app: Option<&str>, status: Option<&str>) -> HSpace {
    HSpace { id: "sp".into(), name: "Platform".into(), folder: String::new(), tabs: vec![HTab { id: "tb".into(), name: "x".into(), terminals: vec![HTerm { terminal: id.into(), pane: "p".into(), status: status.map(String::from), app: app.map(String::from), ..Default::default() }] }] }
}

fn with_session(conn: &Connection, rec: &TaskRecord, terminal_id: &str, started: &str) {
    let id = insert_session(conn, &rec.task.id, "c1", "one", terminal_id, "p", "tb").unwrap();
    conn.execute("UPDATE sessions SET started_at = ?1 WHERE id = ?2", [started, &id]).unwrap();
}

#[test]
fn the_session_column_follows_herdr() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    with_session(&conn, &rec, "t9", "2020-01-01T00:00:00Z");
    let state = |spaces: Result<Vec<HSpace>, String>| {
        let h = record_home_with(&conn, spaces, Utc::now()).unwrap();
        (h.herdr_up, h.spaces[0].tasks[0].session)
    };
    assert_eq!(state(Ok(vec![terminal("t9", Some("claude-code"), Some("working"))])), (true, Some("working")));
    assert_eq!(state(Ok(vec![terminal("t9", Some("claude-code"), Some("blocked"))])), (true, Some("blocked")));
    assert_eq!(state(Ok(vec![terminal("t9", Some("claude-code"), Some("idle"))])), (true, Some("idle")));
    assert_eq!(state(Ok(vec![terminal("t9", Some("claude-code"), None)])), (true, Some("idle")));
    assert_eq!(state(Ok(vec![terminal("t9", None, None)])), (true, None), "the terminal no longer runs Claude Code");
    assert_eq!(state(Ok(vec![terminal("other", Some("claude-code"), Some("working"))])), (true, None), "the terminal is gone");
    assert_eq!(state(Ok(vec![])), (true, None));
    assert_eq!(state(Err("Herdr is not running".into())), (false, None), "when Herdr is down nothing is known");
}

#[test]
fn a_session_that_just_began_is_starting() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    with_session(&conn, &rec, "", &crate::models::now_iso());
    let h = record_home_with(&conn, Ok(vec![]), Utc::now()).unwrap();
    assert_eq!(h.spaces[0].tasks[0].session, Some("starting"));
    // After the grace period, with no terminal, it is gone.
    conn.execute("UPDATE sessions SET started_at = '2020-01-01T00:00:00Z'", []).unwrap();
    let h = record_home_with(&conn, Ok(vec![]), Utc::now()).unwrap();
    assert_eq!(h.spaces[0].tasks[0].session, None);
    // An ended session shows nothing.
    conn.execute("UPDATE sessions SET ended_at = '2020-01-02T00:00:00Z'", []).unwrap();
    let h = record_home_with(&conn, Ok(vec![terminal("", Some("claude-code"), Some("working"))]), Utc::now()).unwrap();
    assert_eq!(h.spaces[0].tasks[0].session, None);
}

#[test]
fn herdr_is_asked_once_per_home_and_the_answer_is_kept_for_a_few_seconds() {
    let calls = Cell::new(0);
    let fetch = || {
        calls.set(calls.get() + 1);
        Ok(vec![])
    };
    let cache = ListCache::default();
    let t0 = std::time::Instant::now();
    cache.get_at(t0, fetch).unwrap();
    cache.get_at(t0 + std::time::Duration::from_secs(2), fetch).unwrap();
    assert_eq!(calls.get(), 1);
    cache.get_at(t0 + std::time::Duration::from_secs(4), fetch).unwrap();
    assert_eq!(calls.get(), 2);
    let failing = ListCache::default();
    assert!(failing.get_at(t0, || Err("down".to_string())).is_err());
    assert_eq!(failing.get_at(t0, || Ok(vec![])).unwrap().len(), 0, "a failure is not kept");
}

// ---- the task page ----

#[test]
fn the_task_page_has_everything_the_owner_reads() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    let id = rec.task.id.clone();
    let source = add_source(&conn, "chat", Some("Alex Morgan"), "Please check the date column.", None).unwrap();
    let ask = add_entry(&conn, &NewEntry { source_id: Some(&source), ..entry(&id, EntryKind::Ask, "Check the date column") }).unwrap();
    let old = add_entry(&conn, &entry(&id, EntryKind::Decision, "Row by row")).unwrap();
    add_entry(&conn, &NewEntry { why: Some("keeps order"), replaces: Some(&old.id), ..entry(&id, EntryKind::Decision, "Use batches") }).unwrap();
    add_entry(&conn, &NewEntry { replaces: Some("free text before"), ..entry(&id, EntryKind::Decision, "Another") }).unwrap();
    let q = add_entry(&conn, &entry(&id, EntryKind::Question, "Keep bad rows?")).unwrap();
    set_stands(&conn, &id, "Half way", Some("Finish the rest")).unwrap();
    let dir = temp_dir();
    let there = dir.join("notes.md");
    std::fs::write(&there, "# notes").unwrap();
    add_file(&conn, &id, &there.to_string_lossy(), "Notes", "What we found").unwrap();
    add_file(&conn, &id, "C:/projects/missing/file.txt", "Gone", "").unwrap();
    add_watch(&conn, &id, "Sam to reply", "person_reply", Some("msg-1")).unwrap();
    with_session(&conn, &rec, "t1", "2026-01-01T00:00:00Z");
    conn.execute("INSERT INTO tasks (id, title, status, priority, parent_id, created_at, updated_at) VALUES ('s1', 'A step', 'todo', 'medium', ?1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')", [&id]).unwrap();

    let page = record_task(&conn, &id).unwrap();
    assert_eq!((page.slug.as_str(), page.space.as_deref(), page.stands.as_deref(), page.next_step.as_deref()), ("fix-the-importer", Some("Platform"), Some("Half way"), Some("Finish the rest")));
    assert_eq!(page.work_state, crate::record::store::WorkState::NeedsYou);
    assert_eq!(page.question.as_ref().map(|e| e.id.as_str()), Some(q.id.as_str()));
    assert_eq!(page.entries.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["ask", "decision", "decision", "decision", "question"], "oldest first");
    let e = |i: usize| &page.entries[i];
    let src = e(0).source.as_ref().unwrap();
    assert_eq!((src.kind.as_str(), src.sender.as_deref(), src.body.as_str()), ("chat", Some("Alex Morgan"), "Please check the date column."));
    assert_eq!(e(0).id, ask.id);
    assert_eq!((e(2).why.as_deref(), e(2).replaces.as_deref(), e(2).replaced_body.as_deref()), (Some("keeps order"), Some(old.id.as_str()), Some("Row by row")));
    assert_eq!((e(3).replaces.as_deref(), e(3).replaced_body.clone()), (Some("free text before"), None));
    assert!(!e(4).answered && !e(4).from_session);
    assert_eq!(page.files.iter().map(|f| (f.title.as_str(), f.exists)).collect::<Vec<_>>(), [("Notes", true), ("Gone", false)]);
    assert_eq!(page.watches.len(), 1);
    assert_eq!((page.watches[0].what.as_str(), page.watches[0].kind.as_str(), page.watches[0].reference.as_deref(), page.watches[0].state.as_str()), ("Sam to reply", "person_reply", Some("msg-1"), "open"));
    assert_eq!((page.sessions.len(), page.sessions[0].account.as_str(), page.sessions[0].live), (1, "one", true));
    assert_eq!(page.subtasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["A step"]);
    assert_eq!(page.task.id, id);

    let json = serde_json::to_value(&page.watches[0]).unwrap();
    assert!(json.get("ref").is_some(), "the screen reads `ref`: {json}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_task_page_by_slug_and_unknown_task() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    assert_eq!(record_task(&conn, "fix-the-importer").unwrap().task.id, rec.task.id);
    assert!(record_task(&conn, "nothing").unwrap_err().contains("No task"));
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert!(page.question.is_none() && page.entries.is_empty() && page.stands.is_none());
}

// ---- acting ----

#[test]
fn answering_records_it_and_hands_it_over() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    let q = add_entry(&conn, &entry(&rec.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
    record_answer(&conn, &h, &dir, &q.id, "Keep them").unwrap();
    let entries = list_entries(&conn, &rec.task.id, None).unwrap();
    let answer = entries.iter().find(|e| e.kind == EntryKind::Answer).expect("an answer");
    assert_eq!((answer.body.as_str(), answer.answer_to.as_deref()), ("Keep them", Some(q.id.as_str())));
    assert!(record_task(&conn, &rec.task.id).unwrap().entries.iter().any(|e| e.id == q.id && e.answered));
    assert!(home(&conn).needs_you.is_empty());
    assert_eq!(h.called("new_space"), 1, "with no session open, one is started to take the answer");
    assert!(record_answer(&conn, &h, &dir, &q.id, "again").is_err(), "a question is answered once");
    assert!(record_answer(&conn, &h, &dir, "nope", "x").is_err());
    assert!(record_answer(&conn, &h, &dir, &q.id, "  ").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn session_buttons_open_park_and_close() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    let id = rec.task.id.clone();
    let said = record_session(&conn, &h, &dir, &id, "open", None).unwrap();
    assert!(said.starts_with("Started"), "{said}");
    assert!(resolve_task(&conn, &id).unwrap().work_state == crate::record::store::WorkState::Running);
    // Idle sessions can be parked.
    h.set_terminal("t1", Some("idle"), Some("claude-code"));
    assert_eq!(record_session(&conn, &h, &dir, &id, "park", None).unwrap(), "Parked.");
    assert_eq!(resolve_task(&conn, &id).unwrap().work_state, crate::record::store::WorkState::Parked);
    assert!(record_session(&conn, &h, &dir, &id, "dance", None).unwrap_err().contains("open, resume, park, done or drop"));
    assert!(record_session(&conn, &h, &dir, "nothing", "open", None).is_err());

    // The owner can finish a task nobody reported on.
    let said = record_session(&conn, &h, &dir, &id, "done", None).unwrap();
    assert!(said.starts_with("Closed."), "{said}");
    assert_eq!(resolve_task(&conn, &id).unwrap().task.status, crate::models::Status::Done);

    let other = task(&conn, "Platform", "Drop me");
    record_session(&conn, &h, &dir, &other.task.id, "drop", None).unwrap();
    assert_eq!(resolve_task(&conn, &other.task.id).unwrap().task.status, crate::models::Status::Dropped);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_open_command_failure_is_a_plain_string() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    h.down.set(true);
    let err = record_session(&conn, &h, &dir, &rec.task.id, "open", None).unwrap_err();
    assert!(err.contains("Herdr is not running"), "{err}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn settings_are_not_touched_by_reading() {
    let conn = open_memory().unwrap();
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    task(&conn, "Platform", "Fix the importer");
    let before: i64 = conn.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)).unwrap();
    home(&conn);
    let after: i64 = conn.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)).unwrap();
    assert_eq!(before, after);
}

#[test]
fn network_paths_are_never_touched() {
    for p in ["\\\\host\\share\\a.md", "//host/share/a.md"] {
        assert!(is_network_path(p));
        assert!(!file_exists(p));
    }
    assert!(!is_network_path("C:/projects/a.md") && !is_network_path("/c/projects"));
}

// ---- search, achievements, suggestions ----

#[test]
fn search_finds_every_kind_and_says_what_each_hit_is() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    let id = rec.task.id.clone();
    let old = add_entry(&conn, &entry(&id, EntryKind::Decision, "Load the importer row by row")).unwrap();
    add_entry(&conn, &NewEntry { why: Some("keeps order"), replaces: Some(&old.id), ..entry(&id, EntryKind::Decision, "Load the importer in batches") }).unwrap();
    add_entry(&conn, &entry(&id, EntryKind::Finding, "14 importer rows have no date")).unwrap();
    add_file(&conn, &id, "C:/projects/atlas/importer-notes.md", "Importer notes", "What we found").unwrap();
    let source = add_source(&conn, "chat", Some("Alex Morgan"), "Is the importer done yet?", None).unwrap();
    add_entry(&conn, &NewEntry { source_id: Some(&source), ..entry(&id, EntryKind::Ask, "Alex wants a date") }).unwrap();
    let other = task(&conn, "Pricing", "Price list");
    add_entry(&conn, &entry(&other.task.id, EntryKind::Decision, "Round prices to whole numbers")).unwrap();

    let all = record_search(&conn, "importer", &[], 50).unwrap();
    let kinds: Vec<&str> = all.iter().map(|h| h.kind.as_str()).collect();
    for k in ["task", "decision", "finding", "file", "source"] {
        assert!(kinds.contains(&k), "{k} missing from {kinds:?}");
    }
    assert!(all.iter().all(|h| !h.text.contains("Round prices")));
    let batches = all.iter().find(|h| h.text.contains("in batches")).unwrap();
    assert_eq!((batches.kind.as_str(), batches.why.as_deref(), batches.replaced.as_deref(), batches.slug.as_deref(), batches.space.as_str(), batches.task_title.as_str()), ("decision", Some("keeps order"), Some("Load the importer row by row"), Some("fix-the-importer"), "Platform", "Fix the importer"));
    let file = all.iter().find(|h| h.kind == "file").unwrap();
    assert_eq!((file.path.as_deref(), file.text.as_str()), (Some("C:/projects/atlas/importer-notes.md"), "Importer notes: What we found"));
    let message = all.iter().find(|h| h.kind == "source").unwrap();
    assert_eq!((message.sender.as_deref(), message.task_id.as_deref()), (Some("Alex Morgan"), Some(id.as_str())), "a message belongs to the task it was passed to");

    let only = record_search(&conn, "importer", &["decision".to_string()], 50).unwrap();
    assert!(only.len() == 2 && only.iter().all(|h| h.kind == "decision"), "{only:?}");
    assert!(record_search(&conn, "zebra", &[], 50).unwrap().is_empty());
    assert_eq!(record_search(&conn, "importer", &[], 2).unwrap().len(), 2);
}

#[test]
fn search_with_an_empty_box_shows_the_latest() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    let id = rec.task.id.clone();
    add_entry(&conn, &entry(&id, EntryKind::Decision, "First decision")).unwrap();
    add_entry(&conn, &entry(&id, EntryKind::Progress, "Some progress")).unwrap();
    add_entry(&conn, &entry(&id, EntryKind::Finding, "A finding")).unwrap();
    add_file(&conn, &id, "C:/projects/atlas/notes.md", "Notes", "").unwrap();
    conn.execute("UPDATE entries SET created_at = '2026-01-0' || (rowid) || 'T00:00:00Z'", []).unwrap();

    let latest = record_search(&conn, "  ", &[], 50).unwrap();
    assert_eq!(latest.iter().map(|h| h.text.as_str()).collect::<Vec<_>>(), vec!["A finding", "First decision"], "decisions and findings, newest first");
    let files = record_search(&conn, "", &["file".to_string()], 50).unwrap();
    assert_eq!((files.len(), files[0].kind.as_str()), (1, "file"));
    let tasks = record_search(&conn, "", &["task".to_string()], 50).unwrap();
    assert_eq!((tasks.len(), tasks[0].text.as_str()), (1, "Fix the importer"));
}

#[test]
fn home_carries_suggestions_the_last_check_and_waiting_achievements() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    let h = home(&conn);
    assert!(h.suggestions.is_empty() && h.last_checked.is_none() && h.achievements_waiting == 0);

    crate::record::offers::suggest(&conn, "Pricing", "Price the Beacon plan", "Alex asks", None, None).unwrap();
    crate::record::goals::draft_achievement(&conn, &crate::record::goals::AchievementInput { title: "Importer done".into(), ..Default::default() }, "suggested").unwrap();
    crate::record::goals::add_goal(&conn, "Atlas move", "", "", "suggested").unwrap();
    crate::record::goals::add_win(&conn, &rec.task.id, "A small win", "", "").unwrap();
    cfg_set(&conn, "record.last_checked", "2026-01-01T10:00:00Z").unwrap();
    let q = add_entry(&conn, &entry(&rec.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
    crate::record::store::set_entry_options(&conn, &q.id, &["Keep them".to_string(), "Drop them".to_string()]).unwrap();

    let h = home(&conn);
    assert_eq!((h.suggestions.len(), h.suggestions[0].title.as_str(), h.last_checked.as_deref(), h.achievements_waiting), (1, "Price the Beacon plan", Some("2026-01-01T10:00:00Z"), 2), "a suggested achievement and a suggested goal wait; a win does not");
    assert_eq!(h.needs_you[0].options, vec!["Keep them", "Drop them"]);
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert_eq!(page.question.unwrap().options, vec!["Keep them", "Drop them"]);
}

#[test]
fn the_achievements_page_has_goals_and_achievements_with_their_tasks() {
    use crate::record::goals::{self, AchievementInput};
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    let goal = goals::add_goal(&conn, "Atlas move", "Customers see prices at once", "2026-02-01", "active").unwrap();
    goals::link_task(&conn, &goal, &rec.task.id).unwrap();
    goals::add_win(&conn, &rec.task.id, "Importer handles bad rows", "It stopped on the first bad row", "Nightly loads finish").unwrap();
    goals::add_goal(&conn, "Beacon alerts", "", "", "suggested").unwrap();
    let dropped = goals::add_goal(&conn, "Old idea", "", "", "suggested").unwrap();
    goals::decide_goal(&conn, &dropped, false).unwrap();
    let a = goals::draft_achievement(&conn, &AchievementInput { goal_id: Some(goal.clone()), title: "Atlas moved".into(), summary: "No downtime.".into(), ..Default::default() }, "suggested").unwrap();
    goals::save_achievement(&conn, &AchievementInput { title: "Beacon went live".into(), happened_on: "2020-01-01".into(), ..Default::default() }).unwrap();

    let page = achievements(&conn).unwrap();
    assert_eq!(page.goals.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Atlas move", "Beacon alerts"], "a dropped goal is not shown");
    assert_eq!((page.goals[0].wins, page.goals[0].tasks[0].slug.as_str(), page.goals[0].state.as_str()), (1, "fix-the-importer", "active"));
    assert_eq!(page.achievements.len(), 2, "the win is not an achievement");
    let got = page.achievements.iter().find(|x| x.id == a).unwrap();
    assert_eq!((got.goal_title.as_deref(), got.status.as_str(), got.tasks[0].title.as_str()), (Some("Atlas move"), "suggested", "Fix the importer"));
    let lone = page.achievements.iter().find(|x| x.title == "Beacon went live").unwrap();
    assert_eq!((lone.goal_id.as_deref(), lone.status.as_str(), lone.tasks.len()), (None, "kept", 0));

    let json = serde_json::to_value(&page).unwrap();
    assert!(json["goals"][0]["tasks"][0]["slug"].is_string() && json["achievements"][0]["metrics"].is_array(), "{json}");
}

#[test]
fn an_earlier_conversation_can_be_reopened() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    let old = insert_session(&conn, &rec.task.id, "11111111-2222-4333-8444-555555555555", "", "", "", "").unwrap();
    crate::record::store::end_session(&conn, &old, "moved in").unwrap();
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert!(page.sessions[0].can_resume && !page.sessions[0].live);

    record_session(&conn, &h, &dir, &rec.task.id, "resume", Some(&old)).unwrap();
    let calls = h.calls.borrow().join("\n");
    assert!(calls.contains("new_space") || calls.contains("new_tab"), "{calls}");
    let live = crate::record::store::live_session(&conn, &rec.task.id).unwrap().unwrap();
    assert_eq!(live.claude_session_id.as_deref(), Some("11111111-2222-4333-8444-555555555555"), "the same conversation carries on");
    assert!(record_session(&conn, &h, &dir, &rec.task.id, "resume", Some("nope")).is_err());
    assert!(record_session(&conn, &h, &dir, &rec.task.id, "resume", None).is_err());
}

// ---- refinements: life, archive, hold, guides, the terminal ----

#[test]
fn a_tasks_life_follows_the_first_rule_that_fits() {
    use crate::models::Status::{Done, Dropped, InProgress, Todo};
    let now = DateTime::parse_from_rfc3339("2026-06-20T12:00:00Z").unwrap().with_timezone(&Utc);
    let (fresh, old) = ("2026-06-18T12:00:00Z", "2026-06-01T12:00:00Z");
    // status, on hold, waiting, live session, last worked, life
    let table = [
        (Done, true, true, true, fresh, Life::Done),
        (Dropped, true, true, true, fresh, Life::Dropped),
        (InProgress, true, true, true, fresh, Life::OnHold),
        (InProgress, false, true, true, old, Life::Waiting),
        (Todo, false, false, true, old, Life::Active),
        (Todo, false, false, false, fresh, Life::Active),
        (Todo, false, false, false, old, Life::Abandoned),
        (InProgress, false, false, false, "not a time", Life::Abandoned),
    ];
    for (status, on_hold, waiting, live, worked, life) in table {
        assert_eq!(life_of(status, on_hold, waiting, live, worked, now, 7), life, "{status:?} {on_hold} {waiting} {live} {worked}");
    }
    assert_eq!(life_of(Todo, false, false, false, old, now, 30), Life::Active, "the owner's own number of days");
}

#[test]
fn home_counts_every_life_and_leaves_archived_tasks_out() {
    let conn = open_memory().unwrap();
    let active = task(&conn, "Platform", "Fresh work");
    let asking = task(&conn, "Platform", "Asks something");
    let held = task(&conn, "Platform", "Held");
    let stale = task(&conn, "Pricing", "Forgotten");
    let done = task(&conn, "Pricing", "Finished");
    let gone = task(&conn, "Pricing", "Dropped");
    add_entry(&conn, &entry(&asking.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
    crate::record::store::set_on_hold(&conn, &held.task.id, true).unwrap();
    conn.execute("UPDATE tasks SET updated_at = '2020-01-01T00:00:00Z' WHERE id = ?1", [&stale.task.id]).unwrap();
    set_status(&conn, &done.task.id, "done", Some("2020-01-01T00:00:00Z"));
    set_status(&conn, &gone.task.id, "dropped", None);
    record_archive(&conn, &done.task.id, true).unwrap();

    let h = home(&conn);
    assert_eq!(h.counts, LifeCounts { active: 1, waiting: 1, on_hold: 1, done: 1, abandoned: 1, dropped: 1 });
    assert_eq!(h.archived, 1);
    let card = |title: &str| h.spaces.iter().flat_map(|s| &s.tasks).find(|t| t.title == title).map(|t| (t.life, t.on_hold));
    assert_eq!((card("Fresh work"), card("Asks something"), card("Held"), card("Forgotten")), (Some((Life::Active, false)), Some((Life::Waiting, false)), Some((Life::OnHold, true)), Some((Life::Abandoned, false))));
    assert!(card("Finished").is_none());
    let _ = active;

    record_archive(&conn, "fresh-work", true).unwrap();
    let after = home(&conn);
    let mut left = names(&after, "Platform");
    left.sort();
    assert_eq!((after.archived, left), (2, vec!["Asks something", "Held"]));
    record_archive(&conn, "fresh-work", false).unwrap();
    assert!(names(&home(&conn), "Platform").contains(&"Fresh work"));
    cfg_set(&conn, "record.abandoned_days", "5000").unwrap();
    assert_eq!(home(&conn).counts.abandoned, 0, "the owner's number of days is used");
}

#[test]
fn a_card_shows_its_last_result_and_steps() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    add_entry(&conn, &entry(&rec.task.id, EntryKind::Result, "First go.")).unwrap();
    let long = format!("Rows fixed. {}", "More detail. ".repeat(40));
    add_entry(&conn, &entry(&rec.task.id, EntryKind::Result, &long)).unwrap();
    for s in ["Read it", "Write it", "Test it"] {
        crate::record::store::add_step(&conn, &rec.task.id, s).unwrap();
    }
    crate::record::store::done_step(&conn, &rec.task.id, "1").unwrap();
    let h = home(&conn);
    let card = &h.spaces[0].tasks[0];
    let last = card.last_result.clone().unwrap();
    assert!(last.starts_with("Rows fixed.") && last.ends_with('…') && last.chars().count() <= 201, "{last}");
    assert_eq!((card.steps_done, card.steps_total, card.blocked), (1, 3, false));
}

#[test]
fn a_session_stuck_in_its_terminal_needs_the_owner() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    with_session(&conn, &rec, "t9", "2020-01-01T00:00:00Z");
    let h = record_home_with(&conn, Ok(vec![terminal("t9", Some("claude-code"), Some("blocked"))]), Utc::now()).unwrap();
    let card = &h.needs_you[0];
    assert_eq!((card.kind.as_str(), card.entry_id.clone(), card.body.as_str()), ("session", format!("session:{}", rec.task.id), STUCK_TEXT));
    assert!(h.spaces[0].tasks[0].blocked);
    assert_eq!(h.spaces[0].tasks[0].life, Life::Waiting);
    let calm = record_home_with(&conn, Ok(vec![terminal("t9", Some("claude-code"), Some("working"))]), Utc::now()).unwrap();
    assert!(calm.needs_you.is_empty());
    let page = record_task_with(&conn, &rec.task.id, &[terminal("t9", Some("claude-code"), Some("blocked"))], Utc::now()).unwrap();
    assert!(page.blocked);
}

#[test]
fn the_task_page_sums_up_what_was_done() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    assert!(record_task(&conn, &rec.task.id).unwrap().summary.is_empty());
    for p in ["Read the code.", "Found the bug.", "Wrote a fix.", "Ran the tests."] {
        add_entry(&conn, &entry(&rec.task.id, EntryKind::Progress, p)).unwrap();
    }
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert_eq!(page.summary, ["Ran the tests.", "Wrote a fix.", "Found the bug."], "the latest progress, newest first");
    add_entry(&conn, &entry(&rec.task.id, EntryKind::Result, "The importer is fixed.")).unwrap();
    record_hold(&conn, &FakeHerdr::default(), &rec.task.id, true).unwrap();
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert_eq!(page.summary, ["The importer is fixed."]);
    assert_eq!((page.on_hold, page.archived, page.life), (true, false, Life::OnHold));
}

#[test]
fn all_work_lists_every_task_last_worked_first() {
    let conn = open_memory().unwrap();
    let a = task(&conn, "Platform", "Older");
    let b = task(&conn, "Pricing", "Newer");
    conn.execute("UPDATE tasks SET updated_at = '2026-01-01T00:00:00Z' WHERE id = ?1", [&a.task.id]).unwrap();
    conn.execute("UPDATE tasks SET updated_at = '2026-02-01T00:00:00Z' WHERE id = ?1", [&b.task.id]).unwrap();
    set_status(&conn, &b.task.id, "done", Some("2026-02-01T00:00:00Z"));
    record_archive(&conn, &b.task.id, true).unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Progress, "worked on")).unwrap();
    let rows = record_overview(&conn, &[], Utc::now()).unwrap();
    assert_eq!(rows.iter().map(|r| (r.title.as_str(), r.space.as_str(), r.archived)).collect::<Vec<_>>(), [("Older", "Platform", false), ("Newer", "Pricing", true)], "an entry counts as work");
    assert_eq!(rows[1].life, Life::Done);
}

#[test]
fn a_guide_is_shown_ticked_and_reported_back_when_finished() {
    use crate::record::store::{set_guide_steps, GuideStep};
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Observability", "Alert rules");
    let g = add_entry(&conn, &entry(&rec.task.id, EntryKind::Guide, "Turn on the alerts")).unwrap();
    let step = |text: &str| GuideStep { text: text.into(), cmd: None, link: None, done: false };
    set_guide_steps(&conn, &g.id, &[step("Sign in"), step("Run the check")]).unwrap();
    let card = home(&conn).needs_you.remove(0);
    assert_eq!((card.kind.as_str(), card.steps.len()), ("guide", 2));

    guide_tick(&conn, &h, &dir, &g.id, 1, true).unwrap();
    assert!(!list_entries(&conn, &rec.task.id, None).unwrap().iter().any(|e| e.kind == EntryKind::Ask), "not finished yet");
    assert!(guide_tick(&conn, &h, &dir, &g.id, 5, true).is_err());
    guide_tick(&conn, &h, &dir, &g.id, 0, true).unwrap();
    let told = list_entries(&conn, &rec.task.id, None).unwrap().into_iter().find(|e| e.kind == EntryKind::Ask).expect("the task is told");
    assert_eq!(told.body, "The owner finished the steps in \"Turn on the alerts\".");
    assert_eq!(h.called("new_space"), 1, "handed to a session like any message");
    let page = record_task(&conn, &rec.task.id).unwrap();
    assert!(page.entries.iter().find(|e| e.id == g.id).unwrap().steps.iter().all(|s| s.done));

    record_seen(&conn, &g.id).unwrap();
    assert!(home(&conn).needs_you.iter().all(|n| n.entry_id != g.id));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_owner_can_tell_a_task_something() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    assert!(record_tell(&conn, &h, &dir, &rec.task.id, "  ").is_err());
    record_tell(&conn, &h, &dir, "fix-the-importer", "Use the new date format.").unwrap();
    let e = list_entries(&conn, &rec.task.id, None).unwrap().remove(0);
    assert_eq!((e.kind, e.body.as_str()), (EntryKind::Ask, "Use the new date format."));
    assert!(record_tell(&conn, &h, &dir, "nothing", "x").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hold_parks_an_idle_session() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    record_session(&conn, &h, &dir, &rec.task.id, "open", None).unwrap();
    h.set_terminal("t1", Some("idle"), Some("claude-code"));
    record_hold(&conn, &h, &rec.task.id, true).unwrap();
    let now = resolve_task(&conn, &rec.task.id).unwrap();
    assert!(now.on_hold && now.work_state == crate::record::store::WorkState::Parked);
    record_hold(&conn, &h, &rec.task.id, false).unwrap();
    assert!(!resolve_task(&conn, &rec.task.id).unwrap().on_hold);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_terminal_is_read_and_answered_only_when_it_waits() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    let rec = task(&conn, "Platform", "Fix the importer");
    let id = rec.task.id.clone();
    assert!(session_screen(&conn, &h, &id).unwrap_err().contains("no open session"));
    record_session(&conn, &h, &dir, &id, "open", None).unwrap();
    *h.screen.borrow_mut() = "\u{1b}[1mDo you want to run this?\u{1b}[0m\r\n  1. Yes\n  2. No\n\n".to_string();
    assert_eq!(session_screen(&conn, &h, &id).unwrap(), "Do you want to run this?\n  1. Yes\n  2. No");

    h.set_terminal("t1", Some("working"), Some("claude-code"));
    assert!(session_reply(&conn, &h, &id, "yes", None).unwrap_err().contains("nothing was pressed"));
    assert!(session_reply(&conn, &h, &id, "type", Some("go on")).is_err(), "never types into a working session");
    assert_eq!(h.called("keys"), 0);

    h.set_terminal("t1", Some("blocked"), Some("claude-code"));
    session_reply(&conn, &h, &id, "yes", None).unwrap();
    session_reply(&conn, &h, &id, "no", None).unwrap();
    assert!(session_reply(&conn, &h, &id, "type", Some("  ")).is_err());
    session_reply(&conn, &h, &id, "type", Some("Use option 2")).unwrap();
    session_reply(&conn, &h, &id, "focus", None).unwrap();
    assert!(session_reply(&conn, &h, &id, "maybe", None).is_err());
    let calls = h.calls.borrow().clone();
    for call in ["keys t1 enter", "keys t1 esc", "send t1 Use option 2", "focus t1"] {
        assert!(calls.iter().any(|c| c == call), "{call}: {calls:?}");
    }

    h.set_terminal("t1", Some("idle"), Some("claude-code"));
    assert!(session_reply(&conn, &h, &id, "no", None).is_err());
    session_reply(&conn, &h, &id, "type", Some("Next, the tests")).unwrap();
    h.set_terminal("t1", None, None);
    conn.execute("UPDATE sessions SET started_at = '2020-01-01T00:00:00Z'", []).unwrap();
    assert!(session_screen(&conn, &h, &id).unwrap_err().contains("gone"), "past its first minute, a terminal without Claude is gone");
    let _ = std::fs::remove_dir_all(dir);
}

// ---- dismissing Needs you cards ----

#[test]
fn a_dismissed_question_result_or_guide_leaves_needs_you() {
    use crate::record::store::{take_undelivered, Side};
    let conn = open_memory().unwrap();
    let a = task(&conn, "Platform", "Fix the importer");
    let b = task(&conn, "Observability", "Alert rules");
    let c = task(&conn, "Observability", "Pager setup");
    let q = add_entry(&conn, &entry(&a.task.id, EntryKind::Question, "Keep bad rows?")).unwrap();
    let r = add_entry(&conn, &entry(&b.task.id, EntryKind::Result, "Rules are live.")).unwrap();
    let g = add_entry(&conn, &entry(&c.task.id, EntryKind::Guide, "Turn on the alerts")).unwrap();
    assert_eq!(home(&conn).needs_you.len(), 3);

    needs_dismiss(&conn, &[q.id.clone(), "no-such-entry".to_string(), "session:no-such-task".to_string()]).unwrap();
    let h = home(&conn);
    let ids: Vec<&str> = h.needs_you.iter().map(|n| n.entry_id.as_str()).collect();
    assert_eq!(ids, [r.id.as_str(), g.id.as_str()], "the question is gone, unknown ids are ignored");
    assert_eq!(h.spaces.iter().flat_map(|s| &s.tasks).find(|t| t.id == a.task.id).unwrap().open_questions, 0);
    assert_ne!(resolve_task(&conn, &a.task.id).unwrap().work_state, crate::record::store::WorkState::NeedsYou, "nothing is open any more");

    needs_dismiss(&conn, &[r.id.clone(), g.id.clone()]).unwrap();
    assert!(home(&conn).needs_you.is_empty());
    assert!(take_undelivered(&conn, Side::Desk, &[]).unwrap().is_empty(), "a front desk is not told about dismissed cards");
    assert!(crate::record::store::open_questions(&conn, None).unwrap().is_empty());
}

#[test]
fn a_dismissed_stuck_card_returns_with_a_new_stop() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Platform", "Fix the importer");
    with_session(&conn, &rec, "t9", "2020-01-01T00:00:00Z");
    let session = crate::record::store::live_session(&conn, &rec.task.id).unwrap().unwrap();
    let stuck = |conn: &Connection| record_home_with(conn, Ok(vec![terminal("t9", Some("claude-code"), Some("blocked"))]), Utc::now()).unwrap().needs_you.len();
    assert_eq!(stuck(&conn), 1);
    let created_at = record_home_with(&conn, Ok(vec![terminal("t9", Some("claude-code"), Some("blocked"))]), Utc::now()).unwrap().needs_you[0].created_at.clone();

    needs_dismiss(&conn, &[format!("session:{}", rec.task.id)]).unwrap();
    assert_eq!(stuck(&conn), 0);
    assert_eq!(crate::record::cfg_get(&conn, &format!("record.dismissed_stuck.{}", rec.task.id)), Some(created_at));

    crate::record::store::set_session(&conn, &session.id, "last_stop_at", Some("2020-01-02T00:00:00Z")).unwrap();
    assert_eq!(stuck(&conn), 1, "a new stop shows it again");
}

// ---- drafts and tasks that are starting ----

fn draft(conn: &Connection, task_id: &str, files_by: &str) -> String {
    let data = serde_json::json!({"draft": {"via": "teams", "to": ["Jordan"], "where": null, "subject": null, "files": [{"path": "C:/projects/Atlas/plan.md", "name": "plan.md"}], "files_by": files_by, "about": null, "stage": "review"}});
    crate::record::store::add_entry_with(conn, &crate::record::store::NewEntry { task_id, kind: EntryKind::Draft, body: "Hi Jordan", why: None, replaces: None, source_id: None, answer_to: None, session_id: None }, Some(&data)).unwrap().id
}

fn answers(conn: &Connection, task_id: &str) -> Vec<String> {
    crate::record::store::list_entries(conn, task_id, None).unwrap().into_iter().filter(|e| e.kind == EntryKind::Answer).map(|e| e.body).collect()
}

#[test]
fn a_draft_is_decided_once_and_the_session_is_told_what() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    h.down.set(true);
    let dir = std::env::temp_dir();
    let cases = [
        ("send", None, "Send it as written."),
        ("send", Some("Hi Jordan"), "Send it as written."),
        ("send", Some("Hello Jordan"), "Send this version instead, exactly as written:\n\nHello Jordan"),
        ("self", None, "I sent it myself. Do not send it."),
        ("change", Some("shorter"), "Do not send it yet. Change this: shorter"),
        ("skip", None, "Do not send it."),
    ];
    for (i, (action, text, said)) in cases.into_iter().enumerate() {
        let t = crate::record::store::create_task(&conn, "Atlas", &format!("Task {i}")).unwrap();
        let d = draft(&conn, &t.task.id, "session");
        draft_decide(&conn, &h, &dir, &d, action, text).unwrap();
        assert_eq!(answers(&conn, &t.task.id), [said]);
        let e = crate::record::store::get_entry(&conn, &d).unwrap().unwrap();
        assert_eq!((e.state.as_deref(), e.draft.unwrap().stage.as_str()), (Some("answered"), "done"));
        assert_eq!(e.body, if said.ends_with("Hello Jordan") { "Hello Jordan" } else { "Hi Jordan" });
        assert!(draft_decide(&conn, &h, &dir, &d, action, text).is_err(), "decided once");
        assert_ne!(crate::record::store::resolve_task(&conn, &t.task.id).unwrap().work_state.as_str(), "needs_you");
    }
}

#[test]
fn files_the_owner_attaches_keep_the_draft_until_they_are_on() {
    let (conn, h, now) = (open_memory().unwrap(), FakeHerdr::default(), Utc::now());
    h.down.set(true);
    let dir = std::env::temp_dir();
    let t = crate::record::store::create_task(&conn, "Atlas", "Send the plan").unwrap();
    let d = draft(&conn, &t.task.id, "owner");
    let home = record_home_with(&conn, Ok(Vec::new()), now).unwrap();
    let card = serde_json::to_value(&home.needs_you[0]).unwrap();
    assert_eq!((card["kind"].as_str(), card["draft"]["stage"].as_str(), card["explained"].as_bool()), (Some("draft"), Some("review"), Some(false)));
    assert_eq!(card["draft"]["files"][0]["exists"], false);
    assert!(draft_decide(&conn, &h, &dir, &d, "attached", None).is_err(), "not sent yet");
    assert!(draft_decide(&conn, &h, &dir, &d, "send", Some("  ")).is_err());

    draft_decide(&conn, &h, &dir, &d, "send", None).unwrap();
    let page = record_task_with(&conn, &t.task.id, &[], now).unwrap();
    assert_eq!(page.draft.unwrap().draft.unwrap().stage, "attach");
    assert_eq!(record_home_with(&conn, Ok(Vec::new()), now).unwrap().needs_you.len(), 1, "still under Needs you");
    assert!(draft_decide(&conn, &h, &dir, &d, "skip", None).is_err());

    draft_decide(&conn, &h, &dir, &d, "attached", None).unwrap();
    assert_eq!(answers(&conn, &t.task.id), ["Send it as written."], "attaching sends no message");
    assert!(record_home_with(&conn, Ok(Vec::new()), now).unwrap().needs_you.is_empty());
    assert!(record_task_with(&conn, &t.task.id, &[], now).unwrap().draft.is_none());
}

#[test]
fn a_task_waiting_for_its_session_says_starting() {
    let conn = open_memory().unwrap();
    let t = crate::record::store::create_task(&conn, "Atlas", "Fix the importer").unwrap();
    crate::record::store::want_start(&conn, &t.task.id).unwrap();
    let now = Utc::now();
    let home = record_home_with(&conn, Ok(Vec::new()), now).unwrap();
    let row = serde_json::to_value(&home.spaces[0].tasks[0]).unwrap();
    assert_eq!((row["starting"].as_bool(), row["start_error"].is_null()), (Some(true), true));
    assert!(record_task_with(&conn, &t.task.id, &[], now).unwrap().starting);
    assert!(record_overview(&conn, &[], now).unwrap()[0].starting);
}
