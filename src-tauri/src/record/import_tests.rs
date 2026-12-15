use super::*;
use crate::db::open_memory;
use crate::record::herdr::fake::FakeHerdr;
use crate::record::herdr::{HTab, HTerm};

fn term(id: &str, status: &str, app: Option<&str>, conversation: Option<&str>) -> HTerm {
    HTerm { terminal: id.into(), pane: id.into(), status: Some(status.into()), app: app.map(String::from), conversation: conversation.map(String::from), ..Default::default() }
}

/// Two Herdr spaces: Atlas with a working and an idle Claude plus a shell, Beacon with a stuck one.
fn herdr() -> FakeHerdr {
    let h = FakeHerdr::default();
    let tab = |id: &str, name: &str, t: HTerm| HTab { id: id.into(), name: name.into(), terminals: vec![t] };
    h.spaces.borrow_mut().push(HSpace {
        id: "sp-a".into(),
        name: "Atlas".into(),
        folder: "C:/projects/atlas".into(),
        tabs: vec![
            tab("tb1", "loader fix", term("t1", "working", Some("claude-code"), Some("conv-1"))),
            tab("tb2", "alerts", term("t2", "idle", Some("claude-code"), Some("conv-2"))),
            tab("tb3", "shell", term("t3", "idle", None, None)),
        ],
    });
    h.spaces.borrow_mut().push(HSpace { id: "sp-b".into(), name: "Beacon".into(), folder: "C:/projects/beacon".into(), tabs: vec![tab("tb4", "report", term("t4", "blocked", Some("claude-code"), None))] });
    h
}

fn none(_: &str) -> Option<String> {
    None
}

fn item(terminal: &str, space: &str, title: &str) -> ImportItem {
    ImportItem { terminal: terminal.into(), space: space.into(), title: title.into() }
}

#[test]
fn only_claude_terminals_that_are_no_tasks_yet_are_listed() {
    let conn = open_memory().unwrap();
    let h = herdr();
    let rec = store::create_task(&conn, "Atlas", "Earlier task").unwrap();
    store::insert_session(&conn, &rec.task.id, "conv-9", "", "t2", "t2", "tb2").unwrap();
    let found = candidates(&conn, &h.list().unwrap(), &|folder| (folder == "C:/projects/beacon").then(|| "conv-4".to_string())).unwrap();
    assert_eq!(found.iter().map(|c| c.terminal.as_str()).collect::<Vec<_>>(), ["t1", "t4"], "the shell and the task's own session are left out");
    let first = &found[0];
    assert_eq!((first.herdr_space.as_str(), first.herdr_space_id.as_str(), first.tab.as_str(), first.folder.as_str(), first.status.as_str(), first.conversation.as_deref()), ("Atlas", "sp-a", "loader fix", "C:/projects/atlas", "working", Some("conv-1")));
    assert_eq!((found[1].status.as_str(), found[1].conversation.as_deref()), ("blocked", Some("conv-4")), "found by its folder when Herdr does not say");
}

#[test]
fn a_conversation_is_not_guessed_when_two_sessions_share_a_folder() {
    let conn = open_memory().unwrap();
    let h = herdr();
    for t in h.spaces.borrow_mut()[0].tabs.iter_mut().flat_map(|t| t.terminals.iter_mut()) {
        t.conversation = None;
    }
    let found = candidates(&conn, &h.list().unwrap(), &|_| Some("conv-x".to_string())).unwrap();
    assert_eq!(found.iter().map(|c| c.conversation.as_deref()).collect::<Vec<_>>(), [None, None, Some("conv-x")]);
}

#[test]
fn herdr_that_is_down_says_so_in_plain_words() {
    let conn = open_memory().unwrap();
    let h = herdr();
    h.down.set(true);
    assert_eq!(bring_in(&conn, &h, &[item("t1", "Atlas", "x")], false, &none).unwrap_err(), OPEN_HERDR);
    assert_eq!(herdr_trouble(GET_HERDR.to_string()), GET_HERDR);
}

#[test]
fn bringing_in_keeps_sessions_running_and_tells_only_the_idle_ones() {
    let conn = open_memory().unwrap();
    let h = herdr();
    let done = bring_in(&conn, &h, &[item("t1", "Atlas", "Fix the loader"), item("t2", "Atlas", "Quiet the alerts"), item("t4", "", "")], false, &none).unwrap();
    assert_eq!(done, ImportDone { added: 3, left_working: vec![] });
    let space = store::find_space(&conn, "Atlas").unwrap().unwrap();
    assert_eq!((space.folder.as_deref(), space.herdr_space.as_deref()), (Some("C:/projects/atlas"), Some("sp-a")), "later tabs of the space open there");
    let mut records = store::list_records(&conn, false).unwrap();
    records.sort_by_key(|r| r.task.title.clone());
    assert_eq!(records.iter().map(|r| (r.task.title.as_str(), r.space.as_ref().unwrap().name.as_str())).collect::<Vec<_>>(), [("Fix the loader", "Atlas"), ("Quiet the alerts", "Atlas"), ("report", "Beacon")], "no names given: the tab and the Herdr space");
    for r in &records {
        assert!(r.stands.starts_with("Brought in from Herdr"), "{}", r.stands);
        assert_eq!(r.work_state, WorkState::Running);
        assert!(store::live_session_brought_in(&conn, &r.task.id).unwrap());
    }
    let live = store::live_session(&conn, &records[0].task.id).unwrap().unwrap();
    assert_eq!((live.terminal.as_deref(), live.tab.as_deref(), live.claude_session_id.as_deref()), (Some("t1"), Some("tb1"), Some("conv-1")));
    let sent: Vec<String> = h.calls.borrow().iter().filter(|c| c.starts_with("send")).cloned().collect();
    assert_eq!(sent.len(), 1, "only the idle session is told: {sent:?}");
    assert!(sent[0].starts_with("send t2 This session is now the Unpack task quiet-the-alerts") && sent[0].contains("--task quiet-the-alerts"));
    assert_eq!(h.called("close_tab"), 0, "nothing is closed without closeTabs");
    assert!(candidates(&conn, &h.list().unwrap(), &none).unwrap().is_empty(), "brought in once");
}

