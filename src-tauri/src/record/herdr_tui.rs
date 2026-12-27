//! The terminal version of Herdr (the `herdr` command, 0.9.x), and the choice between it and the desktop app.
//!
//! Mapping: a Herdr workspace is a space, a tab is a tab, and a pane is what the rest of Unpack calls a terminal
//! (the terminal version's agent commands take the pane id). Every call goes through `herdr <group> <command>`,
//! which answers in JSON (`{"id", "result": {...}}`, or `{"id", "error": {"code", "message"}}` on stderr).

use super::herdr::{find_program, run, run_for, screen_tail, usual_folders, DownMemory, HSpace, HTab, HTerm, Herdr, HerdrApp, Started, GET_HERDR, OPEN_HERDR};
use super::cfg_get;
use super::shell::sh_quote;
use rusqlite::Connection;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The terminal version, through its `herdr` command. `session` names a Herdr session (`--session`); `None` is the person's own.
#[derive(Debug, Clone)]
pub struct HerdrTui {
    pub program: Option<PathBuf>,
    pub session: Option<String>,
}

/// What a Herdr status means here. `unknown` is taken as working, so nothing types into a terminal Herdr cannot read.
pub fn status_word(status: &str) -> &'static str {
    match status {
        "idle" | "done" => "idle",
        "blocked" => "blocked",
        _ => "working",
    }
}

/// The `result` of an answer, or its error in words.
pub fn result_of(text: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("could not read Herdr's answer: {e}"))?;
    if let Some(error) = v.get("error").filter(|e| !e.is_null()) {
        return Err(error["message"].as_str().or_else(|| error.as_str()).unwrap_or("Herdr refused the command").to_string());
    }
    Ok(v.get("result").cloned().unwrap_or(v))
}

/// A failed call's error: Herdr's own message when it answered in JSON, else what the program said.
fn error_words(said: String) -> String {
    match serde_json::from_str::<Value>(said.trim()) {
        Ok(v) if v.get("error").is_some_and(|e| !e.is_null()) => result_of(&said).err().unwrap_or(said),
        _ => said,
    }
}

/// Reads `herdr api snapshot`: workspaces, their tabs, and each tab's panes, as the spaces the record knows.
pub fn parse_snapshot(text: &str) -> Result<Vec<HSpace>, String> {
    let result = result_of(text)?;
    let snap = result.get("snapshot").unwrap_or(&result);
    let list = |key: &str| snap[key].as_array().cloned().unwrap_or_default();
    let text_of = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
    let mut spaces: Vec<HSpace> = list("workspaces").iter().map(|w| HSpace { id: text_of(w, "workspace_id"), name: text_of(w, "label"), ..Default::default() }).collect();
    for t in list("tabs") {
        if let Some(space) = spaces.iter_mut().find(|s| s.id == text_of(&t, "workspace_id")) {
            space.tabs.push(HTab { id: text_of(&t, "tab_id"), name: text_of(&t, "label"), terminals: Vec::new() });
        }
    }
    for p in list("panes") {
        let agent = p["agent"].as_str().map(str::to_lowercase);
        let conversation = match (p["agent_session"]["kind"].as_str(), p["agent_session"]["value"].as_str()) {
            (Some("id"), Some(v)) => Some(v.to_string()),
            (Some("path"), Some(v)) => std::path::Path::new(v).file_stem().map(|s| s.to_string_lossy().to_string()),
            _ => None,
        };
        let term = HTerm {
            terminal: text_of(&p, "pane_id"),
            pane: text_of(&p, "pane_id"),
            status: agent.as_ref().and(p["agent_status"].as_str()).map(|s| status_word(s).to_string()),
            app: agent.map(|a| if a.contains("claude") { "claude-code".to_string() } else { a }),
            folder: p["foreground_cwd"].as_str().or(p["cwd"].as_str()).unwrap_or("").to_string(),
            conversation,
        };
        let (space_id, tab_id) = (text_of(&p, "workspace_id"), text_of(&p, "tab_id"));
        if let Some(tab) = spaces.iter_mut().filter(|s| s.id == space_id).flat_map(|s| s.tabs.iter_mut()).find(|t| t.id == tab_id) {
            tab.terminals.push(term);
        }
    }
    // A space's folder: the folder of its first pane that says one.
    for space in &mut spaces {
        space.folder = space.tabs.iter().flat_map(|t| &t.terminals).map(|t| t.folder.clone()).find(|f| !f.is_empty()).unwrap_or_default();
    }
    Ok(spaces)
}

