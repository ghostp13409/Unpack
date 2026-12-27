use super::*;
use crate::db::open_memory;
use crate::record::herdr::fake::FakeHerdr;
use crate::record::store::{create_task, live_session};
use std::cell::Cell;
use std::path::PathBuf;

/// Waits that take no time, and a count of how long they would have been.
#[derive(Default)]
struct Quick(Cell<u64>);

impl Pace for Quick {
    fn pause(&self, how_long: Duration) {
        self.0.set(self.0.get() + how_long.as_millis() as u64);
    }
}

const CLAUDE_UI: &str = "Atlas - Move the data\n> \n? for shortcuts";
/// The shell's prompt on this computer, as far as its sign.
const AT: &str = if cfg!(windows) { "PS C:\\work\\atlas> " } else { "sam@mac atlas % " };
const PROMPT: &str = if cfg!(windows) { "Goodbye!\nPS C:\\work\\atlas> " } else { "Goodbye!\nsam@mac atlas % " };
const POSIX: bool = !cfg!(windows);

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-switch-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A task with an open session in terminal `t1`, idle, on the standard login, and a login "b" set up.
fn setup() -> (Connection, FakeHerdr, PathBuf, TaskRecord) {
    let (conn, h, dir) = (open_memory().unwrap(), FakeHerdr::default(), temp_dir());
    cfg_set(&conn, "record.config_dir.b", "C:/accounts/b").unwrap();
    let rec = create_task(&conn, "Atlas", "Move the data").unwrap();
    session::open(&conn, &h, &rec, None, &dir, Utc::now()).unwrap();
    *h.screen.borrow_mut() = CLAUDE_UI.to_string();
    (conn, h, dir, rec)
}

fn after_start(h: &FakeHerdr) -> Vec<String> {
    let calls = h.calls.borrow();
    let from = calls.iter().position(|c| c.starts_with("keys")).unwrap_or(calls.len());
    calls[from..].iter().filter(|c| !c.starts_with("read")).cloned().collect()
}

