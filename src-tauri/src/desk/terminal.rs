//! A front desk in a Herdr terminal instead of the app's chat: how its tab is started, when it counts as still there, and how it comes back.
//! The pieces that decide are plain functions; `open` and `close` take the Herdr trait, so tests use the fake.

use super::commands::{desk_settings, non_empty_env};
use super::launch::{front_desk_rules_for, ALWAYS_ALLOWED};
use super::store::{self, DeskRow};
use crate::ai::claude_code;
use crate::record::herdr::{HSpace, Herdr};
use crate::record::session::ps_quote;
use crate::record::shell::{export, path_first, sh_quote, Shell};
use rusqlite::Connection;
use std::path::Path;

/// The Herdr space that holds front desk tabs.
pub const SPACE: &str = "Front desks";
pub const IN_HERDR: &str = "This front desk is open in Herdr. Bring it back here first.";
pub const BUSY: &str = "The front desk is busy. Try again when it has finished.";

/// Said to a desk that runs in a terminal, on top of its usual rules.
const TERMINAL_NOTE: &str = "You are open in a Herdr terminal: the owner reads and types here, so answer here. \
What your tasks report arrives in the app, not in this terminal; run `unpack inbox` when the owner asks what is new.";

/// What `open` needs: the folder to start in and the program with its arguments, all worked out beforehand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub folder: String,
    pub argv: Vec<String>,
}

/// The arguments for `claude` in a terminal: the desk's conversation (resumed when it has started), its rules, and what it may do
/// without asking. No stream or permission-tool options: the owner answers permission questions in the terminal itself.
pub fn terminal_args(desk: &DeskRow, allow: &[String], model: Option<&str>, rules: &str, command: &str) -> Vec<String> {
    let mut args = vec![if desk.started { "--resume" } else { "--session-id" }.to_string(), desk.claude_session_id.clone(), "--append-system-prompt".to_string(), rules.to_string()];
    if let Some(model) = model {
        args.extend(["--model".to_string(), model.to_string()]);
    }
    args.push("--allowedTools".to_string());
    let mut tools: Vec<String> = ALWAYS_ALLOWED.map(String::from).to_vec();
    // The `unpack` commands the rules name (the app's own desk asks the owner for anything else; here the terminal does).
    tools.extend([format!("Bash({command}:*)"), format!("PowerShell({command}:*)")]);
    for tool in allow {
        if !tools.contains(tool) {
            tools.push(tool.clone());
        }
    }
    args.extend(tools);
    args
}

/// Windows PowerShell hands an argument with double quotes to a program without escaping them; a backslash before each one is what the program reads back.
fn native_arg(arg: &str) -> String {
    ps_quote(&arg.replace('"', "\\\""))
}

/// The PowerShell text that sets the desk's environment and starts `claude`.
pub fn terminal_script(exe: &Path, args: &[String], desk_id: &str, config_dir: Option<&str>, bin_dir: Option<&Path>, data_dir: Option<&str>) -> String {
    let mut script = format!("$env:UNPACK_DESK={}; ", ps_quote(desk_id));
    if let Some(bin) = bin_dir {
        script.push_str(&format!("$env:PATH={}+$env:PATH; ", ps_quote(&format!("{};", bin.display()))));
    }
    if let Some(dir) = config_dir {
        script.push_str(&format!("$env:CLAUDE_CONFIG_DIR={}; ", ps_quote(dir)));
    }
    if let Some(dir) = data_dir {
        script.push_str(&format!("$env:UNPACK_DATA_DIR={}; ", ps_quote(dir)));
    }
    script.push_str(&format!("& {}", ps_quote(&exe.display().to_string())));
    for arg in args {
        script.push(' ');
        script.push_str(&native_arg(arg));
    }
    script
}

