use super::*;
use crate::db::open_memory;
use crate::record::search::{find_tasks, search};

fn entry<'a>(task_id: &'a str, kind: EntryKind, body: &'a str) -> NewEntry<'a> {
    NewEntry { task_id, kind, body, why: None, replaces: None, source_id: None, answer_to: None, session_id: None }
}

#[test]
fn create_task_makes_space_and_unique_slug() {
    let conn = open_memory().unwrap();
    let a = create_task(&conn, "Atlas", "Move the pricing page").unwrap();
    let b = create_task(&conn, "atlas", "Move the pricing page").unwrap();
    assert_eq!(a.slug, "move-the-pricing-page");
    assert_eq!(b.slug, "move-the-pricing-page-2");
    assert_eq!(list_spaces(&conn).unwrap().len(), 1, "space names ignore case");
    assert_eq!(a.space.as_ref().unwrap().name, "Atlas");
    assert_eq!(a.task.category.as_deref(), Some("Atlas"));
    assert_eq!(a.work_state, WorkState::None);
}

#[test]
fn resolve_task_by_id_prefix_and_slug() {
    let conn = open_memory().unwrap();
    let a = create_task(&conn, "Atlas", "Fix the importer").unwrap();
    assert_eq!(resolve_task(&conn, &a.task.id).unwrap().task.id, a.task.id);
    assert_eq!(resolve_task(&conn, &a.task.id[..8]).unwrap().task.id, a.task.id);
    assert_eq!(resolve_task(&conn, "fix-the-importer").unwrap().task.id, a.task.id);
    let err = resolve_task(&conn, &a.task.id[..3]).unwrap_err();
    assert!(err.contains("No task matches"), "{err}");
}

#[test]
fn resolve_task_ambiguous_lists_candidates() {
    let conn = open_memory().unwrap();
    let a = create_task(&conn, "Atlas", "One").unwrap();
    let b = create_task(&conn, "Atlas", "Two").unwrap();
    conn.execute("UPDATE tasks SET id = 'abcdef-1' WHERE id = ?1", [&a.task.id]).unwrap();
    conn.execute("UPDATE tasks SET id = 'abcdef-2' WHERE id = ?1", [&b.task.id]).unwrap();
    let err = resolve_task(&conn, "abcdef").unwrap_err();
    assert!(err.contains("More than one task matches"), "{err}");
    assert!(err.contains("one") && err.contains("two"), "{err}");
}

#[test]
fn question_sets_needs_you_and_answer_clears_it() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "Fix the importer").unwrap();
    let q = add_entry(&conn, &entry(&t.task.id, EntryKind::Question, "Drop or keep bad rows?")).unwrap();
    assert_eq!(q.state.as_deref(), Some("open"));
    assert_eq!(resolve_task(&conn, &t.task.id).unwrap().work_state, WorkState::NeedsYou);
    assert_eq!(open_questions(&conn, None).unwrap().len(), 1);

    let mut ans = entry(&t.task.id, EntryKind::Answer, "Keep them");
    ans.answer_to = Some(&q.id);
    add_entry(&conn, &ans).unwrap();
    assert!(open_questions(&conn, Some(&t.task.id)).unwrap().is_empty());
    assert_eq!(resolve_task(&conn, &t.task.id).unwrap().work_state, WorkState::Parked, "no live session");

    let sid = insert_session(&conn, &t.task.id, "c-1", "a", "t9", "p9", "tb9").unwrap();
    let q2 = add_entry(&conn, &entry(&t.task.id, EntryKind::Question, "Again?")).unwrap();
    let mut ans2 = entry(&t.task.id, EntryKind::Answer, "Yes");
    ans2.answer_to = Some(&q2.id);
    add_entry(&conn, &ans2).unwrap();
    assert_eq!(resolve_task(&conn, &t.task.id).unwrap().work_state, WorkState::Running, "live session");
    assert!(live_session(&conn, &t.task.id).unwrap().unwrap().last_write_at.is_some(), "the question counted as a session write");
    end_session(&conn, &sid, "parked").unwrap();
    assert!(live_session(&conn, &t.task.id).unwrap().is_none());
}

#[test]
fn take_undelivered_is_once_only_and_sided() {
    let conn = open_memory().unwrap();
    let a = create_task(&conn, "Atlas", "One").unwrap();
    let b = create_task(&conn, "Atlas", "Two").unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Ask, "please look")).unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Result, "done")).unwrap();
    add_entry(&conn, &entry(&b.task.id, EntryKind::Result, "also done")).unwrap();
    add_entry(&conn, &entry(&a.task.id, EntryKind::Finding, "not a message")).unwrap();

    let for_task = take_undelivered(&conn, Side::Task, std::slice::from_ref(&a.task.id)).unwrap();
    assert_eq!(for_task.iter().map(|e| e.body.as_str()).collect::<Vec<_>>(), ["please look"]);
    assert!(take_undelivered(&conn, Side::Task, std::slice::from_ref(&a.task.id)).unwrap().is_empty(), "once only");

    let for_desk_b = take_undelivered(&conn, Side::Desk, std::slice::from_ref(&b.task.id)).unwrap();
    assert_eq!(for_desk_b.len(), 1);
    let for_desk_all = take_undelivered(&conn, Side::Desk, &[]).unwrap();
    assert_eq!(for_desk_all.iter().map(|e| e.body.as_str()).collect::<Vec<_>>(), ["done"]);
}

