//! Bringing in the Claude Code sessions a person already runs in Herdr: each becomes a task in a space.
//!
//! A brought-in session keeps running where it is. Unpack did not start it, so it has no `UNPACK_TASK`, no hooks and
//! no allow list: the `unpack` command knows its task only from `--task <slug>`, which its brief and every nudge tell
//! it to add (see `brief::outside_line` and `session::nudge_for`). The session row is marked `brought_in`.

use super::herdr::{HSpace, Herdr, GET_HERDR, OPEN_HERDR};
use super::session::MOVED_IN;
use super::store::{self, WorkState};
use super::db_err;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportCandidate {
    pub terminal: String,
    pub herdr_space: String,
    pub herdr_space_id: String,
    pub tab: String,
    pub folder: String,
    /// "working" | "idle" | "blocked"
    pub status: String,
    /// The Claude conversation id, when it could be found.
    pub conversation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportItem {
    pub terminal: String,
    pub space: String,
    pub title: String,
}

/// The tidy names the model gave (same shape as an item).
pub type ImportName = ImportItem;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportDone {
    pub added: usize,
    /// The tab names left open because their session was still working.
    pub left_working: Vec<String>,
}

/// What a terminal's state is, in the three words the bring-in screen knows.
fn state_of(status: Option<&str>) -> &'static str {
    match status {
        Some("idle" | "done") => "idle",
        Some("blocked") => "blocked",
        _ => "working",
    }
}

/// The plain error for a Herdr that did not answer.
pub fn herdr_trouble(e: String) -> String {
    if e == GET_HERDR { e } else { OPEN_HERDR.to_string() }
}

/// Terminals Unpack already uses: live task sessions and front desks in a terminal.
fn taken(conn: &Connection) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = store::live_sessions(conn)?.into_iter().filter_map(|s| s.terminal).filter(|t| !t.is_empty()).collect();
    out.extend(crate::desk::store::in_terminals(conn)?.into_iter().map(|(_, t)| t));
    Ok(out)
}

/// Every Herdr terminal that runs Claude Code and is not already a task's session (or a front desk).
/// `find_conversation` finds a conversation id for a folder when Herdr does not say it.
pub fn candidates(conn: &Connection, spaces: &[HSpace], find_conversation: &dyn Fn(&str) -> Option<String>) -> Result<Vec<ImportCandidate>, String> {
    let taken = taken(conn)?;
    let known: Vec<String> = conn
        .prepare("SELECT claude_session_id FROM sessions WHERE claude_session_id IS NOT NULL AND claude_session_id != ''")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(db_err)?;
    let mut out = Vec::new();
    for space in spaces {
        for tab in &space.tabs {
            for term in tab.terminals.iter().filter(|t| t.app.as_deref() == Some("claude-code") && !taken.contains(&t.terminal)) {
                let folder = if term.folder.is_empty() { space.folder.clone() } else { term.folder.clone() };
                out.push(ImportCandidate {
                    terminal: term.terminal.clone(),
                    herdr_space: space.name.clone(),
                    herdr_space_id: space.id.clone(),
                    tab: tab.name.clone(),
                    folder,
                    status: state_of(term.status.as_deref()).to_string(),
                    conversation: term.conversation.clone(),
                });
            }
        }
    }
    // A conversation found by folder is only trusted when one terminal works in that folder, and it is no task's yet.
    let mut found: Vec<Option<String>> = Vec::new();
    for c in &out {
        let alone = out.iter().filter(|o| o.folder.eq_ignore_ascii_case(&c.folder)).count() == 1;
        found.push(match &c.conversation {
            Some(id) => Some(id.clone()),
            None if alone && !c.folder.is_empty() => find_conversation(&c.folder),
            None => None,
        });
    }
    for (c, id) in out.iter_mut().zip(found) {
        c.conversation = id.filter(|id| !known.contains(id));
    }
    Ok(out)
}

/// The folder name Claude Code keeps a project's conversations under: every character that is not a letter or digit becomes `-`.
pub fn project_key(folder: &str) -> String {
    folder.trim_end_matches(['/', '\\']).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The newest conversation of `folder` (changed in the last day), from Claude Code's project folders.
pub fn newest_conversation(projects_dirs: &[PathBuf], folder: &str) -> Option<String> {
    let key = project_key(folder);
    let day = std::time::Duration::from_secs(24 * 3600);
    projects_dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&key))
        .filter_map(|e| std::fs::read_dir(e.path()).ok())
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(at, _)| at.elapsed().is_ok_and(|age| age < day))
        .max_by_key(|(at, _)| *at)
        .and_then(|(_, p)| p.file_stem().map(|s| s.to_string_lossy().to_string()))
}