/// The new tab of `workspace create` / `tab create`: (workspace, tab, pane).
pub fn parse_created(text: &str) -> Result<(String, String, String), String> {
    let r = result_of(text)?;
    let pick = |a: &Value, b: &Value| a.as_str().or(b.as_str()).unwrap_or("").to_string();
    let tab = pick(&r["tab"]["tab_id"], &Value::Null);
    let pane = pick(&r["root_pane"]["pane_id"], &Value::Null);
    let space = pick(&r["workspace"]["workspace_id"], &r["tab"]["workspace_id"]);
    if tab.is_empty() || pane.is_empty() {
        return Err("Herdr made the tab but did not say its pane.".to_string());
    }
    Ok((space, tab, pane))
}

/// One command line for `pane run` from a program and its arguments; `posix` when a zsh or bash reads it.
pub fn command_line(argv: &[String], posix: bool) -> String {
    let word = |a: &String| {
        let plain = !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "_-./=:,+".contains(c));
        if posix {
            if plain { a.clone() } else { sh_quote(a) }
        } else if a.is_empty() || a.contains([' ', '\t']) {
            format!("\"{a}\"")
        } else {
            a.clone()
        }
    };
    argv.iter().map(word).collect::<Vec<_>>().join(" ")
}

/// A Mac's terminal drops what is typed past 1024 bytes before the shell is ready to read it, and a new pane may not be.
const TYPED_MAX: usize = 900;

/// `line` as it is when it is short enough to type, else a command that runs it from a file in `dir`, which removes itself.
pub fn typeable(line: String, dir: &std::path::Path) -> Result<String, String> {
    if line.len() <= TYPED_MAX {
        return Ok(line);
    }
    let file = dir.join(format!("unpack-start-{}.sh", crate::models::new_id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&file).and_then(|mut f| std::io::Write::write_all(&mut f, format!("rm -f -- \"$0\"\n{line}\n").as_bytes())).map_err(|e| format!("Could not write {}: {e}", file.display()))?;
    Ok(format!("sh {}", sh_quote(&file.display().to_string())))
}

impl HerdrTui {
    pub fn found(setting: Option<String>) -> HerdrTui {
        HerdrTui { program: find_program(setting, "herdr", &usual_folders("herdr")), session: None }
    }
    fn call(&self, args: &[&str]) -> Result<Value, String> {
        let program = self.program.clone().ok_or_else(|| GET_HERDR.to_string())?;
        let mut all: Vec<&str> = Vec::new();
        if let Some(s) = &self.session {
            all.extend(["--session", s.as_str()]);
        }
        all.extend_from_slice(args);
        let text = run(program, &all).map_err(error_words)?;
        if text.trim().is_empty() { Ok(Value::Null) } else { result_of(&text) }
    }
    fn start_in(&self, space: String, tab: String, pane: String, name: &str, argv: &[String]) -> Result<Started, String> {
        let _ = self.call(&["tab", "rename", &tab, name]);
        let posix = !cfg!(windows);
        let mut line = command_line(argv, posix);
        if posix {
            line = typeable(line, &std::env::temp_dir())?;
        }
        self.call(&["pane", "run", &pane, &line])?;
        Ok(Started { space, tab, terminal: pane })
    }
}

static TUI_DOWN: DownMemory = DownMemory::new();

impl Herdr for HerdrTui {
    fn list(&self) -> Result<Vec<HSpace>, String> {
        let program = self.program.clone().ok_or_else(|| GET_HERDR.to_string())?;
        let mut args: Vec<&str> = Vec::new();
        if let Some(s) = &self.session {
            args.extend(["--session", s.as_str()]);
        }
        args.extend(["api", "snapshot"]);
        TUI_DOWN.through(|| run(program, &args).and_then(|t| parse_snapshot(&t)).map_err(|e| format!("{OPEN_HERDR} ({e})")))
    }
    fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<Started, String> {
        let made = self.call(&["workspace", "create", "--cwd", folder, "--label", name, "--no-focus"])?;
        let (space, tab_id, pane) = parse_created(&serde_json::json!({ "result": made }).to_string())?;
        self.start_in(space, tab_id, pane, tab, argv)
    }
    fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<Started, String> {
        let made = self.call(&["tab", "create", "--workspace", space_id, "--cwd", folder, "--label", name, "--no-focus"])?;
        let (_, tab, pane) = parse_created(&serde_json::json!({ "result": made }).to_string())?;
        self.start_in(space_id.to_string(), tab, pane, name, argv)
    }
    fn close_tab(&self, tab_id: &str) -> Result<(), String> {
        self.call(&["tab", "close", tab_id]).map(|_| ())
    }
    fn close_space(&self, space_id: &str) -> Result<(), String> {
        self.call(&["workspace", "close", space_id]).map(|_| ())
    }
    fn focus(&self, terminal: &str) -> Result<(), String> {
        self.call(&["agent", "focus", terminal]).map(|_| ())
    }
    fn send(&self, terminal: &str, text: &str) -> Result<(), String> {
        self.call(&["agent", "prompt", terminal, text]).map(|_| ())
    }
    /// The terminal version keeps a pane only while its server runs; nothing brings a pane back on its own.
    fn forget_on_restart(&self, _terminal: &str) -> Result<(), String> {
        Ok(())
    }
    fn read(&self, terminal: &str) -> Result<String, String> {
        let r = self.call(&["pane", "read", terminal, "--source", "recent", "--lines", "80", "--format", "text"])?;
        Ok(screen_tail(r["read"]["text"].as_str().or(r["text"].as_str()).unwrap_or("")))
    }
    fn keys(&self, terminal: &str, keys: &[&str]) -> Result<(), String> {
        let args: Vec<&str> = ["pane", "send-keys", terminal].into_iter().chain(keys.iter().copied()).collect();
        self.call(&args).map(|_| ())
    }
}

/// Which Herdr runs the sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    App,
    Tui,
}

