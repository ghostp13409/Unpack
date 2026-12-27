use super::*;
use crate::db::open_memory;
use crate::models::Status;
use crate::record::herdr::fake::FakeHerdr;
use crate::record::herdr::{HSpace, HTab, HTerm, HERDR_DOWN};
use crate::record::cfg_set;
use crate::record::store::*;
use chrono::{Duration, Utc};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-session-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn task(conn: &Connection, title: &str) -> TaskRecord {
    create_task(conn, "Atlas", title).unwrap()
}

fn again(conn: &Connection, rec: &TaskRecord) -> TaskRecord {
    resolve_task(conn, &rec.task.id).unwrap()
}

fn live(conn: &Connection, rec: &TaskRecord) -> SessionRow {
    live_session(conn, &rec.task.id).unwrap().expect("a live session")
}

fn result<'a>(task_id: &'a str) -> NewEntry<'a> {
    NewEntry { task_id, kind: EntryKind::Result, body: "It is fixed", why: None, replaces: None, source_id: None, answer_to: None, session_id: None }
}

fn decode(encoded: &str) -> String {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
    String::from_utf16(&bytes.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).unwrap()
}

/// The script inside a recorded `new_space` / `new_tab` call.
fn script_of(call: &str) -> String {
    if cfg!(windows) {
        return decode(call.rsplit(' ').next().unwrap());
    }
    use base64::Engine;
    let encoded = call.split("printf %s ").nth(1).and_then(|r| r.split(' ').next()).expect("an encoded script");
    let script = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(encoded).unwrap()).unwrap();
    // What follows Claude Code (the mark, then the shell that stays) is the same for every session.
    script.split(&format!("; {PRINT_CLOSED}")).next().unwrap().to_string()
}

#[test]
fn launch_script_quotes_and_resume() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Fix Sam's \"big\" importer");
    let mut l = Launch { account_cmd: "claude-two", claude_session_id: "uuid-1", resume: false, settings_file: Path::new("C:/data/task-settings.json"), bin_dir: Some(Path::new("C:/bin")), data_dir_override: None, quiet: false, subagent_model: None, config_dir: None };
    let s = launch_script(&rec, &l);
    assert!(s.starts_with(&format!("$env:UNPACK_TASK='{}'; $env:UNPACK_RULES='3'; $env:PATH='C:/bin;'+$env:PATH; ", rec.task.id)), "{s}");
    assert!(!s.contains("CLAUDE_CODE_SUBAGENT_MODEL") && !s.contains("CLAUDE_CONFIG_DIR"), "no forced helper model, no config folder: {s}");
    assert!(s.ends_with("claude-two --settings 'C:/data/task-settings.json' -n 'Atlas - Fix Sam''s big importer' --session-id uuid-1 'Read your brief above (if it is cut short, run: unpack brief), then carry on from its Next step.'"), "{s}");
    assert!(!s.contains('"'), "double quotes do not survive Windows PowerShell: {s}");
    assert!(!s.contains("UNPACK_DATA_DIR"));

    l.resume = true;
    l.data_dir_override = Some("C:/trial dir");
    let s = launch_script(&rec, &l);
    assert!(s.contains("--resume uuid-1 ") && !s.contains("--session-id"), "{s}");
    assert!(s.contains("$env:UNPACK_DATA_DIR='C:/trial dir'; "), "{s}");

    l.subagent_model = Some("sonnet");
    l.config_dir = Some("C:/accounts/two");
    let s = launch_script(&rec, &l);
    assert!(s.contains("$env:UNPACK_RULES='3'; $env:CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; $env:CLAUDE_CONFIG_DIR='C:/accounts/two'; "), "{s}");
}

#[test]
fn the_posix_launch_sets_the_same_things_and_quotes_them() {
    let conn = open_memory().unwrap();
    let rec = task(&conn, "Fix Sam's \"big\" $HOME `id` importer");
    let mut l = Launch { account_cmd: "claude-two", claude_session_id: "uuid-1", resume: false, settings_file: Path::new("/Users/sam/Library/Application Support/Unpack/task-settings.json"), bin_dir: Some(Path::new("/Users/sam/.local/bin")), data_dir_override: Some("/tmp/trial dir"), quiet: false, subagent_model: Some("sonnet"), config_dir: Some("/Users/sam/.claude-two") };
    let s = launch_script_posix(&rec, &l);
    let environment = format!("export UNPACK_TASK='{}'; export UNPACK_RULES='3'; export CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; export CLAUDE_CONFIG_DIR='/Users/sam/.claude-two'; export PATH='/Users/sam/.local/bin':\"$PATH\"; export UNPACK_DATA_DIR='/tmp/trial dir'; ", rec.task.id);
    assert!(s.starts_with(&environment), "{s}");
    assert!(s.contains("claude-two --settings '/Users/sam/Library/Application Support/Unpack/task-settings.json' -n 'Atlas - Fix Sam'\\''s big $HOME `id` importer' --session-id uuid-1 'Read your brief above"), "{s}");
    assert!(s.ends_with(&format!("; {PRINT_CLOSED}")), "{s}");

    (l.resume, l.quiet) = (true, true);
    let s = launch_script_posix(&rec, &l);
    assert!(s.ends_with(&format!("--resume uuid-1; {PRINT_CLOSED}")), "{s}");

    let argv = launch_argv(&Shell::Posix("/bin/zsh".to_string()), &rec, &l);
    assert_eq!(argv[..4], ["/bin/zsh", "-l", "-i", "-c"]);
}