#[test]
fn entries_keep_why_and_replaces_newest_first() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    add_entry(&conn, &entry(&t.task.id, EntryKind::Finding, "first")).unwrap();
    let mut d = entry(&t.task.id, EntryKind::Decision, "Use the batch route");
    d.why = Some("it is the only one that keeps order");
    d.replaces = Some("row by row");
    add_entry(&conn, &d).unwrap();
    let all = list_entries(&conn, &t.task.id, None).unwrap();
    assert_eq!(all[0].body, "Use the batch route");
    assert_eq!(all[0].why.as_deref(), Some("it is the only one that keeps order"));
    assert_eq!(all[0].replaces.as_deref(), Some("row by row"));
    assert_eq!(list_entries(&conn, &t.task.id, Some(1)).unwrap().len(), 1);
}

#[test]
fn add_file_upserts() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    add_file(&conn, &t.task.id, "notes/a.md", "Notes", "first").unwrap();
    add_file(&conn, &t.task.id, "notes/a.md", "Notes v2", "second").unwrap();
    let files = list_files(&conn, &t.task.id).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].title, "Notes v2");
    assert_eq!(files[0].summary, "second");
}

#[test]
fn stands_and_work_state_round_trip() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    set_stands(&conn, &t.task.id, "Half way", Some("Finish the rest")).unwrap();
    set_stands(&conn, &t.task.id, "Nearly there", None).unwrap();
    set_work_state(&conn, &t.task.id, WorkState::Running).unwrap();
    let r = resolve_task(&conn, &t.task.id).unwrap();
    assert_eq!((r.stands.as_str(), r.next_step.as_str(), r.work_state), ("Nearly there", "Finish the rest", WorkState::Running));
    assert_eq!(list_records(&conn, false).unwrap().len(), 1);
}

#[test]
fn watch_open_then_arrived() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    let id = add_watch(&conn, &t.task.id, "Jordan's review", "pull_request", Some("PR 12")).unwrap();
    assert_eq!(list_watches(&conn, None).unwrap().len(), 1);
    close_watch(&conn, &id[..8], "arrived").unwrap();
    assert!(list_watches(&conn, Some(&t.task.id)).unwrap().is_empty());
    assert!(close_watch(&conn, "zzzzzzzz", "arrived").is_err());
}

#[test]
fn find_tasks_ranks_title_over_entry() {
    let conn = open_memory().unwrap();
    let a = create_task(&conn, "Atlas", "Fix the importer").unwrap();
    let b = create_task(&conn, "Beacon", "Alert rules").unwrap();
    add_entry(&conn, &entry(&b.task.id, EntryKind::Finding, "the importer feeds these alerts")).unwrap();
    create_task(&conn, "Beacon", "Unrelated").unwrap();
    let hits = find_tasks(&conn, "importer", 5).unwrap();
    assert_eq!(hits.iter().map(|r| r.task.id.as_str()).collect::<Vec<_>>(), [a.task.id.as_str(), b.task.id.as_str()]);
}

#[test]
fn search_survives_operators() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "Fix the importer").unwrap();
    add_entry(&conn, &entry(&t.task.id, EntryKind::Finding, "rows with a dash - are dropped")).unwrap();
    for q in ["\"", "a - b", "x OR", "foo:*", "", "NEAR(", "importer AND"] {
        assert!(search(&conn, q, 10).is_ok(), "search failed on {q:?}");
        assert!(find_tasks(&conn, q, 5).is_ok(), "find failed on {q:?}");
    }
    assert!(search(&conn, "", 10).unwrap().is_empty());
    let hits = search(&conn, "dropped rows", 10).unwrap();
    assert_eq!(hits[0].kind, "entry");
    assert_eq!(hits[0].task_title, "Fix the importer");
    assert_eq!(hits[0].space, "Atlas");
}

#[test]
fn sources_and_achievements_are_stored() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    let sid = add_source(&conn, "chat", Some("Alex Morgan"), "Can you look at the importer?", None).unwrap();
    let mut ask = entry(&t.task.id, EntryKind::Ask, "Look at the importer");
    ask.source_id = Some(&sid);
    add_entry(&conn, &ask).unwrap();
    assert_eq!(get_source(&conn, &sid).unwrap().unwrap().sender.as_deref(), Some("Alex Morgan"));
    suggest_achievement(&conn, &t.task.id, "Importer fixed", "It dropped rows", "No more lost data").unwrap();
    let n: i64 = conn.query_row("SELECT count(*) FROM achievements WHERE status = 'suggested'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

#[test]
fn an_answered_question_is_not_handed_to_the_desk_again() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "One").unwrap();
    let q = add_entry(&conn, &entry(&t.task.id, EntryKind::Question, "Which way?")).unwrap();
    let mut ans = entry(&t.task.id, EntryKind::Answer, "The short way");
    ans.answer_to = Some(&q.id);
    add_entry(&conn, &ans).unwrap();
    assert!(peek_undelivered(&conn, Side::Desk, &[]).unwrap().is_empty(), "the owner has seen it: they answered it");
    assert!(take_undelivered(&conn, Side::Desk, &[]).unwrap().is_empty());
    assert_eq!(take_undelivered(&conn, Side::Task, &[]).unwrap().len(), 1, "the answer still goes to the task");
}

#[test]
fn a_task_is_found_by_its_short_name_in_any_case() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "Fix the importer").unwrap();
    assert_eq!(resolve_task(&conn, "Fix-The-Importer").unwrap().task.id, t.task.id);
}

#[test]
fn many_first_opens_at_once_all_succeed() {
    let dir = std::env::temp_dir().join(format!("unpack-first-open-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tasks.db");
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let path = path.clone();
            std::thread::spawn(move || crate::db::open(&path).map(|_| ()).map_err(|e| e.to_string()))
        })
        .collect();
    for t in threads {
        assert_eq!(t.join().unwrap(), Ok(()));
    }
    let _ = std::fs::remove_dir_all(dir);
}
