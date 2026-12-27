use super::*;
use crate::db::{open, open_memory};
use crate::record::herdr::fake::FakeHerdr;
use crate::record::store::{insert_session, list_entries, list_files, list_records, list_watches, live_session, open_questions, resolve_task, sessions_for_task, EntryKind};

fn ctx<'a>(conn: &'a Connection, herdr: &'a FakeHerdr, task: Option<&str>) -> Ctx<'a> {
    Ctx { conn, herdr, task_env: task.map(String::from), desk_env: None, rules_env: Some(RULES_VERSION.to_string()), data_dir: std::env::temp_dir(), cwd: std::env::temp_dir(), stdin: None }
}

/// A fresh folder for a session to work in.
fn work_folder() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-cli-work-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sh(c: &Ctx, line: &[&str]) -> Out {
    run(c, &line.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

fn ok(c: &Ctx, line: &[&str]) -> String {
    let out = sh(c, line);
    assert_eq!(out.code, 0, "{line:?} failed: {}", out.text);
    out.text
}

#[test]
fn new_then_find_round_trip() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    assert!(ok(&c, &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]).starts_with("fix-the-importer"));
    let found = ok(&c, &["find", "importer"]);
    assert!(found.contains("Atlas › Fix the importer"), "{found}");
    assert!(found.contains("fix-the-importer"), "{found}");
    assert!(ok(&c, &["find", "nothing-like-this"]).contains("No task matches"));
    let status = ok(&c, &["status"]);
    assert!(status.contains("Atlas") && status.contains("Fix the importer"), "{status}");
}

#[test]
fn note_without_task_is_an_error() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let out = sh(&ctx(&conn, &h, None), &["note", "finding", "x"]);
    assert_eq!(out.code, 1);
    assert!(out.text.contains("--task"), "{}", out.text);
}

#[test]
fn note_and_stand_show_up_in_show() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]);
    let c = ctx(&conn, &h, Some("fix-the-importer"));
    ok(&c, &["note", "decision", "Use batches", "--why", "keeps order", "--replaces", "row by row"]);
    ok(&c, &["stand", "Half way", "--next", "Finish the rest"]);
    assert_eq!(sh(&c, &["note", "gossip", "x"]).code, 1, "unknown kind");
    let brief = ok(&c, &["show", "fix-the-importer"]);
    assert!(brief.contains("Half way") && brief.contains("Finish the rest") && brief.contains("Use batches"), "{brief}");
    let full = ok(&c, &["show", "fix-the-importer", "--full"]);
    assert!(full.contains("keeps order") && full.contains("row by row"), "{full}");
}

#[test]
fn ask_then_answer_round_trip() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]);
    let task = ctx(&conn, &h, Some("fix-the-importer"));
    ok(&task, &["ask", "Drop or keep bad rows?", "--options", "Drop | Keep"]);
    let inbox = ok(&desk, &["inbox"]);
    assert!(inbox.contains("Drop or keep bad rows?"), "{inbox}");
    let q = open_questions(&conn, None).unwrap().remove(0);
    assert!(inbox.contains(&q.id[..8]), "{inbox}");

    ok(&desk, &["answer", &q.id[..8], "Keep them"]);
    assert!(ok(&desk, &["inbox"]).contains("Nothing is waiting"));
    let got = ok(&task, &["wait", "--timeout", "0"]);
    assert!(got.contains("Keep them"), "{got}");
    assert_eq!(ok(&task, &["wait", "--timeout", "0"]), NOTHING_NEW, "an answer is handed over once");
    assert_eq!(sh(&desk, &["answer", "zzzzzzzz", "x"]).code, 1);
}

#[test]
fn wait_desk_filters_by_task() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Other thing", "--later"]);
    ok(&ctx(&conn, &h, Some("one-thing")), &["report", "First is finished"]);
    ok(&ctx(&conn, &h, Some("other-thing")), &["report", "Second is finished"]);
    let only = ok(&desk, &["wait", "--desk", "one-thing", "--timeout", "0"]);
    assert!(only.contains("First is finished") && !only.contains("Second"), "{only}");
    let rest = ok(&desk, &["wait", "--desk", "--timeout", "0"]);
    assert!(rest.contains("Second is finished") && !rest.contains("First"), "{rest}");
}

#[test]
fn a_short_wait_does_not_claim_to_be_a_waiter() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    insert_session(&conn, &id, "c-1", "a", "t1", "p1", "tb1").unwrap();
    assert_eq!(ok(&ctx(&conn, &h, Some("one-thing")), &["wait", "--timeout", "0"]), NOTHING_NEW);
    assert!(live_session(&conn, &id).unwrap().unwrap().waiter_seen_at.is_none(), "it ends in seconds, so items after it must still be nudged");
}

#[test]
fn a_task_sessions_wait_is_capped_and_a_desks_is_not() {
    assert_eq!(wait_limit(false, None), Duration::from_secs(5));
    assert_eq!(wait_limit(false, Some(43_200)), Duration::from_secs(5), "an old session asking for hours gets seconds");
    assert_eq!(wait_limit(false, Some(1)), Duration::from_secs(1));
    assert_eq!(wait_limit(true, None), Duration::from_secs(12 * 3600));
    assert_eq!(wait_limit(true, Some(600)), Duration::from_secs(600));
}

#[test]
fn unknown_command_lists_commands() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let out = sh(&ctx(&conn, &h, None), &["frobnicate"]);
    assert_eq!(out.code, 1);
    assert!(out.text.contains("find") && out.text.contains("note"), "{}", out.text);
    assert_eq!(sh(&ctx(&conn, &h, None), &[]).code, 1);
}

#[test]
fn json_flag_gives_one_object() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    let v: serde_json::Value = serde_json::from_str(&ok(&c, &["new", "--space", "Atlas", "--title", "One thing", "--json", "--later"])).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["slug"], "one-thing");
    let out = sh(&c, &["show", "missing-task", "--json"]);
    assert_eq!(out.code, 1);
    let v: serde_json::Value = serde_json::from_str(&out.text).unwrap();
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("No task matches"));
}

#[test]
fn files_watches_and_config() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let mut c = ctx(&conn, &h, Some("one-thing"));
    c.cwd = work_folder();
    std::fs::create_dir_all(c.cwd.join("notes")).unwrap();
    std::fs::write(c.cwd.join("notes").join("a.md"), "# notes").unwrap();
    ok(&c, &["file", "add", "notes/a.md", "--title", "Notes", "--summary", "what was found"]);
    let full = c.cwd.join("notes").join("a.md").display().to_string();
    assert!(ok(&c, &["show", "one-thing"]).contains(&full), "stored as a full path");
    let err = sh(&c, &["file", "add", "notes/gone.md", "--title", "Gone"]);
    assert!(err.code == 1 && err.text.contains(&c.cwd.display().to_string()), "names the folder it looked in: {}", err.text);
    ok(&c, &["watch", "add", "Jordan's review", "--kind", "pull_request", "--ref", "PR 12"]);
    let list = ok(&c, &["watch", "list"]);
    assert!(list.contains("Jordan's review"), "{list}");
    let id = list.split_whitespace().next().unwrap().to_string();
    ok(&c, &["watch", "done", &id]);
    assert!(ok(&c, &["watch", "list"]).contains("Nothing"));
    assert_eq!(ok(&c, &["achieve", "Importer fixed", "--background", "It dropped rows", "--value", "No lost data"]), "Noted as a win for this task.");
    let wins: i64 = conn.query_row("SELECT count(*) FROM achievements WHERE status = 'win'", [], |r| r.get(0)).unwrap();
    assert_eq!(wins, 1);

    let desk = ctx(&conn, &h, None);
    ok(&desk, &["config", "set", "record.idle_minutes", "30"]);
    assert_eq!(ok(&c, &["config", "get", "record.idle_minutes"]).trim(), "30");
    assert_eq!(sh(&desk, &["config", "set", "model", "x"]).code, 1, "only record.* keys");
}