/// `terminal_script` for zsh and bash, where a quoted argument reaches the program as it is.
pub fn terminal_script_posix(exe: &Path, args: &[String], desk_id: &str, config_dir: Option<&str>, bin_dir: Option<&Path>, data_dir: Option<&str>) -> String {
    let mut script = export("UNPACK_DESK", desk_id);
    if let Some(bin) = bin_dir {
        script.push_str(&path_first(&bin.display().to_string()));
    }
    if let Some(dir) = config_dir {
        script.push_str(&export("CLAUDE_CONFIG_DIR", dir));
    }
    if let Some(dir) = data_dir {
        script.push_str(&export("UNPACK_DATA_DIR", dir));
    }
    script.push_str(&sh_quote(&exe.display().to_string()));
    for arg in args {
        script.push(' ');
        script.push_str(&sh_quote(arg));
    }
    script
}

/// Everything needed to start this desk in a terminal, from the same settings the in-app desk uses (account folder, model, allowed tools).
pub fn spec(conn: &Connection, desk: &DeskRow) -> Result<Spec, String> {
    let exe = claude_code::locate(&crate::settings::load(conn).claude_code_path).ok_or_else(|| claude_code::CcError::NotFound.to_string())?;
    let s = desk_settings(conn, &desk.account);
    let data_dir = non_empty_env("UNPACK_DATA_DIR");
    let bin = crate::folders::command_dir();
    let folder = crate::folders::desk_folder(conn)?.display().to_string();
    let rules = format!("{} {TERMINAL_NOTE}", front_desk_rules_for(conn));
    let args = terminal_args(desk, &s.allow, s.model.as_deref(), &rules, "unpack");
    let shell = Shell::here();
    let build = match shell {
        Shell::PowerShell => terminal_script,
        Shell::Posix(_) => terminal_script_posix,
    };
    let script = build(&exe, &args, &desk.id, s.config_dir.as_deref(), bin.as_deref(), data_dir.as_deref());
    Ok(Spec { folder, argv: shell.run_and_stay(&script) })
}

/// Whether Herdr still has this terminal.
pub fn is_alive(spaces: &[HSpace], terminal: &str) -> bool {
    spaces.iter().flat_map(|s| &s.tabs).flat_map(|t| &t.terminals).any(|t| t.terminal == terminal)
}

/// The desks (by id) whose terminal Herdr no longer has.
pub fn gone(in_terminals: &[(String, String)], spaces: &[HSpace]) -> Vec<String> {
    in_terminals.iter().filter(|(_, terminal)| !is_alive(spaces, terminal)).map(|(desk, _)| desk.clone()).collect()
}

/// Starts the desk in a Herdr tab (space "Front desks", made when it is not there) and records the terminal.
/// A desk that is already there is only brought to the front.
pub fn open(conn: &Connection, herdr: &dyn Herdr, desk: &DeskRow, spec: &Spec) -> Result<String, String> {
    let spaces = herdr.list()?;
    if let Some(term) = desk.terminal.as_deref().filter(|t| is_alive(&spaces, t)) {
        let _ = herdr.focus(term);
        return Ok(term.to_string());
    }
    let started = match spaces.iter().find(|s| s.name.eq_ignore_ascii_case(SPACE)) {
        Some(space) => herdr.new_tab(&space.id, &desk.name, &spec.folder, &spec.argv)?,
        None => herdr.new_space(SPACE, &spec.folder, &desk.name, &spec.argv)?,
    };
    // A tab Herdr brings back after a restart would start a second copy of this conversation.
    let _ = herdr.forget_on_restart(&started.terminal);
    store::set_terminal(conn, &desk.id, Some(&started.terminal))?;
    let _ = herdr.focus(&started.terminal);
    Ok(started.terminal)
}

/// True when Claude Code has written this conversation to disk (it does so with the first message).
pub fn conversation_exists(claude_session_id: &str, config_dir: Option<&str>) -> bool {
    if crate::record::hooks::conversation_file(claude_session_id).is_some() {
        return true;
    }
    let name = format!("{claude_session_id}.jsonl");
    let projects = config_dir.map(|d| Path::new(d).join("projects"));
    projects.and_then(|p| std::fs::read_dir(p).ok()).is_some_and(|dirs| dirs.flatten().any(|d| d.path().join(&name).is_file()))
}

