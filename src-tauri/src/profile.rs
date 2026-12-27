//! The owner's profile: how they work, where sessions run, their folders and their Claude logins. All of it lives in
//! the settings table under `record.*`, so the `unpack` console reads the same values.

use crate::record::brief::OWNER_NOTES_MAX;
use crate::record::{cfg_get, cfg_set, db_err};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub config_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub owner_notes: String,
    pub update_sources: String,
    pub default_folder: String,
    pub home: String,
    pub editor_cmd: String,
    /// "" | "herdr-app" | "herdr"
    pub terminal: String,
    pub subagent_model: String,
    pub onboarded: bool,
    pub accounts: Vec<Account>,
    pub account_default: String,
}

/// The list of login names, in the owner's order (`record.accounts`, one per line).
const ACCOUNTS: &str = "record.accounts";
const CMD: &str = "record.account_cmd.";
const DIR: &str = "record.config_dir.";

fn text(conn: &Connection, key: &str) -> String {
    cfg_get(conn, key).unwrap_or_default()
}

/// The logins: those listed, then any with a command or a folder set by hand, then the default one when it is no other.
fn accounts(conn: &Connection) -> Result<Vec<Account>, String> {
    let mut names: Vec<String> = text(conn, ACCOUNTS).lines().map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect();
    let mut stmt = conn.prepare("SELECT key FROM settings WHERE (key LIKE 'record.account_cmd.%' OR key LIKE 'record.config_dir.%') AND trim(value) != '' ORDER BY key").map_err(db_err)?;
    let keys: Vec<String> = stmt.query_map([], |r| r.get(0)).map_err(db_err)?.collect::<rusqlite::Result<_>>().map_err(db_err)?;
    let set_by_hand = keys.iter().filter_map(|k| k.strip_prefix(CMD).or_else(|| k.strip_prefix(DIR)));
    let default = cfg_get(conn, "record.account_default");
    for name in set_by_hand.map(String::from).chain(default) {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    Ok(names.into_iter().map(|name| Account { command: text(conn, &format!("{CMD}{name}")), config_dir: text(conn, &format!("{DIR}{name}")), name }).collect())
}

/// What the owner set up has its own word: `record.onboarded`, else "set up" as soon as there is any space.
fn onboarded(conn: &Connection) -> bool {
    match cfg_get(conn, "record.onboarded") {
        Some(v) => v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"),
        None => conn.query_row("SELECT EXISTS (SELECT 1 FROM spaces)", [], |r| r.get(0)).unwrap_or(false),
    }
}

pub fn get(conn: &Connection) -> Result<Profile, String> {
    Ok(Profile {
        owner_notes: text(conn, "record.owner_notes"),
        update_sources: text(conn, "record.update_sources"),
        default_folder: text(conn, "record.default_folder"),
        home: text(conn, "record.home"),
        editor_cmd: text(conn, "record.editor_cmd"),
        terminal: text(conn, "record.terminal"),
        subagent_model: text(conn, "record.subagent_model"),
        onboarded: onboarded(conn),
        accounts: accounts(conn)?,
        account_default: text(conn, "record.account_default"),
    })
}

/// A login name: letters, digits, `-` and `_`.
fn good_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Checks the profile and returns it tidied (trimmed), or says in plain words what is wrong.
pub fn check(p: &Profile) -> Result<Profile, String> {
    let mut p = p.clone();
    for field in [&mut p.owner_notes, &mut p.update_sources, &mut p.default_folder, &mut p.home, &mut p.editor_cmd, &mut p.terminal, &mut p.account_default] {
        *field = field.trim().to_string();
    }
    if p.owner_notes.chars().count() > OWNER_NOTES_MAX {
        return Err(format!("The notes about how you work are {} characters; keep them to {OWNER_NOTES_MAX}.", p.owner_notes.chars().count()));
    }
    if !["", "herdr-app", "herdr"].contains(&p.terminal.as_str()) {
        return Err(format!("Sessions run in the Herdr app (herdr-app) or the Herdr terminal version (herdr), not {:?}.", p.terminal));
    }
    for (name, label) in [(&p.default_folder, "projects folder"), (&p.home, "Unpack folder")] {
        if !name.is_empty() && !std::path::Path::new(name).is_absolute() {
            let like = if cfg!(windows) { "C:/projects" } else { "/Users/you/projects" };
            return Err(format!("The {label} needs a full path, like {like}."));
        }
    }
    for a in &mut p.accounts {
        a.name = a.name.trim().to_string();
        a.command = a.command.trim().to_string();
        a.config_dir = a.config_dir.trim().to_string();
    }
    p.accounts.retain(|a| !(a.name.is_empty() && a.command.is_empty() && a.config_dir.is_empty()));
    for (i, a) in p.accounts.iter().enumerate() {
        if !good_name(&a.name) {
            return Err(format!("A login name uses letters, numbers, - and _ only: {:?}.", a.name));
        }
        if p.accounts[..i].iter().any(|b| b.name.eq_ignore_ascii_case(&a.name)) {
            return Err(format!("There are two logins named {:?}.", a.name));
        }
    }
    if !p.account_default.is_empty() {
        match p.accounts.iter().find(|a| a.name.eq_ignore_ascii_case(&p.account_default)) {
            Some(a) => p.account_default = a.name.clone(),
            None => return Err(format!("The default login {:?} is not in the list.", p.account_default)),
        }
    }
    Ok(p)
}

/// Saves the profile. The helper model (`subagent_model`) has no field on the screen, so the stored one is kept.
pub fn save(conn: &Connection, profile: &Profile) -> Result<(), String> {
    let p = check(profile)?;
    let before = accounts(conn)?;
    let tx = conn.unchecked_transaction().map_err(db_err)?;
    for (key, value) in [
        ("record.owner_notes", &p.owner_notes),
        ("record.update_sources", &p.update_sources),
        ("record.default_folder", &p.default_folder),
        ("record.home", &p.home),
        ("record.editor_cmd", &p.editor_cmd),
        ("record.terminal", &p.terminal),
        ("record.account_default", &p.account_default),
    ] {
        cfg_set(&tx, key, value)?;
    }
    cfg_set(&tx, "record.onboarded", if p.onboarded { "1" } else { "0" })?;
    for gone in before.iter().filter(|b| !p.accounts.iter().any(|a| a.name.eq_ignore_ascii_case(&b.name))) {
        for key in [format!("{CMD}{}", gone.name), format!("{DIR}{}", gone.name)] {
            tx.execute("DELETE FROM settings WHERE key = ?1", [key]).map_err(db_err)?;
        }
    }
    for a in &p.accounts {
        cfg_set(&tx, &format!("{CMD}{}", a.name), &a.command)?;
        cfg_set(&tx, &format!("{DIR}{}", a.name), &a.config_dir)?;
    }
    cfg_set(&tx, ACCOUNTS, &p.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join("\n"))?;
    tx.commit().map_err(db_err)?;
    crate::record::herdr_tui::forget_choice();
    Ok(())
}

/// Adds one line to the owner's notes (`unpack profile add`). Refused when the notes would grow past the limit.
pub fn add_note(conn: &Connection, fact: &str) -> Result<String, String> {
    let fact = fact.split_whitespace().collect::<Vec<_>>().join(" ");
    if fact.is_empty() {
        return Err("Give the fact to keep, in quotes: unpack profile add \"<one lasting fact>\"".to_string());
    }
    let notes = text(conn, "record.owner_notes");
    let next = if notes.trim().is_empty() { fact } else { format!("{}\n{fact}", notes.trim_end()) };
    if next.chars().count() > OWNER_NOTES_MAX {
        return Err(format!("The notes would pass {OWNER_NOTES_MAX} characters. Ask the owner to shorten them in Settings, How I work."));
    }
    cfg_set(conn, "record.owner_notes", &next)?;
    Ok(next)
}

pub mod cmd {
    use super::*;
    use crate::commands::{lock_db, AppState};
    use crate::record::herdr::HerdrApp;
    use crate::record::herdr_tui::{terminal_check as check_tools, HerdrTui, TerminalCheck};
    use std::time::Duration;
    use tauri::State;

    #[tauri::command]
    pub fn profile_get(state: State<'_, AppState>) -> Result<Profile, String> {
        get(&*lock_db(&state.db)?)
    }

    #[tauri::command]
    pub fn profile_save(state: State<'_, AppState>, profile: Profile) -> Result<(), String> {
        save(&*lock_db(&state.db)?, &profile)
    }

    /// Looks at both Herdr programs and Claude Code, each for at most two seconds and all at once, off the async threads.
    #[tauri::command]
    pub async fn terminal_check(state: State<'_, AppState>) -> Result<TerminalCheck, String> {
        let (setting, app, tui, claude) = {
            let conn = lock_db(&state.db)?;
            let claude_path = crate::settings::load(&conn).claude_code_path;
            (
                cfg_get(&conn, "record.terminal"),
                HerdrApp::found(cfg_get(&conn, "record.herdr_app_path"), cfg_get(&conn, "record.hc_path")),
                HerdrTui::found(cfg_get(&conn, "record.herdr_path")),
                crate::ai::claude_code::locate(&claude_path),
            )
        };
        tauri::async_runtime::spawn_blocking(move || check_tools(setting.as_deref(), app, tui, claude, Duration::from_secs(2))).await.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    fn account(name: &str, command: &str, config_dir: &str) -> Account {
        Account { name: name.into(), command: command.into(), config_dir: config_dir.into() }
    }

    #[test]
    fn a_new_install_has_an_empty_profile_and_is_not_set_up() {
        let conn = open_memory().unwrap();
        let p = get(&conn).unwrap();
        assert_eq!((p.owner_notes.as_str(), p.terminal.as_str(), p.account_default.as_str(), p.onboarded, p.accounts.len()), ("", "", "", false, 0));
        crate::record::store::ensure_space(&conn, "Atlas").unwrap();
        assert!(get(&conn).unwrap().onboarded, "any space means it is in use");
        cfg_set(&conn, "record.onboarded", "0").unwrap();
        assert!(!get(&conn).unwrap().onboarded, "show the welcome again");
    }

    #[test]
    fn logins_set_by_hand_and_the_default_are_listed() {
        let conn = open_memory().unwrap();
        cfg_set(&conn, "record.account_cmd.one", "claude-one").unwrap();
        cfg_set(&conn, "record.config_dir.two", "C:/accounts/two").unwrap();
        cfg_set(&conn, "record.account_default", "three").unwrap();
        assert_eq!(get(&conn).unwrap().accounts, [account("one", "claude-one", ""), account("two", "", "C:/accounts/two"), account("three", "", "")]);
    }

    #[test]
    fn saving_keeps_the_helper_model_and_removes_dropped_logins() {
        let conn = open_memory().unwrap();
        cfg_set(&conn, "record.subagent_model", "sonnet").unwrap();
        cfg_set(&conn, "record.account_cmd.old", "claude-old").unwrap();
        let mut p = get(&conn).unwrap();
        p.owner_notes = "  Sam works in C:/projects/atlas.  ".into();
        p.terminal = "herdr".into();
        p.subagent_model = "something else".into();
        p.accounts = vec![account(" one ", "claude-one", ""), account("two", "", "C:/accounts/two"), account("", "", "")];
        p.account_default = "ONE".into();
        p.onboarded = true;
        save(&conn, &p).unwrap();
        let back = get(&conn).unwrap();
        assert_eq!(back.subagent_model, "sonnet");
        assert_eq!(back.owner_notes, "Sam works in C:/projects/atlas.");
        assert_eq!((back.terminal.as_str(), back.account_default.as_str(), back.onboarded), ("herdr", "one", true));
        assert_eq!(back.accounts, [account("one", "claude-one", ""), account("two", "", "C:/accounts/two")]);
        assert_eq!(cfg_get(&conn, "record.account_cmd.old"), None);
        assert_eq!(crate::record::session::login(&conn, "two"), ("claude".to_string(), Some("C:/accounts/two".to_string())));
    }

    #[test]
    fn a_profile_that_does_not_fit_is_refused_in_plain_words() {
        let conn = open_memory().unwrap();
        let base = get(&conn).unwrap();
        let with = |f: &dyn Fn(&mut Profile)| {
            let mut p = base.clone();
            f(&mut p);
            save(&conn, &p).unwrap_err()
        };
        assert!(with(&|p| p.owner_notes = "x".repeat(OWNER_NOTES_MAX + 1)).contains("3000"));
        assert!(with(&|p| p.terminal = "tmux".into()).contains("herdr-app"));
        assert!(with(&|p| p.accounts = vec![account("my login", "", "")]).contains("letters, numbers"));
        assert!(with(&|p| p.accounts = vec![account("one", "", ""), account("ONE", "", "")]).contains("two logins"));
        assert!(with(&|p| p.account_default = "two".into()).contains("not in the list"));
        assert!(with(&|p| p.default_folder = "projects".into()).contains("full path"));
    }

    #[test]
    fn a_fact_is_added_as_a_line_up_to_the_limit() {
        let conn = open_memory().unwrap();
        assert_eq!(add_note(&conn, "  Uses   Beacon for builds ").unwrap(), "Uses Beacon for builds");
        assert_eq!(add_note(&conn, "Projects live in C:/projects").unwrap(), "Uses Beacon for builds\nProjects live in C:/projects");
        assert!(add_note(&conn, "").is_err());
        cfg_set(&conn, "record.owner_notes", &"x".repeat(OWNER_NOTES_MAX - 3)).unwrap();
        assert!(add_note(&conn, "too long").unwrap_err().contains("Settings"));
    }
}