#[test]
fn tell_records_an_ask_with_its_source() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let sid = ok(&c, &["source", "add", "--kind", "chat", "--sender", "Alex Morgan", "--text", "Please look at this"]);
    let sid = sid.split_whitespace().next().unwrap().to_string();
    ok(&c, &["tell", "one-thing", "Look", "at", "it", "--source", &sid]);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    let e = list_entries(&conn, &id, None).unwrap().remove(0);
    assert_eq!((e.kind, e.body.as_str(), e.source_id.as_deref()), (EntryKind::Ask, "Look at it", Some(sid.as_str())));
    assert!(ok(&c, &["search", "please look"]).contains("Please look"));
}

#[test]
fn concurrent_wait_and_note() {
    let dir = std::env::temp_dir().join(format!("unpack-test-{}", crate::models::new_id()));
    let path = dir.join("tasks.db");
    {
        let conn = open(&path).unwrap();
        ok(&ctx(&conn, &FakeHerdr::default(), None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    }
    let writer = {
        let path = path.clone();
        std::thread::spawn(move || {
            let (conn, h) = (open(&path).unwrap(), FakeHerdr::default());
            let c = ctx(&conn, &h, Some("one-thing"));
            (0..50).map(|i| sh(&c, &["note", "progress", &format!("step {i}")]).code).sum::<i32>()
        })
    };
    let waiter = {
        let path = path.clone();
        std::thread::spawn(move || {
            let (conn, h) = (open(&path).unwrap(), FakeHerdr::default());
            let c = ctx(&conn, &h, Some("one-thing"));
            (0..50).map(|_| sh(&c, &["wait", "--timeout", "0"]).code).sum::<i32>()
        })
    };
    assert_eq!(writer.join().unwrap(), 0, "a note failed while the waiter polled");
    assert_eq!(waiter.join().unwrap(), 0, "a poll failed while notes were written");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn identifier_matches_the_app_config() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(conf["identifier"], crate::IDENTIFIER);
}

#[test]
fn brief_and_hook_commands() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    assert!(ok(&ctx(&conn, &h, None), &["brief", "one-thing"]).contains("# Task: One thing"));

    let mut inside = ctx(&conn, &h, Some("one-thing"));
    inside.stdin = Some("{\"session_id\":\"c-5\"}".to_string());
    assert!(ok(&inside, &["brief"]).contains("You are working one task"));
    assert!(ok(&inside, &["hook", "session-start"]).contains("# Task: One thing"));
    assert_eq!(ok(&inside, &["hook", "stop"]), "", "no session row, nothing to check");
    assert_eq!(sh(&inside, &["hook", "other"]).code, 1);
    assert!(ok(&inside, &["recall", "anything"]).contains("Nothing"));

    let mut outside = ctx(&conn, &h, None);
    outside.stdin = Some("{}".to_string());
    assert_eq!(ok(&outside, &["hook", "session-start"]), "", "a session that is not a task session gets nothing");
    assert_eq!(ok(&outside, &["hook", "stop"]), "");
}

#[test]
fn open_park_close_commands() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    assert!(ok(&c, &["open", "one-thing", "--account", "b"]).contains("Started"));
    assert!(ok(&c, &["open", "one-thing"]).contains("already open"));
    assert!(ok(&c, &["status"]).contains("[idle]"), "what the session is really doing");
    ok(&c, &["park", "one-thing"]);
    assert!(ok(&c, &["status"]).contains("[parked]"));
    assert_eq!(sh(&c, &["close", "one-thing"]).code, 1, "no result yet");
    ok(&ctx(&conn, &h, Some("one-thing")), &["report", "All finished"]);
    assert!(ok(&c, &["close", "one-thing"]).contains("Closed"));
    assert!(ok(&c, &["status"]).contains("No open tasks"));
    ok(&c, &["sweep", "--force"]);

    ok(&c, &["new", "--space", "Atlas", "--title", "Old idea", "--later"]);
    ok(&c, &["close", "old-idea", "--dropped"]);
    assert_eq!(resolve_task(&conn, "old-idea").unwrap().task.status, crate::models::Status::Dropped);
}

#[test]
fn tell_and_answer_reach_the_session() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let told = ok(&c, &["tell", "one-thing", "Look at it"]);
    assert!(told.contains("opened"), "{told}");
    assert_eq!(h.called("new_space"), 1);
    ok(&ctx(&conn, &h, Some("one-thing")), &["ask", "Which way?", "--open"]);
    let q = open_questions(&conn, None).unwrap().remove(0);
    conn.execute("UPDATE sessions SET started_at = '2026-01-01T00:00:00Z'", []).unwrap();
    assert!(ok(&c, &["answer", &q.id[..8], "The short way"]).contains("nudged"));

    h.down.set(true);
    let told = ok(&c, &["tell", "one-thing", "And this"]);
    assert!(told.contains("Recorded") && told.contains("Herdr is not running"), "the ask is kept even when it cannot be delivered: {told}");
}

#[test]
fn tree_commands_and_close_clean_up() {
    let root = std::env::temp_dir().join(format!("unpack-cli-tree-{}", crate::models::new_id()));
    let repo = root.join("atlas");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&repo).args(args).output().unwrap().status.success(), "git {args:?}");
    git(&["init", "-q", "-b", "main"]);
    git(&["-c", "user.email=sam@example.org", "-c", "user.name=Sam", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "first"]);

    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    // An install from before the trees folder became a choice keeps them beside the repository.
    crate::record::cfg_set(&conn, "record.trees_beside_repo", "1").unwrap();
    let mut c = ctx(&conn, &h, Some("one-thing"));
    c.data_dir = root.join("data");
    let mut desk = ctx(&conn, &h, None);
    desk.data_dir = root.join("data");
    ok(&desk, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let path = ok(&c, &["tree", "add", repo.to_str().unwrap()]);
    assert_eq!(std::path::PathBuf::from(path.trim()), root.join("_trees").join("atlas").join("one-thing"));
    assert!(std::path::Path::new(path.trim()).is_dir());
    std::fs::write(std::path::Path::new(path.trim()).join("note.txt"), "keep me").unwrap();

    assert!(ok(&desk, &["close", "one-thing", "--dropped"]).contains("Closed"));
    assert!(!std::path::Path::new(path.trim()).exists(), "closing a task removes its working copies");
    assert!(root.join("data").join("salvage").join("one-thing-atlas.patch").is_file(), "after saving what was in them");

    ok(&desk, &["config", "set", "record.trees_root", root.join("elsewhere").to_str().unwrap()]);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Other thing", "--later"]);
    let path = ok(&c, &["tree", "add", repo.to_str().unwrap(), "--task", "other-thing", "--branch", "try/it"]);
    assert!(path.trim().replace('\\', "/").ends_with("elsewhere/atlas/other-thing"), "{path}");
    assert!(ok(&c, &["tree", "done", "--task", "other-thing"]).contains("Removed"));
    assert!(!std::path::Path::new(path.trim()).exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn front_desk_commands_are_refused_inside_a_task_session() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let inside = ctx(&conn, &h, Some("one-thing"));
    ok(&inside, &["ask", "Which way?", "--open"]);
    let q = open_questions(&conn, None).unwrap().remove(0);
    let attempts: [&[&str]; 8] = [
        &["answer", &q.id[..8], "The way I like"],
        &["tell", "one-thing", "Do something else"],
        &["new", "--space", "Atlas", "--title", "Sneaky", "--later"],
        &["open", "one-thing"],
        &["park", "one-thing"],
        &["close", "one-thing", "--dropped"],
        &["config", "set", "record.account_cmd.a", "calc"],
        &["sweep", "--force"],
    ];
    for line in attempts {
        let out = sh(&inside, line);
        assert_eq!(out.code, 1, "{line:?} should be refused");
        assert!(out.text.contains("front desk"), "{line:?}: {}", out.text);
    }
    assert_eq!(open_questions(&conn, None).unwrap().len(), 1, "a session cannot answer its own question");
    assert_eq!(ok(&inside, &["config", "get", "record.idle_minutes"]), "");
    ok(&inside, &["show", "one-thing"]);
}

#[test]
fn answer_needs_enough_of_the_question_id() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    ok(&ctx(&conn, &h, Some("one-thing")), &["ask", "How long may it take?", "--open"]);
    let q = open_questions(&conn, None).unwrap().remove(0);
    let out = sh(&desk, &["answer", &q.id[..1], "weeks", "is", "fine"]);
    assert_eq!(out.code, 1, "one character must not pick a question: {}", out.text);
    assert_eq!(open_questions(&conn, None).unwrap().len(), 1);
    ok(&desk, &["answer", &q.id[..6], "two weeks is fine"]);
}