/// Brings the desk back: closes its tab (when it is still there) and clears the record, so the next message starts it in the app again.
/// When Herdr cannot be reached there is nothing to close and the desk is brought back anyway.
pub fn close(conn: &Connection, herdr: &dyn Herdr, desk: &DeskRow) -> Result<(), String> {
    let Some(terminal) = desk.terminal.as_deref() else { return Ok(()) };
    if let Ok(spaces) = herdr.list()
        && let Some(tab) = spaces.iter().flat_map(|s| &s.tabs).find(|t| t.terminals.iter().any(|x| x.terminal == terminal))
    {
        herdr.close_tab(&tab.id)?;
    }
    // A desk that never ran in the app has no conversation file until the owner typed something in the terminal; from then on it is resumed.
    if !desk.started {
        let config_dir = desk_settings(conn, &desk.account).config_dir;
        if conversation_exists(&desk.claude_session_id, config_dir.as_deref()) {
            store::mark_started(conn, &desk.id)?;
        }
    }
    store::set_terminal(conn, &desk.id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::record::cfg_set;
    use crate::record::herdr::fake::FakeHerdr;
    use crate::record::herdr::{HTab, HTerm};

    fn desk(conn: &Connection) -> DeskRow {
        store::create(conn, Some("Platform"), Some("one")).unwrap()
    }

    fn spec_for_tests() -> Spec {
        Spec { folder: "C:/projects".to_string(), argv: vec!["powershell".to_string(), "-NoLogo".to_string()] }
    }

    #[test]
    fn a_new_desk_gets_a_session_id_and_a_started_one_resumes() {
        let conn = open_memory().unwrap();
        let mut d = desk(&conn);
        let fresh = terminal_args(&d, &[], None, "rules", "unpack");
        assert_eq!(fresh[..2], ["--session-id".to_string(), d.claude_session_id.clone()]);
        d.started = true;
        let again = terminal_args(&d, &[], None, "rules", "unpack");
        assert_eq!(again[..2], ["--resume".to_string(), d.claude_session_id.clone()]);
        assert!(!again.iter().any(|a| a == "-p" || a == "--input-format" || a == "--permission-prompt-tool" || a == "--mcp-config"), "a terminal chat, not the app's stream: {again:?}");
    }

    #[test]
    fn the_rules_the_model_and_the_tools_travel_with_it() {
        let conn = open_memory().unwrap();
        let d = desk(&conn);
        let allow = vec!["WebFetch".to_string(), "Read".to_string()];
        let args = terminal_args(&d, &allow, Some("sonnet"), "the rules", "unpack");
        let at = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert_eq!(args[at("--append-system-prompt") + 1], "the rules");
        assert_eq!(args[at("--model") + 1], "sonnet");
        assert_eq!(args[at("--allowedTools") + 1..], ["Read", "Glob", "Grep", "Skill", "Bash(unpack:*)", "PowerShell(unpack:*)", "WebFetch"], "the list ends the arguments; the owner's list is added once");
        assert!(!terminal_args(&d, &[], None, "r", "unpack").contains(&"--model".to_string()));
    }

    #[test]
    fn the_script_sets_the_desk_account_and_data_then_starts_claude() {
        let script = terminal_script(
            Path::new("C:/Users/Sam/.local/bin/claude.exe"),
            &["--resume".to_string(), "abc".to_string(), "--append-system-prompt".to_string(), "Say \"hi\" to Sam's desk".to_string()],
            "d1",
            Some("C:/accounts/two"),
            Some(Path::new("C:/Users/Sam/AppData/Local/Unpack/bin")),
            Some("C:/scratch"),
        );
        assert_eq!(
            script,
            "$env:UNPACK_DESK='d1'; $env:PATH='C:/Users/Sam/AppData/Local/Unpack/bin;'+$env:PATH; $env:CLAUDE_CONFIG_DIR='C:/accounts/two'; $env:UNPACK_DATA_DIR='C:/scratch'; \
& 'C:/Users/Sam/.local/bin/claude.exe' '--resume' 'abc' '--append-system-prompt' 'Say \\\"hi\\\" to Sam''s desk'"
        );
        let bare = terminal_script(Path::new("claude.exe"), &[], "d1", None, None, None);
        assert_eq!(bare, "$env:UNPACK_DESK='d1'; & 'claude.exe'");
    }

    #[test]
    fn the_argv_is_an_encoded_powershell() {
        let conn = open_memory().unwrap();
        let d = desk(&conn);
        let rules = format!("{} {TERMINAL_NOTE}", super::super::launch::front_desk_rules(None, None));
        let script = terminal_script(Path::new("claude.exe"), &terminal_args(&d, &[], None, &rules, "unpack"), &d.id, None, None, None);
        let argv = Shell::PowerShell.run_and_stay(&script);
        assert_eq!(argv[..4], ["powershell", "-NoLogo", "-NoExit", "-EncodedCommand"]);
        assert!(argv[4].len() < 30_000, "the command line must stay under the Windows limit: {}", argv[4].len());
    }

    #[test]
    fn the_posix_script_quotes_every_argument_as_it_is() {
        let script = terminal_script_posix(
            Path::new("/Users/sam/.local/bin/claude"),
            &["--append-system-prompt".to_string(), "Say \"hi\" to Sam's desk\n$HOME `id`".to_string()],
            "d1",
            Some("/Users/sam/.claude-two"),
            Some(Path::new("/Users/sam/.local/bin")),
            Some("/tmp/scratch"),
        );
        assert_eq!(
            script,
            "export UNPACK_DESK='d1'; export PATH='/Users/sam/.local/bin':\"$PATH\"; export CLAUDE_CONFIG_DIR='/Users/sam/.claude-two'; export UNPACK_DATA_DIR='/tmp/scratch'; \
'/Users/sam/.local/bin/claude' '--append-system-prompt' 'Say \"hi\" to Sam'\\''s desk\n$HOME `id`'"
        );
    }

    #[test]
    fn a_terminal_counts_while_herdr_has_it() {
        let h = FakeHerdr::default();
        let spaces = vec![HSpace { id: "s1".into(), name: "Front desks".into(), folder: String::new(), tabs: vec![HTab { id: "tb1".into(), name: "Platform".into(), terminals: vec![HTerm { terminal: "t1".into(), pane: "p1".into(), status: Some("idle".into()), app: None, ..Default::default() }] }] }];
        assert!(is_alive(&spaces, "t1") && !is_alive(&spaces, "t2") && !is_alive(&[], "t1"));
        let in_terminals = vec![("d1".to_string(), "t1".to_string()), ("d2".to_string(), "t2".to_string())];
        assert_eq!(gone(&in_terminals, &spaces), ["d2"]);
        assert_eq!(gone(&in_terminals, &[]), ["d1", "d2"]);
        let _ = h;
    }

    #[test]
    fn opening_starts_a_tab_in_the_front_desks_space_and_records_it() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let d = desk(&conn);
        let t = open(&conn, &h, &d, &spec_for_tests()).unwrap();
        assert_eq!(h.calls.borrow()[0], "new_space Front desks | C:/projects | Platform | powershell -NoLogo");
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal.as_deref(), Some(t.as_str()));
        assert_eq!(h.called("forget"), 1, "not brought back by a Herdr restart");
        assert_eq!(store::in_terminals(&conn).unwrap(), vec![(d.id.clone(), t.clone())]);
        // A second desk joins the same space.
        let e = store::create(&conn, Some("Cloud"), None).unwrap();
        open(&conn, &h, &e, &spec_for_tests()).unwrap();
        assert_eq!(h.spaces.borrow().len(), 1);
        assert!(h.calls.borrow().iter().any(|c| c.starts_with("new_tab") && c.contains("| Cloud |")));
    }

    #[test]
    fn opening_a_desk_that_is_already_there_starts_nothing_new() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let d = desk(&conn);
        let t = open(&conn, &h, &d, &spec_for_tests()).unwrap();
        let there = store::get(&conn, &d.id).unwrap();
        assert_eq!(open(&conn, &h, &there, &spec_for_tests()).unwrap(), t);
        assert_eq!(h.called("new_"), 1);
        // Its tab went away: it is started again, with a new terminal.
        let space = h.spaces.borrow()[0].tabs[0].id.clone();
        h.close_tab(&space).unwrap();
        let again = open(&conn, &h, &there, &spec_for_tests()).unwrap();
        assert_ne!(again, t);
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal.as_deref(), Some(again.as_str()));
    }

    #[test]
    fn herdr_being_down_leaves_the_desk_where_it_was() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let d = desk(&conn);
        h.down.set(true);
        assert!(open(&conn, &h, &d, &spec_for_tests()).unwrap_err().contains("Herdr is not running"));
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal, None);
        h.down.set(false);
        h.fail_new.set(true);
        assert!(open(&conn, &h, &d, &spec_for_tests()).is_err());
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal, None, "nothing is recorded for a tab that was not made");
    }

    #[test]
    fn bringing_it_back_closes_the_tab_and_clears_the_record() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let d = desk(&conn);
        open(&conn, &h, &d, &spec_for_tests()).unwrap();
        let there = store::get(&conn, &d.id).unwrap();
        close(&conn, &h, &there).unwrap();
        assert_eq!(h.called("close_tab"), 1);
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal, None);
        assert!(store::in_terminals(&conn).unwrap().is_empty());
        // Closing again, or a desk that was never in a terminal, changes nothing.
        close(&conn, &h, &store::get(&conn, &d.id).unwrap()).unwrap();
        assert_eq!(h.called("close_tab"), 1);
    }

    #[test]
    fn a_tab_the_owner_already_closed_is_not_an_error() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let d = desk(&conn);
        open(&conn, &h, &d, &spec_for_tests()).unwrap();
        let tab = h.spaces.borrow()[0].tabs[0].id.clone();
        h.close_tab(&tab).unwrap();
        close(&conn, &h, &store::get(&conn, &d.id).unwrap()).unwrap();
        assert_eq!(h.called("close_tab"), 1, "only the owner's own close");
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal, None);
        // Herdr not answering: the desk comes back anyway.
        open(&conn, &h, &store::get(&conn, &d.id).unwrap(), &spec_for_tests()).unwrap();
        h.down.set(true);
        close(&conn, &h, &store::get(&conn, &d.id).unwrap()).unwrap();
        assert_eq!(store::get(&conn, &d.id).unwrap().terminal, None);
    }

    #[test]
    fn a_conversation_started_in_the_terminal_is_resumed_in_the_app_afterwards() {
        let (conn, h) = (open_memory().unwrap(), FakeHerdr::default());
        let config = std::env::temp_dir().join(format!("unpack-desk-config-{}", crate::models::new_id()));
        cfg_set(&conn, "record.config_dir.one", &config.to_string_lossy()).unwrap();
        let d = desk(&conn);
        assert!(!d.started);
        open(&conn, &h, &d, &spec_for_tests()).unwrap();
        // Nothing was typed: no conversation file, so the app starts it with --session-id again.
        close(&conn, &h, &store::get(&conn, &d.id).unwrap()).unwrap();
        assert!(!store::get(&conn, &d.id).unwrap().started);
        // The owner talked to it in the terminal: Claude Code wrote the conversation.
        open(&conn, &h, &store::get(&conn, &d.id).unwrap(), &spec_for_tests()).unwrap();
        let project = config.join("projects").join("C--projects");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join(format!("{}.jsonl", d.claude_session_id)), "{}\n").unwrap();
        close(&conn, &h, &store::get(&conn, &d.id).unwrap()).unwrap();
        assert!(store::get(&conn, &d.id).unwrap().started, "from now on --resume");
        let _ = std::fs::remove_dir_all(config);
    }
}
