//! Herdr, where sessions run, seen through the few operations the record needs. Two programs answer them:
//! the desktop app (`HerdrApp`, here) and the terminal version (`HerdrTui`, in `herdr_tui.rs`); `pick_herdr` chooses.

use serde::Deserialize;

/// A missing or null detail becomes an empty text, so one odd field never reads as "Herdr is down".
fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct HTerm {
    pub terminal: String,
    #[serde(default, deserialize_with = "lenient")]
    pub pane: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub app: Option<String>,
    /// The folder the terminal runs in, when Herdr says (the terminal version does; the app says it per space).
    #[serde(default, deserialize_with = "lenient")]
    pub folder: String,
    /// The Claude conversation in it, when Herdr knows it (the terminal version does).
    #[serde(default)]
    pub conversation: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct HTab {
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
    #[serde(default)]
    pub terminals: Vec<HTerm>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct HSpace {
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub folder: String,
    #[serde(default)]
    pub tabs: Vec<HTab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Started {
    pub space: String,
    pub tab: String,
    pub terminal: String,
}

pub const HERDR_DOWN: &str = "Herdr is not running";
/// What to say when Herdr does not answer.
pub const OPEN_HERDR: &str = "Herdr is not running. Open Herdr, then try again.";
/// What to say when no Herdr program is found.
pub const GET_HERDR: &str = "Herdr is not installed. Get it from https://herdr.dev, or pick it in Settings.";

/// Reads what `herdr-app ls` prints.
pub fn parse_list(text: &str) -> Result<Vec<HSpace>, String> {
    #[derive(Deserialize)]
    struct Listing {
        #[serde(default)]
        spaces: Vec<HSpace>,
        #[serde(default)]
        error: Option<String>,
    }
    let listing: Listing = serde_json::from_str(text).map_err(|e| format!("could not read the Herdr list: {e}"))?;
    match listing.error {
        Some(error) => Err(error),
        None => Ok(listing.spaces),
    }
}

/// Reads what `herdr-app do space.new|tab.new` prints: the new terminal, or the error.
pub fn parse_started(text: &str) -> Result<Started, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("could not read Herdr's answer: {e}"))?;
    if let Some(error) = value["error"].as_str() {
        return Err(error.to_string());
    }
    serde_json::from_value(value).map_err(|e| format!("could not read Herdr's answer: {e}"))
}

// New tabs and spaces never take the view away from what the owner is looking at.
pub fn space_new_args(name: &str, folder: &str, tab: &str, argv: &[String]) -> serde_json::Value {
    serde_json::json!({"name": name, "folder": folder, "tab": tab, "argv": argv, "focus": false})
}

pub fn tab_new_args(space_id: &str, name: &str, folder: &str, argv: &[String]) -> serde_json::Value {
    serde_json::json!({"space": space_id, "name": name, "folder": folder, "argv": argv, "focus": false})
}

pub fn close_args(id: &str) -> serde_json::Value {
    serde_json::json!({"id": id, "confirmed": true})
}

pub trait Herdr {
    fn list(&self) -> Result<Vec<HSpace>, String>;
    fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<Started, String>;
    fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<Started, String>;
    fn close_tab(&self, tab_id: &str) -> Result<(), String>;
    fn close_space(&self, space_id: &str) -> Result<(), String>;
    fn focus(&self, terminal: &str) -> Result<(), String>;
    fn send(&self, terminal: &str, text: &str) -> Result<(), String>;
    /// Tells Herdr not to bring this terminal back after a restart.
    fn forget_on_restart(&self, terminal: &str) -> Result<(), String>;
    /// The last lines on the terminal's screen, as plain text.
    fn read(&self, terminal: &str) -> Result<String, String>;
    /// Presses keys in the terminal: `enter`, `esc`, ...
    fn keys(&self, terminal: &str, keys: &[&str]) -> Result<(), String>;
}

/// Lines of a screen kept for the owner to read.
pub const SCREEN_LINES: usize = 40;

/// A terminal's screen as the owner reads it: colour and cursor codes removed, blank lines at the end dropped, the last 40 lines.
pub fn screen_tail(raw: &str) -> String {
    let mut plain = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.peek() {
                // CSI: ESC [ ... final byte in @..~
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: ESC ] ... ended by BEL or ESC \
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            },
            '\r' => {}
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => plain.push(c),
        }
    }
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
    lines[end.saturating_sub(SCREEN_LINES)..end].join("\n")
}