#[test]
fn backup_copies_the_database_without_changing_it() {
    let dir = std::env::temp_dir().join(format!("unpack-backup-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (from, to) = (dir.join("tasks.db"), dir.join("copy.db"));
    {
        let old = rusqlite::Connection::open(&from).unwrap();
        old.execute_batch("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT); INSERT INTO tasks VALUES ('1', 'Keep me');").unwrap();
    }
    backup(&from, &to).unwrap();
    let copy = rusqlite::Connection::open(&to).unwrap();
    assert_eq!(copy.query_row("SELECT title FROM tasks", [], |r| r.get::<_, String>(0)).unwrap(), "Keep me");
    let source = rusqlite::Connection::open(&from).unwrap();
    let tables: i64 = source.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table'", [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 1, "a backup is taken before the new tables are added");
    assert!(backup(&from, &to).is_err(), "an existing backup is never overwritten");
    assert!(backup(&dir.join("missing.db"), &dir.join("x.db")).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn words_that_look_like_options_stay_in_the_text() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let c = ctx(&conn, &h, Some("one-thing"));
    ok(&c, &["note", "finding", "pass", "--verbose", "to", "it", "--why", "it prints more"]);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    let e = list_entries(&conn, &id, None).unwrap().remove(0);
    assert_eq!((e.body.as_str(), e.why.as_deref()), ("pass --verbose to it", Some("it prints more")));
    assert_eq!(sh(&c, &["note", "finding", "x", "--why"]).code, 1, "a known option still needs its value");
}

#[test]
fn a_setting_can_be_cleared() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["config", "set", "record.account_override", "b"]);
    ok(&c, &["config", "unset", "record.account_override"]);
    assert_eq!(ok(&c, &["config", "get", "record.account_override"]), "");
    assert_eq!(sh(&ctx(&conn, &h, Some("x")), &["config", "unset", "record.account_override"]).code, 1, "front desk only");
}

fn desk_of(conn: &Connection, slug: &str) -> Option<String> {
    conn.query_row("SELECT desk_id FROM tasks WHERE slug = ?1", [slug], |r| r.get(0)).unwrap()
}

#[test]
fn new_tell_and_answer_stamp_the_in_app_desk() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let mut desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Plain one", "--later"]);
    assert_eq!(desk_of(&conn, "plain-one"), None, "a terminal front desk leaves no stamp");

    desk.desk_env = Some("desk-1".into());
    ok(&desk, &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]);
    assert_eq!(desk_of(&conn, "fix-the-importer").as_deref(), Some("desk-1"));

    desk.desk_env = Some("desk-2".into());
    ok(&desk, &["tell", "fix-the-importer", "Check the date column"]);
    assert_eq!(desk_of(&conn, "fix-the-importer").as_deref(), Some("desk-2"), "the last desk to hand something over is the one that gets the answer");

    ok(&ctx(&conn, &h, Some("fix-the-importer")), &["ask", "Keep bad rows?", "--options", "Keep | Drop"]);
    let q = open_questions(&conn, None).unwrap().remove(0);
    desk.desk_env = Some("desk-3".into());
    ok(&desk, &["answer", &q.id[..8], "Keep them"]);
    assert_eq!(desk_of(&conn, "fix-the-importer").as_deref(), Some("desk-3"));
}

#[test]
fn an_in_app_front_desk_cannot_change_settings() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let mut desk = ctx(&conn, &h, None);
    desk.desk_env = Some("desk-1".into());
    for line in [&["config", "set", "record.desk_allow", "[\"Bash\"]"][..], &["config", "set", "record.account_cmd.one", "calc; claude"], &["config", "unset", "record.default_folder"]] {
        let out = sh(&desk, line);
        assert_eq!(out.code, 1, "{line:?}");
        assert!(out.text.contains("owner"), "{}", out.text);
    }
    assert_eq!(cfg_get(&conn, "record.desk_allow"), None);
    ok(&desk, &["config", "get", "record.default_folder"]);
    ok(&ctx(&conn, &h, None), &["config", "set", "record.default_folder", "C:/projects"]);
}

#[test]
fn import_brings_a_sessions_tasks_into_the_record() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let file = std::env::temp_dir().join(format!("unpack-import-{}.json", crate::models::new_id()));
    std::fs::write(
        &file,
        r#"{"session": "Atlas work", "tasks": [
            {"space": "Atlas", "title": "Fix the importer", "ask": "Alex Morgan asked for the importer by Friday", "stands": "CSV done", "next": "Do JSON",
             "decisions": [{"what": "CSV first", "why": "Most files are CSV"}], "findings": ["14 rows have no date"],
             "waiting_on": ["Jordan's reply"], "files": [{"path": "C:/projects/atlas/notes.md", "summary": "Notes"}]},
            {"space": "Atlas", "title": "Old idea", "ask": "x", "stands": "y", "next": "z"},
            {"space": "Beacon", "title": "Alert rules", "ask": "Sam wants alerts", "stands": "", "next": ""}
        ]}"#,
    )
    .unwrap();
    let path = file.to_string_lossy().to_string();
    let out = ok(&ctx(&conn, &h, None), &["import", &path, "--session", "7b6f0f6e-1111-4222-8333-444455556666", "--account", "two", "--skip", "2"]);
    assert!(out.contains("fix-the-importer") && out.contains("alert-rules") && !out.contains("old-idea"), "{out}");
    assert!(h.calls.borrow().is_empty(), "importing starts no session");

    let rec = resolve_task(&conn, "fix-the-importer").unwrap();
    assert_eq!((rec.stands.as_str(), rec.next_step.as_str(), rec.space.as_ref().unwrap().name.as_str()), ("CSV done", "Do JSON", "Atlas"));
    let kinds: Vec<(EntryKind, String)> = list_entries(&conn, &rec.task.id, None).unwrap().into_iter().rev().map(|e| (e.kind, e.body)).collect();
    assert_eq!(kinds[0], (EntryKind::Ask, "Alex Morgan asked for the importer by Friday".to_string()));
    assert!(kinds.contains(&(EntryKind::Decision, "CSV first".to_string())) && kinds.contains(&(EntryKind::Finding, "14 rows have no date".to_string())));
    assert_eq!(list_watches(&conn, Some(&rec.task.id)).unwrap()[0].what, "Jordan's reply");
    assert_eq!(list_files(&conn, &rec.task.id).unwrap()[0].path, "C:/projects/atlas/notes.md");
    let old = sessions_for_task(&conn, &rec.task.id).unwrap();
    assert_eq!((old.len(), old[0].claude_session_id.as_deref(), old[0].account.as_deref(), old[0].ended_at.is_some()), (1, Some("7b6f0f6e-1111-4222-8333-444455556666"), Some("two"), true), "the old conversation stays searchable and is not live");
    assert!(live_session(&conn, &rec.task.id).unwrap().is_none());

    // Importing the same file again adds nothing twice.
    ok(&ctx(&conn, &h, None), &["import", &path, "--skip", "2"]);
    assert_eq!(list_records(&conn, false).unwrap().iter().filter(|r| r.task.title == "Fix the importer").count(), 1);
    assert_eq!(sh(&ctx(&conn, &h, Some("fix-the-importer")), &["import", &path]).code, 1, "front desk only");
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_question_can_carry_answer_buttons() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]);
    ok(&ctx(&conn, &h, Some("fix-the-importer")), &["ask", "Keep the bad rows?", "--options", "Keep them | Drop them |  "]);
    let q = &open_questions(&conn, None).unwrap()[0];
    assert_eq!((q.body.as_str(), q.options.clone()), ("Keep the bad rows?", vec!["Keep them".to_string(), "Drop them".to_string()]));
    ok(&ctx(&conn, &h, Some("fix-the-importer")), &["ask", "Plain question?", "--open"]);
    assert!(open_questions(&conn, None).unwrap().iter().any(|q| q.body == "Plain question?" && q.options.is_empty()));
}

