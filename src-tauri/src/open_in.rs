//! "Open in...": a file or folder in the editor, File Explorer, a terminal, Herdr or its default program.
//!
//! What to run is worked out first by pure functions (`plan`); only `run` and the command start anything.
//! The path is always handed over as an argument of its own, never put into a command line.

use crate::record::herdr::Herdr;
use crate::record::shell::Shell;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Default,
    Editor,
    Explorer,
    Terminal,
    Herdr,
}

impl How {
    pub fn parse(how: &str) -> Result<How, String> {
        match how.trim() {
            "default" => Ok(How::Default),
            "editor" => Ok(How::Editor),
            "explorer" => Ok(How::Explorer),
            "terminal" => Ok(How::Terminal),
            "herdr" => Ok(How::Herdr),
            other => Err(format!("Do not know how to open in {other:?}.")),
        }
    }
}

/// One program to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    /// A window of its own (a console program the owner is going to type in), else no window at all.
    pub window: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The system's default program for it.
    Open(PathBuf),
    /// File Explorer with the file selected.
    Reveal(PathBuf),
    /// Start the first of these that starts; `fail` is the message when none does.
    Run { cmds: Vec<Cmd>, fail: String },
    /// A new Herdr tab in this folder.
    Herdr(PathBuf),
}

/// The full path of something that exists, and whether it is a folder.
pub fn check(path: &str) -> Result<(PathBuf, bool), String> {
    let path = path.trim();
    if crate::record_view::is_network_path(path) {
        return Err("Files on a network share are not opened here.".to_string());
    }
    if path.is_empty() || !Path::new(path).is_absolute() {
        return Err("Give the full path.".to_string());
    }
    if !crate::record_view::file_exists(path) {
        return Err(format!("Could not find \"{path}\"."));
    }
    Ok((PathBuf::from(path), Path::new(path).is_dir()))
}

/// The first of `names` that is a file in a folder of `path_var`.
pub fn find_on_path(names: &[&str], path_var: Option<&OsStr>) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = path_var.map(|v| std::env::split_paths(v).collect()).unwrap_or_default();
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir()))
}

/// The program for the setting `record.editor_cmd`: a full path as it is, a bare name looked for on the PATH.
pub fn editor_program(setting: &str, path_var: Option<&OsStr>) -> PathBuf {
    editor_on(setting, path_var, cfg!(windows))
}

fn editor_on(setting: &str, path_var: Option<&OsStr>, windows: bool) -> PathBuf {
    let name = setting.trim().trim_matches('"');
    if name.contains(['/', '\\']) {
        return PathBuf::from(name);
    }
    let with_ending: Vec<String> = if !windows || Path::new(name).extension().is_some() { vec![name.to_string()] } else { ["exe", "cmd", "bat"].iter().map(|e| format!("{name}.{e}")).collect() };
    let names: Vec<&str> = with_ending.iter().map(String::as_str).collect();
    find_on_path(&names, path_var).unwrap_or_else(|| PathBuf::from(name))
}

fn folder_of(path: &Path, is_dir: bool) -> PathBuf {
    if is_dir { path.to_path_buf() } else { path.parent().map(Path::to_path_buf).unwrap_or_else(|| path.to_path_buf()) }
}

/// What to do for `how`. `editor` is the setting `record.editor_cmd`; `path_var` is the PATH to look in.
pub fn plan(how: How, path: &Path, is_dir: bool, editor: Option<&str>, path_var: Option<&OsStr>) -> Plan {
    if cfg!(target_os = "macos") {
        let apps: Vec<PathBuf> = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications")).into_iter().chain([PathBuf::from("/Applications")]).collect();
        return mac_plan(how, path, is_dir, editor, path_var, &apps);
    }
    windows_plan(how, path, is_dir, editor, path_var)
}

const VS_CODE: &str = "Visual Studio Code";