/// The desktop app, driven through `herdr-app` (spaces and tabs) and `hc` (talking to a terminal).
/// `None` for a program that was not found: every call then says how to get Herdr.
#[derive(Debug, Clone, Default)]
pub struct HerdrApp {
    pub app: Option<std::path::PathBuf>,
    pub hc: Option<std::path::PathBuf>,
}

impl HerdrApp {
    /// The programs as `find_program` finds them: a setting, the PATH, then their usual install folders.
    pub fn found(app_setting: Option<String>, hc_setting: Option<String>) -> HerdrApp {
        let named = hc_setting.as_deref().is_some_and(|s| !s.trim().is_empty());
        let core = usual_folders("herdr-core");
        // On a Mac the same program is also installed under its long name.
        let hc = find_program(hc_setting, "hc", &core).or_else(|| (!cfg!(windows) && !named).then(|| find_program(None, "herdr-core", &core)).flatten());
        HerdrApp { app: find_program(app_setting, "herdr-app", &usual_folders("herdr-app")), hc }
    }
    fn app(&self) -> Result<std::path::PathBuf, String> {
        self.app.clone().ok_or_else(|| GET_HERDR.to_string())
    }
    fn hc(&self) -> Result<std::path::PathBuf, String> {
        self.hc.clone().ok_or_else(|| GET_HERDR.to_string())
    }
    fn app_do(&self, command: &str, args: serde_json::Value) -> Result<String, String> {
        run(self.app()?, &["do", command, &args.to_string()])
    }
}

/// The usual install folders of a Herdr program on this machine.
pub fn usual_folders(folder: &str) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(std::path::PathBuf::from(base).join("Programs").join(folder));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(std::path::PathBuf::from(&home).join(".herdr").join("bin"));
        dirs.push(std::path::PathBuf::from(home).join(".local").join("bin"));
    }
    if !cfg!(windows) {
        dirs.extend(mac_folders(folder, std::env::var_os("HOME").as_deref().map(std::path::Path::new)));
    }
    dirs
}

/// Where a Mac keeps them: Homebrew's folders, and for the desktop app's programs the app itself. The terminal version
/// is never looked for inside the app: the disk ignores capitals, so the app's own `Herdr` would pass for `herdr`.
pub fn mac_folders(folder: &str, home: Option<&std::path::Path>) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![std::path::PathBuf::from("/opt/homebrew/bin"), std::path::PathBuf::from("/usr/local/bin")];
    if folder != "herdr" {
        let apps = home.map(|h| h.join("Applications")).into_iter().chain([std::path::PathBuf::from("/Applications")]);
        dirs.extend(apps.map(|a| a.join("Herdr.app").join("Contents").join("MacOS")));
    }
    dirs
}

/// A program by name: the setting when it is set (and the file is there), else the first match on PATH, else in `usual`.
pub fn find_program(setting: Option<String>, name: &str, usual: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    if let Some(set) = setting.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let p = std::path::PathBuf::from(set);
        return p.is_file().then_some(p);
    }
    let names: Vec<String> = if cfg!(windows) { vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()] } else { vec![name.to_string()] };
    let path: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|v| std::env::split_paths(&v).collect()).unwrap_or_default();
    path.iter().chain(usual).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// Herdr answers in well under a second; this only stops a hung program from hanging every `unpack` with it.
const HERDR_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

pub(crate) fn run(program: std::path::PathBuf, args: &[&str]) -> Result<String, String> {
    run_for(program, args, HERDR_LIMIT)
}

