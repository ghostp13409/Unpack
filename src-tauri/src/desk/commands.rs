//! The commands the screen calls for front desks, and the plain functions under them.

use super::host::{finish_requests, DeskHost, Plan};
use super::launch::{claude_args, claude_env, front_desk_rules_for, turn_text, user_line};
use super::permission::{self, Decision};
use super::store::{self, DeskEvent, DeskRow, DeskTask};
use super::terminal;
use super::{emit_event, emit_status};
use crate::ai::claude_code;
use crate::commands::{lock_db, AppState};
use crate::record::cfg_get;
use crate::record::herdr_tui::pick_herdr;
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;
use tauri::{AppHandle, State};

type CmdResult<T> = Result<T, String>;

/// What the front desk list shows.
#[derive(Debug, Clone, Serialize)]
pub struct Desk {
    pub id: String,
    pub name: String,
    pub account: String,
    pub state: &'static str,
    pub created_at: String,
    pub last_used_at: String,
    pub preview: String,
    /// The tasks it handed off that are worth a look right now.
    pub tasks: Vec<DeskTask>,
    /// The desk is open in a Herdr tab and the chat here is paused (`desk_terminal`).
    pub in_terminal: bool,
}

/// `needs_you` while a permission request waits, else what the process is doing.
/// `session` is what each task's live session is doing (see `record_view::session_states`).
pub fn view(conn: &Connection, desk: DeskRow, run_state: &'static str, session: &HashMap<String, &'static str>) -> Result<Desk, String> {
    let state = if permission::pending_count(conn, &desk.id) > 0 || store::has_unseen(conn, &desk.id) { "needs_you" } else { run_state };
    Ok(Desk {
        preview: store::preview(conn, &desk.id),
        tasks: store::desk_tasks(conn, &desk.id, session)?,
        in_terminal: desk.terminal.is_some(),
        id: desk.id,
        name: desk.name,
        account: desk.account,
        state,
        created_at: desk.created_at,
        last_used_at: desk.last_used_at,
    })
}

pub fn list_desks(conn: &Connection, run_state: impl Fn(&str) -> &'static str, session: &HashMap<String, &'static str>) -> Result<Vec<Desk>, String> {
    store::list_open(conn)?
        .into_iter()
        .map(|d| {
            let state = run_state(&d.id);
            view(conn, d, state, session)
        })
        .collect()
}

/// The settings that shape a front desk's process.
#[derive(Debug, PartialEq, Eq)]
pub struct DeskSettings {
    pub allow: Vec<String>,
    pub model: Option<String>,
    pub config_dir: Option<String>,
    pub folder: Option<String>,
}

pub fn desk_settings(conn: &Connection, account: &str) -> DeskSettings {
    DeskSettings {
        allow: permission::desk_allow(conn),
        model: cfg_get(conn, "record.desk_model"),
        config_dir: if account.is_empty() { None } else { cfg_get(conn, &format!("record.config_dir.{account}")) },
        folder: cfg_get(conn, "record.default_folder"),
    }
}

pub(super) fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Everything needed to start this desk's process, or why it cannot be started.
pub fn launch_plan(conn: &Connection, desk: &DeskRow) -> Result<Plan, String> {
    let exe = claude_code::locate(&crate::settings::load(conn).claude_code_path).ok_or_else(|| claude_code::CcError::NotFound.to_string())?;
    let me = std::env::current_exe().map_err(|e| format!("Could not find this program: {e}"))?;
    let s = desk_settings(conn, &desk.account);
    let data_dir = non_empty_env("UNPACK_DATA_DIR");
    let bin = crate::folders::command_dir();
    let cwd = crate::folders::desk_folder(conn)?;
    Ok(Plan {
        exe,
        args: claude_args(desk, &s.allow, s.model.as_deref(), &me, data_dir.as_deref(), &front_desk_rules_for(conn)),
        env: claude_env(&desk.id, s.config_dir.as_deref(), bin.as_deref(), &std::env::var("PATH").unwrap_or_default(), data_dir.as_deref()),
        cwd,
    })
}

