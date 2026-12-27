//! A task's session in Herdr: start it, reach it, park it, close it.
//! Sessions are disposable; the record is what lasts.

use super::herdr::{HSpace, HTab, HTerm, Herdr, HERDR_DOWN};
use super::shell::{export, path_first, sh_quote, Shell, PRINT_CLOSED};
use super::store::{self, SessionRow, Space, TaskRecord, WorkState};
use super::trees;
use super::{cfg_get, cfg_set, db_err};
use crate::models::{Status, TaskPatch};
use crate::repo::tasks::update_task;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    Focused,
    /// Another `unpack` is starting this task's session right now.
    Starting,
    Started { fresh: bool },
}

pub struct Launch<'a> {
    pub account_cmd: &'a str,
    pub claude_session_id: &'a str,
    pub resume: bool,
    pub settings_file: &'a Path,
    /// Folder of the `unpack` command, put first on the session's PATH. `None` leaves PATH as it is.
    pub bin_dir: Option<&'a Path>,
    /// A trial's data folder; Herdr does not pass our environment on, so it is set by hand.
    pub data_dir_override: Option<&'a str>,
    /// Start without a first message: the owner opened an earlier conversation to read or ask, not to set it working.
    pub quiet: bool,
    /// The model for the session's helpers (`record.subagent_model`); `None` leaves Claude Code's own choice.
    pub subagent_model: Option<&'a str>,
    /// The Claude config folder of the login (`record.config_dir.<name>`); `None` keeps the default one.
    pub config_dir: Option<&'a str>,
}

// A long brief can be cut short by Claude Code, so the prompt says where the whole of it is.
pub const FIRST_PROMPT: &str = "Read your brief above (if it is cut short, run: unpack brief), then carry on from its Next step.";
pub const NUDGE: &str = "New item in your record. Run: unpack wait --timeout 1";
const SAVE_NOW: &str = "Save your checkpoint now, then stop.";
const WAITING: &str = "the waiting session will pick it up";
const BUSY: &str = "the session is busy; it will pick it up when its turn ends";

/// A previous session is carried on only this soon after it was last active.
const RESUME_WITHIN_MIN: i64 = 60;
/// A new terminal gets this long to show Claude Code before it counts as gone.
const START_GRACE_SECS: i64 = 90;
const WAITER_FRESH_SECS: i64 = 10;
const SWEEP_EVERY_MIN: i64 = 10;
const SAVE_GRACE_SECS: i64 = 60;
/// Activity this long after a park request means the owner is using the session again.
const BACK_IN_USE_MIN: i64 = 5;
const DEFAULT_IDLE_MIN: i64 = 240;

pub fn stamp(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

/// How long ago `stamp` was; `None` when there is no stamp.
fn age(now: DateTime<Utc>, stamp: Option<&str>) -> Option<Duration> {
    stamp.and_then(parse).map(|t| now - t)
}

fn young(now: DateTime<Utc>, session: &SessionRow) -> bool {
    age(now, Some(&session.started_at)).is_some_and(|a| a < Duration::seconds(START_GRACE_SECS))
}

struct Seen<'a> {
    space: &'a HSpace,
    tab: &'a HTab,
    term: &'a HTerm,
}

fn find_terminal<'a>(spaces: &'a [HSpace], terminal: Option<&str>) -> Option<Seen<'a>> {
    let terminal = terminal.filter(|t| !t.is_empty())?;
    spaces.iter().flat_map(|space| space.tabs.iter().map(move |tab| (space, tab))).find_map(|(space, tab)| {
        tab.terminals.iter().find(|t| t.terminal == terminal).map(|term| Seen { space, tab, term })
    })
}

fn runs_claude(term: &HTerm) -> bool {
    term.app.as_deref() == Some("claude-code")
}

fn busy(term: &HTerm) -> bool {
    matches!(term.status.as_deref(), Some("working" | "blocked"))
}

/// What a live session is doing, as the screen says it; `None` when its terminal has gone.
pub fn live_state(spaces: &[HSpace], live: &SessionRow, now: DateTime<Utc>) -> Option<&'static str> {
    match find_terminal(spaces, live.terminal.as_deref()) {
        Some(seen) if runs_claude(seen.term) => Some(match seen.term.status.as_deref() {
            Some("working") => "working",
            Some("blocked") => "blocked",
            _ => "idle",
        }),
        _ if young(now, live) => Some("starting"),
        _ => None,
    }
}