impl Which {
    pub fn word(self) -> &'static str {
        match self {
            Which::App => "herdr-app",
            Which::Tui => "herdr",
        }
    }
}

/// The choice: the setting when it names one; else the desktop app when its program is there and answers, else the terminal
/// version when it is there; else whichever is installed (the app first).
pub fn choose(setting: Option<&str>, app: (bool, bool), tui: (bool, bool)) -> Option<Which> {
    match setting.map(str::trim) {
        Some("herdr-app") => return Some(Which::App),
        Some("herdr") => return Some(Which::Tui),
        _ => {}
    }
    let ((app_found, app_up), (tui_found, tui_up)) = (app, tui);
    if app_found && app_up {
        Some(Which::App)
    } else if tui_found && tui_up {
        Some(Which::Tui)
    } else if app_found {
        Some(Which::App)
    } else if tui_found {
        Some(Which::Tui)
    } else {
        None
    }
}

/// How long a found-out choice is kept, so a command that asks many times asks Herdr once.
const KEEP_CHOICE: Duration = Duration::from_secs(60);
static CHOSEN: std::sync::Mutex<Option<(Instant, Which)>> = std::sync::Mutex::new(None);

/// Whether the terminal version's server runs, asked with `herdr status server --json` (which only looks; it starts nothing).
fn server_up(program: &Option<PathBuf>, limit: Duration) -> bool {
    program.as_ref().is_some_and(|p| run_for(p.clone(), &["status", "server", "--json"], limit).is_ok_and(|text| says_running(&text)))
}

/// Reads the server status: running unless it says otherwise.
pub fn says_running(text: &str) -> bool {
    let flat: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    !(flat.is_empty() || flat.contains("notrunning") || flat.contains("\"running\":false") || flat.contains("\"status\":\"stopped\"") || flat.contains("\"error\""))
}

/// A quick "does it answer": a short limit, so a hung program never holds a command up.
fn answers(program: &Option<PathBuf>, args: &[&str], limit: Duration) -> bool {
    program.as_ref().is_some_and(|p| run_for(p.clone(), args, limit).is_ok())
}