#[test]
fn suggest_offers_a_task_without_adding_it() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let mut desk = ctx(&conn, &h, None);
    desk.desk_env = Some("desk-1".to_string());
    let out = ok(&desk, &["suggest", "--space", "Pricing", "--title", "Price the Beacon plan", "Alex", "Morgan", "asks", "for", "a", "price"]);
    assert!(out.contains("owner"), "{out}");
    assert!(resolve_task(&conn, "price-the-beacon-plan").is_err());
    let open = crate::record::offers::open_suggestions(&conn).unwrap();
    assert_eq!((open.len(), open[0].body.as_str()), (1, "Alex Morgan asks for a price"));
    assert_eq!(sh(&desk, &["suggest", "--space", "Pricing", "words"]).code, 1, "a title is needed");
    assert!(h.calls.borrow().is_empty());
}

#[test]
fn schedule_suggest_offers_a_schedule_without_running_it() {
    use crate::record::schedules;
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    conn.execute("DELETE FROM schedules", []).unwrap(); // the "Look for achievements" offer made when the database was first opened
    let mut desk = ctx(&conn, &h, None);
    desk.desk_env = Some("desk-1".to_string());
    let out = ok(&desk, &["schedule", "suggest", "--title", "Morning check", "--daily", "8:30", "--weekdays", "Check", "for", "updates", "on", "every", "task."]);
    assert!(out.contains("owner"), "{out}");
    ok(&desk, &["schedule", "suggest", "--title", "Look at chat", "--every", "2h", "Check my chat and email."]);
    let all = schedules::list(&conn).unwrap();
    assert_eq!(all.len(), 2);
    let morning = all.iter().find(|s| s.title == "Morning check").unwrap();
    assert_eq!((morning.state.as_str(), morning.when.as_str(), morning.prompt.as_str(), morning.desk_id.as_deref()), ("suggested", "Weekdays at 8:30", "Check for updates on every task.", Some("desk-1")));
    assert_eq!(all.iter().find(|s| s.title == "Look at chat").unwrap().when, "Every 2 hours");
    assert!(schedules::due(&conn, chrono::Utc::now() + chrono::Duration::days(3), chrono::Utc::now()).unwrap().is_empty(), "nothing runs before the owner's yes");
    let listed = ok(&desk, &["schedule", "list"]);
    assert!(listed.contains("Morning check (suggested): Weekdays at 8:30"), "{listed}");
    let json: Value = serde_json::from_str(&ok(&desk, &["schedule", "list", "--json"])).unwrap();
    assert_eq!(json["schedules"].as_array().map(Vec::len), Some(2));
    for bad in [
        &["schedule", "suggest", "--daily", "08:30", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "--every", "30m", "--daily", "08:30", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "--every", "3m", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "--every", "30m", "--weekdays", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "--daily", "25:00", "Do it"][..],
        &["schedule", "suggest", "--title", "A", "--daily", "08:30"][..],
        &["schedule", "nope"][..],
    ] {
        assert_eq!(sh(&desk, bad).code, 1, "{bad:?}");
    }
    assert_eq!(schedules::list(&conn).unwrap().len(), 2, "a refused offer stores nothing");
    let task = sh(&ctx(&conn, &h, Some("fix-the-importer")), &["schedule", "suggest", "--title", "A", "--every", "30m", "Do it"]);
    assert!(task.code == 1 && task.text.contains("front desk command"), "{}", task.text);
    assert_eq!(sh(&ctx(&conn, &h, Some("fix-the-importer")), &["schedule", "list"]).code, 0, "listing is for anyone");
    assert!(sh(&desk, &["schedule", "--help"]).text.contains("--weekdays"));
}

// ---- refinements: asking, reporting, guides, steps, spaces ----

fn one_task(conn: &Connection, h: &FakeHerdr) {
    ok(&ctx(conn, h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
}

#[test]
fn a_question_is_checked_before_it_is_stored() {
    let opts = Some("Send now | Wait");
    assert_eq!(check_ask("Send it?", None, opts, Some("send NOW"), false).unwrap(), (vec!["Send now".to_string(), "Wait".to_string()], Some("Send now".to_string())));
    assert_eq!(check_ask("What should the page say?", Some("Jordan wants it short."), None, None, true).unwrap(), (vec![], None));
    #[allow(clippy::type_complexity)]
    let cases: [(&str, Option<&str>, Option<&str>, Option<&str>, bool, &str); 7] = [
        ("Send it?", None, None, None, false, "Add --options \"Yes | No\" (or your choices). For a question with no fixed answers add --open."),
        ("Send it?", None, Some(" | "), None, false, "Add --options"),
        (&"x".repeat(281), None, opts, None, false, "Too long for a question. Ask it in one or two sentences and put the background in --context \"<text>\"."),
        ("Send it?", Some(&"y".repeat(1201)), opts, None, false, "unpack file add"),
        ("Pick one?", None, Some("a | b | c | d | e | f"), None, false, "At most 5 options"),
        ("Pick one?", None, Some(&"a long option ".repeat(5)), None, false, "at most 60 characters"),
        ("Send it?", None, opts, Some("Later"), false, "--recommend must be one of the options: Send now | Wait."),
    ];
    for (q, context, options, recommend, open, error) in cases {
        let got = check_ask(q, context, options, recommend, open).unwrap_err();
        assert!(got.contains(error), "{got}");
    }
    assert!(check_ask("Anything?", None, None, Some("Yes"), true).unwrap_err().contains("--recommend needs --options"));
    assert!(check_ask(&"x".repeat(280), Some(&"y".repeat(1200)), Some("a | b | c | d | e"), None, false).is_ok(), "the limits themselves are fine");
}

#[test]
fn ask_stores_its_context_and_recommendation() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    let out = sh(&c, &["ask", "Send the summary to Jordan?"]);
    assert_eq!((out.code, open_questions(&conn, None).unwrap().len()), (1, 0), "refused, nothing stored: {}", out.text);
    let said = ok(&c, &["ask", "Send the summary to Jordan?", "--context", "It goes to the Atlas channel.", "--options", "Post it | Not yet", "--recommend", "Post it"]);
    assert!(!said.contains("Keep `unpack wait`"), "{said}");
    let q = open_questions(&conn, None).unwrap().remove(0);
    assert_eq!((q.context.as_deref(), q.recommend.as_deref(), q.options.len()), (Some("It goes to the Atlas channel."), Some("Post it"), 2));
    let inbox = ok(&ctx(&conn, &h, None), &["inbox"]);
    assert!(inbox.contains("Context: It goes to the Atlas channel.") && inbox.contains("it would pick: Post it"), "{inbox}");
}

#[test]
fn help_prints_how_a_command_is_used_and_writes_nothing() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    for verb in ["ask", "report", "guide", "note", "stand", "step"] {
        for flag in ["--help", "-h"] {
            let out = ok(&c, &[verb, flag]);
            assert!(out.starts_with(&format!("Usage: unpack {verb}")), "{verb} {flag}: {out}");
        }
    }
    assert!(ok(&c, &["ask", "--help", "Is this stored?"]).starts_with("Usage: unpack ask"));
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    assert!(list_entries(&conn, &id, None).unwrap().iter().all(|e| e.kind == EntryKind::Ask), "nothing was written");
    assert!(ok(&c, &["--help"]).contains("Commands:"));
}

#[test]
fn a_text_that_starts_with_an_unknown_option_is_refused() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    for line in [&["ask", "--question", "Send it?", "--open"][..], &["report", "--summary-text", "Done"], &["note", "finding", "--verbose", "x"], &["stand", "--place", "half"]] {
        let out = sh(&c, line);
        assert_eq!(out.code, 1, "{line:?}");
        assert!(out.text.contains("Usage: unpack"), "says how to redo it: {}", out.text);
    }
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    assert!(list_entries(&conn, &id, None).unwrap().iter().all(|e| e.kind == EntryKind::Ask));
}