#[tauri::command]
pub async fn desk_list(state: State<'_, AppState>, host: State<'_, DeskHost>) -> CmdResult<Vec<Desk>> {
    // Herdr is asked before the database is locked, from the list Home keeps for a few seconds.
    let listing = crate::record_view::cmd::herdr_list(&state).await?;
    let spaces = listing.clone().unwrap_or_default();
    release_gone_terminals(&state, listing.is_ok(), &spaces).await?;
    let conn = lock_db(&state.db)?;
    let session = crate::record_view::session_states(&crate::record::store::live_sessions(&conn)?, &spaces, chrono::Utc::now());
    list_desks(&conn, |id| host.run_state(id), &session)
}

#[tauri::command]
pub fn desk_create(state: State<'_, AppState>, name: Option<String>, account: Option<String>) -> CmdResult<Desk> {
    let conn = lock_db(&state.db)?;
    let desk = store::create(&conn, name.as_deref(), account.as_deref())?;
    view(&conn, desk, "idle", &HashMap::new())
}

#[tauri::command]
pub fn desk_rename(state: State<'_, AppState>, id: String, name: String) -> CmdResult<()> {
    store::rename(&*lock_db(&state.db)?, &id, &name)
}

#[tauri::command]
pub fn desk_close(app: AppHandle, state: State<'_, AppState>, host: State<'_, DeskHost>, id: String) -> CmdResult<()> {
    host.kill(&id);
    let conn = lock_db(&state.db)?;
    finish_requests(&app, &conn, &id);
    store::close(&conn, &id)
}

/// The owner has this chat open: its results and questions count as seen.
#[tauri::command]
pub fn desk_seen(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    store::mark_seen(&*lock_db(&state.db)?, &id)
}

/// One page of a chat, and whether there are older lines.
#[derive(Debug, Serialize)]
pub struct History {
    pub events: Vec<DeskEvent>,
    pub more: bool,
}

#[tauri::command]
pub fn desk_history(state: State<'_, AppState>, id: String, before: Option<i64>, limit: Option<u32>) -> CmdResult<History> {
    let (events, more) = store::history_page(&*lock_db(&state.db)?, &id, before, limit)?;
    Ok(History { events: events.iter().map(|e| store::for_screen(e).into_owned()).collect(), more })
}

/// A line in full, for a tool line the owner opens.
#[tauri::command]
pub fn desk_event_full(state: State<'_, AppState>, seq: i64) -> CmdResult<DeskEvent> {
    store::event(&*lock_db(&state.db)?, seq)
}

/// What a send says when the desk is in the middle of a turn.
pub const STILL_ANSWERING: &str = "The front desk is still answering. Stop it or wait.";

#[tauri::command]
pub async fn desk_send(app: AppHandle, state: State<'_, AppState>, host: State<'_, DeskHost>, id: String, text: String) -> CmdResult<()> {
    send_turn(&app, &state, &host, &id, &text, None, false).await
}

/// One owner turn to a desk: the path a typed message takes, and a schedule too (`scheduled` is its title, kept on the turn).
/// The database is locked only for the short steps, never while the desk's process starts.
/// `listener`: the turn comes from a message watch, not a schedule.
pub async fn send_turn(app: &AppHandle, state: &AppState, host: &DeskHost, id: &str, text: &str, scheduled: Option<&str>, listener: bool) -> CmdResult<()> {
    if text.trim().is_empty() {
        return Err("Write something first.".to_string());
    }
    let _one = host.one_send_at_a_time().await;
    if host.run_state(id) == "working" {
        return Err(STILL_ANSWERING.to_string());
    }
    refuse_if_in_terminal(state, id).await?;
    let (plan, line, user_event) = {
        let conn = lock_db(&state.db)?;
        let desk = store::get_open(&conn, id)?;
        let plan = launch_plan(&conn, &desk);
        if let (Err(e), false) = (&plan, host.has_process(id)) {
            return Err(e.clone());
        }
        let (user_event, updates) = store::begin_turn(&conn, id, text, scheduled, listener)?;
        (plan, user_line(&turn_text(&updates, text)), user_event)
    };
    emit_event(app, &user_event);
    let sent = host.deliver(app, &state.data_dir.join("tasks.db"), id, plan, &line).await;
    if let Err(e) = &sent {
        emit_status(app, id, "error", Some(e));
    }
    sent
}