/// Closes the session's tab, unless the owner has put other terminals in it.
fn close_own_tab(herdr: &dyn Herdr, seen: &Seen) {
    if seen.tab.terminals.len() == 1 {
        let _ = herdr.close_tab(&seen.tab.id);
    }
}

/// Parked, unless an open question keeps the task at "needs you".
fn rest(conn: &Connection, task_id: &str) -> Result<(), String> {
    conn.execute("UPDATE tasks SET work_state = 'parked' WHERE id = ?1 AND work_state != 'needs_you'", [task_id]).map(|_| ()).map_err(db_err)
}

/// PowerShell ends a quoted text at any of these, not only at the plain apostrophe.
const PS_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

pub(crate) fn ps_quote(value: &str) -> String {
    let doubled: String = value.chars().flat_map(|c| std::iter::repeat_n(c, if PS_QUOTES.contains(&c) { 2 } else { 1 })).collect();
    format!("'{doubled}'")
}

/// What a task session may run without asking. The front desk commands (answer, tell, close, config set…) are not in it.
const SESSION_VERBS: [&str; 17] = ["stand", "note", "ask", "draft", "report", "guide", "step", "wait", "file", "watch", "achieve", "show", "search", "recall", "brief", "tree", "suggest"];

/// The hooks and the permissions a task session gets, as a Claude Code settings file.
pub fn settings_json(command: &str) -> String {
    let hook = |name: &str| json!([{"hooks": [{"type": "command", "command": format!("{command} hook {name}")}]}]);
    // Claude Code on Windows runs commands through either shell tool.
    let allow: Vec<String> = ["Bash", "PowerShell"].iter().flat_map(|shell| SESSION_VERBS.iter().map(move |verb| format!("{shell}({command} {verb}:*)"))).collect();
    json!({
        "hooks": {"SessionStart": hook("session-start"), "Stop": hook("stop")},
        "permissions": {"allow": allow}
    })
    .to_string()
}

/// The PowerShell script a task's tab runs: it sets the task and starts Claude Code under the right account.
/// Set by the app's window program at start. Its own file is not the `unpack` command, so a session it starts must not put it on PATH.
pub static IS_APP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The folder to put first on a session's PATH and the command's name, as seen from the running program.
pub fn cli_home(exe: &Path, is_app: bool) -> (Option<std::path::PathBuf>, String) {
    let folder = exe.parent().unwrap_or(Path::new("."));
    if is_app {
        // A Mac app has no command beside it: the installed one is in the person's own folder.
        let bin = if cfg!(windows) { Some(folder.join("bin")) } else { crate::folders::command_dir() };
        let Some(bin) = bin else { return (None, "unpack".to_string()) };
        let there = bin.join("unpack.exe").is_file() || bin.join("unpack").is_file();
        return (there.then_some(bin), "unpack".to_string());
    }
    (Some(folder.to_path_buf()), exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "unpack".to_string()))
}

/// The name Claude Code shows for a task's session (`-n`).
pub(crate) fn session_name(rec: &TaskRecord) -> String {
    let space = rec.space.as_ref().map(|s| s.name.as_str()).unwrap_or("General");
    // Windows PowerShell drops double quotes, and a backslash at the end swallows the closing one, when it hands this to a program.
    let name = format!("{space} - {}", rec.task.title).replace('"', "");
    name.trim_end_matches('\\').to_string()
}

pub fn launch_script(rec: &TaskRecord, l: &Launch) -> String {
    let name = session_name(rec);
    // UNPACK_RULES tells the unpack command which rules this session was briefed with (see `cli::legacy_session`).
    let mut script = format!("$env:UNPACK_TASK={}; $env:UNPACK_RULES='{}'; ", ps_quote(&rec.task.id), crate::cli::RULES_VERSION);
    if let Some(model) = l.subagent_model.filter(|m| !m.trim().is_empty()) {
        script.push_str(&format!("$env:CLAUDE_CODE_SUBAGENT_MODEL={}; ", ps_quote(model.trim())));
    }
    if let Some(dir) = l.config_dir.filter(|d| !d.trim().is_empty()) {
        script.push_str(&format!("$env:CLAUDE_CONFIG_DIR={}; ", ps_quote(dir.trim())));
    }
    if let Some(bin) = l.bin_dir {
        script.push_str(&format!("$env:PATH={}+$env:PATH; ", ps_quote(&format!("{};", bin.display()))));
    }
    if let Some(dir) = l.data_dir_override {
        script.push_str(&format!("$env:UNPACK_DATA_DIR={}; ", ps_quote(dir)));
    }
    let which = if l.resume { "--resume" } else { "--session-id" };
    script.push_str(&format!(
        "{} --settings {} -n {} {which} {}",
        l.account_cmd,
        ps_quote(&l.settings_file.display().to_string()),
        ps_quote(&name),
        l.claude_session_id,
    ));
    if !l.quiet {
        script.push_str(&format!(" {}", ps_quote(FIRST_PROMPT)));
    }
    script
}