#[test]
fn a_login_is_its_command_or_plain_claude_with_its_folder() {
    let conn = open_memory().unwrap();
    assert_eq!(login(&conn, ""), ("claude".to_string(), None));
    cfg_set(&conn, "record.account_cmd.one", "claude-one").unwrap();
    cfg_set(&conn, "record.config_dir.one", "C:/accounts/one").unwrap();
    cfg_set(&conn, "record.config_dir.two", "C:/accounts/two").unwrap();
    assert_eq!(login(&conn, "one"), ("claude-one".to_string(), None), "a login with its own command is left to it");
    assert_eq!(login(&conn, "two"), ("claude".to_string(), Some("C:/accounts/two".to_string())));
}

#[test]
fn a_session_with_no_folder_works_in_unpacks_own_folder_and_no_login_is_plain_claude() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let home = std::env::temp_dir().join(format!("unpack-home-{}", crate::models::new_id()));
    cfg_set(&conn, "record.home", &home.to_string_lossy()).unwrap();
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let call = h.calls.borrow()[0].clone();
    let folder = home.join("work").join("atlas");
    assert!(call.starts_with(&format!("new_space Atlas | {} | ", folder.display())), "{call}");
    assert!(folder.is_dir());
    let script = script_of(&call);
    assert!(script.contains("; claude --settings") && !script.contains("SUBAGENT"), "{script}");
    assert_eq!(live(&conn, &a).account.as_deref(), Some(""));
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_helper_model_is_set_only_when_the_setting_is() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    cfg_set(&conn, "record.subagent_model", "sonnet").unwrap();
    open(&conn, &h, &task(&conn, "Fix the importer"), None, &dir, now).unwrap();
    let set = if cfg!(windows) { "$env:CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; " } else { "export CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; " };
    assert!(script_of(&h.calls.borrow()[0]).contains(set));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn launch_survives_curly_quotes_and_a_trailing_backslash() {
    let conn = open_memory().unwrap();
    // PowerShell also ends a quoted text at the curly quotes that pasted text is full of.
    let rec = task(&conn, "Fix the customer\u{2019}s \u{2018}big\u{201A} importer\\");
    let l = Launch { account_cmd: "claude", claude_session_id: "uuid-1", resume: false, settings_file: Path::new("C:/d/s.json"), bin_dir: Some(Path::new("C:/bin")), data_dir_override: None, quiet: false, subagent_model: None, config_dir: None };
    let s = launch_script(&rec, &l);
    assert!(s.contains("-n 'Atlas - Fix the customer\u{2019}\u{2019}s \u{2018}\u{2018}big\u{201A}\u{201A} importer' "), "{s}");

    let argv = launch_argv(&Shell::PowerShell, &rec, &l);
    assert_eq!(argv[..4], ["powershell", "-NoLogo", "-NoExit", "-EncodedCommand"]);
    assert_eq!(argv.len(), 5);
    assert!(argv[4].chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)), "nothing in it for any shell to re-read: {}", argv[4]);
    assert_eq!(decode(&argv[4]), s);
}

#[test]
fn settings_file_has_both_hooks() {
    let v: serde_json::Value = serde_json::from_str(&settings_json("unpack")).unwrap();
    assert_eq!(v["hooks"]["SessionStart"][0]["hooks"][0]["command"], "unpack hook session-start");
    assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "unpack hook stop");
    assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["type"], "command");
}