/// `plan` on a Mac. `apps` are the Applications folders. A file or folder is shown in Finder the same way as in Explorer.
pub fn mac_plan(how: How, path: &Path, is_dir: bool, editor: Option<&str>, path_var: Option<&OsStr>, apps: &[PathBuf]) -> Plan {
    let run = |program: PathBuf, args: Vec<OsString>, fail: String| Plan::Run { cmds: vec![Cmd { program, args, cwd: None, window: false }], fail };
    let with_app = |app: &str, target: &Path| vec![OsString::from("-a"), OsString::from(app), target.as_os_str().to_owned()];
    let no_code = "Could not start Visual Studio Code. Set another editor: unpack config set record.editor_cmd \"<program>\"";
    match how {
        How::Editor => match editor.map(str::trim).filter(|e| !e.is_empty()) {
            Some(setting) => {
                let fail = format!("Could not start the editor \"{setting}\". Set the program to use: unpack config set record.editor_cmd \"<program>\"");
                let name = setting.trim_matches('"');
                // An app is a folder: it is opened through `open`, not started as a program.
                if name.ends_with(".app") {
                    run(PathBuf::from("open"), with_app(name, path), fail)
                } else {
                    run(editor_on(setting, path_var, false), vec![path.as_os_str().to_owned()], fail)
                }
            }
            None => match find_on_path(&["code"], path_var) {
                Some(code) => run(code, vec![path.as_os_str().to_owned()], no_code.to_string()),
                None if apps.iter().any(|a| a.join(format!("{VS_CODE}.app")).is_dir()) => run(PathBuf::from("open"), with_app(VS_CODE, path), no_code.to_string()),
                None => Plan::Open(path.to_path_buf()),
            },
        },
        How::Terminal => run(PathBuf::from("open"), with_app("Terminal", &folder_of(path, is_dir)), "Could not start a terminal.".to_string()),
        _ => windows_plan(how, path, is_dir, editor, path_var),
    }
}

fn windows_plan(how: How, path: &Path, is_dir: bool, editor: Option<&str>, path_var: Option<&OsStr>) -> Plan {
    match how {
        How::Default => Plan::Open(path.to_path_buf()),
        How::Editor => match editor.map(str::trim).filter(|e| !e.is_empty()) {
            Some(setting) => Plan::Run {
                cmds: vec![Cmd { program: editor_on(setting, path_var, true), args: vec![path.as_os_str().to_owned()], cwd: None, window: false }],
                fail: format!("Could not start the editor \"{setting}\". Set the program to use: unpack config set record.editor_cmd \"<program>\""),
            },
            None => match find_on_path(&["code.exe", "code.cmd", "code.bat"], path_var) {
                Some(code) => Plan::Run {
                    cmds: vec![Cmd { program: code, args: vec![path.as_os_str().to_owned()], cwd: None, window: false }],
                    fail: "Could not start Visual Studio Code. Set another editor: unpack config set record.editor_cmd \"<program>\"".to_string(),
                },
                // No editor found: the system's program for it (for a folder, File Explorer).
                None => Plan::Open(path.to_path_buf()),
            },
        },
        How::Explorer if is_dir => Plan::Open(path.to_path_buf()),
        How::Explorer => Plan::Reveal(path.to_path_buf()),
        How::Terminal => {
            let folder = folder_of(path, is_dir);
            Plan::Run {
                cmds: vec![
                    Cmd { program: PathBuf::from("wt.exe"), args: vec![OsString::from("-d"), folder.as_os_str().to_owned()], cwd: None, window: false },
                    Cmd { program: PathBuf::from("powershell.exe"), args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")], cwd: Some(folder), window: true },
                ],
                fail: "Could not start a terminal.".to_string(),
            }
        }
        How::Herdr => Plan::Herdr(folder_of(path, is_dir)),
    }
}

/// The name of the Herdr space that holds tabs opened from the file panel.
pub const FILES_SPACE: &str = "Files";

/// Opens a plain shell tab in `folder` (no Claude), in the space "Files", made when it is not there.
pub fn open_in_herdr(herdr: &dyn Herdr, folder: &Path) -> Result<(), String> {
    let spaces = herdr.list()?;
    let name = folder.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| FILES_SPACE.to_string());
    let dir = folder.to_string_lossy().to_string();
    let argv = Shell::here().plain();
    let started = match spaces.iter().find(|s| s.name.eq_ignore_ascii_case(FILES_SPACE)) {
        Some(space) => herdr.new_tab(&space.id, &name, &dir, &argv)?,
        None => herdr.new_space(FILES_SPACE, &dir, &name, &argv)?,
    };
    // The owner asked for it, so show it; a tab that cannot be shown is still open.
    let _ = herdr.focus(&started.terminal);
    Ok(())
}