/// A desk whose terminal Herdr no longer has is back in the app. `listing_ok` is false when Herdr did not answer: then nothing is cleared.
/// A terminal missing from the kept list is asked about once more, fresh, so a tab opened a moment ago is never cleared by an old list.
async fn release_gone_terminals(state: &State<'_, AppState>, listing_ok: bool, spaces: &[crate::record::herdr::HSpace]) -> CmdResult<()> {
    if !listing_ok {
        return Ok(());
    }
    let missing = terminal::gone(&store::in_terminals(&*lock_db(&state.db)?)?, spaces);
    if missing.is_empty() {
        return Ok(());
    }
    let herdr = pick_herdr(&*lock_db(&state.db)?);
    let fresh = tauri::async_runtime::spawn_blocking(move || herdr.list()).await.map_err(|e| e.to_string())?;
    let Ok(fresh) = fresh else { return Ok(()) };
    let conn = lock_db(&state.db)?;
    let in_terminals = store::in_terminals(&conn)?;
    for id in terminal::gone(&in_terminals, &fresh) {
        store::set_terminal(&conn, &id, None)?;
    }
    Ok(())
}

/// A message to a desk that is open in Herdr is refused. A desk whose tab has gone is back in the app, so it goes through.
async fn refuse_if_in_terminal(state: &AppState, id: &str) -> CmdResult<()> {
    let Some(term) = store::get_open(&*lock_db(&state.db)?, id)?.terminal else { return Ok(()) };
    let t = term.clone();
    let herdr = pick_herdr(&*lock_db(&state.db)?);
    let alive = tauri::async_runtime::spawn_blocking(move || herdr.list().map(|spaces| terminal::is_alive(&spaces, &t))).await.map_err(|e| e.to_string())?;
    match alive {
        // Herdr not answering is not proof that the terminal is gone.
        Ok(true) | Err(_) => Err(terminal::IN_HERDR.to_string()),
        Ok(false) => store::set_terminal(&*lock_db(&state.db)?, id, None),
    }
}