#[test]
fn closing_tabs_closes_the_idle_ones_and_keeps_their_conversation_to_carry_on() {
    let conn = open_memory().unwrap();
    let h = herdr();
    let done = bring_in(&conn, &h, &[item("t1", "Atlas", "Fix the loader"), item("t2", "Atlas", "Quiet the alerts"), item("t4", "Beacon", "Report")], true, &none).unwrap();
    assert_eq!(done, ImportDone { added: 3, left_working: vec!["loader fix".to_string(), "report".to_string()] });
    assert_eq!(h.calls.borrow().iter().filter(|c| c.starts_with("close_tab")).cloned().collect::<Vec<_>>(), ["close_tab tb2"]);
    let quiet = store::resolve_task(&conn, "quiet-the-alerts").unwrap();
    assert_eq!(quiet.work_state, WorkState::Parked);
    assert!(store::live_session(&conn, &quiet.task.id).unwrap().is_none());
    let earlier = store::sessions_for_task(&conn, &quiet.task.id).unwrap();
    assert_eq!((earlier[0].end_reason.as_deref(), earlier[0].claude_session_id.as_deref()), (Some(MOVED_IN), Some("conv-2")));
    assert_eq!(h.called("send"), 0, "a closed tab is not told anything");
}

#[test]
fn a_space_the_owner_already_set_up_keeps_its_folder() {
    let conn = open_memory().unwrap();
    let space = store::ensure_space(&conn, "Atlas").unwrap();
    store::set_space(&conn, &space.id, Some("C:/projects/own"), None, None).unwrap();
    bring_in(&conn, &herdr(), &[item("t1", "Atlas", "Fix the loader")], false, &none).unwrap();
    let space = store::find_space(&conn, "Atlas").unwrap().unwrap();
    assert_eq!((space.folder.as_deref(), space.herdr_space.as_deref()), (Some("C:/projects/own"), Some("sp-a")));
}

#[test]
fn tidy_names_fill_in_what_the_model_gave_and_keep_the_rest() {
    let items = [item("t1", "Atlas", "loader fix"), item("t2", "Atlas", "alerts")];
    let answer = serde_json::json!({"names": [{"terminal": "t1", "space": "Atlas", "title": "Fix the nightly loader"}, {"terminal": "zz", "space": "X", "title": "Y"}, {"terminal": "t2", "space": " ", "title": "Quiet the alerts"}]});
    assert_eq!(merge_names(&items, &answer), [item("t1", "Atlas", "Fix the nightly loader"), item("t2", "Atlas", "Quiet the alerts")]);
    assert_eq!(merge_names(&items, &serde_json::json!({})), items.to_vec(), "no answer: the names given");
    let prompt = names_prompt(&items, &|t| ("Atlas".into(), format!("tab of {t}"), "C:/projects/atlas".into(), "  first ask: fix it\n".into()));
    assert!(prompt.contains("terminal: t2") && prompt.contains("tab: tab of t1") && prompt.contains("first ask: fix it"));
}

#[test]
fn the_first_and_last_asks_are_read_from_a_conversation() {
    let dir = std::env::temp_dir().join(format!("unpack-import-{}", crate::models::new_id()));
    let project = dir.join(project_key("C:/projects/atlas"));
    std::fs::create_dir_all(&project).unwrap();
    let lines = [
        r#"{"type":"user","isMeta":true,"message":{"content":"<command>x</command>"}}"#,
        r#"{"type":"user","message":{"content":"Fix the nightly loader for Atlas"}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"On it"}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"text","text":"Now add a test"}]}}"#,
    ];
    let file = project.join("conv-7.jsonl");
    std::fs::write(&file, lines.join("\n")).unwrap();
    assert_eq!(first_and_last_asks(&file, 10), ("Fix the ni".to_string(), "Now add a ".to_string()));
    assert_eq!(project_key("C:/projects/atlas"), "C--projects-atlas");
    assert_eq!(newest_conversation(std::slice::from_ref(&dir), "C:/projects/atlas").as_deref(), Some("conv-7"));
    assert_eq!(newest_conversation(std::slice::from_ref(&dir), "C:/projects/beacon"), None);
    let _ = std::fs::remove_dir_all(dir);
}