/// The Herdr that runs sessions on this machine, as the settings say (`record.terminal`, `record.herdr_app_path`,
/// `record.hc_path`, `record.herdr_path`). Everything that talks to Herdr gets it here.
pub fn pick_herdr(conn: &Connection) -> Box<dyn Herdr + Send + Sync> {
    let app = HerdrApp::found(cfg_get(conn, "record.herdr_app_path"), cfg_get(conn, "record.hc_path"));
    let tui = HerdrTui::found(cfg_get(conn, "record.herdr_path"));
    let setting = cfg_get(conn, "record.terminal");
    let which = match setting.as_deref().map(str::trim) {
        Some("herdr-app") => Some(Which::App),
        Some("herdr") => Some(Which::Tui),
        _ => found_out(&app, &tui),
    };
    match which {
        Some(Which::Tui) => Box::new(tui),
        _ => Box::new(app),
    }
}

/// The choice when the setting is not set, kept for a minute. Only when both are installed is either asked whether it answers.
fn found_out(app: &HerdrApp, tui: &HerdrTui) -> Option<Which> {
    let (has_app, has_tui) = (app.app.is_some(), tui.program.is_some());
    if !(has_app && has_tui) {
        return choose(None, (has_app, has_app), (has_tui, has_tui));
    }
    let mut kept = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, which)) = *kept
        && at.elapsed() < KEEP_CHOICE
    {
        return Some(which);
    }
    let limit = Duration::from_secs(2);
    let app_up = answers(&app.app, &["ls"], limit);
    let tui_up = !app_up && server_up(&tui.program, limit);
    let which = choose(None, (true, app_up), (true, tui_up));
    if let Some(w) = which {
        *kept = Some((Instant::now(), w));
    }
    which
}

/// Forgets the kept choice (after the owner changes where sessions run).
pub fn forget_choice() {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// One program's state for the welcome sheet and Settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ToolState {
    pub found: bool,
    pub running: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TerminalCheck {
    pub herdr_app: ToolState,
    pub herdr: ToolState,
    pub claude: ToolState,
    pub picked: Option<&'static str>,
}

/// The first line a program printed, for a version.
fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string()
}