#[test]
fn a_task_session_may_only_run_its_own_commands_unasked() {
    let v: serde_json::Value = serde_json::from_str(&settings_json("unpack")).unwrap();
    let allowed: Vec<&str> = v["permissions"]["allow"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    for verb in ["stand", "note", "ask", "report", "wait", "file", "watch", "show", "search", "recall", "brief", "achieve", "tree"] {
        assert!(allowed.contains(&format!("Bash(unpack {verb}:*)").as_str()), "{verb} is missing from {allowed:?}");
        assert!(allowed.contains(&format!("PowerShell(unpack {verb}:*)").as_str()), "{verb} is missing for PowerShell");
    }
    for rule in &allowed {
        assert!(!["Bash(unpack:*)", "answer", "close", "config", "tell", "park", "open", "new"].iter().any(|bad| rule == bad || rule.contains(&format!(" {bad}:"))), "{rule} lets a session act as the front desk");
    }
}

#[test]
fn open_creates_space_then_reuses_it() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let (a, b) = (task(&conn, "Fix the importer"), task(&conn, "Alert rules"));
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    cfg_set(&conn, "record.account_default", "a").unwrap();
    cfg_set(&conn, "record.account_cmd.a", "claude-one").unwrap();

    assert_eq!(open(&conn, &h, &a, None, &dir, now).unwrap(), Opened::Started { fresh: true });
    assert_eq!((h.called("new_space"), h.called("new_tab")), (1, 0));
    let call = h.calls.borrow()[0].clone();
    assert!(call.starts_with(&format!("new_space Atlas | C:/projects | fix the importer | {}", Shell::here().plain()[0])), "{call}");
    let script = script_of(&call);
    assert!(script.contains("claude-one --settings") && script.contains("--session-id"), "{script}");
    let s = live(&conn, &a);
    assert_eq!((s.terminal.as_deref(), s.tab.as_deref(), s.account.as_deref()), (Some("t1"), Some("tb1"), Some("a")));
    assert!(script.contains(s.claude_session_id.as_deref().unwrap()));
    let rec = again(&conn, &a);
    assert_eq!(rec.work_state, WorkState::Running);
    assert_eq!(rec.task.status, Status::InProgress);
    assert_eq!(rec.space.unwrap().herdr_space.as_deref(), Some("sp2"));
    assert!(std::fs::read_to_string(dir.join("task-settings.json")).unwrap().contains("hook session-start"));

    assert_eq!(open(&conn, &h, &b, Some("b"), &dir, now).unwrap(), Opened::Started { fresh: true });
    assert_eq!((h.called("new_space"), h.called("new_tab")), (1, 1));
    assert_eq!(h.spaces.borrow()[0].tabs.len(), 2);
    assert_eq!(live(&conn, &b).account.as_deref(), Some("b"));
    let second = h.calls.borrow().iter().filter(|c| c.starts_with("new_")).nth(1).unwrap().clone();
    assert!(script_of(&second).contains("; claude --settings"), "account b has no command set, so plain claude");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn open_keeps_needs_you_when_a_question_is_open() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    add_entry(&conn, &NewEntry { kind: EntryKind::Question, body: "Which?", ..result(&a.task.id) }).unwrap();
    open(&conn, &h, &a, None, &dir, Utc::now()).unwrap();
    assert_eq!(again(&conn, &a).work_state, WorkState::NeedsYou);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn open_focuses_live_session() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    assert_eq!(open(&conn, &h, &a, None, &dir, now).unwrap(), Opened::Focused);
    assert_eq!((h.called("focus t1"), h.called("new_")), (1, 1));

    h.set_terminal("t1", None, None);
    assert_eq!(open(&conn, &h, &a, None, &dir, now).unwrap(), Opened::Focused, "a session that is still starting counts as live");
    assert_eq!(open(&conn, &h, &a, None, &dir, now + Duration::minutes(5)).unwrap(), Opened::Started { fresh: true }, "claude has left that terminal");
    assert_eq!(h.called("close_tab tb1"), 1);
    assert_ne!(live(&conn, &a).terminal.as_deref(), Some("t1"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn open_resumes_within_the_hour_else_fresh() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let first = live(&conn, &a);
    park(&conn, &h, &a).unwrap();
    assert_eq!(open(&conn, &h, &a, None, &dir, now + Duration::minutes(5)).unwrap(), Opened::Started { fresh: true }, "it never finished a turn, so there is nothing to resume");

    set_session(&conn, &live(&conn, &a).id, "last_stop_at", Some(&crate::models::now_iso())).unwrap();
    let second = live(&conn, &a);
    park(&conn, &h, &a).unwrap();
    assert_eq!(open(&conn, &h, &a, None, &dir, now + Duration::minutes(30)).unwrap(), Opened::Started { fresh: false });
    let call = h.calls.borrow().iter().rev().find(|c| c.starts_with("new_")).unwrap().clone();
    assert!(script_of(&call).contains(&format!("--resume {}", second.claude_session_id.clone().unwrap())), "{call}");
    assert_ne!(first.claude_session_id, second.claude_session_id);

    set_session(&conn, &live(&conn, &a).id, "last_stop_at", Some(&crate::models::now_iso())).unwrap();
    park(&conn, &h, &a).unwrap();
    assert_eq!(open(&conn, &h, &a, None, &dir, now + Duration::hours(3)).unwrap(), Opened::Started { fresh: true });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deliver_three_cases() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    assert_eq!(deliver(&conn, &h, &a, &dir, now).unwrap(), "opened");
    let later = now + Duration::minutes(5);

    set_session(&conn, &live(&conn, &a).id, "waiter_seen_at", Some(&stamp(later))).unwrap();
    assert_eq!(deliver(&conn, &h, &a, &dir, later + Duration::seconds(3)).unwrap(), "the waiting session will pick it up");
    assert_eq!(h.called("send"), 0);

    assert_eq!(deliver(&conn, &h, &a, &dir, later + Duration::minutes(1)).unwrap(), "nudged");
    assert_eq!(h.called("send t1 New item in your record. Run: unpack wait --timeout 1"), 1);

    h.set_terminal("t1", Some("working"), Some("claude-code"));
    assert_eq!(deliver(&conn, &h, &a, &dir, later + Duration::minutes(1)).unwrap(), "the session is busy; it will pick it up when its turn ends");
    assert_eq!(h.called("send"), 1);

    h.set_terminal("t1", Some("idle"), None);
    assert_eq!(deliver(&conn, &h, &a, &dir, later + Duration::minutes(1)).unwrap(), "opened", "claude left, so a new session is started");
    assert_eq!(h.called("new_"), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn park_refuses_working() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    assert!(park(&conn, &h, &a).unwrap_err().contains("no open session"));
    open(&conn, &h, &a, None, &dir, Utc::now()).unwrap();
    h.set_terminal("t1", Some("working"), Some("claude-code"));
    assert!(park(&conn, &h, &a).unwrap_err().contains("still working"));
    assert_eq!(h.called("close_tab"), 0);

    h.set_terminal("t1", Some("idle"), Some("claude-code"));
    add_entry(&conn, &NewEntry { kind: EntryKind::Question, body: "Which?", ..result(&a.task.id) }).unwrap();
    park(&conn, &h, &a).unwrap();
    assert_eq!(h.called("close_tab tb1"), 1);
    assert!(live_session(&conn, &a.task.id).unwrap().is_none());
    assert_eq!(sessions_for_task(&conn, &a.task.id).unwrap()[0].end_reason.as_deref(), Some("parked"));
    assert_eq!(again(&conn, &a).work_state, WorkState::NeedsYou, "an open question outranks parked");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn park_leaves_a_tab_that_has_other_terminals() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, Utc::now()).unwrap();
    h.spaces.borrow_mut()[0].tabs[0].terminals.push(HTerm { terminal: "mine".into(), pane: "px".into(), status: None, app: None, ..Default::default() });
    park(&conn, &h, &a).unwrap();
    assert_eq!(h.called("close_tab"), 0, "the owner split that tab; it is not ours to close");
    assert_eq!(again(&conn, &a).work_state, WorkState::Parked);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_marks_gone_and_two_phase_idle() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let (a, b) = (task(&conn, "Fix the importer"), task(&conn, "Alert rules"));
    open(&conn, &h, &a, None, &dir, now).unwrap();
    open(&conn, &h, &b, None, &dir, now).unwrap();
    assert!(sweep(&conn, &h, now + Duration::seconds(30), true).unwrap().is_empty(), "young sessions are left alone");

    h.set_terminal("t1", None, None);
    let lines = sweep(&conn, &h, now + Duration::minutes(10), true).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Fix the importer"), "{lines:?}");
    assert_eq!(sessions_for_task(&conn, &a.task.id).unwrap()[0].end_reason.as_deref(), Some("gone"));
    assert_eq!(again(&conn, &a).work_state, WorkState::Parked);
    assert_eq!(h.called("close_tab tb1"), 1);

    let late = now + Duration::hours(5);
    let lines = sweep(&conn, &h, late, true).unwrap();
    assert!(lines.len() == 1 && lines[0].contains("Alert rules"), "{lines:?}");
    assert_eq!(h.called("send t3 Save your checkpoint now, then stop."), 1);
    assert!(live(&conn, &b).park_requested_at.is_some());
    assert!(sweep(&conn, &h, late + Duration::seconds(30), true).unwrap().is_empty(), "it gets a minute to save");
    assert_eq!(h.called("close_tab tb3"), 0);

    let lines = sweep(&conn, &h, late + Duration::minutes(2), true).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(h.called("close_tab tb3"), 1);
    assert_eq!(sessions_for_task(&conn, &b.task.id).unwrap()[0].end_reason.as_deref(), Some("idle"));
    assert_eq!(again(&conn, &b).work_state, WorkState::Parked);
    assert_eq!(h.called("send"), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_spares_a_session_that_came_back_to_life() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let late = now + Duration::hours(5);
    sweep(&conn, &h, late, true).unwrap();
    set_session(&conn, &live(&conn, &a).id, "last_active_at", Some(&stamp(late + Duration::minutes(10)))).unwrap();
    assert!(sweep(&conn, &h, late + Duration::minutes(20), true).unwrap().is_empty());
    assert!(live(&conn, &a).park_requested_at.is_none(), "the owner is using it again");
    assert_eq!(h.called("close_tab"), 0);

    h.set_terminal("t1", Some("working"), Some("claude-code"));
    assert!(sweep(&conn, &h, late + Duration::hours(9), true).unwrap().is_empty(), "a working session is never asked to park");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_ignores_foreign_tabs() {
    let (conn, h, now) = (open_memory().unwrap(), FakeHerdr::default(), Utc::now());
    let foreign = HTab { id: "mine".into(), name: "my own".into(), terminals: vec![HTerm { terminal: "tx".into(), pane: "px".into(), status: Some("idle".into()), app: Some("claude-code".into()), ..Default::default() }] };
    h.spaces.borrow_mut().push(HSpace { id: "spx".into(), name: "Atlas".into(), folder: String::new(), tabs: vec![foreign] });
    assert!(sweep(&conn, &h, now + Duration::hours(50), true).unwrap().is_empty());
    assert!(h.calls.borrow().is_empty(), "{:?}", h.calls.borrow());
    assert_eq!(h.spaces.borrow()[0].tabs.len(), 1);
}

#[test]
fn sweep_runs_at_most_every_ten_minutes() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let t = now + Duration::minutes(10);
    assert!(sweep(&conn, &h, t, false).unwrap().is_empty());
    h.set_terminal("t1", None, None);
    assert!(sweep(&conn, &h, t + Duration::minutes(9), false).unwrap().is_empty(), "too soon after the last one");
    assert!(live_session(&conn, &a.task.id).unwrap().is_some());
    assert_eq!(sweep(&conn, &h, t + Duration::minutes(11), false).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn close_needs_result_unless_dropped() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let (a, b, c) = (task(&conn, "Fix the importer"), task(&conn, "Alert rules"), task(&conn, "Old idea"));
    open(&conn, &h, &a, None, &dir, now).unwrap();
    open(&conn, &h, &b, None, &dir, now).unwrap();
    assert!(close(&conn, &h, &a, false, &dir).unwrap_err().contains("unpack report"));
    assert_eq!(again(&conn, &a).task.status, Status::InProgress);

    add_entry(&conn, &result(&a.task.id)).unwrap();
    add_watch(&conn, &a.task.id, "a reply", "other", None).unwrap();
    assert!(close(&conn, &h, &a, false, &dir).unwrap().is_empty());
    let rec = again(&conn, &a);
    assert_eq!((rec.task.status, rec.work_state), (Status::Done, WorkState::None));
    assert_eq!(sessions_for_task(&conn, &a.task.id).unwrap()[0].end_reason.as_deref(), Some("closed"));
    assert!(list_watches(&conn, None).unwrap().is_empty(), "nothing is waited on for a closed task");
    assert_eq!((h.called("close_tab tb1"), h.called("close_space")), (1, 0), "the space still has another tab");

    add_entry(&conn, &result(&b.task.id)).unwrap();
    close(&conn, &h, &b, false, &dir).unwrap();
    assert_eq!(h.called("close_space sp2"), 1, "the last tab is gone, so the space goes too");

    assert!(close(&conn, &h, &c, true, &dir).unwrap().is_empty());
    assert_eq!(again(&conn, &c).task.status, Status::Dropped);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn herdr_down_messages() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let (a, b) = (task(&conn, "Fix the importer"), task(&conn, "Alert rules"));
    open(&conn, &h, &a, None, &dir, now).unwrap();
    h.down.set(true);
    assert!(open(&conn, &h, &b, None, &dir, now).unwrap_err().contains(HERDR_DOWN));
    assert!(live_session(&conn, &b.task.id).unwrap().is_none());
    assert!(park(&conn, &h, &a).unwrap_err().contains(HERDR_DOWN));
    assert!(live_session(&conn, &a.task.id).unwrap().is_some(), "nothing changes while Herdr cannot be seen");
    assert!(sweep(&conn, &h, now + Duration::hours(9), true).unwrap_err().contains(HERDR_DOWN));
    assert!(deliver(&conn, &h, &b, &dir, now).unwrap_err().contains(HERDR_DOWN));

    add_entry(&conn, &result(&a.task.id)).unwrap();
    let warnings = close(&conn, &h, &a, false, &dir).unwrap();
    assert!(warnings.len() == 1 && warnings[0].contains(HERDR_DOWN), "{warnings:?}");
    assert_eq!(again(&conn, &a).task.status, Status::Done);
    let _ = std::fs::remove_dir_all(dir);
}

/// Looks at the record at the moment a tab is closed: closing a tab can end the very program that is doing it.
struct Spy<'a> {
    inner: &'a FakeHerdr,
    conn: &'a Connection,
    task_id: String,
    at_close: std::cell::RefCell<Vec<(WorkState, bool)>>,
}

impl crate::record::herdr::Herdr for Spy<'_> {
    fn list(&self) -> Result<Vec<HSpace>, String> {
        self.inner.list()
    }
    fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<crate::record::herdr::Started, String> {
        self.inner.new_space(name, folder, tab, argv)
    }
    fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<crate::record::herdr::Started, String> {
        self.inner.new_tab(space_id, name, folder, argv)
    }
    fn close_tab(&self, tab_id: &str) -> Result<(), String> {
        let state = resolve_task(self.conn, &self.task_id).unwrap().work_state;
        self.at_close.borrow_mut().push((state, live_session(self.conn, &self.task_id).unwrap().is_some()));
        self.inner.close_tab(tab_id)
    }
    fn close_space(&self, space_id: &str) -> Result<(), String> {
        self.inner.close_space(space_id)
    }
    fn focus(&self, terminal: &str) -> Result<(), String> {
        self.inner.focus(terminal)
    }
    fn send(&self, terminal: &str, text: &str) -> Result<(), String> {
        self.inner.send(terminal, text)
    }
    fn forget_on_restart(&self, terminal: &str) -> Result<(), String> {
        self.inner.forget_on_restart(terminal)
    }
    fn read(&self, terminal: &str) -> Result<String, String> {
        self.inner.read(terminal)
    }
    fn keys(&self, terminal: &str, keys: &[&str]) -> Result<(), String> {
        self.inner.keys(terminal, keys)
    }
}

#[test]
fn the_record_is_settled_before_a_tab_is_closed() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    let spy = Spy { inner: &h, conn: &conn, task_id: a.task.id.clone(), at_close: Default::default() };
    open(&conn, &spy, &a, None, &dir, now).unwrap();
    park(&conn, &spy, &a).unwrap();

    open(&conn, &spy, &a, None, &dir, now).unwrap();
    let late = now + Duration::hours(5);
    sweep(&conn, &spy, late, true).unwrap();
    sweep(&conn, &spy, late + Duration::minutes(2), true).unwrap();

    open(&conn, &spy, &a, None, &dir, late + Duration::minutes(3)).unwrap();
    let terminal = live(&conn, &a).terminal.unwrap();
    h.set_terminal(&terminal, Some("idle"), None);
    sweep(&conn, &spy, late + Duration::minutes(20), true).unwrap();

    assert_eq!(*spy.at_close.borrow(), vec![(WorkState::Parked, false); 3], "park, idle sweep, gone sweep");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_nudges_an_idle_session_that_has_something_waiting() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let later = now + Duration::minutes(10);
    assert!(sweep(&conn, &h, later, true).unwrap().is_empty());
    add_entry(&conn, &NewEntry { kind: EntryKind::Ask, body: "One more thing", ..result(&a.task.id) }).unwrap();

    h.set_terminal("t1", Some("working"), Some("claude-code"));
    assert!(sweep(&conn, &h, later, true).unwrap().is_empty(), "a busy session gets it from its stop hook");
    h.set_terminal("t1", Some("idle"), Some("claude-code"));
    set_session(&conn, &live(&conn, &a).id, "waiter_seen_at", Some(&stamp(later))).unwrap();
    assert!(sweep(&conn, &h, later + Duration::seconds(2), true).unwrap().is_empty(), "its waiter has it");
    assert_eq!(h.called("send"), 0);

    let lines = sweep(&conn, &h, later + Duration::minutes(1), true).unwrap();
    assert!(lines.len() == 1 && lines[0].contains("Fix the importer"), "{lines:?}");
    assert_eq!(h.called("send t1 New item in your record"), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_does_nothing_while_herdr_shows_no_spaces() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    let kept = std::mem::take(&mut *h.spaces.borrow_mut());
    assert!(sweep(&conn, &h, now + Duration::hours(9), true).unwrap().is_empty(), "an empty list is Herdr still starting, not every session gone");
    assert!(live_session(&conn, &a.task.id).unwrap().is_some());
    *h.spaces.borrow_mut() = kept;
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn open_does_not_start_twice() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    // Another `unpack` has claimed the start and is talking to Herdr right now.
    insert_session(&conn, &a.task.id, "c-1", "a", "", "", "").unwrap();
    assert_eq!(open(&conn, &h, &a, None, &dir, now).unwrap(), Opened::Starting);
    assert_eq!(deliver(&conn, &h, &a, &dir, now).unwrap(), "the waiting session will pick it up");
    assert_eq!(h.called("new_"), 0);

    assert_eq!(open(&conn, &h, &a, None, &dir, now + Duration::minutes(5)).unwrap(), Opened::Started { fresh: true }, "a claim that never got a terminal is dropped");
    assert_eq!(live_sessions(&conn).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn open_leaves_no_session_when_herdr_refuses() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    h.fail_new.set(true);
    assert!(open(&conn, &h, &a, None, &dir, now).unwrap_err().contains("refused"));
    assert!(live_session(&conn, &a.task.id).unwrap().is_none());
    assert_eq!(again(&conn, &a).work_state, WorkState::None);
    h.fail_new.set(false);
    assert_eq!(open(&conn, &h, &a, None, &dir, now).unwrap(), Opened::Started { fresh: true });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn park_refuses_a_session_that_waits_on_a_prompt() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, Utc::now()).unwrap();
    h.set_terminal("t1", Some("blocked"), Some("claude-code"));
    assert!(park(&conn, &h, &a).unwrap_err().contains("still working"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_park_request_counts_only_once_the_session_was_told() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    h.fail_send.set(true);
    let late = now + Duration::hours(5);
    assert!(sweep(&conn, &h, late, true).is_err());
    assert!(live(&conn, &a).park_requested_at.is_none(), "it was never told to save, so it must not be parked on the next pass");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sweep_corrects_a_task_that_says_running_with_no_session() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    let (a, b) = (task(&conn, "Fix the importer"), task(&conn, "Alert rules"));
    open(&conn, &h, &b, None, &dir, now).unwrap();
    set_work_state(&conn, &a.task.id, WorkState::Running).unwrap();
    sweep(&conn, &h, now + Duration::minutes(10), true).unwrap();
    assert_eq!(again(&conn, &a).work_state, WorkState::Parked);
    assert_eq!(again(&conn, &b).work_state, WorkState::Running);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_started_tab_is_not_brought_back_by_herdr_after_a_restart() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, Utc::now()).unwrap();
    assert_eq!(h.called("forget t1"), 1, "a restored tab would re-run its start command; the record is what survives a restart");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_old_conversation_is_reopened_on_request_however_old() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    let old = store::insert_session(&conn, &a.task.id, "11111111-2222-4333-8444-555555555555", "", "", "", "").unwrap();
    store::end_session(&conn, &old, "moved in").unwrap();
    let old_row = store::sessions_for_task(&conn, &a.task.id).unwrap().remove(0);
    let now = Utc::now() + Duration::days(30);
    assert_eq!(open_from(&conn, &h, &a, None, &dir, now, Some(&old_row)).unwrap(), Opened::Started { fresh: false });
    let call = h.calls.borrow().iter().rev().find(|c| c.starts_with("new_")).unwrap().clone();
    assert!(script_of(&call).contains("--resume 11111111-2222-4333-8444-555555555555"), "{call}");
    assert!(script_of(&call).trim_end().ends_with("--resume 11111111-2222-4333-8444-555555555555"), "it waits for the owner instead of starting to work: {}", script_of(&call));

    // With a session already running, the earlier conversation is not opened over it.
    let err = open_from(&conn, &h, &again(&conn, &a), None, &dir, now, Some(&old_row)).unwrap_err();
    assert!(err.contains("Park"), "{err}");
}

#[test]
fn a_conversation_file_says_which_folder_it_ran_in() {
    let file = std::env::temp_dir().join(format!("unpack-conv-{}.jsonl", crate::models::new_id()));
    std::fs::write(&file, "{\"type\":\"summary\"}\nnot json\n{\"type\":\"user\",\"cwd\":\"C:\\\\projects\\\\atlas\"}\n").unwrap();
    assert_eq!(crate::record::hooks::conversation_cwd(&file).as_deref(), Some("C:\\projects\\atlas"));
    std::fs::write(&file, "{}\n").unwrap();
    assert_eq!(crate::record::hooks::conversation_cwd(&file), None);
    let _ = std::fs::remove_file(file);
}

#[cfg(windows)]
#[test]
fn a_session_started_from_the_app_calls_the_command_not_the_app() {
    let root = std::env::temp_dir().join(format!("unpack-home-{}", crate::models::new_id()));
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let app = root.join("unpack.exe");
    // The installed app: the command sits in `bin` beside it.
    std::fs::write(root.join("bin").join("unpack.exe"), b"").unwrap();
    assert_eq!(cli_home(&app, true), (Some(root.join("bin")), "unpack".to_string()));
    // An app with no command beside it (a build folder): leave PATH alone, so the installed command is found.
    std::fs::remove_file(root.join("bin").join("unpack.exe")).unwrap();
    assert_eq!(cli_home(&app, true), (None, "unpack".to_string()));
    // The command itself: its own folder first, under its own name.
    assert_eq!(cli_home(&root.join("bin").join("unpack.exe"), false), (Some(root.join("bin")), "unpack".to_string()));
    assert_eq!(cli_home(&root.join("unpack-cli.exe"), false), (Some(root.clone()), "unpack-cli".to_string()));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_launch_leaves_path_alone_when_there_is_no_command_folder() {
    let rec = task(&open_memory().unwrap(), "Fix the importer");
    let l = Launch { account_cmd: "claude", claude_session_id: "uuid-1", resume: false, settings_file: Path::new("C:/d/s.json"), bin_dir: None, data_dir_override: None, quiet: false, subagent_model: None, config_dir: None };
    assert!(!launch_script(&rec, &l).contains("$env:PATH"));
}

#[test]
fn the_sweep_archives_finished_tasks_a_day_later() {
    let (conn, h, now) = (open_memory().unwrap(), FakeHerdr::default(), Utc::now());
    let (done, fresh, dropped, open_one) = (task(&conn, "Done a while ago"), task(&conn, "Done just now"), task(&conn, "Dropped one"), task(&conn, "Still open"));
    let set = |rec: &TaskRecord, status: &str, when: chrono::DateTime<Utc>| {
        conn.execute("UPDATE tasks SET status = ?1, completed_at = CASE WHEN ?1 = 'done' THEN ?2 END, updated_at = ?2 WHERE id = ?3", rusqlite::params![status, stamp(when), rec.task.id]).unwrap();
    };
    set(&done, "done", now - Duration::hours(30));
    set(&fresh, "done", now - Duration::hours(2));
    set(&dropped, "dropped", now - Duration::days(3));
    set(&open_one, "todo", now - Duration::days(30));
    h.down.set(true);
    assert!(sweep(&conn, &h, now, true).is_err(), "Herdr is down, but the archiving is still done");
    let archived = |rec: &TaskRecord| again(&conn, rec).archived_at.is_some();
    assert_eq!((archived(&done), archived(&fresh), archived(&dropped), archived(&open_one)), (true, false, true, false));
    h.down.set(false);
    assert!(sweep(&conn, &h, now, true).unwrap().is_empty(), "each task is archived once");
}

// ---- a new task starts by itself ----

fn wanted(conn: &Connection, rec: &TaskRecord) -> (Option<String>, Option<String>) {
    let r = again(conn, rec);
    (r.start_wanted, r.start_error)
}

#[test]
fn a_wanted_start_opens_one_session_and_clears_the_stamp() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    let old = task(&conn, "Made before");
    let a = task(&conn, "Fix the importer");
    assert!(!start_is_wanted(&conn) && start_wanted(&conn, &h, &dir, now, 5).unwrap().is_empty());
    want_start(&conn, &a.task.id).unwrap();
    assert_eq!(start_wanted(&conn, &h, &dir, now, 1).unwrap(), ["fix-the-importer"]);
    assert_eq!(wanted(&conn, &a), (None, None));
    assert!(live_session(&conn, &old.task.id).unwrap().is_none(), "a task nobody asked to start is left alone");
    assert!(!h.calls.borrow().iter().any(|c| c.starts_with("focus")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_task_with_a_session_is_never_focused_by_a_start() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    let a = task(&conn, "Fix the importer");
    open(&conn, &h, &a, None, &dir, now).unwrap();
    want_start(&conn, &a.task.id).unwrap();
    let calls = h.calls.borrow().len();
    assert!(start_wanted(&conn, &h, &dir, now, 1).unwrap().is_empty());
    assert_eq!(h.calls.borrow().len(), calls);
    assert_eq!(wanted(&conn, &a), (None, None));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn herdr_down_is_not_a_try_and_other_failures_stop_after_five() {
    let (conn, h, dir, now) = (open_memory().unwrap(), FakeHerdr::default(), data_dir(), Utc::now());
    cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
    let a = task(&conn, "Fix the importer");
    want_start(&conn, &a.task.id).unwrap();
    h.down.set(true);
    for i in 0..10 {
        assert!(start_wanted(&conn, &h, &dir, now + Duration::seconds(i), 1).unwrap().is_empty());
    }
    let (stamp, error) = wanted(&conn, &a);
    assert!(stamp.is_some() && error.unwrap().contains(HERDR_DOWN));
    h.down.set(false);

    // A data folder that is not there: the settings file cannot be written.
    let gone = dir.join("missing").join("deeper");
    assert_eq!(start_one(&conn, &h, &gone, now, &again(&conn, &a)).unwrap(), {
        AutoStart::Failed(wanted(&conn, &a).1.unwrap())
    });
    assert!(start_wanted(&conn, &h, &dir, now + Duration::seconds(30), 1).unwrap().is_empty(), "not before a minute has passed");
    for minute in 1..5 {
        assert!(wanted(&conn, &a).0.is_some(), "still trying before try {}", minute + 1);
        start_wanted(&conn, &h, &gone, now + Duration::minutes(minute), 1).unwrap();
    }
    let (stamp, error) = wanted(&conn, &a);
    assert!(stamp.is_none() && error.is_some(), "given up, the error stays");

    // Asking again starts afresh.
    want_start(&conn, &a.task.id).unwrap();
    assert_eq!(wanted(&conn, &a).1, None);
    assert_eq!(start_wanted(&conn, &h, &dir, now + Duration::minutes(10), 1).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn holding_parking_archiving_and_finishing_cancel_a_wanted_start() {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), data_dir());
    let a = task(&conn, "Fix the importer");
    let set = || want_start(&conn, &a.task.id).unwrap();
    set();
    hold(&conn, &h, &a, true).unwrap();
    assert_eq!(wanted(&conn, &a).0, None);
    hold(&conn, &h, &a, false).unwrap();
    set();
    let _ = park(&conn, &h, &a);
    assert_eq!(wanted(&conn, &a).0, None);
    set();
    set_archived(&conn, &a.task.id, true).unwrap();
    assert_eq!(wanted(&conn, &a).0, None);
    set();
    finish(&conn, &h, &a, true, &dir).unwrap();
    assert_eq!(wanted(&conn, &a).0, None);
    set();
    crate::repo::tasks::update_task(&conn, &a.task.id, &crate::models::TaskPatch { status: Some(Status::Done), ..Default::default() }).unwrap();
    assert_eq!(wanted(&conn, &a).0, None);
    let step = add_step(&conn, &a.task.id, "a step").unwrap();
    want_start(&conn, &step.id).unwrap();
    assert!(!start_is_wanted(&conn), "steps are never started");
    let _ = std::fs::remove_dir_all(dir);
}