#[cfg(windows)]
fn spawn(cmd: &Cmd) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut c = std::process::Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(if cmd.window { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW });
    if let Some(cwd) = &cmd.cwd {
        c.current_dir(cwd);
    }
    c.spawn().map(|_| ())
}

/// Starts the first program that starts.
pub fn run(cmds: &[Cmd], fail: &str) -> Result<(), String> {
    let mut last = String::new();
    for cmd in cmds {
        match spawn(cmd) {
            Ok(()) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("{fail} ({last})"))
}

#[cfg(not(windows))]
fn spawn(cmd: &Cmd) -> std::io::Result<()> {
    use std::process::Stdio;
    let mut c = std::process::Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(cwd) = &cmd.cwd {
        c.current_dir(cwd);
    }
    let mut child = c.spawn()?;
    // Waited for on the side, so it does not stay behind as a dead entry in the process list.
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub mod cmd {
    use super::*;
    use crate::commands::{external_target, lock_db, AppState};
    use crate::record::cfg_get;
    use tauri::{AppHandle, State};
    use tauri_plugin_opener::OpenerExt;

    #[tauri::command]
    pub async fn open_in(app: AppHandle, state: State<'_, AppState>, path: String, how: String) -> Result<(), String> {
        let how = How::parse(&how)?;
        let (target, is_dir) = check(&path)?;
        let editor = if how == How::Editor { cfg_get(&*lock_db(&state.db)?, "record.editor_cmd") } else { None };
        match plan(how, &target, is_dir, editor.as_deref(), std::env::var_os("PATH").as_deref()) {
            Plan::Open(p) => {
                // A program or script is shown in its folder, never started.
                let shown = external_target(&p.to_string_lossy())?;
                app.opener().open_path(shown, None::<&str>).map_err(|e| e.to_string())
            }
            Plan::Reveal(p) => app.opener().reveal_item_in_dir(p).map_err(|e| e.to_string()),
            Plan::Run { cmds, fail } => tauri::async_runtime::spawn_blocking(move || run(&cmds, &fail)).await.map_err(|e| e.to_string())?,
            Plan::Herdr(folder) => {
                let herdr = crate::record::herdr_tui::pick_herdr(&*lock_db(&state.db)?);
                tauri::async_runtime::spawn_blocking(move || open_in_herdr(herdr.as_ref(), &folder)).await.map_err(|e| e.to_string())?
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::herdr::fake::FakeHerdr;
    use crate::record::herdr::{HSpace, HTab};

    fn os(s: &str) -> OsString {
        OsString::from(s)
    }

    #[test]
    fn the_ways_to_open_are_named() {
        assert_eq!(How::parse("default"), Ok(How::Default));
        assert_eq!(How::parse(" editor "), Ok(How::Editor));
        assert_eq!(How::parse("explorer"), Ok(How::Explorer));
        assert_eq!(How::parse("terminal"), Ok(How::Terminal));
        assert_eq!(How::parse("herdr"), Ok(How::Herdr));
        assert!(How::parse("cmd /c calc").is_err());
    }

    #[test]
    fn the_path_must_be_full_and_there() {
        let dir = std::env::temp_dir();
        assert_eq!(check(&dir.to_string_lossy()), Ok((dir.clone(), true)));
        let file = dir.join(format!("unpack-open-{}.txt", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        assert_eq!(check(&format!(" {} ", file.display())), Ok((file.clone(), false)));
        let _ = std::fs::remove_file(&file);
        assert_eq!(check("notes.md"), Err("Give the full path.".to_string()));
        assert_eq!(check(""), Err("Give the full path.".to_string()));
        let gone = if cfg!(windows) { "C:/projects/no-such-file-here.md" } else { "/projects/no-such-file-here.md" };
        assert_eq!(check(gone), Err(format!("Could not find \"{gone}\".")));
        assert!(check("\\\\host\\share\\a.md").unwrap_err().contains("network"));
        assert!(check("//host/share/a.md").unwrap_err().contains("network"));
    }

    #[test]
    fn the_editor_comes_from_the_setting_or_code_or_the_default_program() {
        let bin = std::env::temp_dir().join(format!("unpack-open-bin-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        let path_var = std::env::join_paths([bin.clone()]).unwrap();
        let file = Path::new("C:/projects/atlas/src/main.rs");
        // Nothing installed: the system's program.
        assert_eq!(windows_plan(How::Editor, file, false, None, Some(&path_var)), Plan::Open(file.to_path_buf()));
        // `code` on the PATH, found as a .cmd.
        std::fs::write(bin.join("code.cmd"), "").unwrap();
        let Plan::Run { cmds, fail } = windows_plan(How::Editor, file, false, None, Some(&path_var)) else { panic!("expected a program") };
        assert_eq!(cmds, vec![Cmd { program: bin.join("code.cmd"), args: vec![os("C:/projects/atlas/src/main.rs")], cwd: None, window: false }]);
        assert!(fail.contains("record.editor_cmd"));
        // A folder goes to the editor as it is.
        let Plan::Run { cmds, .. } = windows_plan(How::Editor, Path::new("C:/projects/atlas"), true, Some(""), Some(&path_var)) else { panic!("expected a program") };
        assert_eq!(cmds[0].args, vec![os("C:/projects/atlas")]);
        // The setting wins: a bare name is looked for on the PATH, a full path is used as written, quotes are dropped.
        std::fs::write(bin.join("notepad2.exe"), "").unwrap();
        let Plan::Run { cmds, fail } = windows_plan(How::Editor, file, false, Some("notepad2"), Some(&path_var)) else { panic!("expected a program") };
        assert_eq!((cmds[0].program.clone(), fail.contains("\"notepad2\"")), (bin.join("notepad2.exe"), true));
        let Plan::Run { cmds, .. } = windows_plan(How::Editor, file, false, Some("\"C:/tools/Edit Pro/edit.exe\""), Some(&path_var)) else { panic!("expected a program") };
        assert_eq!(cmds[0].program, PathBuf::from("C:/tools/Edit Pro/edit.exe"));
        let Plan::Run { cmds, .. } = windows_plan(How::Editor, file, false, Some("missing-editor"), Some(&path_var)) else { panic!("expected a program") };
        assert_eq!(cmds[0].program, PathBuf::from("missing-editor"), "left to fail with the message that says how to set it");
        let _ = std::fs::remove_dir_all(bin);
    }

    #[test]
    fn a_path_with_spaces_and_odd_characters_stays_one_argument() {
        let tricky = Path::new("C:/projects/Atlas & Beacon/a \"b\" $(x).md");
        let Plan::Run { cmds, .. } = windows_plan(How::Editor, tricky, false, Some("C:/tools/edit.exe"), None) else { panic!("expected a program") };
        assert_eq!(cmds[0].args, vec![tricky.as_os_str().to_owned()], "one argument, not put into a command line");
        let Plan::Run { cmds, .. } = windows_plan(How::Terminal, tricky, false, None, None) else { panic!("expected a program") };
        assert_eq!(cmds[0].args[1], Path::new("C:/projects/Atlas & Beacon").as_os_str().to_owned());
    }

    #[test]
    fn explorer_selects_a_file_and_opens_a_folder() {
        let file = Path::new("C:/projects/atlas/notes.md");
        assert_eq!(windows_plan(How::Explorer, file, false, None, None), Plan::Reveal(file.to_path_buf()));
        let dir = Path::new("C:/projects/atlas");
        assert_eq!(windows_plan(How::Explorer, dir, true, None, None), Plan::Open(dir.to_path_buf()));
        assert_eq!(windows_plan(How::Default, file, false, None, None), Plan::Open(file.to_path_buf()));
    }

    #[test]
    fn a_terminal_opens_in_the_folder_with_windows_terminal_first_then_powershell() {
        let file = Path::new("C:/projects/atlas/notes.md");
        let Plan::Run { cmds, .. } = windows_plan(How::Terminal, file, false, None, None) else { panic!("expected a program") };
        assert_eq!(cmds.len(), 2);
        assert_eq!((cmds[0].program.clone(), cmds[0].args.clone(), cmds[0].window), (PathBuf::from("wt.exe"), vec![os("-d"), os("C:/projects/atlas")], false));
        assert_eq!((cmds[1].program.clone(), cmds[1].args.clone(), cmds[1].cwd.clone(), cmds[1].window), (PathBuf::from("powershell.exe"), vec![os("-NoLogo"), os("-NoExit")], Some(PathBuf::from("C:/projects/atlas")), true));
        let Plan::Run { cmds, .. } = windows_plan(How::Terminal, Path::new("C:/projects/atlas"), true, None, None) else { panic!("expected a program") };
        assert_eq!(cmds[0].args, vec![os("-d"), os("C:/projects/atlas")], "a folder is its own folder");
    }

    #[test]
    fn on_a_mac_finder_terminal_and_the_editor_are_opened_through_open() {
        let base = std::env::temp_dir().join(format!("unpack-open-mac-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = Path::new("/projects/atlas/notes.md");
        let none = std::slice::from_ref(&base);
        let one = |plan: Plan| {
            let Plan::Run { cmds, .. } = plan else { panic!("expected a program: {plan:?}") };
            assert_eq!(cmds.len(), 1);
            (cmds[0].program.clone(), cmds[0].args.clone())
        };
        let open = |args: [&str; 3]| (PathBuf::from("open"), args.map(os).to_vec());
        assert_eq!(one(mac_plan(How::Terminal, file, false, None, None, none)), open(["-a", "Terminal", "/projects/atlas"]));
        assert_eq!(mac_plan(How::Explorer, file, false, None, None, none), Plan::Reveal(file.to_path_buf()));
        assert_eq!(mac_plan(How::Editor, file, false, None, None, none), Plan::Open(file.to_path_buf()), "no editor: the system's program");
        std::fs::create_dir_all(base.join("Visual Studio Code.app")).unwrap();
        assert_eq!(one(mac_plan(How::Editor, file, false, None, None, none)), open(["-a", "Visual Studio Code", "/projects/atlas/notes.md"]));
        assert_eq!(one(mac_plan(How::Editor, file, false, Some("/Applications/Zed.app"), None, none)), open(["-a", "/Applications/Zed.app", "/projects/atlas/notes.md"]));
        std::fs::write(base.join("code"), "").unwrap();
        let path_var = std::env::join_paths([base.clone()]).unwrap();
        assert_eq!(one(mac_plan(How::Editor, file, false, None, Some(&path_var), none)), (base.join("code"), vec![os("/projects/atlas/notes.md")]));
        assert_eq!(one(mac_plan(How::Editor, file, false, Some("code"), Some(&path_var), none)).0, base.join("code"));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn herdr_gets_the_folder_of_a_file() {
        assert_eq!(windows_plan(How::Herdr, Path::new("C:/projects/atlas/notes.md"), false, None, None), Plan::Herdr(PathBuf::from("C:/projects/atlas")));
        assert_eq!(windows_plan(How::Herdr, Path::new("C:/projects/atlas"), true, None, None), Plan::Herdr(PathBuf::from("C:/projects/atlas")));
    }

    #[test]
    fn a_herdr_tab_goes_into_the_files_space_made_when_missing() {
        let h = FakeHerdr::default();
        open_in_herdr(&h, Path::new("C:/projects/atlas")).unwrap();
        assert_eq!(h.calls.borrow()[0], format!("new_space Files | C:/projects/atlas | atlas | {}", Shell::here().plain().join(" ")), "a plain shell, no Claude");
        assert_eq!(h.called("focus"), 1);
        open_in_herdr(&h, Path::new("C:/projects/beacon")).unwrap();
        let calls = h.calls.borrow().clone();
        let space = h.spaces.borrow()[0].id.clone();
        assert_eq!(calls[2], format!("new_tab {space} | beacon | C:/projects/beacon | {}", Shell::here().plain().join(" ")), "the second one joins the same space");
        assert_eq!(h.spaces.borrow().len(), 1);
    }

    #[test]
    fn a_files_space_the_owner_renamed_in_capitals_is_still_used() {
        let h = FakeHerdr::default();
        h.spaces.borrow_mut().push(HSpace { id: "sp-9".into(), name: "FILES".into(), folder: String::new(), tabs: Vec::<HTab>::new() });
        open_in_herdr(&h, Path::new("C:/projects/atlas")).unwrap();
        assert!(h.calls.borrow()[0].starts_with("new_tab sp-9 | atlas"));
    }

    #[test]
    fn herdr_being_down_is_a_plain_error() {
        let h = FakeHerdr::default();
        h.down.set(true);
        assert!(open_in_herdr(&h, Path::new("C:/projects/atlas")).unwrap_err().contains("Herdr is not running"));
    }
}