/// Runs a program and returns what it printed; a failure carries its own message. Gives up after `limit`.
pub(crate) fn run_for(program: std::path::PathBuf, args: &[&str], limit: std::time::Duration) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut command = std::process::Command::new(&program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash per call
    }
    let mut child = command.spawn().map_err(|e| format!("{}: {e}", program.display()))?;
    // Read both pipes on their own threads so a chatty program cannot fill one and stall.
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).trim().to_string()
        })
    };
    let out = reader(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = reader(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} did not answer in {} s", program.display(), limit.as_secs().max(1)));
            }
            None => std::thread::sleep(std::time::Duration::from_millis(15)),
        }
    };
    let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        return Ok(stdout);
    }
    let said = if stdout.is_empty() { stderr } else { stdout };
    Err(serde_json::from_str::<serde_json::Value>(&said).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or(said))
}

/// How long a failed `list` is remembered, so a poll does not start a program every few seconds while Herdr is down.
pub const DOWN_FOR: std::time::Duration = std::time::Duration::from_secs(30);

/// The last failed `list` and when it happened. One per Herdr program kind.
pub struct DownMemory(std::sync::Mutex<Option<(std::time::Instant, String)>>);

impl Default for DownMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl DownMemory {
    pub const fn new() -> DownMemory {
        DownMemory(std::sync::Mutex::new(None))
    }
    /// The remembered error while it is younger than `DOWN_FOR` at `now`.
    pub fn remembered(&self, now: std::time::Instant) -> Option<String> {
        let kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.as_ref().filter(|(at, _)| now.saturating_duration_since(*at) < DOWN_FOR).map(|(_, e)| e.clone())
    }
    pub fn remember(&self, now: std::time::Instant, error: &str) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, error.to_string()));
    }
    pub fn clear(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    /// Runs `ask` unless Herdr was found down a moment ago; keeps the failure, or forgets it on success.
    pub fn through<T>(&self, ask: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        if let Some(error) = self.remembered(std::time::Instant::now()) {
            return Err(error);
        }
        match ask() {
            Ok(v) => {
                self.clear();
                Ok(v)
            }
            Err(e) => {
                self.remember(std::time::Instant::now(), &e);
                Err(e)
            }
        }
    }
}

static APP_DOWN: DownMemory = DownMemory::new();

impl Herdr for HerdrApp {
    fn list(&self) -> Result<Vec<HSpace>, String> {
        let program = self.app()?;
        APP_DOWN.through(|| run(program, &["ls"]).and_then(|text| parse_list(&text)).map_err(|e| format!("{OPEN_HERDR} ({e})")))
    }
    fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<Started, String> {
        parse_started(&self.app_do("space.new", space_new_args(name, folder, tab, argv))?)
    }
    fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<Started, String> {
        parse_started(&self.app_do("tab.new", tab_new_args(space_id, name, folder, argv))?)
    }
    fn close_tab(&self, tab_id: &str) -> Result<(), String> {
        self.app_do("tab.close", close_args(tab_id)).map(|_| ())
    }
    fn close_space(&self, space_id: &str) -> Result<(), String> {
        self.app_do("space.close", close_args(space_id)).map(|_| ())
    }
    fn focus(&self, terminal: &str) -> Result<(), String> {
        self.app_do("agent.focus", serde_json::json!({"terminal": terminal})).map(|_| ())
    }
    fn send(&self, terminal: &str, text: &str) -> Result<(), String> {
        run(self.hc()?, &["send", terminal, text]).map(|_| ())
    }
    fn forget_on_restart(&self, terminal: &str) -> Result<(), String> {
        run(self.hc()?, &["keep", terminal, "--off"]).map(|_| ())
    }
    fn read(&self, terminal: &str) -> Result<String, String> {
        run(self.hc()?, &["read", terminal]).map(|text| screen_tail(&text))
    }
    fn keys(&self, terminal: &str, keys: &[&str]) -> Result<(), String> {
        let args: Vec<&str> = ["keys", terminal].into_iter().chain(keys.iter().copied()).collect();
        run(self.hc()?, &args).map(|_| ())
    }
}

