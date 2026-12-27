//! Running schedules, and the commands the Schedules screen calls. What a schedule is and when it is due
//! lives in `record::schedules`; a run sends the schedule's text to a front desk the way a typed message goes.

use super::commands::{send_turn, STILL_ANSWERING};
use super::host::DeskHost;
use super::store;
use super::terminal::IN_HERDR;
use crate::commands::{lock_db, AppState};
use crate::record::schedules::{self, Schedule, ScheduleDraft};
use chrono::Utc;
use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager, State};

type CmdResult<T> = Result<T, String>;

/// What one try at a run came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The desk is mid-turn or open in Herdr: nothing was recorded, so a schedule that is due stays due.
    Waiting(String),
    /// The send failed; the text is recorded as its status.
    Failed(String),
}

/// The desk a schedule's text goes to: its own while that is open, else the one used last, else a new one named "Schedules".
pub fn target_desk(conn: &Connection, s: &Schedule) -> Result<String, String> {
    match open_desk(conn, s.desk_id.as_deref())? {
        Some(id) => Ok(id),
        None => Ok(store::create(conn, Some("Schedules"), None)?.id),
    }
}

/// `own` while it is open, else the desk used last, if there is one.
pub(super) fn open_desk(conn: &Connection, own: Option<&str>) -> Result<Option<String>, String> {
    if let Some(id) = own
        && store::get_open(conn, id).is_ok()
    {
        return Ok(Some(id.to_string()));
    }
    Ok(store::list_open(conn)?.into_iter().next().map(|d| d.id))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("record-changed", ());
}

/// Sends one schedule's text now. `Err` means it could not even be tried (it is gone, the database is busy).
/// The database lock is held only to read and to record, never while the desk starts.
pub async fn run_schedule(app: &AppHandle, id: &str) -> Result<Outcome, String> {
    let state = app.state::<AppState>();
    let host = app.state::<DeskHost>();
    let (s, desk_id) = {
        let conn = lock_db(&state.db)?;
        let s = schedules::get(&conn, id)?.ok_or("That schedule is gone.")?;
        let desk_id = target_desk(&conn, &s)?;
        (s, desk_id)
    };
    if host.run_state(&desk_id) == "working" {
        return Ok(Outcome::Waiting(STILL_ANSWERING.to_string()));
    }
    let sent = send_turn(app, &state, &host, &desk_id, &s.prompt, Some(&s.title), false).await;
    let (status, outcome) = match sent {
        Ok(()) => ("sent".to_string(), Outcome::Sent),
        Err(e) if e == STILL_ANSWERING || e == IN_HERDR => return Ok(Outcome::Waiting(e)),
        Err(e) => (e.clone(), Outcome::Failed(e)),
    };
    schedules::mark_run(&*lock_db(&state.db)?, id, Utc::now(), &status)?;
    changed(app);
    Ok(outcome)
}

// ---- the commands ----

#[tauri::command]
pub fn schedule_list(state: State<'_, AppState>) -> CmdResult<Vec<Schedule>> {
    schedules::list(&*lock_db(&state.db)?)
}

/// A new schedule, or an edit; `draft.on` is the switch.
#[tauri::command]
pub fn schedule_save(app: AppHandle, state: State<'_, AppState>, draft: ScheduleDraft) -> CmdResult<Schedule> {
    let saved = schedules::save(&*lock_db(&state.db)?, &draft, Utc::now())?;
    changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn schedule_delete(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    schedules::delete(&*lock_db(&state.db)?, &id)?;
    changed(&app);
    Ok(())
}

/// The owner's answer to an offered schedule: yes turns it on as it is, no removes it.
#[tauri::command]
pub fn schedule_decide(app: AppHandle, state: State<'_, AppState>, id: String, add: bool) -> CmdResult<()> {
    schedules::decide(&*lock_db(&state.db)?, &id, add, Utc::now())?;
    changed(&app);
    Ok(())
}

/// Run it now. A desk that is busy or open in Herdr is an error here: the owner asked, so they are told.
#[tauri::command]
pub async fn schedule_run(app: AppHandle, id: String) -> CmdResult<()> {
    match run_schedule(&app, &id).await? {
        Outcome::Sent => Ok(()),
        Outcome::Waiting(why) | Outcome::Failed(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::record::schedules::check;

    fn schedule(conn: &Connection, desk: Option<&str>) -> Schedule {
        let c = check("Morning check", "Check for updates on every task.", "every", Some(60), None, &[]).unwrap();
        let id = schedules::suggest(conn, desk, &c).unwrap();
        schedules::get(conn, &id).unwrap().unwrap()
    }

    #[test]
    fn a_schedule_goes_to_its_own_open_desk() {
        let conn = open_memory().unwrap();
        let mine = store::create(&conn, Some("Morning updates"), None).unwrap();
        store::create(&conn, Some("Pricing questions"), None).unwrap();
        assert_eq!(target_desk(&conn, &schedule(&conn, Some(&mine.id))).unwrap(), mine.id);
    }

    #[test]
    fn without_its_desk_it_goes_to_the_one_used_last() {
        let conn = open_memory().unwrap();
        let old = store::create(&conn, Some("Morning updates"), None).unwrap();
        let used = store::create(&conn, Some("Pricing questions"), None).unwrap();
        conn.execute("UPDATE desks SET last_used_at = '2026-01-01T00:00:00Z' WHERE id = ?1", [&old.id]).unwrap();
        conn.execute("UPDATE desks SET last_used_at = '2026-06-01T00:00:00Z' WHERE id = ?1", [&used.id]).unwrap();
        assert_eq!(target_desk(&conn, &schedule(&conn, None)).unwrap(), used.id, "no desk chosen");
        let gone = store::create(&conn, Some("Atlas desk"), None).unwrap();
        let s = schedule(&conn, Some(&gone.id));
        store::close(&conn, &gone.id).unwrap();
        assert_eq!(target_desk(&conn, &s).unwrap(), used.id, "its desk is closed");
    }

    #[test]
    fn with_no_desk_at_all_one_named_schedules_is_made_once() {
        let conn = open_memory().unwrap();
        let s = schedule(&conn, None);
        let made = target_desk(&conn, &s).unwrap();
        assert_eq!(store::get(&conn, &made).unwrap().name, "Schedules");
        assert_eq!(target_desk(&conn, &s).unwrap(), made, "the next run finds it");
        assert_eq!(store::list_open(&conn).unwrap().len(), 1);
    }
}