/// `launch_script` for zsh and bash.
pub fn launch_script_posix(rec: &TaskRecord, l: &Launch) -> String {
    let mut script = export("UNPACK_TASK", &rec.task.id);
    script.push_str(&export("UNPACK_RULES", &crate::cli::RULES_VERSION.to_string()));
    if let Some(model) = l.subagent_model.filter(|m| !m.trim().is_empty()) {
        script.push_str(&export("CLAUDE_CODE_SUBAGENT_MODEL", model.trim()));
    }
    if let Some(dir) = l.config_dir.filter(|d| !d.trim().is_empty()) {
        script.push_str(&export("CLAUDE_CONFIG_DIR", dir.trim()));
    }
    if let Some(bin) = l.bin_dir {
        script.push_str(&path_first(&bin.display().to_string()));
    }
    if let Some(dir) = l.data_dir_override {
        script.push_str(&export("UNPACK_DATA_DIR", dir));
    }
    let which = if l.resume { "--resume" } else { "--session-id" };
    script.push_str(&format!(
        "{} --settings {} -n {} {which} {}",
        l.account_cmd,
        sh_quote(&l.settings_file.display().to_string()),
        sh_quote(&session_name(rec)),
        l.claude_session_id,
    ));
    if !l.quiet {
        script.push_str(&format!(" {}", sh_quote(FIRST_PROMPT)));
    }
    script.push_str(&format!("; {PRINT_CLOSED}"));
    script
}

/// What Herdr runs in the new tab, for this shell.
pub fn launch_argv(shell: &Shell, rec: &TaskRecord, l: &Launch) -> Vec<String> {
    let script = match shell {
        Shell::PowerShell => launch_script(rec, l),
        Shell::Posix(_) => launch_script_posix(rec, l),
    };
    shell.run_and_stay(&script)
}

/// How a session ended that was brought in from Herdr (or from an old session by `unpack import`).
pub const MOVED_IN: &str = "moved in";

/// A login's command and Claude config folder. `""` is the plain `claude` command with the default config folder.
/// A login with its own command is left to that command; the config folder is set only for a login without one.
pub fn login(conn: &Connection, account: &str) -> (String, Option<String>) {
    if account.is_empty() {
        return ("claude".to_string(), None);
    }
    match cfg_get(conn, &format!("record.account_cmd.{account}")) {
        Some(command) => (command, None),
        None => ("claude".to_string(), cfg_get(conn, &format!("record.config_dir.{account}"))),
    }
}

fn space_of(conn: &Connection, rec: &TaskRecord) -> Result<Space, String> {
    if let Some(space) = &rec.space {
        return Ok(space.clone());
    }
    let space = store::ensure_space(conn, "General")?;
    conn.execute("UPDATE tasks SET space_id = ?1 WHERE id = ?2", params![space.id, rec.task.id]).map_err(db_err)?;
    Ok(space)
}

/// Writes the session row before Herdr is asked for a tab. `None` when another command got there first.
fn claim_start(conn: &Connection, task_id: &str, claude_id: &str, account: &str) -> Result<Option<String>, String> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(db_err)?;
    if store::live_session(&tx, task_id)?.is_some() {
        return Ok(None);
    }
    let session_id = store::insert_session(&tx, task_id, claude_id, account, "", "", "")?;
    tx.commit().map_err(db_err)?;
    Ok(Some(session_id))
}

/// Ends a session row and settles the task, in that order and before any tab is closed:
/// closing a tab can end the very program that is doing this.
fn settle(conn: &Connection, session: &SessionRow, reason: &str) -> Result<(), String> {
    store::end_session(conn, &session.id, reason)?;
    rest(conn, &session.task_id)
}