/// The first and last things the owner typed in a conversation file, each cut short.
pub fn first_and_last_asks(file: &Path, cap: usize) -> (String, String) {
    use std::io::BufRead;
    let Ok(f) = std::fs::File::open(file) else { return (String::new(), String::new()) };
    let mut first = String::new();
    let mut last = String::new();
    for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if v["type"] != "user" || v["isMeta"].as_bool() == Some(true) {
            continue;
        }
        let text = match &v["message"]["content"] {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(parts) => parts.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" "),
            _ => continue,
        };
        let text = text.trim();
        if text.is_empty() || text.starts_with('<') {
            continue;
        }
        let cut: String = text.chars().take(cap).collect();
        if first.is_empty() {
            first = cut.clone();
        }
        last = cut;
    }
    (first, last)
}

/// The most the model is given per session and in all.
const ASK_CAP: usize = 300;
const SESSIONS_CAP: usize = 60;

/// What the model is asked, and the shape of its answer.
pub const NAMES_SYSTEM: &str = "You name work for a task tracker. For each Claude Code session you get its Herdr space, its tab name, \
its folder and the first and last things the owner typed. Give each a space (the project or topic the owner would say out loud, \
never a kind of work like Fixes or Research) and a task title that says the outcome asked for, in at most 8 words. \
Sessions that clearly belong together get the same space. Keep the owner's own space names when they already fit. \
Return every terminal you were given, exactly once.";

pub fn names_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {"names": {"type": "array", "items": {
            "type": "object",
            "properties": {"terminal": {"type": "string"}, "space": {"type": "string"}, "title": {"type": "string"}},
            "required": ["terminal", "space", "title"], "additionalProperties": false
        }}},
        "required": ["names"], "additionalProperties": false
    })
}

/// The text the model is given: one block per session, with what is known of it.
pub fn names_prompt(items: &[ImportItem], about: &dyn Fn(&str) -> (String, String, String, String)) -> String {
    let mut out = String::from("Sessions:\n");
    for item in items.iter().take(SESSIONS_CAP) {
        let (herdr_space, tab, folder, asks) = about(&item.terminal);
        out.push_str(&format!(
            "\n- terminal: {}\n  herdr space: {}\n  tab: {}\n  folder: {}\n  current space: {}\n  current title: {}\n{}",
            item.terminal, herdr_space, tab, folder, item.space, item.title, asks
        ));
    }
    out
}

/// The asks of a session for `names_prompt`, from its conversation when that is on this machine.
pub fn asks_of(conversation: Option<&str>) -> String {
    let Some(file) = conversation.and_then(super::hooks::conversation_file) else { return String::new() };
    let (first, last) = first_and_last_asks(&file, ASK_CAP);
    match (first.is_empty(), first == last) {
        (true, _) => String::new(),
        (false, true) => format!("  first ask: {first}\n"),
        (false, false) => format!("  first ask: {first}\n  last ask: {last}\n"),
    }
}

/// The model's names merged over the items: every item comes back, with its own names where the model gave none.
pub fn merge_names(items: &[ImportItem], answer: &serde_json::Value) -> Vec<ImportName> {
    let given: Vec<ImportName> = answer["names"].as_array().map(|a| a.iter().filter_map(|n| serde_json::from_value(n.clone()).ok()).collect()).unwrap_or_default();
    items
        .iter()
        .map(|item| {
            let tidy = given.iter().find(|n| n.terminal == item.terminal);
            let pick = |new: Option<&String>, old: &String| new.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| old.clone());
            ImportName { terminal: item.terminal.clone(), space: pick(tidy.map(|t| &t.space), &item.space), title: pick(tidy.map(|t| &t.title), &item.title) }
        })
        .collect()
}

/// What a brought-in session is told when it is idle: it is a task now, and how to talk to Unpack from where it runs.
pub fn intro(slug: &str) -> String {
    format!("This session is now the Unpack task {slug}. Run: unpack brief {slug} and work by the rules it gives. Add --task {slug} to every unpack command.")
}