/// A stand-in that behaves like the app's window list, for tests.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) mod fake {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct FakeHerdr {
        pub spaces: RefCell<Vec<HSpace>>,
        pub calls: RefCell<Vec<String>>,
        pub down: Cell<bool>,
        /// Makes `new_space` and `new_tab` fail, as when Herdr rejects a command.
        pub fail_new: Cell<bool>,
        pub fail_send: Cell<bool>,
        /// What `read` returns for any terminal.
        pub screen: RefCell<String>,
        /// When a `send` or `keys` call starts with the first text, the screen becomes the second, as a program reacting to it.
        /// Each one fires once, the first that matches, in the order given.
        pub triggers: RefCell<Vec<(String, String)>>,
        next: Cell<u32>,
    }

    impl FakeHerdr {
        fn up(&self) -> Result<(), String> {
            if self.down.get() { Err(HERDR_DOWN.to_string()) } else { Ok(()) }
        }
        fn may_start(&self) -> Result<(), String> {
            if self.fail_new.get() { Err("Herdr refused the command".to_string()) } else { self.up() }
        }
        fn n(&self) -> u32 {
            self.next.set(self.next.get() + 1);
            self.next.get()
        }
        fn tab(&self, name: &str) -> (HTab, Started) {
            let n = self.n();
            let term = HTerm { terminal: format!("t{n}"), pane: format!("p{n}"), status: Some("idle".into()), app: Some("claude-code".into()), ..Default::default() };
            let started = Started { space: String::new(), tab: format!("tb{n}"), terminal: term.terminal.clone() };
            (HTab { id: format!("tb{n}"), name: name.to_string(), terminals: vec![term] }, started)
        }
        /// Changes one terminal's status or app, as the real app would report it.
        pub fn set_terminal(&self, terminal: &str, status: Option<&str>, app: Option<&str>) {
            for t in self.spaces.borrow_mut().iter_mut().flat_map(|s| s.tabs.iter_mut()).flat_map(|t| t.terminals.iter_mut()) {
                if t.terminal == terminal {
                    t.status = status.map(String::from);
                    t.app = app.map(String::from);
                }
            }
        }
        fn logged(&self, call: String) {
            let hit = self.triggers.borrow().iter().position(|(on, _)| call.starts_with(on.as_str()));
            if let Some(i) = hit {
                let (_, screen) = self.triggers.borrow_mut().remove(i);
                *self.screen.borrow_mut() = screen;
            }
            self.calls.borrow_mut().push(call);
        }
        pub fn called(&self, prefix: &str) -> usize {
            self.calls.borrow().iter().filter(|c| c.starts_with(prefix)).count()
        }
    }

    impl Herdr for FakeHerdr {
        fn list(&self) -> Result<Vec<HSpace>, String> {
            self.up()?;
            Ok(self.spaces.borrow().clone())
        }
        fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<Started, String> {
            self.may_start()?;
            self.calls.borrow_mut().push(format!("new_space {name} | {folder} | {tab} | {}", argv.join(" ")));
            let (t, started) = self.tab(tab);
            let id = format!("sp{}", self.n());
            self.spaces.borrow_mut().push(HSpace { id: id.clone(), name: name.to_string(), folder: folder.to_string(), tabs: vec![t] });
            Ok(Started { space: id, ..started })
        }
        fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<Started, String> {
            self.may_start()?;
            self.calls.borrow_mut().push(format!("new_tab {space_id} | {name} | {folder} | {}", argv.join(" ")));
            let (t, started) = self.tab(name);
            let mut spaces = self.spaces.borrow_mut();
            let space = spaces.iter_mut().find(|s| s.id == space_id).ok_or("no such space")?;
            space.tabs.push(t);
            Ok(Started { space: space_id.to_string(), ..started })
        }
        fn close_tab(&self, tab_id: &str) -> Result<(), String> {
            self.up()?;
            self.calls.borrow_mut().push(format!("close_tab {tab_id}"));
            for s in self.spaces.borrow_mut().iter_mut() {
                s.tabs.retain(|t| t.id != tab_id);
            }
            Ok(())
        }
        fn close_space(&self, space_id: &str) -> Result<(), String> {
            self.up()?;
            self.calls.borrow_mut().push(format!("close_space {space_id}"));
            self.spaces.borrow_mut().retain(|s| s.id != space_id);
            Ok(())
        }
        fn focus(&self, terminal: &str) -> Result<(), String> {
            self.up()?;
            self.calls.borrow_mut().push(format!("focus {terminal}"));
            Ok(())
        }
        fn send(&self, terminal: &str, text: &str) -> Result<(), String> {
            self.up()?;
            if self.fail_send.get() {
                return Err("Herdr could not reach the terminal".to_string());
            }
            self.logged(format!("send {terminal} {text}"));
            Ok(())
        }
        fn forget_on_restart(&self, terminal: &str) -> Result<(), String> {
            self.up()?;
            self.calls.borrow_mut().push(format!("forget {terminal}"));
            Ok(())
        }
        fn read(&self, terminal: &str) -> Result<String, String> {
            self.up()?;
            self.calls.borrow_mut().push(format!("read {terminal}"));
            Ok(screen_tail(&self.screen.borrow()))
        }
        fn keys(&self, terminal: &str, keys: &[&str]) -> Result<(), String> {
            self.up()?;
            self.logged(format!("keys {terminal} {}", keys.join(" ")));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"spaces":[{"id":"s-1","name":"Atlas","folder":"C:\\work\\atlas","machine":null,"active":true,
      "tabs":[{"id":"tab-1","name":"fix the importer","active":true,"settled":true,
        "terminals":[{"terminal":"term-1","pane":"pane-1","status":"idle","app":"claude-code","name":null,"sub_agents":[]}]},
       {"id":"tab-2","name":"shell","active":false,"settled":true,
        "terminals":[{"terminal":"term-2","pane":"pane-2","status":null,"app":null,"name":null,"sub_agents":[]}]}]},
      {"id":"s-2","name":"Beacon","folder":"C:\\work","machine":null,"active":false,"tabs":[]}],
      "recent":[{"name":"Atlas","folder":"C:\\work\\atlas"}]}"#;

    #[test]
    fn parse_list_reads_the_app_output() {
        let spaces = parse_list(SAMPLE).unwrap();
        assert_eq!(spaces.len(), 2);
        assert_eq!((spaces[0].id.as_str(), spaces[0].name.as_str(), spaces[0].tabs.len()), ("s-1", "Atlas", 2));
        let term = &spaces[0].tabs[0].terminals[0];
        assert_eq!((term.terminal.as_str(), term.pane.as_str(), term.status.as_deref(), term.app.as_deref()), ("term-1", "pane-1", Some("idle"), Some("claude-code")));
        assert_eq!(spaces[0].tabs[1].terminals[0].app, None);
        assert!(spaces[1].tabs.is_empty());
        assert!(parse_list("{\"error\":\"no window\"}").unwrap_err().contains("no window"));
        assert!(parse_list("not json").is_err());
        let sparse = r#"{"spaces":[{"id":"s","name":"n","tabs":[{"id":"t","name":null,"terminals":[{"terminal":"term-9","pane":null}]}]}]}"#;
        assert_eq!(parse_list(sparse).unwrap()[0].tabs[0].terminals[0].terminal, "term-9", "a missing detail must not look like Herdr being down");
    }

    #[test]
    fn parse_started_reads_a_new_terminal_or_the_error() {
        // What the app prints for both space.new and tab.new.
        let printed = "{\n  \"space\": \"sp7\",\n  \"tab\": \"tb9\",\n  \"terminal\": \"t9\"\n}";
        assert_eq!(parse_started(printed).unwrap(), Started { space: "sp7".into(), tab: "tb9".into(), terminal: "t9".into() });
        assert_eq!(parse_started("{\"error\":\"no such space\"}").unwrap_err(), "no such space");
        assert!(parse_started("{\"pane\":\"p9\"}").is_err(), "an answer without a terminal is not a start");
        assert!(parse_started("").is_err());
    }

    #[test]
    fn a_failed_list_is_remembered_for_thirty_seconds() {
        let memory = DownMemory::new();
        let t0 = std::time::Instant::now();
        assert_eq!(memory.remembered(t0), None);
        memory.remember(t0, "Herdr is not running");
        assert_eq!(memory.remembered(t0 + std::time::Duration::from_secs(29)).as_deref(), Some("Herdr is not running"));
        assert_eq!(memory.remembered(t0 + DOWN_FOR), None, "forgotten once 30 s have passed");
        memory.remember(t0, "down");
        memory.clear();
        assert_eq!(memory.remembered(t0), None, "a success clears it");
    }

    #[test]
    fn a_remembered_failure_spawns_nothing() {
        let memory = DownMemory::new();
        let mut asked = 0;
        assert_eq!(memory.through(|| { asked += 1; Err::<(), _>("down".to_string()) }), Err("down".to_string()));
        assert_eq!(memory.through(|| { asked += 1; Ok(()) }), Err("down".to_string()));
        assert_eq!(asked, 1);
        memory.clear();
        assert_eq!(memory.through(|| { asked += 1; Ok(()) }), Ok(()));
        assert_eq!(asked, 2);
    }

    #[test]
    fn a_mac_looks_in_homebrew_and_inside_the_app_but_not_there_for_the_terminal_version() {
        let home = std::path::Path::new("/Users/sam");
        let core = mac_folders("herdr-core", Some(home));
        assert!(core.contains(&"/opt/homebrew/bin".into()) && core.contains(&"/usr/local/bin".into()));
        assert!(core.contains(&home.join("Applications").join("Herdr.app").join("Contents").join("MacOS")));
        assert!(mac_folders("herdr", Some(home)).iter().all(|d| !d.to_string_lossy().contains("Herdr.app")));
    }

    #[test]
    fn a_program_that_hangs_is_given_up_on() {
        let started = std::time::Instant::now();
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("powershell", &["-NoProfile", "-Command", "Start-Sleep -Seconds 20"]) } else { ("sleep", &["20"]) };
        let err = run_for(std::path::PathBuf::from(program), args, std::time::Duration::from_millis(700)).unwrap_err();
        assert!(err.contains("did not answer"), "{err}");
        assert!(started.elapsed() < std::time::Duration::from_secs(8));
        assert_eq!(run_for(std::path::PathBuf::from("git"), &["--version"], std::time::Duration::from_secs(20)).map(|v| v.starts_with("git version")), Ok(true));
    }

    #[test]
    fn a_screen_is_plain_text_and_its_last_40_lines() {
        let raw = "\u{1b}[1;32mDo you want to proceed?\u{1b}[0m\r\n\u{1b}]0;title\u{7}\u{276f} 1. Yes\n  2. No\u{1b}[K\n\n   \n";
        assert_eq!(screen_tail(raw), "Do you want to proceed?\n\u{276f} 1. Yes\n  2. No");
        let many: String = (1..=60).map(|i| format!("line {i}\n")).collect();
        let tail = screen_tail(&many);
        assert_eq!((tail.lines().count(), tail.lines().next(), tail.lines().last()), (40, Some("line 21"), Some("line 60")));
        assert_eq!(screen_tail(""), "");
        assert_eq!(screen_tail("a\u{1b}]8;;http://x\u{1b}\\b"), "ab", "a link code ended by ESC \\");
    }

    #[test]
    fn command_objects_never_take_the_view() {
        let argv = vec!["powershell".to_string(), "-Command".to_string(), "claude 'a b'".to_string()];
        let v = space_new_args("Atlas", "C:/work", "fix it", &argv);
        assert_eq!(v, serde_json::json!({"name": "Atlas", "folder": "C:/work", "tab": "fix it", "argv": argv, "focus": false}));
        let v = tab_new_args("s-1", "fix it", "C:/work", &argv);
        assert_eq!(v, serde_json::json!({"space": "s-1", "name": "fix it", "folder": "C:/work", "argv": argv, "focus": false}));
        assert_eq!(close_args("tab-1"), serde_json::json!({"id": "tab-1", "confirmed": true}));
    }
}