/// At most this many tries for a start that fails for another reason than Herdr being down.
const START_TRIES: u32 = 5;
const START_RETRY_SECS: i64 = 60;

/// What became of one attempt to start a task that waits for its session.
#[derive(Debug, PartialEq, Eq)]
pub enum AutoStart {
    Started,
    /// Herdr is not running: not counted, tried again at the next look.
    NoHerdr(String),
    /// It failed; tried again in a minute, at most five times in all.
    Failed(String),
    /// Nothing to do: it has a session already, or another program is starting one.
    Skipped,
}

/// The number of failed tries so far, and when the next one is due.
fn start_tries(conn: &Connection, task_id: &str) -> (u32, Option<DateTime<Utc>>) {
    let kept = cfg_get(conn, &store::start_try_key(task_id)).unwrap_or_default();
    let (count, next) = kept.split_once('|').unwrap_or(("0", ""));
    (count.parse().unwrap_or(0), parse(next))
}

fn note_start_error(conn: &Connection, task_id: &str, error: &str) -> Result<(), String> {
    // Written only when it changes, so a look every two seconds does not keep the database busy.
    conn.execute("UPDATE tasks SET start_error = ?2 WHERE id = ?1 AND start_error IS NOT ?2", params![task_id, error]).map(|_| ()).map_err(db_err)
}

/// Starts the session a new task waits for. Never brings an existing tab to the front.
pub fn start_one(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, now: DateTime<Utc>, rec: &TaskRecord) -> Result<AutoStart, String> {
    let id = &rec.task.id;
    if let Some(live) = store::live_session(conn, id)? {
        // Without a terminal it is still being claimed, and that start may yet fail: keep the stamp until it is up.
        if live.terminal.as_deref().is_some_and(|t| !t.is_empty()) {
            store::clear_start(conn, id)?;
        }
        return Ok(AutoStart::Skipped);
    }
    let opened = match herdr.list() {
        Err(e) => {
            note_start_error(conn, id, &e)?;
            return Ok(AutoStart::NoHerdr(e));
        }
        Ok(_) => open_session(conn, herdr, rec, None, data_dir, now, None, false),
    };
    match opened {
        Ok(Opened::Started { .. }) => Ok(AutoStart::Started),
        Ok(_) => Ok(AutoStart::Skipped),
        Err(e) if e.contains(HERDR_DOWN) => {
            note_start_error(conn, id, &e)?;
            Ok(AutoStart::NoHerdr(e))
        }
        Err(e) => {
            let count = start_tries(conn, id).0 + 1;
            if count >= START_TRIES {
                // No more tries: the error stays for the owner, with Start to try again.
                conn.execute("UPDATE tasks SET start_wanted = NULL, start_error = ?2 WHERE id = ?1", params![id, e]).map_err(db_err)?;
                conn.execute("DELETE FROM settings WHERE key = ?1", [store::start_try_key(id)]).map_err(db_err)?;
            } else {
                note_start_error(conn, id, &e)?;
                cfg_set(conn, &store::start_try_key(id), &format!("{count}|{}", stamp(now + Duration::seconds(START_RETRY_SECS))))?;
            }
            Ok(AutoStart::Failed(e))
        }
    }
}

/// True when some task waits for its session. Cheap: the app asks every two seconds.
pub fn start_is_wanted(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM tasks WHERE start_wanted IS NOT NULL)", [], |r| r.get(0)).unwrap_or(false)
}

/// Starts up to `limit` tasks that wait for a session, oldest first. Returns the slugs of those started.
pub fn start_wanted(conn: &Connection, herdr: &dyn Herdr, data_dir: &Path, now: DateTime<Utc>, limit: usize) -> Result<Vec<String>, String> {
    let waiting: Vec<String> = conn
        .prepare(
            "SELECT id FROM tasks WHERE start_wanted IS NOT NULL AND parent_id IS NULL AND status IN ('todo', 'in_progress')
             AND on_hold = 0 AND archived_at IS NULL ORDER BY start_wanted, rowid",
        )
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(db_err)?;
    let mut started = Vec::new();
    for id in waiting {
        if started.len() >= limit {
            break;
        }
        if start_tries(conn, &id).1.is_some_and(|next| now < next) {
            continue;
        }
        let rec = store::resolve_task(conn, &id)?;
        match start_one(conn, herdr, data_dir, now, &rec)? {
            AutoStart::Started => started.push(rec.slug),
            AutoStart::Skipped => {}
            // One try per look: the next task waits for the next one.
            AutoStart::NoHerdr(_) | AutoStart::Failed(_) => break,
        }
    }
    Ok(started)
}