/// Brings the chosen terminals in. Each one becomes a task (in its space, made when missing, with the Herdr space's folder and id).
/// A terminal still open becomes the task's live session. With `close_tabs`, an idle one is closed instead and its conversation
/// kept as an earlier session to carry on; a working or stuck one is left open and named in `left_working`.
pub fn bring_in(conn: &Connection, herdr: &dyn Herdr, items: &[ImportItem], close_tabs: bool, find_conversation: &dyn Fn(&str) -> Option<String>) -> Result<ImportDone, String> {
    let spaces = herdr.list().map_err(herdr_trouble)?;
    let found = candidates(conn, &spaces, find_conversation)?;
    let mut done = ImportDone { added: 0, left_working: Vec::new() };
    let account = super::cfg_get(conn, "record.account_default").unwrap_or_default();
    for item in items {
        let Some(c) = found.iter().find(|c| c.terminal == item.terminal) else { continue };
        let title = if item.title.trim().is_empty() { c.tab.clone() } else { item.title.trim().to_string() };
        let space_name = if item.space.trim().is_empty() { c.herdr_space.clone() } else { item.space.trim().to_string() };
        let space_name = if space_name.trim().is_empty() { "General".to_string() } else { space_name };
        let rec = store::create_task(conn, &space_name, &title)?;
        let space = rec.space.clone().ok_or("The task has no space.")?;
        // What the owner already set for a space stays; only what is missing is filled in.
        let folder = Some(c.folder.as_str()).filter(|f| !f.is_empty() && space.folder.is_none());
        let herdr_space = Some(c.herdr_space_id.as_str()).filter(|h| !h.is_empty() && space.herdr_space.is_none());
        if folder.is_some() || herdr_space.is_some() {
            store::set_space(conn, &space.id, folder, None, herdr_space)?;
        }
        store::set_stands(conn, &rec.task.id, &format!("Brought in from Herdr (space \"{}\", tab \"{}\"), where it was already running. Nothing is recorded yet beyond that.", c.herdr_space, c.tab), None)?;
        let conversation = c.conversation.clone().unwrap_or_default();
        let session = store::insert_session(conn, &rec.task.id, &conversation, &account, &c.terminal, &c.terminal, &tab_id(&spaces, &c.terminal))?;
        store::set_brought_in(conn, &session)?;
        done.added += 1;
        let idle = c.status == "idle";
        if close_tabs && idle && !conversation.is_empty() {
            store::end_session(conn, &session, MOVED_IN)?;
            store::set_work_state(conn, &rec.task.id, WorkState::Parked)?;
            let tab = tab_id(&spaces, &c.terminal);
            let alone = spaces.iter().flat_map(|s| &s.tabs).find(|t| t.id == tab).is_some_and(|t| t.terminals.len() == 1);
            if alone {
                let _ = herdr.close_tab(&tab);
            }
            continue;
        }
        store::set_work_state(conn, &rec.task.id, WorkState::Running)?;
        if close_tabs && !idle {
            done.left_working.push(c.tab.clone());
        }
        if idle {
            let _ = herdr.send(&c.terminal, &intro(&rec.slug));
        }
    }
    Ok(done)
}

fn tab_id(spaces: &[HSpace], terminal: &str) -> String {
    spaces.iter().flat_map(|s| &s.tabs).find(|t| t.terminals.iter().any(|x| x.terminal == terminal)).map(|t| t.id.clone()).unwrap_or_default()
}

pub mod cmd {
    use super::*;
    use crate::commands::{lock_db, AppState};
    use crate::record::herdr_tui::pick_herdr;
    use tauri::State;

    fn find_by_folder(folder: &str) -> Option<String> {
        newest_conversation(&super::super::hooks::projects_dirs(), folder)
    }

    #[tauri::command]
    pub async fn herdr_import_list(state: State<'_, AppState>) -> Result<Vec<ImportCandidate>, String> {
        let herdr = pick_herdr(&*lock_db(&state.db)?);
        let spaces = tauri::async_runtime::spawn_blocking(move || herdr.list()).await.map_err(|e| e.to_string())?.map_err(herdr_trouble)?;
        let conn = lock_db(&state.db)?;
        candidates(&conn, &spaces, &find_by_folder)
    }

    #[tauri::command]
    pub async fn herdr_import_names(state: State<'_, AppState>, items: Vec<ImportItem>) -> Result<Vec<ImportName>, String> {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let herdr = pick_herdr(&*lock_db(&state.db)?);
        let spaces = tauri::async_runtime::spawn_blocking(move || herdr.list()).await.map_err(|e| e.to_string())?.map_err(herdr_trouble)?;
        let found = candidates(&*lock_db(&state.db)?, &spaces, &find_by_folder)?;
        let about = |terminal: &str| match found.iter().find(|c| c.terminal == terminal) {
            Some(c) => (c.herdr_space.clone(), c.tab.clone(), c.folder.clone(), asks_of(c.conversation.as_deref())),
            None => Default::default(),
        };
        let prompt = names_prompt(&items, &about);
        let answer = crate::commands::ask_model_json(&state.db, &state.data_dir, NAMES_SYSTEM, &prompt, &names_schema()).await;
        match answer {
            Ok(v) => Ok(merge_names(&items, &v)),
            Err(e) => Err(format!("Could not tidy the names, so yours are kept: {e}")),
        }
    }

    #[tauri::command]
    pub async fn herdr_import(state: State<'_, AppState>, items: Vec<ImportItem>, close_tabs: bool) -> Result<ImportDone, String> {
        let path = state.data_dir.join("tasks.db");
        tauri::async_runtime::spawn_blocking(move || {
            let conn = crate::db::open(&path).map_err(|e| e.to_string())?;
            let herdr = pick_herdr(&conn);
            bring_in(&conn, herdr.as_ref(), &items, close_tabs, &find_by_folder)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