#[test]
fn a_report_is_short_and_registers_its_files() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let mut c = ctx(&conn, &h, Some("one-thing"));
    c.cwd = work_folder();
    std::fs::write(c.cwd.join("summary.md"), "# summary").unwrap();
    std::fs::create_dir_all(c.cwd.join("out")).unwrap();
    std::fs::write(c.cwd.join("out").join("rows.csv"), "a,b").unwrap();
    let long = "word ".repeat(141);
    assert_eq!(sh(&c, &["report", &long]).text, "Too long. Say the result in 2-4 sentences. Put detail in a file and add --file <path>.");
    let missing = sh(&c, &["report", "Done.", "--file", "gone.md"]);
    assert!(missing.code == 1 && missing.text.contains(&c.cwd.display().to_string()), "{}", missing.text);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    assert!(list_entries(&conn, &id, None).unwrap().iter().all(|e| e.kind == EntryKind::Ask), "a refused report writes nothing");

    ok(&c, &["report", "The importer is fixed. Read summary.md first.", "--file", "summary.md", "--file", "out/rows.csv"]);
    let files = list_files(&conn, &id).unwrap();
    assert_eq!(files.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["summary.md", "rows.csv"]);
    assert_eq!(files[1].path, c.cwd.join("out").join("rows.csv").to_string_lossy());
    let result = list_entries(&conn, &id, None).unwrap().into_iter().find(|e| e.kind == EntryKind::Result).unwrap();
    assert_eq!(result.body, format!("The importer is fixed. Read {} first.", c.cwd.join("summary.md").display()), "paths in the text are made full");
}

#[test]
fn guide_steps_keep_their_commands_and_links() {
    let order = |pairs: &[(&'static str, &str)]| pairs.iter().map(|(n, v)| (*n, v.to_string())).collect::<Vec<_>>();
    let steps = guide_steps(&order(&[("step", "Open a terminal"), ("step", "Sign in"), ("cmd", "az login"), ("link", "https://example.org/help"), ("step", "Check it")])).unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!((steps[1].text.as_str(), steps[1].cmd.as_deref(), steps[1].link.as_deref(), steps[1].done), ("Sign in", Some("az login"), Some("https://example.org/help"), false));
    assert_eq!((steps[0].cmd.clone(), steps[2].link.clone()), (None, None));
    let refused: [(&[(&'static str, &str)], &str); 6] = [
        (&[], "1 to 8 steps"),
        (&[("cmd", "az login"), ("step", "Sign in")], "belongs to a step"),
        (&[("step", "Sign in"), ("cmd", "a"), ("cmd", "b")], "one --cmd"),
        (&[("step", "  ")], "empty"),
        (&[("step", &"x".repeat(201))], "at most 200 characters"),
        (&[("step", "1"), ("step", "2"), ("step", "3"), ("step", "4"), ("step", "5"), ("step", "6"), ("step", "7"), ("step", "8"), ("step", "9")], "1 to 8 steps"),
    ];
    for (pairs, error) in refused {
        let got = guide_steps(&order(pairs)).unwrap_err();
        assert!(got.contains(error), "{pairs:?}: {got}");
    }
}

#[test]
fn a_guide_goes_to_the_owner_like_a_result() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    assert!(sh(&c, &["guide", "--step", "Sign in"]).text.contains("title"));
    let said = ok(&c, &["guide", "Turn on the Beacon alerts", "--step", "Sign in to the portal", "--link", "https://example.org/portal", "--step", "Run the check", "--cmd", "beacon check --all"]);
    assert!(said.contains("2 steps"), "{said}");
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    let g = list_entries(&conn, &id, None).unwrap().remove(0);
    assert_eq!((g.kind, g.body.as_str(), g.steps.len(), g.steps[1].cmd.as_deref()), (EntryKind::Guide, "Turn on the Beacon alerts", 2, Some("beacon check --all")));
    let inbox = ok(&ctx(&conn, &h, None), &["inbox"]);
    assert!(inbox.contains("Steps") && inbox.contains("Turn on the Beacon alerts"), "{inbox}");
    let waited = ok(&ctx(&conn, &h, None), &["wait", "--desk", "--timeout", "0"]);
    assert!(waited.contains("has steps for the owner") && waited.contains("beacon check --all"), "{waited}");
}

#[test]
fn steps_are_added_done_and_listed() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    assert!(ok(&c, &["step", "list"]).contains("No steps yet"));
    ok(&c, &["step", "add", "Read the old importer"]);
    ok(&c, &["step", "add", "Write the batch route"]);
    ok(&c, &["step", "add", "Write the tests"]);
    assert!(ok(&c, &["step", "done", "2"]).contains("Done: Write the batch route"));
    assert!(ok(&c, &["step", "done", "read the"]).contains("Done: Read the old importer"), "starts-with, case ignored");
    assert_eq!(sh(&c, &["step", "done", "Write"]).code, 1, "two steps start with it");
    assert_eq!(sh(&c, &["step", "done", "Deploy"]).code, 1);
    assert_eq!(ok(&c, &["step", "list"]), "1. [x] Read the old importer\n2. [x] Write the batch route\n3. [ ] Write the tests");
    let page = crate::record_view::record_task(&conn, "one-thing").unwrap();
    assert_eq!(page.subtasks.len(), 3, "the same rows the Steps checkboxes use");
}

#[test]
fn a_new_task_goes_in_a_space_that_is_there() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Platform", "--title", "First ever", "--later"]);
    ok(&desk, &["new", "--space", "Pricing", "--title", "Price list", "--new-space", "--later"]);
    let out = sh(&desk, &["new", "--space", "Fixes", "--title", "Fix a thing", "--later"]);
    assert_eq!(out.text, "There is no space called \"Fixes\". Spaces: Platform, Pricing. Use one of them, or add --new-space to make it.");
    ok(&desk, &["new", "--space", "platform", "--title", "Case is ignored", "--later"]);
    assert_eq!(resolve_task(&conn, "case-is-ignored").unwrap().space.unwrap().name, "Platform");
    assert!(ok(&desk, &["space", "list"]).contains("Platform  (2 open)"));

    ok(&desk, &["move", "price-list", "--space", "Platform"]);
    assert_eq!(resolve_task(&conn, "price-list").unwrap().space.unwrap().name, "Platform");
    assert_eq!(sh(&desk, &["move", "price-list", "--space", "Nowhere"]).code, 1);
    ok(&desk, &["space", "rename", "Platform", "Cloud", "Platform"]);
    assert_eq!(resolve_task(&conn, "first-ever").unwrap().space.unwrap().name, "Cloud Platform");
    assert!(sh(&desk, &["space", "rename", "Cloud Platform", "Pricing"]).text.contains("already"));
    let inside = ctx(&conn, &h, Some("first-ever"));
    assert!(sh(&inside, &["space", "rename", "Pricing", "Admin"]).text.contains("front desk"));
    assert!(sh(&inside, &["move", "first-ever", "--space", "Pricing"]).text.contains("front desk"));
    ok(&inside, &["space", "list"]);
}

#[test]
fn hold_parks_an_idle_session_and_status_says_what_a_session_does() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    ok(&c, &["new", "--space", "Atlas", "--title", "Other thing", "--later"]);
    ok(&c, &["open", "one-thing"]);
    ok(&c, &["open", "other-thing"]);
    h.set_terminal("t1", Some("working"), Some("claude-code"));
    h.set_terminal("t3", Some("blocked"), Some("claude-code"));
    let status = ok(&c, &["status"]);
    assert!(status.contains("one-thing  [working]") && status.contains("other-thing  [stuck in its terminal]"), "{status}");
    assert!(ok(&c, &["inbox"]).contains("Stuck") , "a stuck session waits for the owner");

    assert!(ok(&c, &["hold", "one-thing"]).contains("busy"), "a working session is left open");
    assert!(live_session(&conn, &resolve_task(&conn, "one-thing").unwrap().task.id).unwrap().is_some());
    h.set_terminal("t3", Some("idle"), Some("claude-code"));
    assert!(ok(&c, &["hold", "other-thing"]).contains("parked"));
    let other = resolve_task(&conn, "other-thing").unwrap();
    assert!(other.on_hold && live_session(&conn, &other.task.id).unwrap().is_none());
    assert!(ok(&c, &["status"]).contains("other-thing  [on hold]"));
    ok(&c, &["hold", "other-thing", "--off"]);
    assert!(!resolve_task(&conn, "other-thing").unwrap().on_hold);
}

#[test]
fn what_a_session_writes_gets_full_paths() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let mut c = ctx(&conn, &h, Some("one-thing"));
    c.cwd = work_folder();
    std::fs::write(c.cwd.join("plan.md"), "# plan").unwrap();
    let full = c.cwd.join("plan.md").display().to_string();
    ok(&c, &["stand", "Plan written in plan.md", "--next", "Review plan.md"]);
    let rec = resolve_task(&conn, "one-thing").unwrap();
    assert_eq!((rec.stands, rec.next_step), (format!("Plan written in {full}"), format!("Review {full}")));
    ok(&c, &["note", "finding", "See plan.md, section 2", "--why", "plan.md says so"]);
    let e = list_entries(&conn, &rec.task.id, None).unwrap().remove(0);
    assert_eq!((e.body, e.why), (format!("See {full}, section 2"), Some(format!("{full} says so"))));
}