/// Looks at the two Herdr programs and Claude Code, each at most `limit` and all at once.
pub fn terminal_check(setting: Option<&str>, app: HerdrApp, tui: HerdrTui, claude: Option<PathBuf>, limit: Duration) -> TerminalCheck {
    let app_prog = app.app.clone();
    let app_job = std::thread::spawn(move || app_prog.as_ref().map(|p| run_for(p.clone(), &["ls"], limit)));
    let tui_prog = tui.program.clone();
    let tui_job = std::thread::spawn(move || tui_prog.as_ref().map(|p| (run_for(p.clone(), &["--version"], limit), server_up(&Some(p.clone()), limit))));
    let claude_job = std::thread::spawn(move || claude.as_ref().map(|p| run_for(p.clone(), &["--version"], limit)));

    let herdr_app = match app_job.join().ok().flatten() {
        None => ToolState { found: false, running: false, detail: "Not installed.".to_string() },
        Some(Ok(_)) => ToolState { found: true, running: true, detail: String::new() },
        Some(Err(_)) => ToolState { found: true, running: false, detail: OPEN_HERDR.to_string() },
    };
    let herdr = match tui_job.join().ok().flatten() {
        None => ToolState { found: false, running: false, detail: "Not installed.".to_string() },
        Some((version, up)) => {
            let version = version.map(|v| first_line(&v)).unwrap_or_default();
            match up {
                true => ToolState { found: true, running: true, detail: version },
                false => ToolState { found: true, running: false, detail: format!("{}Not running. Start it with: herdr", if version.is_empty() { String::new() } else { format!("{version}. ") }) },
            }
        }
    };
    let claude = match claude_job.join().ok().flatten() {
        None => ToolState { found: false, running: false, detail: "Claude Code was not found. Install it from https://claude.com/claude-code and sign in.".to_string() },
        Some(Ok(v)) => ToolState { found: true, running: true, detail: first_line(&v) },
        Some(Err(e)) => ToolState { found: true, running: false, detail: format!("Claude Code did not answer ({e}).") },
    };
    let picked = choose(setting, (herdr_app.found, herdr_app.running), (herdr.found, herdr.running)).map(Which::word);
    TerminalCheck { herdr_app, herdr, claude, picked }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `herdr api snapshot` prints, in the shape of its bundled schema (protocol 22).
    const SNAPSHOT: &str = r#"{"id":"cli","result":{"type":"session_snapshot","snapshot":{"version":"0.9.5","protocol":22,
      "workspaces":[{"workspace_id":"w1","number":1,"label":"Atlas","focused":true,"pane_count":2,"tab_count":2,"active_tab_id":"w1:t1","agent_status":"working"},
                    {"workspace_id":"w2","number":2,"label":"Beacon","focused":false,"pane_count":1,"tab_count":1,"active_tab_id":"w2:t1","agent_status":"idle"}],
      "tabs":[{"tab_id":"w1:t1","workspace_id":"w1","number":1,"label":"loader fix","focused":true,"pane_count":1,"agent_status":"working"},
              {"tab_id":"w1:t2","workspace_id":"w1","number":2,"label":"shell","focused":false,"pane_count":1,"agent_status":"idle"},
              {"tab_id":"w2:t1","workspace_id":"w2","number":1,"label":"alerts","focused":false,"pane_count":1,"agent_status":"blocked"}],
      "panes":[{"pane_id":"w1:p1","terminal_id":"term-a","workspace_id":"w1","tab_id":"w1:t1","focused":true,"agent_status":"working","revision":3,
                "agent":"claude","cwd":"C:/projects/atlas","agent_session":{"source":"hook","agent":"claude","kind":"id","value":"c0ffee-1"}},
               {"pane_id":"w1:p2","terminal_id":"term-b","workspace_id":"w1","tab_id":"w1:t2","focused":false,"agent_status":"unknown","revision":1,"agent":null,"cwd":"C:/projects/atlas"},
               {"pane_id":"w2:p1","terminal_id":"term-c","workspace_id":"w2","tab_id":"w2:t1","focused":false,"agent_status":"blocked","revision":9,
                "agent":"claude","foreground_cwd":"C:/projects/beacon","cwd":"C:/projects","agent_session":{"source":"scan","agent":"claude","kind":"path","value":"C:/Users/sam/.claude/projects/x/c0ffee-2.jsonl"}}],
      "layouts":[],"agents":[]}}}"#;

    #[test]
    fn a_snapshot_becomes_spaces_tabs_and_terminals() {
        let spaces = parse_snapshot(SNAPSHOT).unwrap();
        assert_eq!(spaces.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.folder.as_str(), s.tabs.len())).collect::<Vec<_>>(), [("w1", "Atlas", "C:/projects/atlas", 2), ("w2", "Beacon", "C:/projects/beacon", 1)]);
        let claude = &spaces[0].tabs[0].terminals[0];
        assert_eq!((claude.terminal.as_str(), claude.status.as_deref(), claude.app.as_deref(), claude.conversation.as_deref()), ("w1:p1", Some("working"), Some("claude-code"), Some("c0ffee-1")));
        let shell = &spaces[0].tabs[1].terminals[0];
        assert_eq!((shell.status.as_deref(), shell.app.as_deref()), (None, None), "a plain shell has no agent and no state");
        let stuck = &spaces[1].tabs[0].terminals[0];
        assert_eq!((stuck.status.as_deref(), stuck.folder.as_str(), stuck.conversation.as_deref()), (Some("blocked"), "C:/projects/beacon", Some("c0ffee-2")));
        assert!(parse_snapshot(r#"{"id":"x","error":{"code":"server_unavailable","message":"no server"}}"#).unwrap_err().contains("no server"));
        assert!(parse_snapshot("not json").is_err());
    }

    #[test]
    fn states_and_new_tabs_are_read_as_herdr_gives_them() {
        assert_eq!(["idle", "done", "working", "blocked", "unknown"].map(status_word), ["idle", "idle", "working", "blocked", "working"]);
        let made = r#"{"id":"cli","result":{"type":"workspace_created","workspace":{"workspace_id":"w7"},"tab":{"tab_id":"w7:t1","workspace_id":"w7"},"root_pane":{"pane_id":"w7:p1"}}}"#;
        assert_eq!(parse_created(made).unwrap(), ("w7".to_string(), "w7:t1".to_string(), "w7:p1".to_string()));
        let tab = r#"{"id":"cli","result":{"type":"tab_created","tab":{"tab_id":"w1:t3","workspace_id":"w1"},"root_pane":{"pane_id":"w1:p5"}}}"#;
        assert_eq!(parse_created(tab).unwrap(), ("w1".to_string(), "w1:t3".to_string(), "w1:p5".to_string()));
        assert!(parse_created(r#"{"result":{"tab":{"tab_id":"t"}}}"#).is_err());
        let argv: Vec<String> = ["powershell", "-NoLogo", "-EncodedCommand", "QQBC"].map(String::from).to_vec();
        assert_eq!(command_line(&argv, false), "powershell -NoLogo -EncodedCommand QQBC");
        assert_eq!(command_line(&["C:/Program Files/x.exe".to_string()], false), "\"C:/Program Files/x.exe\"");
        let argv = ["/bin/zsh", "-l", "-c", "eval \"$(printf %s QQ== | base64 --decode)\"", "it's"].map(String::from);
        assert_eq!(command_line(&argv, true), "/bin/zsh -l -c 'eval \"$(printf %s QQ== | base64 --decode)\"' 'it'\\''s'");
    }

    #[test]
    fn a_line_too_long_to_type_is_run_from_a_file() {
        let dir = std::env::temp_dir().join(format!("unpack-typed-{}", crate::models::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(typeable("echo hi".to_string(), &dir).unwrap(), "echo hi");
        let long = format!("echo {}", "x".repeat(TYPED_MAX));
        let typed = typeable(long.clone(), &dir).unwrap();
        assert!(typed.starts_with("sh '") && typed.len() < TYPED_MAX, "{typed}");
        let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("rm -f -- \"$0\"\n{long}\n"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_choice_follows_the_setting_then_what_is_there() {
        assert_eq!(choose(Some("herdr"), (true, true), (false, false)), Some(Which::Tui), "the setting wins");
        assert_eq!(choose(Some("herdr-app"), (false, false), (true, true)), Some(Which::App));
        assert_eq!(choose(None, (true, true), (true, true)), Some(Which::App), "the app when it answers");
        assert_eq!(choose(Some(""), (true, false), (true, true)), Some(Which::Tui), "else the terminal version when it answers");
        assert_eq!(choose(None, (true, false), (true, false)), Some(Which::App));
        assert_eq!(choose(None, (false, false), (true, false)), Some(Which::Tui));
        assert_eq!(choose(None, (false, false), (false, false)), None);
        assert!(says_running(r#"{"running": true, "pid": 42}"#));
        assert!(!says_running(r#"{"running": false}"#) && !says_running("Server not running") && !says_running(""));
    }

    #[test]
    fn nothing_found_says_how_to_get_herdr() {
        let none = HerdrTui { program: None, session: None };
        assert!(none.list().unwrap_err().contains("herdr.dev"));
        assert_eq!(none.send("w1:p1", "hi").unwrap_err(), GET_HERDR);
        let app = HerdrApp::default();
        assert_eq!(app.close_tab("tb1").unwrap_err(), GET_HERDR);
        let check = terminal_check(None, HerdrApp::default(), HerdrTui { program: None, session: None }, None, Duration::from_secs(1));
        assert_eq!((check.herdr_app.found, check.herdr.found, check.claude.found, check.picked), (false, false, false, None));
    }

    #[test]
    fn a_program_is_found_by_setting_then_path_then_its_usual_folder() {
        let dir = std::env::temp_dir().join(format!("unpack-find-{}", crate::models::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(if cfg!(windows) { "herdr-test-tool.exe" } else { "herdr-test-tool" });
        std::fs::write(&file, b"").unwrap();
        assert_eq!(find_program(None, "herdr-test-tool", std::slice::from_ref(&dir)), Some(file.clone()));
        assert_eq!(find_program(Some(file.display().to_string()), "anything", &[]), Some(file.clone()), "the setting wins");
        assert_eq!(find_program(Some(dir.join("gone.exe").display().to_string()), "herdr-test-tool", std::slice::from_ref(&dir)), None, "a setting that is wrong is not second-guessed");
        assert_eq!(find_program(None, "herdr-test-tool-missing", std::slice::from_ref(&dir)), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
