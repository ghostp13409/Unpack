//! Where Unpack keeps things on a machine. Nothing here assumes how a person lays out their own folders.
//!
//! - The data folder (the database): `UNPACK_DATA_DIR`, else the folder named in the pointer file
//!   `<local app data>/Unpack/data-dir.txt`, else `<roaming app data>/Unpack`. The window, the console command and the
//!   MCP servers all ask `data_dir()`, so they can never disagree. A database is never moved or copied.
//! - Unpack's own folder (`unpack_home`): the setting `record.home`, else `<user home>/Unpack`. Sessions with no
//!   folder of their own work under `work/`, front desks in `desk/`, git working copies under `trees/`.

use crate::record::{cfg_get, cfg_set, make_slug};
use rusqlite::Connection;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The data folder's name under the roaming app data folder, and the install folder's under the local one.
pub const APP_FOLDER: &str = "Unpack";
/// The file in `<local app data>/Unpack` that names the data folder of an install that keeps its data elsewhere.
pub const POINTER_FILE: &str = "data-dir.txt";
/// The data folder of installs from before the app had its current identifier. Only `resolve_data_dir` looks for it,
/// and only to keep such an install on its own data when nothing else says where that is.
const LEGACY_FOLDER: &str = "com.parth.unpack";

/// Where the data folder is, and whether the pointer file should now be written to remember it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    pub dir: PathBuf,
    /// `Some(pointer file)` when an older data folder was found and nothing pointed at it yet.
    pub write_pointer: Option<PathBuf>,
}

/// The data folder, from the environment and the two app data folders (passed in, so tests never touch the real ones).
/// `local` holds the pointer file; `roaming` holds the default data folder.
pub fn resolve_data_dir(env: Option<OsString>, local: Option<PathBuf>, roaming: Option<PathBuf>) -> DataDir {
    if let Some(dir) = env.filter(|v| !v.is_empty()) {
        return DataDir { dir: PathBuf::from(dir), write_pointer: None };
    }
    let pointer = local.map(|l| l.join(APP_FOLDER).join(POINTER_FILE));
    if let Some(named) = pointer.as_deref().and_then(read_pointer) {
        return DataDir { dir: named, write_pointer: None };
    }
    let roaming = roaming.unwrap_or_else(|| PathBuf::from("."));
    let own = roaming.join(APP_FOLDER);
    // Second safety after the install script: an older install whose data was never pointed at keeps using it.
    let older = roaming.join(LEGACY_FOLDER);
    if !own.join("tasks.db").is_file() && older.join("tasks.db").is_file() && !same_folder(&own, &older) {
        return DataDir { dir: older, write_pointer: pointer };
    }
    DataDir { dir: own, write_pointer: None }
}

/// The first line of the pointer file, when it names a folder that exists.
fn read_pointer(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let first = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    let dir = PathBuf::from(first);
    (!first.is_empty() && dir.is_dir()).then_some(dir)
}