/// Shows the task's session, starting one when there is none.
pub fn open(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, account: Option<&str>, data_dir: &Path, now: DateTime<Utc>) -> Result<Opened, String> {
    open_from(conn, herdr, rec, account, data_dir, now, None)
}

/// As `open`; with `earlier`, that conversation is carried on however old it is (the owner asked for it by name).
pub fn open_from(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, account: Option<&str>, data_dir: &Path, now: DateTime<Utc>, earlier: Option<&SessionRow>) -> Result<Opened, String> {
    open_session(conn, herdr, rec, account, data_dir, now, earlier, true)
}

/// `may_focus`: a session that is already there is brought to the front; a start by itself leaves it alone.
#[allow(clippy::too_many_arguments)]
fn open_session(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, account: Option<&str>, data_dir: &Path, now: DateTime<Utc>, earlier: Option<&SessionRow>, may_focus: bool) -> Result<Opened, String> {
    let mut spaces = herdr.list()?;
    let id = &rec.task.id;
    if earlier.is_some() && store::live_session(conn, id)?.is_some() {
        return Err("This task has a session running. Park it first, then open the earlier conversation.".to_string());
    }
    if let Some(live) = store::live_session(conn, id)? {
        if !may_focus {
            return Ok(Opened::Starting);
        }
        if live.terminal.as_deref().unwrap_or("").is_empty() && young(now, &live) {
            return Ok(Opened::Starting);
        }
        let seen = find_terminal(&spaces, live.terminal.as_deref());
        if let Some(seen) = &seen
            && (runs_claude(seen.term) || young(now, &live))
        {
            herdr.focus(&seen.term.terminal)?;
            store::clear_start(conn, id)?;
            return Ok(Opened::Focused);
        }
        store::end_session(conn, &live.id, "gone")?;
        if let Some(seen) = &seen {
            close_own_tab(herdr, seen);
            spaces = herdr.list()?;
        }
    }

    // Carry the last conversation on only while it is still warm; otherwise the brief is the better start.
    // A conversation brought in from Herdr is always carried on: the record has nothing of it yet.
    let resumable = store::sessions_for_task(conn, id)?
        .into_iter()
        .next()
        .filter(|p| {
            p.end_reason.as_deref() == Some(MOVED_IN) || store::session_brought_in(conn, &p.id) || (p.last_stop_at.is_some() && age(now, p.last_active_at.as_deref()).is_some_and(|a| a < Duration::minutes(RESUME_WITHIN_MIN)))
        })
        .and_then(|p| p.claude_session_id)
        .filter(|c| !c.is_empty());
    let asked_for = earlier.and_then(|e| e.claude_session_id.clone()).filter(|c| !c.is_empty());
    if earlier.is_some() && asked_for.is_none() {
        return Err("That session kept no conversation to open.".to_string());
    }
    let (claude_id, fresh) = match asked_for.clone().or(resumable) {
        Some(previous) => (previous, false),
        None => (uuid::Uuid::new_v4().to_string(), true),
    };

    let space = space_of(conn, rec)?;
    let account = account
        .map(String::from)
        .or_else(|| earlier.and_then(|e| e.account.clone()).filter(|v| !v.is_empty()))
        .or_else(|| cfg_get(conn, "record.account_override").filter(|v| !v.is_empty()))
        .or_else(|| space.account.clone().filter(|v| !v.is_empty()))
        .or_else(|| cfg_get(conn, "record.account_default").filter(|v| !v.is_empty()))
        .unwrap_or_default(); // no login set up: the plain `claude` command
    let (account_cmd, config_dir) = login(conn, &account);
    // An earlier conversation can only be carried on from the folder it ran in.
    let carried = asked_for.clone().or_else(|| (!fresh).then(|| claude_id.clone()));
    let ran_in = carried.as_deref().and_then(super::hooks::conversation_file).and_then(|f| super::hooks::conversation_cwd(&f)).filter(|d| Path::new(d).is_dir());
    let folder = match ran_in.or_else(|| space.folder.clone()).filter(|v| !v.is_empty()).or_else(|| cfg_get(conn, "record.default_folder")) {
        Some(folder) => folder,
        None => crate::folders::work_folder(conn, &space.name)?.display().to_string(),
    };
    let subagent_model = cfg_get(conn, "record.subagent_model");

    let exe = std::env::current_exe().map_err(|e| format!("Could not find this program: {e}"))?;
    let (bin_dir, command) = cli_home(&exe, IS_APP.load(std::sync::atomic::Ordering::Relaxed));
    let settings_file = data_dir.join("task-settings.json");
    std::fs::write(&settings_file, settings_json(&command)).map_err(|e| format!("Could not write {}: {e}", settings_file.display()))?;
    let data_override = std::env::var("UNPACK_DATA_DIR").ok().filter(|v| !v.is_empty());
    let argv = launch_argv(
        &Shell::here(),
        rec,
        &Launch {
            account_cmd: &account_cmd,
            claude_session_id: &claude_id,
            resume: !fresh,
            settings_file: &settings_file,
            bin_dir: bin_dir.as_deref(),
            data_dir_override: data_override.as_deref(),
            quiet: asked_for.is_some(),
            subagent_model: subagent_model.as_deref(),
            config_dir: config_dir.as_deref(),
        },
    );

    let tab_name = rec.slug.replace('-', " ");
    let home = spaces.iter().find(|s| Some(&s.id) == space.herdr_space.as_ref()).or_else(|| spaces.iter().find(|s| s.name.eq_ignore_ascii_case(&space.name)));
    // Claim the start first, so two commands at once cannot both start a session for this task.
    let Some(session_id) = claim_start(conn, id, &claude_id, &account)? else {
        return Ok(Opened::Starting);
    };
    let started = match home {
        Some(herdr_space) => herdr.new_tab(&herdr_space.id, &tab_name, &folder, &argv),
        None => herdr.new_space(&space.name, &folder, &tab_name, &argv),
    };
    let started = match started {
        Ok(started) => started,
        Err(e) => {
            conn.execute("DELETE FROM sessions WHERE id = ?1", [&session_id]).map_err(db_err)?;
            return Err(e);
        }
    };
    // A tab Herdr brings back after a restart would run its start command again; the record is what survives, not the tab.
    let _ = herdr.forget_on_restart(&started.terminal);
    store::set_session(conn, &session_id, "terminal", Some(&started.terminal))?;
    store::set_session(conn, &session_id, "tab", Some(&started.tab))?;
    store::set_space(conn, &space.id, None, None, Some(&started.space))?;
    store::clear_start(conn, id)?;
    if store::waiting_for_owner(conn, Some(id))?.is_empty() {
        store::set_work_state(conn, id, WorkState::Running)?;
    }
    if rec.task.status != Status::InProgress {
        update_task(conn, id, &TaskPatch { status: Some(Status::InProgress), ..Default::default() }).map_err(db_err)?;
    }
    Ok(Opened::Started { fresh })
}