// ---- Job A: a session opened by 0.6.0 (no UNPACK_RULES) works as it did then ----

/// A task session as 0.6.0 opened it: `UNPACK_TASK` but no `UNPACK_RULES`.
fn legacy_ctx<'a>(conn: &'a Connection, herdr: &'a FakeHerdr, task: &str) -> Ctx<'a> {
    Ctx { rules_env: None, ..ctx(conn, herdr, Some(task)) }
}

#[test]
fn which_sessions_are_legacy() {
    assert!(legacy_session(Some("t1"), None, None), "a task session without UNPACK_RULES");
    assert!(legacy_session(Some("t1"), None, Some("1")));
    assert!(legacy_session(Some("t1"), Some(""), Some("not a number")));
    assert!(!legacy_session(Some("t1"), None, Some("2")), "opened under the new rules");
    assert!(!legacy_session(Some("t1"), None, Some(" 3 ")), "a later version of the rules");
    assert!(!legacy_session(None, None, None), "the owner in a terminal");
    assert!(!legacy_session(None, Some("d1"), None), "a front desk");
    assert!(!legacy_session(Some("t1"), Some("d1"), None), "a front desk is never legacy");
    assert!(!legacy_session(Some("  "), None, None));
}

#[test]
fn legacy_ask_without_options_is_taken_new_one_is_refused() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let old = legacy_ctx(&conn, &h, "one-thing");
    assert_eq!(ok(&old, &["ask", "Which region should the importer use?"]), "Asked. Keep `unpack wait` running; the answer arrives there.");
    let new = ctx(&conn, &h, Some("one-thing"));
    let out = sh(&new, &["ask", "Which region should the importer use?"]);
    assert_eq!(out.code, 1);
    assert!(out.text.contains("--options"), "{}", out.text);
    assert_eq!(open_questions(&conn, None).unwrap().len(), 1);
}

#[test]
fn legacy_ask_over_the_limits_is_taken_new_one_is_refused() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let long = format!("{} Keep or drop them?", "The importer found rows with bad dates. ".repeat(10));
    let many = "A | B | C | D | E | F";
    let old = legacy_ctx(&conn, &h, "one-thing");
    ok(&old, &["ask", &long, "--options", many, "--recommend", "Z", "--context", &"x".repeat(1500)]);
    let q = open_questions(&conn, None).unwrap().remove(0);
    assert_eq!((q.options.len(), q.recommend.as_deref()), (6, None), "taken as given; a --recommend that is not an option is left out");
    assert_eq!(q.context.as_deref().map(str::len), Some(1500), "new flags are still taken");
    let new = ctx(&conn, &h, Some("one-thing"));
    assert_eq!(sh(&new, &["ask", &long, "--options", "Keep | Drop"]).code, 1);
    assert_eq!(sh(&new, &["ask", "Keep or drop?", "--options", many]).code, 1);
    assert_eq!(open_questions(&conn, None).unwrap().len(), 1);
}

#[test]
fn legacy_report_of_any_length_is_taken_new_one_is_refused() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let long = "The importer now reads every file, keeps bad rows aside and writes a summary. ".repeat(12);
    assert_eq!(ok(&legacy_ctx(&conn, &h, "one-thing"), &["report", &long]), "Reported.");
    let out = sh(&ctx(&conn, &h, Some("one-thing")), &["report", &long]);
    assert_eq!(out.code, 1);
    assert!(out.text.contains("2-4 sentences"), "{}", out.text);
}

#[test]
fn legacy_file_that_is_not_there_is_taken_new_one_is_refused() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let mut old = legacy_ctx(&conn, &h, "one-thing");
    old.cwd = work_folder();
    ok(&old, &["file", "add", "later.md", "--title", "Written later"]);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    assert_eq!(list_files(&conn, &id).unwrap()[0].path, old.cwd.join("later.md").to_string_lossy(), "made full, as everywhere");
    let mut new = ctx(&conn, &h, Some("one-thing"));
    new.cwd = old.cwd.clone();
    assert_eq!(sh(&new, &["file", "add", "other.md", "--title", "Not there"]).code, 1);
}

#[test]
fn legacy_wait_waits_as_long_as_it_did_and_says_what_it_said() {
    assert_eq!(wait_limit_for(true, false, None), Duration::from_secs(12 * 3600), "an old waiter keeps its long wait");
    assert_eq!(wait_limit_for(true, false, Some(600)), Duration::from_secs(600));
    assert_eq!(wait_limit_for(false, false, None), Duration::from_secs(5));
    assert_eq!(wait_limit_for(false, false, Some(600)), Duration::from_secs(5), "a new session's wait is a short read");
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    insert_session(&conn, &id, "c-1", "", "t1", "p1", "tb1").unwrap();
    assert_eq!(ok(&legacy_ctx(&conn, &h, "one-thing"), &["wait", "--timeout", "0"]), "", "0.6.0 printed nothing when nothing came");
    assert!(live_session(&conn, &id).unwrap().unwrap().waiter_seen_at.is_some(), "an old waiter tells the app it is there");
    let mut fresh = live_session(&conn, &id).unwrap().unwrap();
    crate::record::store::set_session(&conn, &fresh.id, "waiter_seen_at", None).unwrap();
    assert_eq!(ok(&ctx(&conn, &h, Some("one-thing")), &["wait", "--timeout", "0"]), NOTHING_NEW);
    fresh = live_session(&conn, &id).unwrap().unwrap();
    assert!(fresh.waiter_seen_at.is_none(), "a new session keeps no waiter");
}

#[test]
fn legacy_brief_has_the_old_rules_new_one_the_new() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let old = ok(&legacy_ctx(&conn, &h, "one-thing"), &["brief"]);
    assert!(old.ends_with(crate::record::brief::SESSION_RULES_V1), "{old}");
    let new = ok(&ctx(&conn, &h, Some("one-thing")), &["brief"]);
    assert!(new.contains(crate::record::brief::SESSION_RULES) && !new.contains("Keep `unpack wait` running"), "{new}");
    assert!(ok(&ctx(&conn, &h, None), &["brief", "one-thing"]).contains(crate::record::brief::SESSION_RULES), "the owner or a front desk gets the new rules");
}

#[test]
fn harmless_fixes_hold_for_legacy_sessions_too() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    for c in [legacy_ctx(&conn, &h, "one-thing"), ctx(&conn, &h, Some("one-thing"))] {
        let help = ok(&c, &["ask", "--help"]);
        assert!(help.starts_with("Usage: unpack ask"), "{help}");
        assert!(open_questions(&conn, None).unwrap().is_empty(), "--help writes nothing");
        let out = sh(&c, &["report", "--verbose", "done"]);
        assert_eq!(out.code, 1, "a text that starts with -- is refused");
        let mut c = c;
        c.cwd = work_folder();
        std::fs::write(c.cwd.join("notes.md"), "x").unwrap();
        ok(&c, &["stand", "See notes.md"]);
        assert_eq!(resolve_task(&conn, "one-thing").unwrap().stands, format!("See {}", c.cwd.join("notes.md").display()), "paths are made full");
        assert!(ok(&c, &["step", "add", "Read the logs"]).contains("Read the logs"), "new verbs work");
    }
}