/// Two names for one folder (Windows ignores case).
fn same_folder(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// Writes the pointer file so later starts find the data folder without looking again. Failing to write it is harmless.
fn remember(resolved: &DataDir) {
    if let Some(pointer) = &resolved.write_pointer {
        if let Some(parent) = pointer.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(pointer, resolved.dir.to_string_lossy().as_bytes());
    }
}

/// `<local app data>` and `<roaming app data>` of this machine.
fn app_data_folders() -> (Option<PathBuf>, Option<PathBuf>) {
    #[cfg(windows)]
    {
        (std::env::var_os("LOCALAPPDATA").map(PathBuf::from), std::env::var_os("APPDATA").map(PathBuf::from))
    }
    #[cfg(not(windows))]
    {
        let support = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Application Support"));
        (support.clone(), support)
    }
}

/// The data folder of this machine. The window, the console command and the MCP servers all use this one function.
pub fn data_dir() -> PathBuf {
    let (local, roaming) = app_data_folders();
    let resolved = resolve_data_dir(std::env::var_os("UNPACK_DATA_DIR"), local, roaming);
    remember(&resolved);
    resolved.dir
}

/// Where the installed `unpack` command lives: `%LOCALAPPDATA%\Unpack\bin` on Windows, `~/.local/bin` elsewhere.
pub fn command_dir() -> Option<PathBuf> {
    let base = std::env::var(if cfg!(windows) { "LOCALAPPDATA" } else { "HOME" }).ok().filter(|v| !v.trim().is_empty())?;
    Some(command_dir_in(Path::new(&base), cfg!(windows)))
}

/// `base` is the local app data folder on Windows, the home folder elsewhere.
pub fn command_dir_in(base: &Path, windows: bool) -> PathBuf {
    if windows { base.join(APP_FOLDER).join("bin") } else { base.join(".local").join("bin") }
}

/// The folders where tools such as `claude` and `node` usually are on a Mac.
pub fn mac_tool_folders(home: Option<&Path>) -> Vec<PathBuf> {
    let in_home = |parts: &[&str]| home.map(|h| parts.iter().fold(h.to_path_buf(), |d, p| d.join(p)));
    [in_home(&[".local", "bin"]), in_home(&[".claude", "local"]), Some(PathBuf::from("/opt/homebrew/bin")), Some(PathBuf::from("/usr/local/bin")), in_home(&[".npm-global", "bin"])]
        .into_iter()
        .flatten()
        .collect()
}

/// An app opened from Finder gets a bare PATH; this is that PATH with the usual tool folders added at its end.
pub fn with_tool_folders(path: Option<&std::ffi::OsStr>, home: Option<&Path>) -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = path.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    for dir in mac_tool_folders(home) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).ok()
}

/// The person's home folder. Tests get a folder under the temp folder, so they never write into a real profile.
fn user_home() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join("unpack-test-home"));
    }
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Unpack's own folder: `record.home`, else `<user home>/Unpack`. Not created here.
pub fn unpack_home_from(setting: Option<String>, home: Option<PathBuf>) -> PathBuf {
    match setting.filter(|s| !s.trim().is_empty()) {
        Some(s) => PathBuf::from(s.trim()),
        None => home.unwrap_or_else(std::env::temp_dir).join(APP_FOLDER),
    }
}

pub fn unpack_home(conn: &Connection) -> PathBuf {
    unpack_home_from(cfg_get(conn, "record.home"), user_home())
}