/// What is typed into a session to tell it something arrived. A session brought in from Herdr has no `UNPACK_TASK`,
/// so it is told which task to read.
pub fn nudge_for(conn: &Connection, task_id: &str, slug: &str) -> Result<String, String> {
    Ok(if store::live_session_brought_in(conn, task_id)? { format!("{NUDGE} --task {slug}") } else { NUDGE.to_string() })
}

/// Makes sure the task's session gets what was just written for it. Returns what was done.
pub fn deliver(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, data_dir: &Path, now: DateTime<Utc>) -> Result<&'static str, String> {
    if let Some(live) = store::live_session(conn, &rec.task.id)? {
        if age(now, live.waiter_seen_at.as_deref()).is_some_and(|a| a < Duration::seconds(WAITER_FRESH_SECS)) {
            return Ok(WAITING);
        }
        let spaces = herdr.list()?;
        if let Some(seen) = find_terminal(&spaces, live.terminal.as_deref()) {
            if !runs_claude(seen.term) && young(now, &live) {
                return Ok(WAITING); // still starting; its brief and its waiter will have it
            }
            if runs_claude(seen.term) {
                if busy(seen.term) {
                    return Ok(BUSY); // the stop hook hands it over at the end of the turn
                }
                herdr.send(&seen.term.terminal, &nudge_for(conn, &rec.task.id, &rec.slug)?)?;
                return Ok("nudged");
            }
        }
    }
    Ok(match open(conn, herdr, rec, None, data_dir, now)? {
        Opened::Starting => WAITING,
        _ => "opened",
    })
}