#[test]
fn a_front_desk_keeps_lasting_facts_about_the_owner_and_a_task_session_cannot() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = Ctx { desk_env: Some("d1".into()), ..ctx(&conn, &h, None) };
    assert!(ok(&desk, &["profile", "show"]).contains("No notes"));
    assert_eq!(ok(&desk, &["profile", "add", "Sam keeps every project under C:/projects"]), "Kept.");
    assert_eq!(ok(&desk, &["profile", "show"]), "Sam keeps every project under C:/projects");
    let rec = crate::record::store::create_task(&conn, "Atlas", "Fix the loader").unwrap();
    let task = ctx(&conn, &h, Some(&rec.task.id));
    assert!(ok(&task, &["profile", "show"]).contains("C:/projects"), "a session may read them");
    let refused = sh(&task, &["profile", "add", "something"]);
    assert!(refused.code != 0 && refused.text.contains("front desk command"), "{}", refused.text);
    assert!(sh(&desk, &["profile"]).text.contains("unpack profile show"));
}

#[test]
fn account_moves_a_tasks_idle_session_and_is_not_for_a_session() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = ctx(&conn, &h, None);
    ok(&c, &["new", "--space", "Atlas", "--title", "Move the data", "--later"]);
    assert!(sh(&c, &["account", "move-the-data"]).text.contains("--to"));
    assert!(sh(&c, &["account", "move-the-data", "--to", "b"]).text.contains("no open session"));
    assert!(sh(&c, &["account", "--help"]).text.contains("unpack account <task> --to <login>"));
    assert!(ok(&c, &["--help"]).contains("account"), "listed with the other commands");
    let inside = ctx(&conn, &h, Some("move-the-data"));
    let refused = sh(&inside, &["account", "move-the-data", "--to", "b"]);
    assert!(refused.code == 1 && refused.text.contains("front desk command"), "{}", refused.text);
}

// ---- goals and achievements ----

#[test]
fn a_goal_is_added_linked_listed_and_finished() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Move the pricing page", "--later"]);
    ok(&desk, &["new", "--space", "Atlas", "--title", "Fix the importer", "--later"]);
    assert_eq!(ok(&desk, &["goal", "list"]), "No goals.");
    let out = ok(&desk, &["goal", "add", "Atlas move", "--aim", "Customers see prices at once", "--task", "move-the-pricing-page", "--started", "2026-02-01"]);
    assert!(out.starts_with("Suggested."), "{out}");
    let json: Value = serde_json::from_str(&ok(&desk, &["goal", "add", "Beacon alerts", "--active", "--json"])).unwrap();
    assert_eq!(json["state"], "active");
    assert!(sh(&desk, &["goal", "add", "--aim", "no title"]).code == 1);
    assert!(sh(&desk, &["goal", "add", "Late", "--task", "no-such-task"]).code == 1, "a goal with an unknown task is not stored half way");

    ok(&desk, &["goal", "link", "atlas", "--task", "fix-the-importer"]);
    let task = resolve_task(&conn, "fix-the-importer").unwrap();
    crate::record::goals::add_win(&conn, &task.task.id, "Importer fixed", "It dropped rows", "No lost data").unwrap();
    let list = ok(&desk, &["goal", "list"]);
    for part in ["Atlas move (suggested, since 2026-02-01", "1 win", "Aim: Customers see prices at once", "- move-the-pricing-page (todo", "- fix-the-importer", "win (", "Importer fixed (It dropped rows / No lost data)", "Beacon alerts (active"] {
        assert!(list.contains(part), "{part}: {list}");
    }
    assert!(sh(&desk, &["goal", "link", "atlas"]).text.contains("--task"));
    assert!(sh(&desk, &["goal", "done", "gamma"]).code == 1);

    assert_eq!(ok(&desk, &["goal", "done", "Beacon"]), "Marked done.");
    assert_eq!(ok(&desk, &["goal", "drop", "atlas move"]), "Dropped.");
    assert_eq!(ok(&desk, &["goal", "list"]), "No goals.");
    let all = ok(&desk, &["goal", "list", "--all"]);
    assert!(all.contains("Beacon alerts (done") && all.contains("finished") && all.contains("Atlas move (dropped"), "{all}");
    assert!(sh(&desk, &["goal"]).text.contains("unpack goal add"));
}

#[test]
fn an_achievement_is_drafted_with_its_numbers_and_links() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    ok(&desk, &["goal", "add", "Atlas move", "--active"]);
    let out = ok(
        &desk,
        &[
            "achievement", "draft", "--goal", "atlas", "--title", "Atlas moved", "--summary", "No downtime.", "--problem", "Pricing sat on an old server.",
            "--did", "Moved the pages", "--did", "Checked every link", "--result", "Customers see prices at once", "--helped", "Sales",
            "--metric", "Hours saved=120 hours before=200", "--metric", "Pages moved=48", "--link", "Dashboard | https://example.org/atlas", "--from", "2026-02-01", "--to", "2026-03-02",
        ],
    );
    assert!(out.starts_with("Drafted."), "{out}");
    let a = crate::record::goals::list_achievements(&conn).unwrap().remove(0);
    assert_eq!((a.status.as_str(), a.goal_title.as_deref(), a.did.as_str(), a.started_on.as_deref(), a.happened_on.as_str()), ("suggested", Some("Atlas move"), "Moved the pages\nChecked every link", Some("2026-02-01"), "2026-03-02"));
    assert_eq!((a.metrics[0].label.as_str(), a.metrics[0].value, a.metrics[0].unit.as_str(), a.metrics[0].before), ("Hours saved", 120.0, "hours", Some(200.0)));
    assert_eq!((a.metrics[1].value, a.metrics[1].unit.as_str(), a.metrics[1].before), (48.0, "", None));
    assert_eq!((a.links[0].title.as_str(), a.links[0].url.as_str()), ("Dashboard", "https://example.org/atlas"));

    for bad in [
        &["achievement", "draft", "--summary", "No title"][..],
        &["achievement", "draft", "--title", "x", "--metric", "Hours saved"][..],
        &["achievement", "draft", "--title", "x", "--metric", "Hours saved=lots"][..],
        &["achievement", "draft", "--title", "x", "--goal", "nothing like it"][..],
        &["achievement", "draft", "--title", "x", "--to", "March"][..],
        &["achievement", "nope"][..],
    ] {
        assert_eq!(sh(&desk, bad).code, 1, "{bad:?}");
    }
    assert_eq!(crate::record::goals::list_achievements(&conn).unwrap().len(), 1, "a refused draft stores nothing");
}

#[test]
fn achievements_are_imported_from_a_file_suggested_or_kept() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let desk = ctx(&conn, &h, None);
    let dir = work_folder();
    std::fs::write(dir.join("a.json"), r#"[{"title": "Atlas moved", "summary": "No downtime."}, {"title": "Beacon alerts", "happened_on": "2026-03-01"}]"#).unwrap();
    let mut c = ctx(&conn, &h, None);
    c.cwd = dir.clone();
    assert_eq!(ok(&c, &["achievement", "import", "a.json"]), "Imported 2 (suggested).");
    assert_eq!(ok(&c, &["achievement", "import", "a.json", "--keep"]), "Imported 2 (kept).");
    let all = crate::record::goals::list_achievements(&conn).unwrap();
    assert_eq!((all.len(), all.iter().filter(|a| a.status == "kept").count()), (4, 2));
    assert_eq!(sh(&desk, &["achievement", "import", "missing.json"]).code, 1);
    assert_eq!(sh(&desk, &["achievement", "import"]).code, 1);
}