#[test]
fn a_plain_switch_leaves_claude_and_resumes_on_the_other_login() {
    let (conn, h, dir, rec) = setup();
    let claude_id = live_session(&conn, &rec.task.id).unwrap().unwrap().claude_session_id.unwrap();
    let line = resume_line(&conn, &rec, &dir, "", "b", &claude_id, POSIX);
    *h.triggers.borrow_mut() = vec![
        ("keys t1 enter".into(), PROMPT.into()),
        ("send t1".into(), format!("{AT}{line}\nAtlas - Move the data\n? for shortcuts")),
    ];
    let now = Utc::now();
    let out = switch_account_with(&conn, &h, &dir, "move-the-data", "b", now, &Quick::default()).unwrap();
    assert_eq!(out, "Moved to login b.");
    assert_eq!(after_start(&h), ["keys t1 esc", "keys t1 ctrl+c", "keys t1 / e x i t", "keys t1 enter", &format!("send t1 {line}")]);
    let windows = resume_line(&conn, &rec, &dir, "", "b", &claude_id, false);
    assert!(windows.starts_with("$env:CLAUDE_CONFIG_DIR='C:/accounts/b'; claude --settings '"), "{windows}");
    assert!(windows.ends_with(&format!("-n 'Atlas - Move the data' --resume {claude_id}")), "{windows}");
    let posix = resume_line(&conn, &rec, &dir, "", "b", &claude_id, true);
    assert!(posix.starts_with("export CLAUDE_CONFIG_DIR='C:/accounts/b'; claude --settings '"), "{posix}");
    assert!(posix.ends_with(&format!("-n 'Atlas - Move the data' --resume {claude_id}; {PRINT_CLOSED}")), "{posix}");
    assert!(line.contains("task-settings.json"), "{line}");
    assert_eq!(live_session(&conn, &rec.task.id).unwrap().unwrap().account.as_deref(), Some("b"));
    let held = cfg_get(&conn, "record.last_sweep_at").expect("the sweep is kept away while the tab is swapped");
    assert!(held >= session::stamp(now), "held from the clock: {held}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_working_session_is_not_touched() {
    let (conn, h, dir, rec) = setup();
    h.set_terminal("t1", Some("working"), Some("claude-code"));
    let err = switch_account_with(&conn, &h, &dir, &rec.task.id, "b", Utc::now(), &Quick::default()).unwrap_err();
    assert_eq!(err, "It is working; switch when it is idle.");
    assert_eq!(h.called("keys"), 0);
    assert_eq!(h.called("send"), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_same_login_is_already_there() {
    let (conn, h, dir, rec) = setup();
    assert_eq!(switch_account_with(&conn, &h, &dir, &rec.task.id, "", Utc::now(), &Quick::default()).unwrap(), "Already on the standard login.");
    store::set_session_account(&conn, &live_session(&conn, &rec.task.id).unwrap().unwrap().id, "b").unwrap();
    assert_eq!(switch_account_with(&conn, &h, &dir, &rec.task.id, "b", Utc::now(), &Quick::default()).unwrap(), "Already on login b.");
    assert_eq!(h.called("keys"), 0);
    assert!(switch_account_with(&conn, &h, &dir, &rec.task.id, "nobody", Utc::now(), &Quick::default()).unwrap_err().contains("no login named nobody"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_saved_name_for_the_standard_login_is_the_same_account() {
    let (conn, h, dir, rec) = setup();
    cfg_set(&conn, "record.account_cmd.a", "claude-a").unwrap();
    assert_eq!(switch_account_with(&conn, &h, &dir, &rec.task.id, "a", Utc::now(), &Quick::default()).unwrap(), "Already on login a.");
    assert_eq!(h.called("keys"), 0, "the session is not restarted");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_stuck_session_is_let_go_of_first_and_a_stuck_exit_is_left_alone() {
    let (conn, h, dir, rec) = setup();
    h.set_terminal("t1", Some("blocked"), Some("claude-code"));
    let pace = Quick::default();
    let err = switch_account_with(&conn, &h, &dir, &rec.task.id, "b", Utc::now(), &pace).unwrap_err();
    assert_eq!(err, "Claude Code did not exit; left as it is.");
    assert_eq!(after_start(&h)[..2], ["keys t1 esc", "keys t1 esc"], "esc on the prompt, then esc for the timer");
    assert_eq!(h.called("keys t1 ctrl+c"), 3, "one to clear the box, two more when it will not leave");
    assert_eq!(h.called("send"), 0, "nothing is typed while Claude Code is still running");
    assert!(pace.0.get() >= 6000 + 40_000 + 20_000, "the waits of the contract were kept");
    assert_eq!(live_session(&conn, &rec.task.id).unwrap().unwrap().account.unwrap_or_default(), "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_copy_prompts_are_answered_only_when_they_are_where_expected() {
    let (conn, h, dir, rec) = setup();
    let ask = if cfg!(windows) { "PS C:\\work\\atlas> $env:CLAUDE_CONFIG_DIR='C:/accounts/b'; claude --settings 'x'" } else { "sam@mac atlas % export CLAUDE_CONFIG_DIR='C:/accounts/b'; claude --settings 'x'" };
    *h.triggers.borrow_mut() = vec![
        ("keys t1 enter".into(), PROMPT.into()),
        ("send t1".into(), format!("{ask}\nThis conversation belongs to another account.\n  Continue here\n\u{276f} Copy to this account")),
        ("keys t1 enter".into(), format!("{ask}\nCopy this session to account b?\n\u{276f} Cancel\n  Continue")),
        ("keys t1 up".into(), format!("{ask}\nCopy this session to account b?\n  Cancel\n\u{276f} Continue")),
        ("keys t1 enter".into(), format!("{ask}\nCopied to account b\n? for shortcuts")),
    ];
    let out = switch_account_with(&conn, &h, &dir, &rec.task.id, "b", Utc::now(), &Quick::default()).unwrap();
    assert_eq!(out, "Moved to login b.");
    let calls = after_start(&h);
    assert_eq!(calls[4..].iter().skip(1).cloned().collect::<Vec<_>>(), ["keys t1 down", "keys t1 down", "keys t1 enter", "keys t1 up", "keys t1 enter"]);
    let _ = std::fs::remove_dir_all(dir);

    // The pointer is not on "Copy to": nothing more is pressed and the tab is left for the owner.
    let (conn, h, dir, rec) = setup();
    *h.triggers.borrow_mut() = vec![
        ("keys t1 enter".into(), PROMPT.into()),
        ("send t1".into(), format!("{ask}\nThis conversation belongs to another account.\n\u{276f} Something else\n  Copy to this account")),
    ];
    let err = switch_account_with(&conn, &h, &dir, &rec.task.id, "b", Utc::now(), &Quick::default()).unwrap_err();
    assert!(err.starts_with("Check the tab: the account prompt is not where expected"), "{err}");
    assert_eq!(h.called("keys t1 enter"), 1, "only the /exit enter");
    assert_eq!(live_session(&conn, &rec.task.id).unwrap().unwrap().account.unwrap_or_default(), "", "the row is not changed on a guess");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_login_with_no_config_folder_clears_the_old_one() {
    let (conn, _h, dir, rec) = setup();
    cfg_set(&conn, "record.account_cmd.a", "claude-a").unwrap();
    cfg_set(&conn, "record.subagent_model", "sonnet").unwrap();
    let line = resume_line(&conn, &rec, &dir, "b", "a", "c0ffee", false);
    assert!(line.starts_with("$env:CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; Remove-Item Env:CLAUDE_CONFIG_DIR -ErrorAction SilentlyContinue; claude-a --settings '"), "{line}");
    let plain = resume_line(&conn, &rec, &dir, "", "a", "c0ffee", false);
    assert!(!plain.contains("Remove-Item"), "the standard login had no folder to clear: {plain}");
    let posix = resume_line(&conn, &rec, &dir, "b", "a", "c0ffee", true);
    assert!(posix.starts_with("export CLAUDE_CODE_SUBAGENT_MODEL='sonnet'; unset CLAUDE_CONFIG_DIR; claude-a --settings '"), "{posix}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_idle_sessions_on_another_login_are_moved_together() {
    let (conn, h, dir, rec) = setup();
    let other = create_task(&conn, "Beacon", "Check the logs").unwrap();
    session::open(&conn, &h, &other, None, &dir, Utc::now()).unwrap();
    h.set_terminal("t3", Some("working"), Some("claude-code"));
    *h.screen.borrow_mut() = CLAUDE_UI.to_string();
    *h.triggers.borrow_mut() = vec![
        ("keys t1 enter".into(), PROMPT.into()),
        ("send t1".into(), format!("{AT}{}\nready\n? for shortcuts", if POSIX { "export CLAUDE_CONFIG" } else { "$env:CLAUDE_CONFIG" })),
    ];
    let lines = switch_all(&conn, &h, &dir, "b", Utc::now(), &Quick::default()).unwrap();
    assert_eq!(lines, ["Move the data: Moved to login b."], "the working one is left; {:?}", h.calls.borrow());
    assert_eq!(live_session(&conn, &other.task.id).unwrap().unwrap().account.unwrap_or_default(), "");
    let again = switch_all(&conn, &h, &dir, "b", Utc::now(), &Quick::default()).unwrap();
    assert_eq!(again.len(), 1);
    assert!(again[0].starts_with("Nothing to move"), "{again:?}");
    let _ = rec;
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_screen_readers_follow_the_prompt_and_the_pointer() {
    assert!(at_prompt("Goodbye!\n\nPS C:\\work> \n\n", false));
    assert!(!at_prompt("PS C:\\work> claude --resume x", false));
    assert!(!at_prompt("? for shortcuts", false));
    assert!(at_prompt("Goodbye!\nsam@mac atlas % \n\n", true) && at_prompt("x\nbash-5.2$", true) && at_prompt("mac:atlas sam $", true));
    assert!(at_prompt(&format!("Goodbye!\n{CLOSED_MARK}\n~/atlas on main\n\u{276f}"), true), "any prompt under the mark");
    assert!(!at_prompt("> \n? for shortcuts", true) && !at_prompt("Context left: 12%", true) && !at_prompt("", true));
    assert!(!at_prompt(&format!("sam@mac % claude; {PRINT_CLOSED}\nAtlas\n> \n? for shortcuts"), true), "the typed command is not the mark");
    let screen = "old ui\n? for shortcuts\nPS C:\\w> claude --settings 'x'\nCopied to b";
    assert_eq!(after_command(screen, "claude --settin", 16, false), ["Copied to b"], "older text above the typed command is ignored");
    assert_eq!(after_command("only this", "claude --settin", 16, false), ["only this"]);
    assert_eq!(after_command("? for shortcuts\nsam@mac w % export CLAUDE_CON\nCopied to b", "export CLAUDE_CO", 16, true), ["Copied to b"]);
    assert!(selected_is(&["  Cancel".to_string(), "\u{276f} Copy to this account".to_string()], "Copy to"));
    assert!(!selected_is(&["\u{276f} Cancel".to_string(), "  Copy to this account".to_string()], "Copy to"));
}