/// Closes the task's tab and keeps the task for later. Refused while the session is working.
pub fn park(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord) -> Result<(), String> {
    store::clear_start(conn, &rec.task.id)?;
    let Some(live) = store::live_session(conn, &rec.task.id)? else {
        return Err("This task has no open session.".to_string());
    };
    let spaces = herdr.list()?;
    let seen = find_terminal(&spaces, live.terminal.as_deref());
    if seen.as_ref().is_some_and(|s| busy(s.term)) {
        return Err("The session is still working; park it when it is idle.".to_string());
    }
    settle(conn, &live, "parked")?;
    if let Some(seen) = &seen {
        close_own_tab(herdr, seen);
    }
    Ok(())
}

/// Puts a task on hold, or takes it off. Holding parks its session when that session is idle. Says what was done.
pub fn hold(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, on: bool) -> Result<&'static str, String> {
    store::set_on_hold(conn, &rec.task.id, on)?;
    if !on {
        return Ok("Taken off hold.");
    }
    if store::live_session(conn, &rec.task.id)?.is_none() {
        return Ok("On hold.");
    }
    Ok(match park(conn, herdr, rec) {
        Ok(()) => "On hold; its session was parked.",
        Err(_) => "On hold; its session is busy, so it was left open.",
    })
}

/// Marks the task done (or dropped), closes its tab and removes its working copies. Returns warnings.
pub fn close(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, dropped: bool, data_dir: &Path) -> Result<Vec<String>, String> {
    let id = &rec.task.id;
    let has_result = store::list_entries(conn, id, None)?.iter().any(|e| e.kind == store::EntryKind::Result);
    if !dropped && !has_result {
        return Err(format!("Report the result first: unpack report \"<result in plain words>\" --task {}. Or close it with --dropped.", rec.slug));
    }
    finish(conn, herdr, rec, dropped, data_dir)
}

/// `close` without asking for a report first: the owner decided the task is finished.
pub fn finish(conn: &Connection, herdr: &dyn Herdr, rec: &TaskRecord, dropped: bool, data_dir: &Path) -> Result<Vec<String>, String> {
    let id = &rec.task.id;
    let status = if dropped { Status::Dropped } else { Status::Done };
    update_task(conn, id, &TaskPatch { status: Some(status), ..Default::default() }).map_err(db_err)?;
    store::set_work_state(conn, id, WorkState::None)?;
    store::clear_start(conn, id)?;
    conn.execute("UPDATE watches SET state = 'dropped' WHERE task_id = ?1 AND state = 'open'", [id]).map_err(db_err)?;

    let mut warnings = Vec::new();
    if let Some(live) = store::live_session(conn, id)? {
        store::end_session(conn, &live.id, "closed")?;
        match herdr.list() {
            Err(e) => warnings.push(format!("{e}; the tab was left open.")),
            Ok(spaces) => {
                if let Some(seen) = find_terminal(&spaces, live.terminal.as_deref()) {
                    close_own_tab(herdr, &seen);
                    let space_id = seen.space.id.clone();
                    let emptied = herdr.list().unwrap_or_default().iter().any(|s| s.id == space_id && s.tabs.is_empty());
                    if emptied {
                        let _ = herdr.close_space(&space_id);
                    }
                }
            }
        }
    }
    // After the tab is gone, so nothing still sits inside the working copy.
    warnings.extend(trees::done_all(conn, rec, &data_dir.join("salvage"))?);
    Ok(warnings)
}