/// Opens the desk in a Herdr terminal (`open`) or brings it back to the chat in the app.
#[tauri::command]
pub async fn desk_terminal(app: AppHandle, state: State<'_, AppState>, host: State<'_, DeskHost>, id: String, open: bool) -> CmdResult<()> {
    let _one = host.one_send_at_a_time().await;
    let db_path = state.data_dir.join("tasks.db");
    if !open {
        let desk = store::get(&*lock_db(&state.db)?, &id)?;
        let result = tauri::async_runtime::spawn_blocking(move || {
            let conn = crate::db::open(&db_path).map_err(|e| e.to_string())?;
            terminal::close(&conn, pick_herdr(&conn).as_ref(), &desk)
        }).await.map_err(|e| e.to_string())?;
        emit_status(&app, &id, "idle", None);
        return result;
    }
    if host.run_state(&id) == "working" {
        return Err(terminal::BUSY.to_string());
    }
    let (desk, spec) = {
        let conn = lock_db(&state.db)?;
        let desk = store::get_open(&conn, &id)?;
        let spec = terminal::spec(&conn, &desk)?;
        (desk, spec)
    };
    // One conversation, one place: the app's process ends before the terminal takes the conversation over.
    host.kill(&id);
    for _ in 0..100 {
        if !host.has_process(&id) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    if host.has_process(&id) {
        return Err("Could not stop the front desk. Try again.".to_string());
    }
    finish_requests(&app, &*lock_db(&state.db)?, &id);
    tauri::async_runtime::spawn_blocking(move || {
        let conn = crate::db::open(&db_path).map_err(|e| e.to_string())?;
        terminal::open(&conn, pick_herdr(&conn).as_ref(), &desk, &spec).map(|_| ())
    }).await.map_err(|e| e.to_string())??;
    emit_status(&app, &id, "stopped", None);
    Ok(())
}

/// What a switch says while the desk is answering.
pub const SWITCH_BUSY: &str = "Wait until the front desk finishes, then switch.";
/// What a switch says while the desk is open in Herdr.
pub const SWITCH_IN_HERDR: &str = "Close it in Herdr first.";

/// Whether the desk may move to another login now: not mid-turn, not open in a Herdr terminal.
pub fn check_can_switch(run_state: &str, in_terminal: bool) -> Result<(), String> {
    if run_state == "working" {
        return Err(SWITCH_BUSY.to_string());
    }
    if in_terminal {
        return Err(SWITCH_IN_HERDR.to_string());
    }
    Ok(())
}

/// Moves a front desk to another login. Its idle process is ended; the next message starts it again with `--resume` on the new login.
#[tauri::command]
pub async fn desk_set_account(app: AppHandle, state: State<'_, AppState>, host: State<'_, DeskHost>, desk_id: String, account: String) -> CmdResult<Desk> {
    let _one = host.one_send_at_a_time().await;
    let open_in_herdr = match refuse_if_in_terminal(&state, &desk_id).await {
        Ok(()) => false,
        Err(e) if e == terminal::IN_HERDR => true,
        Err(e) => return Err(e),
    };
    check_can_switch(host.run_state(&desk_id), open_in_herdr)?;
    store::get_open(&*lock_db(&state.db)?, &desk_id)?;
    host.kill(&desk_id);
    for _ in 0..100 {
        if !host.has_process(&desk_id) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    if host.has_process(&desk_id) {
        return Err("Could not stop the front desk. Try again.".to_string());
    }
    let conn = lock_db(&state.db)?;
    finish_requests(&app, &conn, &desk_id);
    store::set_account(&conn, &desk_id, &account)?;
    let desk = store::get(&conn, &desk_id)?;
    view(&conn, desk, "idle", &HashMap::new())
}

#[tauri::command]
pub async fn desk_stop(app: AppHandle, state: State<'_, AppState>, host: State<'_, DeskHost>, id: String) -> CmdResult<()> {
    let stopped = host.interrupt(&id).await;
    finish_requests(&app, &*lock_db(&state.db)?, &id);
    stopped
}

#[tauri::command]
pub fn desk_permission(app: AppHandle, state: State<'_, AppState>, id: String, decision: String) -> CmdResult<()> {
    let decision = Decision::parse(&decision)?;
    let conn = lock_db(&state.db)?;
    let row = permission::decide(&conn, &id, decision)?;
    if let Some(desk) = &row.desk_id {
        let ev = store::append_event(&conn, desk, "permission_done", &serde_json::json!({"id": row.id, "decision": decision.as_str()}))?;
        emit_event(&app, &ev);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::record::cfg_set;
    use serde_json::json;

    #[test]
    fn the_list_shows_state_and_the_last_line() {
        let conn = open_memory().unwrap();
        let a = store::create(&conn, Some("Platform"), None).unwrap();
        let b = store::create(&conn, Some("Cloud"), None).unwrap();
        store::append_event(&conn, &a.id, "user", &json!({"text": "What is open?"})).unwrap();
        permission::add(&conn, Some(&b.id), "Edit", &json!({})).unwrap();
        let list = list_desks(&conn, |id| if id == a.id { "working" } else { "idle" }, &HashMap::new()).unwrap();
        let by = |name: &str| list.iter().find(|d| d.name == name).unwrap();
        assert_eq!((by("Platform").state, by("Platform").preview.as_str()), ("working", "What is open?"));
        assert_eq!(by("Cloud").state, "needs_you", "a waiting request beats what the process is doing");
        let json = serde_json::to_value(by("Cloud")).unwrap();
        for key in ["id", "name", "account", "state", "created_at", "last_used_at", "preview", "tasks", "in_terminal"] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!((json["tasks"].clone(), json["in_terminal"].clone()), (json!([]), json!(false)));
    }

    #[test]
    fn a_switch_waits_for_an_idle_desk_outside_herdr() {
        assert_eq!(check_can_switch("working", false), Err(SWITCH_BUSY.to_string()));
        assert_eq!(check_can_switch("idle", true), Err(SWITCH_IN_HERDR.to_string()));
        assert_eq!(check_can_switch("idle", false), Ok(()));
        assert_eq!(check_can_switch("stopped", false), Ok(()));
    }

    #[test]
    fn a_desk_in_a_terminal_says_so_until_it_is_back() {
        let conn = open_memory().unwrap();
        let d = store::create(&conn, Some("Platform"), None).unwrap();
        let in_terminal = |conn: &Connection| list_desks(conn, |_| "idle", &HashMap::new()).unwrap()[0].in_terminal;
        assert!(!in_terminal(&conn));
        store::set_terminal(&conn, &d.id, Some("t1")).unwrap();
        assert!(in_terminal(&conn));
        let json = serde_json::to_value(&list_desks(&conn, |_| "idle", &HashMap::new()).unwrap()[0]).unwrap();
        assert_eq!(json["in_terminal"], json!(true));
        store::set_terminal(&conn, &d.id, None).unwrap();
        assert!(!in_terminal(&conn));
    }

    #[test]
    fn a_desk_lists_only_the_tasks_worth_a_look() {
        use crate::record::store::{add_entry, create_task, set_desk, EntryKind, NewEntry};
        let conn = open_memory().unwrap();
        let desk = store::create(&conn, Some("Platform"), None).unwrap();
        let other = store::create(&conn, Some("Cloud"), None).unwrap();
        let entry = |task_id: &str, kind: EntryKind, body: &str| {
            add_entry(&conn, &NewEntry { task_id, kind, body, why: None, replaces: None, source_id: None, answer_to: None, session_id: None }).unwrap().id
        };
        let mk = |title: &str, d: &str| {
            let t = create_task(&conn, "Platform", title).unwrap();
            set_desk(&conn, &t.task.id, d).unwrap();
            t.task.id
        };
        let (asking, stuck, reported, guided, working, idle, quiet, elsewhere) =
            (mk("Asks", &desk.id), mk("Stuck", &desk.id), mk("Reported", &desk.id), mk("Guided", &desk.id), mk("Working", &desk.id), mk("Idle", &desk.id), mk("Quiet", &desk.id), mk("Elsewhere", &other.id));
        let q = entry(&asking, EntryKind::Question, "Keep bad rows?");
        let old = entry(&reported, EntryKind::Result, "First try.");
        let r = entry(&reported, EntryKind::Result, "Rows fixed.");
        let g = entry(&guided, EntryKind::Guide, "Turn on alerts");
        entry(&elsewhere, EntryKind::Result, "Not this desk's.");
        let session: HashMap<String, &'static str> = [(stuck.clone(), "blocked"), (working.clone(), "working"), (idle.clone(), "idle"), (quiet.clone(), "idle")].into_iter().collect();

        let got = |conn: &Connection| store::desk_tasks(conn, &desk.id, &session).unwrap().into_iter().map(|t| (t.title, t.state, t.entry_id)).collect::<Vec<_>>();
        let list = got(&conn);
        let states: Vec<&str> = list.iter().map(|t| t.1).collect();
        assert_eq!(states, ["needs_you", "needs_you", "result", "result", "running"], "needs you first, then results, then running");
        let mut sorted = list.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec![
                ("Asks".to_string(), "needs_you", Some(q.clone())),
                ("Guided".to_string(), "result", Some(g.clone())),
                ("Reported".to_string(), "result", Some(r.clone())),
                ("Stuck".to_string(), "needs_you", None),
                ("Working".to_string(), "running", None),
            ],
            "an idle session with nothing new is not listed; only the newest result counts"
        );
        crate::record_view::record_seen(&conn, &r).unwrap();
        crate::record_view::record_seen(&conn, &g).unwrap();
        let mut titles: Vec<String> = got(&conn).into_iter().map(|t| t.0).collect();
        titles.sort();
        assert_eq!(titles, ["Asks", "Stuck", "Working"], "seen results leave the list; the older one ({old}) does not come back");
    }

    #[test]
    fn the_settings_that_shape_the_process() {
        let conn = open_memory().unwrap();
        assert_eq!(desk_settings(&conn, "one"), DeskSettings { allow: vec![], model: None, config_dir: None, folder: None });
        cfg_set(&conn, "record.desk_model", "sonnet").unwrap();
        cfg_set(&conn, "record.config_dir.one", "C:/accounts/one").unwrap();
        cfg_set(&conn, "record.config_dir.two", "C:/accounts/two").unwrap();
        cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
        permission::allow_add(&conn, "WebFetch").unwrap();
        let s = desk_settings(&conn, "one");
        assert_eq!((s.model.as_deref(), s.config_dir.as_deref(), s.folder.as_deref(), s.allow.as_slice()), (Some("sonnet"), Some("C:/accounts/one"), Some("C:/projects"), ["WebFetch".to_string()].as_slice()));
        assert_eq!(desk_settings(&conn, "").config_dir, None, "no account, no config folder");
    }
}