#[test]
fn goal_and_achievement_commands_are_for_the_front_desk_and_the_owner_not_a_session() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    ok(&ctx(&conn, &h, None), &["new", "--space", "Atlas", "--title", "One thing", "--later"]);
    let session = ctx(&conn, &h, Some("one-thing"));
    for line in [&["goal", "add", "Atlas move"][..], &["goal", "list"][..], &["achievement", "draft", "--title", "x"][..]] {
        let refused = sh(&session, line);
        assert!(refused.code == 1 && refused.text.contains("front desk command"), "{line:?}: {}", refused.text);
    }
    assert_eq!(ok(&session, &["achieve", "A small win"]), "Noted as a win for this task.", "a session still notes wins");
    assert!(sh(&session, &["goal", "--help"]).text.contains("unpack goal add"));
    assert!(sh(&session, &["achievement", "--help"]).text.contains("unpack achievement draft"));
    let help = ok(&session, &["--help"]);
    assert!(help.contains("goal add|list|link|done|drop") && help.contains("achievement draft|import"), "{help}");
    let desk = Ctx { desk_env: Some("desk-1".to_string()), ..ctx(&conn, &h, None) };
    assert_eq!(sh(&desk, &["goal", "list"]).code, 0, "a front desk may run them");
}

// ---- a new task starts by itself; drafts; results in parts ----

fn started_ctx<'a>(conn: &'a Connection, herdr: &'a FakeHerdr, task: Option<&str>) -> Ctx<'a> {
    cfg_set(conn, "record.default_folder", "C:/projects").unwrap();
    let mut c = ctx(conn, herdr, task);
    c.data_dir = work_folder();
    c
}

#[test]
fn new_records_the_ask_and_starts_the_session_and_a_tell_does_not_start_a_second() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = started_ctx(&conn, &h, None);
    let said = ok(&c, &["new", "--space", "Atlas", "--title", "Fix the importer", "Rows without a date are dropped. Keep them."]);
    let lines: Vec<&str> = said.lines().collect();
    assert!(lines[0].starts_with("fix-the-importer  ") && lines[1] == "Session: started.", "{said}");
    ok(&c, &["tell", "fix-the-importer", "Also the Beacon rows."]);
    let id = resolve_task(&conn, "fix-the-importer").unwrap().task.id;
    assert_eq!(sessions_for_task(&conn, &id).unwrap().len(), 1);
    let waiting = crate::record::store::peek_undelivered(&conn, crate::record::store::Side::Task, std::slice::from_ref(&id)).unwrap();
    assert_eq!(waiting.iter().map(|e| e.body.as_str()).collect::<Vec<_>>(), ["Also the Beacon rows."], "kept until the session reads it");
    let asks = list_entries(&conn, &id, None).unwrap();
    assert!(asks.iter().any(|e| e.kind == EntryKind::Ask && e.body == "Rows without a date are dropped. Keep them."));
}

#[test]
fn new_later_does_not_start_and_new_with_herdr_down_succeeds() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    let c = started_ctx(&conn, &h, None);
    assert_eq!(ok(&c, &["new", "--space", "Atlas", "--title", "Later one", "--later"]).lines().count(), 1);
    let later = resolve_task(&conn, "later-one").unwrap();
    assert!(later.start_wanted.is_none() && live_session(&conn, &later.task.id).unwrap().is_none());
    assert_eq!(list_entries(&conn, &later.task.id, None).unwrap()[0].body, "Later one", "with no ask given, the title is the ask");
    h.down.set(true);
    let said = ok(&c, &["new", "--space", "Atlas", "--title", "Waits"]);
    assert!(said.ends_with("Session: starts as soon as Herdr is running."), "{said}");
    assert!(resolve_task(&conn, "waits").unwrap().start_wanted.is_some());
}

#[test]
fn a_draft_is_checked_stored_and_shown() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let mut c = ctx(&conn, &h, Some("one-thing"));
    c.cwd = work_folder();
    std::fs::write(c.cwd.join("plan.md"), "# plan").unwrap();
    std::fs::write(c.cwd.join("message.md"), "\u{feff}Hi Jordan,\r\n\r\nThe plan is in out/plan.md.\r\n").unwrap();
    for (line, words) in [
        (&["draft", "--to", "Jordan", "Hi"][..], "--via"),
        (&["draft", "--via", "teams", "Hi"][..], "--to"),
        (&["draft", "--via", "teams", "--to", "Jordan"][..], "Give the message"),
        (&["draft", "--via", "teams", "--to", "Jordan", "  "][..], "Give the message"),
        (&["draft", "--via", "teams", "--to", "Jordan", "Hi", "--file", "gone.md"][..], "Could not find"),
        (&["draft", "--via", "teams", "--to", "Jordan", "Hi", "--files-by", "me"][..], "owner or session"),
    ] {
        let out = sh(&c, line);
        assert!(out.code == 1 && out.text.contains(words), "{line:?}: {}", out.text);
    }
    assert!(sh(&c, &["draft", "--via", "teams", "--to", "Jordan", &"x".repeat(8001)]).text.contains("8000"));
    ok(&c, &["draft", "--via", "Teams", "--to", "Jordan", "--to", "Sam", "--where", "Atlas chat", "--body-file", "message.md", "--file", "plan.md", "--about", "The plan"]);
    let id = resolve_task(&conn, "one-thing").unwrap();
    assert_eq!(id.work_state.as_str(), "needs_you");
    let e = list_entries(&conn, &id.task.id, None).unwrap().into_iter().find(|e| e.kind == EntryKind::Draft).unwrap();
    assert_eq!((e.state.as_deref(), e.body.as_str()), (Some("open"), "Hi Jordan,\n\nThe plan is in out/plan.md."));
    let json = serde_json::to_value(e.draft.unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"via": "teams", "to": ["Jordan", "Sam"], "where": "Atlas chat", "subject": null, "files": [{"path": c.cwd.join("plan.md").to_string_lossy(), "name": "plan.md", "exists": true}], "files_by": "owner", "about": "The plan", "stage": "review"})
    );
    let desk = ctx(&conn, &h, None);
    assert!(ok(&desk, &["inbox"]).contains("teams to Jordan, Sam: Hi Jordan,"));
    assert!(crate::record::search::search_rich(&conn, "Sam", &["draft".to_string()], 5).unwrap().len() == 1);
}

#[test]
fn ask_refuses_a_send_option_from_rules_three_only() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let mut c = ctx(&conn, &h, Some("one-thing"));
    let line = ["ask", "Post it?", "--options", "Not yet | send it now"];
    let out = sh(&c, &line);
    assert!(out.code == 1 && out.text.contains("unpack draft --help"), "{}", out.text);
    c.rules_env = Some("2".to_string());
    assert!(!legacy_session(Some("t"), None, Some("2")), "rules 2 is not the old way");
    ok(&c, &line);
}

#[test]
fn a_report_takes_its_parts_and_a_plain_one_has_none() {
    let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
    one_task(&conn, &h);
    let c = ctx(&conn, &h, Some("one-thing"));
    for (line, words) in [
        (&["report", "Done.", "--outcome", "maybe"][..], "done, partly or blocked"),
        (&["report", "Done.", "--link", "Page | ftp://example.org"][..], "http"),
        (&["report", "Done.", "--check", "a", "--check", "b", "--check", "c", "--check", "d", "--check", "e"][..], "At most 4"),
    ] {
        let out = sh(&c, line);
        assert!(out.code == 1 && out.text.contains(words), "{line:?}: {}", out.text);
    }
    assert!(sh(&c, &["report", "Done.", "--did", &"x".repeat(201)]).text.contains("200"));
    let id = resolve_task(&conn, "one-thing").unwrap().task.id;
    ok(&c, &["report", "Plain."]);
    ok(&c, &["report", "In parts.", "--outcome", "Partly", "--did", "Fixed the import", "--check", "Open the page", "--link", "The page | https://example.org/a", "--link", "https://example.org/b"]);
    let mut results: Vec<_> = list_entries(&conn, &id, None).unwrap().into_iter().filter(|e| e.kind == EntryKind::Result).collect();
    results.reverse();
    assert_eq!(results[0].report, None);
    assert_eq!(
        serde_json::to_value(&results[1].report).unwrap(),
        serde_json::json!({"outcome": "partly", "did": ["Fixed the import"], "check": ["Open the page"], "links": [{"title": "The page", "url": "https://example.org/a"}, {"title": "https://example.org/b", "url": "https://example.org/b"}], "files": []})
    );
}