/// True when this call may sweep: forced, or the last sweep was long enough ago. The claim is atomic.
fn claim_sweep(conn: &Connection, now: DateTime<Utc>, force: bool) -> Result<bool, String> {
    let too_soon = |c: &Connection| !force && age(now, cfg_get(c, "record.last_sweep_at").as_deref()).is_some_and(|a| a < Duration::minutes(SWEEP_EVERY_MIN));
    if too_soon(conn) {
        return Ok(false); // the usual case, answered without taking the write lock
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(db_err)?;
    if too_soon(&tx) {
        return Ok(false);
    }
    cfg_set(&tx, "record.last_sweep_at", &stamp(now))?;
    tx.commit().map_err(db_err)?;
    Ok(true)
}

/// Tidies up: ends sessions whose terminal is gone and parks sessions that sat idle.
/// It only ever touches tabs it started. Returns one line per thing it did.
pub fn sweep(conn: &Connection, herdr: &dyn Herdr, now: DateTime<Utc>, force: bool) -> Result<Vec<String>, String> {
    if !claim_sweep(conn, now, force)? {
        return Ok(Vec::new());
    }
    let mut lines = Vec::new();
    // Finished tasks leave Home a day after they finished; they stay in All work.
    let archived = conn
        .execute(
            "UPDATE tasks SET archived_at = ?1 WHERE archived_at IS NULL AND parent_id IS NULL AND status IN ('done', 'dropped') AND COALESCE(completed_at, updated_at) < ?2",
            params![stamp(now), stamp(now - Duration::days(1))],
        )
        .map_err(db_err)?;
    if archived > 0 {
        lines.push(format!("Archived {archived} finished task{}.", if archived == 1 { "" } else { "s" }));
    }
    let spaces = herdr.list()?;
    if spaces.is_empty() {
        return Ok(lines); // Herdr still starting up looks like this; it must not read as "every session is gone"
    }
    let idle_minutes = cfg_get(conn, "record.idle_minutes").and_then(|v| v.parse::<i64>().ok()).unwrap_or(DEFAULT_IDLE_MIN);
    for live in store::live_sessions(conn)? {
        if young(now, &live) {
            continue;
        }
        let title: String = conn.query_row("SELECT title FROM tasks WHERE id = ?1", [&live.task_id], |r| r.get(0)).unwrap_or_default();
        let seen = find_terminal(&spaces, live.terminal.as_deref());
        let Some(seen) = seen.filter(|s| runs_claude(s.term)) else {
            settle(conn, &live, "gone")?;
            if let Some(leftover) = find_terminal(&spaces, live.terminal.as_deref()) {
                close_own_tab(herdr, &leftover);
            }
            lines.push(format!("{title}: its session was gone; the task is parked."));
            continue;
        };
        // An item that arrived while nobody was listening: the stop hook hands it to a busy session, this to an idle one.
        let waiter_alive = age(now, live.waiter_seen_at.as_deref()).is_some_and(|a| a < Duration::seconds(WAITER_FRESH_SECS));
        if !busy(seen.term) && !waiter_alive && !store::peek_undelivered(conn, store::Side::Task, std::slice::from_ref(&live.task_id))?.is_empty() {
            let slug: String = conn.query_row("SELECT slug FROM tasks WHERE id = ?1", [&live.task_id], |r| r.get(0)).unwrap_or_default();
            herdr.send(&seen.term.terminal, &nudge_for(conn, &live.task_id, &slug)?)?;
            lines.push(format!("{title}: reminded of an item that was waiting for it."));
            continue;
        }
        // A session brought in from Herdr whose conversation could not be found is never closed by Unpack: it could not be opened again.
        if live.claude_session_id.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        if let Some(requested) = live.park_requested_at.as_deref().and_then(parse) {
            let active = live.last_active_at.as_deref().and_then(parse);
            if active.is_some_and(|a| a > requested + Duration::minutes(BACK_IN_USE_MIN)) {
                store::set_session(conn, &live.id, "park_requested_at", None)?;
            } else if !busy(seen.term) && now - requested >= Duration::seconds(SAVE_GRACE_SECS) {
                settle(conn, &live, "idle")?;
                close_own_tab(herdr, &seen);
                lines.push(format!("{title}: parked after sitting idle."));
            }
        } else if !busy(seen.term) && age(now, live.last_active_at.as_deref()).is_some_and(|a| a >= Duration::minutes(idle_minutes)) {
            herdr.send(&seen.term.terminal, SAVE_NOW)?;
            store::set_session(conn, &live.id, "park_requested_at", Some(&stamp(now)))?;
            lines.push(format!("{title}: idle, asked to save before it is parked."));
        }
    }
    // A task can be left saying "running" when its session ended in a way nothing recorded.
    conn.execute("UPDATE tasks SET work_state = 'parked' WHERE work_state = 'running' AND id NOT IN (SELECT task_id FROM sessions WHERE ended_at IS NULL)", [])
        .map_err(db_err)?;
    Ok(lines)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
