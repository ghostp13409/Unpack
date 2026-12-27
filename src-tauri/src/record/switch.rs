//! Moves a task's open session to another login, in place: leave Claude Code, then start it again in the same
//! shell under the other login with `--resume`. Claude Code asks twice before it carries a conversation over to
//! another login; the answers are pressed here, and every press is checked first. Nothing is typed into the conversation.

use super::herdr::Herdr;
use super::shell::{export, sh_quote, CLOSED_MARK, PRINT_CLOSED};
use super::store::{self, SessionRow, TaskRecord};
use super::{cfg_get, cfg_set, session};
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use std::path::Path;
use std::time::Duration;

/// How the waits pass. Tests pass one that does not sleep.
pub trait Pace {
    fn pause(&self, how_long: Duration);
}

pub struct Sleeper;

impl Pace for Sleeper {
    fn pause(&self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}
const fn millis(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// After esc on a stuck session: the approval prompt takes a moment to let go.
const BLOCKED_PAUSE: Duration = secs(6);
const EXIT_WAIT: Duration = secs(40);
const EXIT_WAIT_MORE: Duration = secs(20);
const COME_UP_WAIT: Duration = secs(90);
const COPY_PROMPT_WAIT: Duration = secs(30);
const COPIED_WAIT: Duration = secs(180);
const READ_EVERY: Duration = millis(1500);
const EXIT_EVERY: Duration = secs(1);
/// Lines of the screen read for a wait, and for the selected line of a prompt.
const WATCH_LINES: usize = 16;
const SELECTED_LINES: usize = 8;

const TO_ANOTHER_ACCOUNT: &str = "belongs to another account";
const COPIED: &str = "Copied to";
const COPY_CONFIRM: &str = "Copy this session to";

/// Lines a shell may print under the mark that Claude Code closed: its greeting and a prompt of a few lines.
const UNDER_MARK: usize = 4;

/// True when the screen shows a shell waiting for a command. PowerShell: `PS C:\work>` on the last line.
/// zsh or bash (`posix`): the mark our launch prints near the end, else a last line ending as the standard prompts do.
/// The space before the sign matters: a status line such as "12%" must never pass, or the command would be typed into Claude.
pub fn at_prompt(screen: &str, posix: bool) -> bool {
    let mut lines = screen.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    if !posix {
        return lines.next().is_some_and(|l| l.starts_with("PS ") && l.ends_with('>'));
    }
    let lines: Vec<&str> = lines.take(UNDER_MARK).collect();
    let Some(last) = lines.first() else { return false };
    lines.iter().any(|l| l.starts_with(CLOSED_MARK)) || [" %", " $", " #"].iter().any(|end| last.ends_with(end)) || (last.starts_with("bash-") && last.ends_with('$'))
}

/// The lines printed since the typed command (the last prompt line that starts with `head`), the last `n` of them.
/// When that line has scrolled away, the whole screen.
fn after_command(screen: &str, head: &str, n: usize, posix: bool) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    // A zsh or bash prompt can end with anything, so there the typed text is looked for anywhere in the line.
    let typed = |l: &str| if posix { l.contains(head) } else { l.find("> ").is_some_and(|i| l[i + 2..].starts_with(head)) };
    let start = lines.iter().rposition(|l| typed(l)).map_or(0, |i| i + 1);
    let rest = &lines[start..];
    rest[rest.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

/// True when the selected line (the one with the pointer) of these lines starts with `word`.
fn selected_is(lines: &[String], word: &str) -> bool {
    lines.iter().rev().find_map(|l| l.find('\u{276f}').map(|i| l[i + '\u{276f}'.len_utf8()..].trim_start().starts_with(word))).unwrap_or(false)
}

/// Runs `check` now and then every `step` until it says yes or `limit` has passed.
fn wait_until(pace: &dyn Pace, limit: Duration, step: Duration, mut check: impl FnMut() -> Result<bool, String>) -> Result<bool, String> {
    let mut waited = Duration::ZERO;
    loop {
        if check()? {
            return Ok(true);
        }
        if waited >= limit {
            return Ok(false);
        }
        pace.pause(step);
        waited += step;
    }
}

/// The standard login and a saved login without a config folder (for example "a" = `claude-a`) are the same account.
fn same_standard(conn: &Connection, from: &str, to: &str) -> bool {
    let named = |a: &str| !a.is_empty() && session::login(conn, a).1.is_none();
    (from.is_empty() && named(to)) || (to.is_empty() && named(from))
}

fn plain_name(account: &str) -> String {
    if account.is_empty() { "the standard login".to_string() } else { format!("login {account}") }
}

/// The line typed into the shell: the same parts the launch script has (the login's command or its config folder,
/// the task's settings file, the session's name, its helpers' model), carrying on `claude_id`.
/// `UNPACK_TASK` and `UNPACK_RULES` are already set in that shell.
pub fn resume_line(conn: &Connection, rec: &TaskRecord, data_dir: &Path, from: &str, to: &str, claude_id: &str, posix: bool) -> String {
    let (command, config_dir) = session::login(conn, to);
    let (_, old_config_dir) = session::login(conn, from);
    let quote = |v: &str| if posix { sh_quote(v) } else { session::ps_quote(v) };
    let set = |name: &str, v: &str| if posix { export(name, v) } else { format!("$env:{name}={}; ", quote(v)) };
    let mut line = String::new();
    if let Some(model) = cfg_get(conn, "record.subagent_model") {
        line.push_str(&set("CLAUDE_CODE_SUBAGENT_MODEL", model.trim()));
    }
    match (config_dir, old_config_dir) {
        (Some(dir), _) => line.push_str(&set("CLAUDE_CONFIG_DIR", dir.trim())),
        // The shell still has the old login's folder; the new login must not inherit it.
        (None, Some(_)) => line.push_str(if posix { "unset CLAUDE_CONFIG_DIR; " } else { "Remove-Item Env:CLAUDE_CONFIG_DIR -ErrorAction SilentlyContinue; " }),
        (None, None) => {}
    }
    let settings = data_dir.join("task-settings.json");
    line.push_str(&format!(
        "{command} --settings {} -n {} --resume {claude_id}",
        quote(&settings.display().to_string()),
        quote(&session::session_name(rec)),
    ));
    if posix {
        line.push_str(&format!("; {PRINT_CLOSED}"));
    }
    line
}

/// Keeps the sweep from parking the tab while it shows no Claude Code. The clock, not `now`: moving many tabs takes minutes.
fn hold_sweep(conn: &Connection) -> Result<(), String> {
    cfg_set(conn, "record.last_sweep_at", &session::stamp(Utc::now()))
}

fn check_tab(why: &str) -> String {
    format!("Check the tab: {why}")
}

/// Moves the task's open session to the login `to` (`""` is the standard login). Returns one plain line. The tab is
/// left as it is when something is not as expected; the error then says what to look at.
pub fn switch_account(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, task_id: &str, to: &str, now: DateTime<Utc>) -> Result<String, String> {
    switch_account_with(conn, herdr, data_dir, task_id, to, now, &Sleeper)
}

pub fn switch_account_with(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, task_id: &str, to: &str, now: DateTime<Utc>, pace: &dyn Pace) -> Result<String, String> {
    let to = to.trim();
    let rec = store::resolve_task(conn, task_id)?;
    let live: SessionRow = store::live_session(conn, &rec.task.id)?.ok_or("This task has no open session.")?;
    let terminal = live.terminal.clone().filter(|t| !t.is_empty()).ok_or("Its session is still starting.")?;
    let from = live.account.clone().unwrap_or_default();
    if from == to || same_standard(conn, &from, to) {
        return Ok(format!("Already on {}.", plain_name(to)));
    }
    if !to.is_empty() && cfg_get(conn, &format!("record.account_cmd.{to}")).is_none() && cfg_get(conn, &format!("record.config_dir.{to}")).is_none() {
        return Err(format!("There is no login named {to}. Add it in Settings first."));
    }
    let claude_id = live.claude_session_id.clone().filter(|c| !c.is_empty()).ok_or("This session has no conversation to carry on.")?;
    let state = match session::live_state(&herdr.list()?, &live, now) {
        Some(state) => state,
        None => return Err("Its terminal is gone.".to_string()),
    };
    match state {
        "working" => return Err("It is working; switch when it is idle.".to_string()),
        "starting" => return Err("Its session is still starting.".to_string()),
        _ => {}
    }

    hold_sweep(conn)?;
    if state == "blocked" {
        herdr.keys(&terminal, &["esc"])?; // leaves the approval prompt unanswered: nothing is sent
        pace.pause(BLOCKED_PAUSE);
    }
    // Leave Claude Code: esc cancels a timer if one shows, ctrl+c clears the input box, then /exit.
    herdr.keys(&terminal, &["esc"])?;
    pace.pause(millis(600));
    herdr.keys(&terminal, &["ctrl+c"])?;
    pace.pause(millis(800));
    herdr.keys(&terminal, &["/", "e", "x", "i", "t"])?;
    pace.pause(millis(800));
    herdr.keys(&terminal, &["enter"])?;
    let posix = !cfg!(windows);
    let exited = |limit: Duration| wait_until(pace, limit, EXIT_EVERY, || herdr.read(&terminal).map(|s| at_prompt(&s, posix)));
    if !exited(EXIT_WAIT)? {
        herdr.keys(&terminal, &["ctrl+c"])?;
        pace.pause(millis(400));
        herdr.keys(&terminal, &["ctrl+c"])?;
        if !exited(EXIT_WAIT_MORE)? {
            return Err("Claude Code did not exit; left as it is.".to_string());
        }
    }
    pace.pause(secs(2)); // let the shell draw its prompt
    hold_sweep(conn)?;

    let line = resume_line(conn, &rec, data_dir, &from, to, &claude_id, posix);
    herdr.send(&terminal, &line).map_err(|e| format!("Could not type the resume command ({e}). Run it by hand: {line}"))?;
    let head: String = line.chars().take(16).collect();
    let lines = |n: usize| herdr.read(&terminal).map(|s| after_command(&s, &head, n, posix));
    // The first of the needles to show after the typed command.
    let watch = |needles: &[&str], limit: Duration| -> Result<Option<String>, String> {
        let mut found = None;
        wait_until(pace, limit, READ_EVERY, || {
            let text = lines(WATCH_LINES)?.join("\n");
            found = needles.iter().find(|n| text.contains(**n)).map(|n| n.to_string());
            Ok(found.is_some())
        })?;
        Ok(found)
    };

    // Claude Code asks twice before it carries a conversation over to another login.
    let step = watch(&[TO_ANOTHER_ACCOUNT, COPIED, "? for shortcuts", "auto mode on"], COME_UP_WAIT).map_err(|e| check_tab(&e))?;
    match step.as_deref() {
        None => return Err(check_tab("Claude Code did not come up.")),
        Some(TO_ANOTHER_ACCOUNT) => {
            let press = |keys: &[&str], gap: Duration| -> Result<(), String> {
                herdr.keys(&terminal, keys).map_err(|e| check_tab(&e))?;
                pace.pause(gap);
                Ok(())
            };
            press(&["down"], millis(500))?;
            press(&["down"], millis(800))?;
            if !selected_is(&lines(SELECTED_LINES).map_err(|e| check_tab(&e))?, "Copy to") {
                return Err(check_tab("the account prompt is not where expected; left for you."));
            }
            press(&["enter"], Duration::ZERO)?;
            if watch(&[COPY_CONFIRM], COPY_PROMPT_WAIT).map_err(|e| check_tab(&e))?.is_none() {
                return Err(check_tab("no confirm prompt after choosing Copy."));
            }
            press(&["up"], millis(800))?;
            if !selected_is(&lines(SELECTED_LINES).map_err(|e| check_tab(&e))?, "Continue") {
                return Err(check_tab("the confirm prompt is not where expected; left for you."));
            }
            press(&["enter"], Duration::ZERO)?;
            if watch(&[COPIED], COPIED_WAIT).map_err(|e| check_tab(&e))?.is_none() {
                return Err(check_tab("the copy was not confirmed after 3 minutes."));
            }
        }
        Some(_) => {}
    }
    // The new conversation id is recorded by the session-start hook.
    store::set_session_account(conn, &live.id, to)?;
    Ok(format!("Moved to {}.", plain_name(to)))
}

/// Moves every task whose open session is idle and on another login to `to`, one after the other. One line each.
pub fn switch_all(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, to: &str, now: DateTime<Utc>, pace: &dyn Pace) -> Result<Vec<String>, String> {
    let to = to.trim();
    let spaces = herdr.list()?;
    let mut lines = Vec::new();
    for live in store::live_sessions(conn)? {
        let from = live.account.clone().unwrap_or_default();
        if from == to || same_standard(conn, &from, to) || session::live_state(&spaces, &live, now) != Some("idle") {
            continue;
        }
        let Ok(rec) = store::resolve_task(conn, &live.task_id) else { continue };
        let outcome = switch_account_with(conn, herdr, data_dir, &live.task_id, to, now, pace).unwrap_or_else(|e| e);
        lines.push(format!("{}: {outcome}", rec.task.title));
    }
    if lines.is_empty() {
        lines.push(format!("Nothing to move: no idle session is on another login than {}.", plain_name(to)));
    }
    Ok(lines)
}

#[cfg(test)]
#[path = "switch_tests.rs"]
mod tests;