/// A folder under Unpack's own folder, made when it is not there yet.
fn own_folder(conn: &Connection, parts: &[&str]) -> Result<PathBuf, String> {
    let dir = parts.iter().fold(unpack_home(conn), |d, p| d.join(p));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make the folder {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Where a session with no folder of its own works: `<unpack_home>/work/<space slug>`.
pub fn work_folder(conn: &Connection, space: &str) -> Result<PathBuf, String> {
    own_folder(conn, &["work", &make_slug(space)])
}

/// Where a front desk runs: `record.default_folder` when set, else `<unpack_home>/desk`.
pub fn desk_folder(conn: &Connection) -> Result<PathBuf, String> {
    match cfg_get(conn, "record.default_folder") {
        Some(folder) => Ok(PathBuf::from(folder)),
        None => own_folder(conn, &["desk"]),
    }
}

/// Where git working copies of `repo` go: `record.trees_root` when set; for an install that had data before this
/// became a choice (`record.trees_beside_repo`), `_trees` beside the repository as before; else `<unpack_home>/trees`.
pub fn trees_root(conn: &Connection, repo: &Path) -> PathBuf {
    if let Some(root) = cfg_get(conn, "record.trees_root") {
        return PathBuf::from(root);
    }
    if cfg_get(conn, "record.trees_beside_repo").is_some() {
        return repo.parent().unwrap_or(repo).join("_trees");
    }
    unpack_home(conn).join("trees")
}

/// Settings an install that already had data keeps from before they became optional, written once, the first time this
/// version opens the database: the helpers' model (`sonnet`), the login (`a`) sessions used, working copies beside the
/// repository, and the Herdr desktop app. A new install gets none of them.
pub fn keep_earlier_defaults(conn: &Connection) -> Result<(), String> {
    const DONE: &str = "record.defaults_kept";
    if cfg_get(conn, DONE).is_some() {
        return Ok(());
    }
    let has_tasks: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM tasks)", [], |r| r.get(0)).map_err(crate::record::db_err)?;
    if has_tasks {
        if cfg_get(conn, "record.subagent_model").is_none() {
            cfg_set(conn, "record.subagent_model", "sonnet")?;
        }
        if cfg_get(conn, "record.account_default").is_none() {
            cfg_set(conn, "record.account_default", "a")?;
        }
        cfg_set(conn, "record.trees_beside_repo", "1")?;
        // Its sessions run in the Herdr desktop app; finding out afresh could pick the terminal version and lose sight of them.
        if cfg_get(conn, "record.terminal").is_none() {
            cfg_set(conn, "record.terminal", "herdr-app")?;
        }
    }
    cfg_set(conn, DONE, "1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    /// A throwaway machine: `local` and `roaming` app data folders under the temp folder.
    fn machine() -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("unpack-folders-{}", crate::models::new_id()));
        let (local, roaming) = (root.join("Local"), root.join("Roaming"));
        std::fs::create_dir_all(&local).unwrap();
        std::fs::create_dir_all(&roaming).unwrap();
        (root, local, roaming)
    }

    fn db_in(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tasks.db"), b"").unwrap();
    }

    #[test]
    fn the_environment_wins() {
        let (root, local, roaming) = machine();
        db_in(&roaming.join(LEGACY_FOLDER));
        let d = resolve_data_dir(Some("C:/projects/trial".into()), Some(local), Some(roaming));
        assert_eq!(d, DataDir { dir: PathBuf::from("C:/projects/trial"), write_pointer: None });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_machine_uses_the_roaming_unpack_folder() {
        let (root, local, roaming) = machine();
        let d = resolve_data_dir(Some("".into()), Some(local), Some(roaming.clone()));
        assert_eq!(d, DataDir { dir: roaming.join("Unpack"), write_pointer: None });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_pointer_file_names_the_folder_when_it_exists() {
        let (root, local, roaming) = machine();
        let elsewhere = root.join("Data elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(local.join("Unpack")).unwrap();
        std::fs::write(local.join("Unpack").join(POINTER_FILE), format!("\u{feff}  {}  \r\nignored line\r\n", elsewhere.display())).unwrap();
        assert_eq!(resolve_data_dir(None, Some(local.clone()), Some(roaming.clone())).dir, elsewhere);
        // A pointer at a folder that is not there is ignored.
        std::fs::write(local.join("Unpack").join(POINTER_FILE), root.join("gone").display().to_string()).unwrap();
        assert_eq!(resolve_data_dir(None, Some(local), Some(roaming.clone())).dir, roaming.join("Unpack"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_older_install_keeps_its_data_and_the_pointer_is_written_once() {
        let (root, local, roaming) = machine();
        let older = roaming.join(LEGACY_FOLDER);
        db_in(&older);
        let d = resolve_data_dir(None, Some(local.clone()), Some(roaming.clone()));
        assert_eq!(d, DataDir { dir: older.clone(), write_pointer: Some(local.join("Unpack").join(POINTER_FILE)) });
        remember(&d);
        assert_eq!(std::fs::read_to_string(local.join("Unpack").join(POINTER_FILE)).unwrap(), older.display().to_string());
        assert_eq!(resolve_data_dir(None, Some(local), Some(roaming)), DataDir { dir: older.clone(), write_pointer: None }, "the pointer now says it");
        assert!(older.join("tasks.db").is_file(), "never moved or copied");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_database_in_the_new_folder_wins_over_an_older_one() {
        let (root, local, roaming) = machine();
        db_in(&roaming.join(LEGACY_FOLDER));
        db_in(&roaming.join("Unpack"));
        assert_eq!(resolve_data_dir(None, Some(local), Some(roaming.clone())), DataDir { dir: roaming.join("Unpack"), write_pointer: None });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn unpack_home_is_the_setting_else_a_folder_in_the_home_folder() {
        assert_eq!(unpack_home_from(Some("C:/projects/own".into()), Some(PathBuf::from("C:/Users/sam"))), PathBuf::from("C:/projects/own"));
        assert_eq!(unpack_home_from(Some("  ".into()), Some(PathBuf::from("C:/Users/sam"))), PathBuf::from("C:/Users/sam").join("Unpack"));
        let conn = open_memory().unwrap();
        let home = std::env::temp_dir().join(format!("unpack-home-{}", crate::models::new_id()));
        cfg_set(&conn, "record.home", &home.to_string_lossy()).unwrap();
        assert_eq!(work_folder(&conn, "Atlas Loader").unwrap(), home.join("work").join("atlas-loader"));
        assert!(home.join("work").join("atlas-loader").is_dir(), "made when needed");
        assert_eq!(desk_folder(&conn).unwrap(), home.join("desk"));
        let repo = Path::new("C:/projects/atlas");
        assert_eq!(trees_root(&conn, repo), home.join("trees"));
        cfg_set(&conn, "record.trees_beside_repo", "1").unwrap();
        assert_eq!(trees_root(&conn, repo), PathBuf::from("C:/projects/_trees"), "an earlier install keeps them beside the repository");
        cfg_set(&conn, "record.default_folder", "C:/projects").unwrap();
        cfg_set(&conn, "record.trees_root", "C:/work/trees").unwrap();
        assert_eq!((desk_folder(&conn).unwrap(), trees_root(&conn, repo)), (PathBuf::from("C:/projects"), PathBuf::from("C:/work/trees")), "a setting wins");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn earlier_defaults_are_kept_only_for_an_install_with_data() {
        let fresh = open_memory().unwrap();
        keep_earlier_defaults(&fresh).unwrap();
        assert_eq!((cfg_get(&fresh, "record.subagent_model"), cfg_get(&fresh, "record.account_default")), (None, None), "a new install has no override and no login");
        crate::record::store::create_task(&fresh, "Atlas", "Fix the importer").unwrap();
        keep_earlier_defaults(&fresh).unwrap();
        assert_eq!(cfg_get(&fresh, "record.subagent_model"), None, "decided once, at the first open");

        let used = open_memory().unwrap();
        used.execute("DELETE FROM settings WHERE key = 'record.defaults_kept'", []).unwrap();
        crate::record::store::create_task(&used, "Atlas", "Fix the importer").unwrap();
        cfg_set(&used, "record.account_default", "two").unwrap();
        keep_earlier_defaults(&used).unwrap();
        assert_eq!((cfg_get(&used, "record.subagent_model").as_deref(), cfg_get(&used, "record.account_default").as_deref()), (Some("sonnet"), Some("two")), "a login already set stays");
        assert!(cfg_get(&used, "record.trees_beside_repo").is_some() && cfg_get(&fresh, "record.trees_beside_repo").is_none());
        assert_eq!((cfg_get(&used, "record.terminal").as_deref(), cfg_get(&fresh, "record.terminal")), (Some("herdr-app"), None), "an earlier install stays on the desktop app");
    }

    #[test]
    fn a_bare_path_gets_the_tool_folders_once_and_the_command_has_its_own() {
        let home = std::path::Path::new("/Users/sam");
        let path = std::env::join_paths(["/usr/bin", "/usr/local/bin"]).unwrap();
        let got = super::with_tool_folders(Some(&path), Some(home)).unwrap();
        let dirs: Vec<_> = std::env::split_paths(&got).collect();
        assert_eq!(dirs[..2], [std::path::PathBuf::from("/usr/bin"), "/usr/local/bin".into()], "what was there stays first");
        assert_eq!(dirs.iter().filter(|d| **d == std::path::Path::new("/usr/local/bin")).count(), 1);
        for want in [home.join(".local").join("bin"), home.join(".claude").join("local"), "/opt/homebrew/bin".into(), home.join(".npm-global").join("bin")] {
            assert!(dirs.contains(&want), "{want:?} in {dirs:?}");
        }
        assert_eq!(super::command_dir_in(home, false), home.join(".local").join("bin"));
        assert_eq!(super::command_dir_in(std::path::Path::new("C:/local"), true), std::path::Path::new("C:/local").join("Unpack").join("bin"));
    }
}
