//! The `unpack` command: the record, from a terminal or a Claude Code session.

use crate::models::Status;
use crate::record::brief::build_brief_for;
use crate::record::herdr::Herdr;
use crate::record::goals;
use crate::record::hooks;
use crate::record::session::{self, Opened};
use crate::record::trees;
use crate::record::search::{find_tasks, search};
use crate::record::store::{self, Entry, EntryKind, GuideStep, NewEntry, Side, TaskRecord, WorkState};
use crate::record::paths::{absolutize, full_path};
use crate::record::{cfg_get, cfg_set};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Ctx<'a> {
    pub conn: &'a Connection,
    pub herdr: &'a dyn Herdr,
    /// The task this session works on (`UNPACK_TASK`), if any.
    pub task_env: Option<String>,
    /// The in-app front desk this command runs for (`UNPACK_DESK`), if any.
    pub desk_env: Option<String>,
    /// The rules a task session was started under (`UNPACK_RULES`); unset for sessions opened before rules 2.
    pub rules_env: Option<String>,
    pub data_dir: PathBuf,
    pub cwd: PathBuf,
    /// What was piped in; only the hook commands read it.
    pub stdin: Option<String>,
}

pub struct Out {
    pub code: i32,
    pub text: String,
}

/// What a command answers: words for a person, and the same as data for `--json`.
pub(crate) struct Reply {
    pub text: String,
    pub data: Value,
}

impl Reply {
    pub fn new(text: impl Into<String>, data: Value) -> Reply {
        Reply { text: text.into(), data }
    }
}

const USAGE: &str = "Commands: new, find, search, status, show, note, stand, step add|done|list, ask, draft, report, guide, answer, tell, inbox, wait, \
file add, source add, watch add|done|list|checked, achieve, goal add|list|link|done|drop, achievement draft|import, config get|set, profile show|add, brief, recall, open, account, park, close, hold, move, space list|rename, schedule suggest|list, listen suggest|list, sweep, tree add|done. \
Add --help to any of them to see how it is used.";

/// How each command is used, for `unpack <command> --help`.
const VERB_USAGE: [(&str, &str); 40] = [
    ("new", "unpack new --space <space> --title \"<the outcome asked for>\" [\"<the ask in full>\"] [--source <source id>] [--later] [--new-space]\nStarts the task's session by itself and hands it the ask: do not `tell` the same ask again. --later adds it without starting.\nRun `unpack space list` first; --new-space only when no space fits."),
    ("find", "unpack find <words>"),
    ("search", "unpack search <words>"),
    ("status", "unpack status"),
    ("show", "unpack show [<task>] [--full]"),
    ("note", "unpack note finding|decision|progress|checkpoint \"<text>\" [--why \"<reason>\"] [--replaces \"<what it was before>\"]"),
    ("stand", "unpack stand \"<where it stands>\" [--next \"<next step>\"]"),
    ("step", "unpack step add \"<step>\" | unpack step done \"<text or number>\" | unpack step list"),
    ("ask", "unpack ask \"<the question, one or two sentences>\" [--context \"<what the owner needs to know to answer>\"] --options \"A | B\" [--recommend \"A\"]\nUse --open instead of --options when there are no fixed answers. One decision per question."),
    ("report", "unpack report \"<2-4 sentences: what was done, what the owner should look at or do next>\" [--outcome done|partly|blocked] [--did \"<one thing done>\"]... [--check \"<what the owner should look at or do>\"]... [--link \"<title> | <url>\"]... [--file <path>]..."),
    ("draft", "unpack draft --via teams|email|c2c|jira|<other> --to \"<name>\" [--to ...] [--where \"<chat, channel or thread>\"] [--subject \"<subject>\"] (--body-file <path> | \"<message>\") [--file <path>]... [--files-by owner|session] [--about \"<one line: what this is for>\"]\nShows the owner a message before it leaves in their name. Write it exactly as it will be sent; use --body-file for anything longer than one line.\n--files-by owner (the default): the owner attaches the files by hand. session: you attach them yourself."),
    ("guide", "unpack guide \"<title>\" --step \"<one action>\" [--cmd \"<exact command>\"] [--link \"<url>\"] --step \"...\"\n1 to 8 steps; --cmd and --link belong to the step before them."),
    ("answer", "unpack answer <question id> \"<answer>\""),
    ("tell", "unpack tell <task> \"<what to pass on>\" [--source <source id>]"),
    ("inbox", "unpack inbox"),
    ("wait", "unpack wait --timeout 1 (a task session, when told something arrived) | unpack wait --desk [<task>...] [--timeout <seconds>]"),
    ("file", "unpack file add <path> --title \"<title>\" [--summary \"<one line>\"]"),
    ("source", "unpack source add --kind <chat|email|transcript|typed> [--sender S] (--file P | --text T)"),
    ("watch", "unpack watch add \"<what>\" [--kind K] [--ref R] | watch done <id> [--dropped] | watch list [--task ref] | watch checked"),
    ("achieve", "unpack achieve \"<what was achieved>\" [--background \"<the problem before>\"] [--value \"<what it gave>\"]\nNotes a win for the task: evidence for an achievement, not shown as one."),
    ("goal", "unpack goal add \"<title>\" --aim \"<what it will help>\" [--task <task>]... [--started YYYY-MM-DD] [--active] | goal list [--all] | goal link <goal> --task <task>... | goal done <goal> | goal drop <goal>\n<goal> is its id or a unique part of its title. A goal is a big piece of work, more than one task; it is offered to the owner unless --active. A front desk command."),
    ("achievement", "unpack achievement draft --title \"<one line>\" --summary \"<2-3 sentences>\" [--goal <goal>] [--problem \"...\"] [--did \"<one thing done>\"]... [--result \"...\"] [--helped \"<who>\"] [--metric \"<label>=<value> <unit> [before=<n>]\"]... [--link \"<title> | <url>\"]... [--from YYYY-MM-DD] [--to YYYY-MM-DD] | unpack achievement import <file.json> [--keep]\nDrafts are offered to the owner; --keep on import keeps them at once. A front desk command."),
    ("config", "unpack config get|set|unset record.<key> [<value>]"),
    ("profile", "unpack profile show | unpack profile add \"<one lasting fact about how the owner works>\""),
    ("brief", "unpack brief [<task>]"),
    ("recall", "unpack recall <words>"),
    ("open", "unpack open <task> [--account <account>] [--resume <session>]"),
    ("account", "unpack account <task> --to <login>\nMoves the task's idle session to another login, in place. Owner use: run it in a terminal."),
    ("park", "unpack park <task>"),
    ("close", "unpack close <task> [--dropped]"),
    ("hold", "unpack hold <task> [--off]"),
    ("move", "unpack move <task> --space <space> [--new-space]"),
    ("space", "unpack space list | unpack space rename \"<old name>\" \"<new name>\""),
    ("sweep", "unpack sweep [--force]"),
    ("tree", "unpack tree add <repository folder> [--branch B] | unpack tree done"),
    ("suggest", "unpack suggest --space <space> --title \"<title>\" \"<the ask, and who it is from>\""),
    ("schedule", "unpack schedule suggest --title \"<short name>\" (--every 30m|2h | --daily 08:30 [--weekdays]) \"<what to do each time>\" | unpack schedule list\nOffers something to happen regularly; the owner decides. A front desk command."),
    ("listen", "unpack listen suggest --source teams|email --title \"<short name>\" [--person \"<name>\"]... [--word \"<word>\"]... [--every 5m] [\"<what to do with the messages>\"] | unpack listen list\nOffers to watch for new messages and wake a front desk; the owner decides. A front desk command."),
    ("import", "unpack import <file.json> [--session <id>] [--account <account>] [--skip 2,5]"),
    ("hook", "unpack hook session-start|stop (run by Claude Code itself)"),
];

const SWITCHES: [&str; 13] = ["--later", "--json", "--full", "--desk", "--dropped", "--force", "--open", "--new-space", "--off", "--weekdays", "--active", "--all", "--keep"];
/// Options that take a value. Any other `--word` is part of the text.
const VALUE_FLAGS: [&str; 14] = ["space", "title", "task", "why", "replaces", "next", "source", "kind", "sender", "file", "text", "ref", "summary", "timeout"];
const MORE_VALUE_FLAGS: [&str; 16] = ["to", "background", "value", "account", "branch", "session", "skip", "options", "resume", "context", "recommend", "step", "cmd", "link", "every", "daily"];
const GOAL_VALUE_FLAGS: [&str; 9] = ["goal", "aim", "started", "problem", "did", "result", "helped", "metric", "from"];
const WORK_VALUE_FLAGS: [&str; 11] = ["person", "word", "via", "where", "subject", "body-file", "files-by", "about", "outcome", "did", "check"];
const POLL: Duration = Duration::from_secs(2);
/// A task session's `unpack wait` never waits longer than this: it is run after being told something arrived.
const TASK_WAIT_MAX: u64 = 5;
const NOTHING_NEW: &str = "Nothing new. Do not wait in the background any more; you are told when something arrives.";

const QUESTION_MAX: usize = 280;
const CONTEXT_MAX: usize = 1200;
const OPTIONS_MAX: usize = 5;
const OPTION_MAX: usize = 60;
const REPORT_MAX: usize = 700;
const GUIDE_STEPS_MAX: usize = 8;
const STEP_MAX: usize = 200;
const DRAFT_MAX: usize = 8000;
const DID_MAX: usize = 6;
const CHECK_MAX: usize = 4;
const REPORT_LINE_MAX: usize = 200;

/// The rules a session opened now is briefed with. The launch script sets `UNPACK_RULES` to it.
pub const RULES_VERSION: u32 = 3;
/// Sessions briefed with rules older than this work as 0.6.0 did.
const LEGACY_BELOW: u32 = 2;
/// From these rules on, `ask` refuses to carry a message to send.
const DRAFT_RULES: u32 = 3;
/// What 0.6.0 said after `unpack ask`; sessions it opened still keep a waiter running.
const ASKED_V1: &str = "Asked. Keep `unpack wait` running; the answer arrives there.";
/// A 0.6.0 session's waiter waits this long unless told otherwise.
const WAIT_V1: Duration = Duration::from_secs(12 * 3600);
/// How often a 0.6.0 waiter tells the app it is alive.
const STAMP_EVERY: Duration = Duration::from_secs(5);

/// True when this command runs for a task session that was started before rules 2 (by version 0.6.0): it has
/// `UNPACK_TASK` but not `UNPACK_RULES` = 2 or higher. Such a session was briefed under the old rules and keeps
/// working by them: `ask`, `report`, `wait`, the hooks and the brief behave for it as they did in 0.6.0.
/// A front desk is never legacy: it gets its rules as arguments every time it starts.
pub fn legacy_session(task_env: Option<&str>, desk_env: Option<&str>, rules_env: Option<&str>) -> bool {
    let rules = rules_number(rules_env);
    task_env.is_some_and(|t| !t.trim().is_empty()) && desk_env.is_none_or(|d| d.trim().is_empty()) && rules < LEGACY_BELOW
}

fn rules_number(rules_env: Option<&str>) -> u32 {
    rules_env.and_then(|r| r.trim().parse::<u32>().ok()).unwrap_or(0)
}

fn legacy(ctx: &Ctx) -> bool {
    legacy_session(ctx.task_env.as_deref(), ctx.desk_env.as_deref(), ctx.rules_env.as_deref())
}

pub(crate) struct Args {
    pub pos: Vec<String>,
    flags: HashMap<String, String>,
    /// Every option with a value, in the order given (for options that repeat).
    order: Vec<(String, String)>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Args, String> {
        let (mut pos, mut flags, mut order, mut i) = (Vec::new(), HashMap::new(), Vec::new(), 0);
        while i < args.len() {
            let a = &args[i];
            match a.strip_prefix("--").filter(|n| !n.is_empty()) {
                Some(name) if SWITCHES.contains(&a.as_str()) => {
                    flags.insert(name.to_string(), "1".to_string());
                }
                Some(name) if VALUE_FLAGS.contains(&name) || MORE_VALUE_FLAGS.contains(&name) || GOAL_VALUE_FLAGS.contains(&name) || WORK_VALUE_FLAGS.contains(&name) => {
                    let value = args.get(i + 1).ok_or_else(|| format!("{a} needs a value."))?;
                    flags.insert(name.to_string(), value.clone());
                    order.push((name.to_string(), value.clone()));
                    i += 1;
                }
                _ => pos.push(a.clone()),
            }
            i += 1;
        }
        Ok(Args { pos, flags, order })
    }
    pub fn flag(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }
    /// Every value of an option that can be given more than once, in order.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.order.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str()).collect()
    }
    pub fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }
    pub fn at(&self, i: usize, what: &str) -> Result<&str, String> {
        self.pos.get(i).map(String::as_str).ok_or_else(|| format!("Give {what}."))
    }
    /// The words from position `from` on, as one text.
    pub fn text(&self, from: usize) -> Result<String, String> {
        let t = self.pos.get(from..).unwrap_or(&[]).join(" ");
        if t.trim().is_empty() { Err("Give the text.".to_string()) } else { Ok(t) }
    }
}

/// What `unpack <verb> --help` prints.
pub(crate) fn verb_help(verb: Option<&str>) -> String {
    match verb.and_then(|v| VERB_USAGE.iter().find(|(name, _)| *name == v)) {
        Some((_, usage)) => format!("Usage: {usage}"),
        None => USAGE.to_string(),
    }
}

pub fn run(ctx: &Ctx, args: &[String]) -> Out {
    let as_json = args.iter().any(|a| a == "--json");
    // Asking how a command is used never writes anything.
    if args.iter().any(|a| a == "--help" || a == "-h") {
        let text = verb_help(args.first().map(String::as_str));
        return if as_json { Out { code: 0, text: json!({"ok": true, "usage": text}).to_string() } } else { Out { code: 0, text } };
    }
    match Args::parse(args).and_then(|a| dispatch(ctx, &a)) {
        Ok(reply) if as_json => {
            let mut data = reply.data;
            if let Some(map) = data.as_object_mut() {
                map.insert("ok".to_string(), json!(true));
            }
            Out { code: 0, text: data.to_string() }
        }
        Ok(reply) => Out { code: 0, text: reply.text },
        Err(e) if as_json => Out { code: 1, text: json!({"ok": false, "error": e}).to_string() },
        Err(e) => Out { code: 1, text: e },
    }
}

/// Commands only the front desk may run. A task session asks the owner instead.
const DESK_ONLY: [&str; 13] = ["new", "answer", "tell", "open", "park", "close", "sweep", "import", "hold", "move", "account", "goal", "achievement"];

fn dispatch(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let command = a.pos.first().map(String::as_str).unwrap_or("");
    let sets_config = command == "config" && matches!(a.pos.get(1).map(String::as_str), Some("set" | "unset"));
    let renames_space = command == "space" && a.pos.get(1).map(String::as_str) == Some("rename");
    let adds_to_profile = command == "profile" && a.pos.get(1).map(String::as_str) == Some("add");
    let suggests_schedule = command == "schedule" && a.pos.get(1).map(String::as_str) == Some("suggest");
    let suggests_listener = command == "listen" && a.pos.get(1).map(String::as_str) == Some("suggest");
    if ctx.task_env.is_some() && (DESK_ONLY.contains(&command) || sets_config || renames_space || adds_to_profile || suggests_schedule || suggests_listener) {
        return Err(format!("`{command}` is a front desk command; a task session cannot run it. Need something from the owner? unpack ask \"<question>\""));
    }
    // A front desk in the app reads mail and messages; what it reads must never be able to change what it is allowed to do.
    if ctx.desk_env.is_some() && sets_config {
        return Err("Settings are changed by the owner, in a terminal: a front desk in the app cannot run `config set`.".to_string());
    }
    match a.pos.first().map(String::as_str) {
        Some("new") => cmd_new(ctx, a),
        Some("find") => cmd_find(ctx, a),
        Some("search") => cmd_search(ctx, a),
        Some("status") => cmd_status(ctx),
        Some("show") => cmd_show(ctx, a),
        Some("note") => cmd_note(ctx, a),
        Some("stand") => cmd_stand(ctx, a),
        Some("ask") => cmd_ask(ctx, a),
        Some("report") => cmd_report(ctx, a),
        Some("draft") => cmd_draft(ctx, a),
        Some("guide") => cmd_guide(ctx, a),
        Some("step") => cmd_step(ctx, a),
        Some("hold") => cmd_hold(ctx, a),
        Some("move") => cmd_move(ctx, a),
        Some("space") => cmd_space(ctx, a),
        Some("answer") => cmd_answer(ctx, a),
        Some("tell") => cmd_tell(ctx, a),
        Some("inbox") => cmd_inbox(ctx),
        Some("wait") => cmd_wait(ctx, a),
        Some("file") => cmd_file(ctx, a),
        Some("source") => cmd_source(ctx, a),
        Some("watch") => cmd_watch(ctx, a),
        Some("achieve") => cmd_achieve(ctx, a),
        Some("goal") => cmd_goal(ctx, a),
        Some("achievement") => cmd_achievement(ctx, a),
        Some("config") => cmd_config(ctx, a),
        Some("profile") => cmd_profile(ctx, a),
        Some("brief") => cmd_brief(ctx, a),
        Some("hook") => cmd_hook(ctx, a),
        Some("recall") => cmd_recall(ctx, a),
        Some("open") => cmd_open(ctx, a),
        Some("account") => cmd_account(ctx, a),
        Some("park") => cmd_park(ctx, a),
        Some("close") => cmd_close(ctx, a),
        Some("sweep") => cmd_sweep(ctx, a),
        Some("import") => cmd_import(ctx, a),
        Some("suggest") => cmd_suggest(ctx, a),
        Some("schedule") => cmd_schedule(ctx, a),
        Some("listen") => cmd_listen(ctx, a),
        Some("tree") => cmd_tree(ctx, a),
        Some(other) => Err(format!("Unknown command {other:?}. {USAGE}")),
        None => Err(USAGE.to_string()),
    }
}

// ---- shared helpers ----

/// The task a command is about: `--task <ref>`, else the session's own task.
pub(crate) fn task_of(ctx: &Ctx, a: &Args) -> Result<TaskRecord, String> {
    match a.flag("task").or(ctx.task_env.as_deref()) {
        Some(reference) => store::resolve_task(ctx.conn, reference),
        None => Err("No task: pass --task <ref>, or run this inside a task session.".to_string()),
    }
}

fn own_session(ctx: &Ctx, rec: &TaskRecord) -> Result<Option<String>, String> {
    if ctx.task_env.is_none() {
        return Ok(None);
    }
    Ok(store::live_session(ctx.conn, &rec.task.id)?.map(|s| s.id))
}

pub(crate) fn label(rec: &TaskRecord) -> String {
    format!("{} › {}", rec.space.as_ref().map(|s| s.name.as_str()).unwrap_or("(no space)"), rec.task.title)
}

/// The task's state in a word or two. `session` is what Herdr says its live session is doing, when Herdr answered.
pub(crate) fn state_word(rec: &TaskRecord, session: Option<&str>) -> &'static str {
    match (rec.task.status, rec.work_state) {
        (Status::Done, _) => "done",
        (Status::Dropped, _) => "dropped",
        _ if rec.on_hold => "on hold",
        (_, WorkState::Running) => match session {
            Some("working") => "working",
            Some("idle") => "idle",
            Some("blocked") => "stuck in its terminal",
            Some("starting") => "starting",
            _ => "running",
        },
        (_, WorkState::Parked) => "parked",
        (_, WorkState::NeedsYou) => "needs you",
        (_, WorkState::None) if rec.start_wanted.is_some() => "starting",
        (_, WorkState::None) => "not started",
    }
}

/// What each live session is doing, by task id; empty when Herdr does not answer.
fn session_states(ctx: &Ctx) -> HashMap<String, &'static str> {
    let Ok(spaces) = ctx.herdr.list() else { return HashMap::new() };
    crate::record_view::session_states(&store::live_sessions(ctx.conn).unwrap_or_default(), &spaces, chrono::Utc::now())
}

fn short(id: &str) -> &str {
    &id[..id.len().min(8)]
}

/// The text a session writes: refused when it starts with an option this command does not know, and every file path in it made full.
fn written(ctx: &Ctx, a: &Args, from: usize) -> Result<String, String> {
    let text = a.text(from)?;
    if text.trim_start().starts_with("--") {
        let verb = a.pos.first().map(String::as_str).unwrap_or("");
        return Err(format!("The text starts with {:?}, an option `{verb}` does not know. Put the text first, in quotes.\n{}", text.split_whitespace().next().unwrap_or(""), verb_help(Some(verb))));
    }
    Ok(absolutize(&text, &ctx.cwd))
}

/// An option's text with its file paths made full.
fn written_flag(ctx: &Ctx, a: &Args, name: &str) -> Option<String> {
    a.flag(name).map(|t| absolutize(t, &ctx.cwd))
}

fn task_line(rec: &TaskRecord) -> String {
    let mut line = format!("{}  [{}]  {}", label(rec), state_word(rec, None), rec.slug);
    if !rec.stands.is_empty() {
        line.push_str(&format!("\n    {}", rec.stands));
    }
    line
}

/// Remembers which in-app front desk last handed the task something, so its answers come back to that chat.
fn stamp_desk(ctx: &Ctx, task_id: &str) -> Result<(), String> {
    match ctx.desk_env.as_deref() {
        Some(desk) => store::set_desk(ctx.conn, task_id, desk),
        None => Ok(()),
    }
}

// ---- tasks ----

/// A space must already be there unless `--new-space` says to make it (the very first space is always made).
fn known_space(ctx: &Ctx, a: &Args, space: &str) -> Result<(), String> {
    if a.has("new-space") || store::find_space(ctx.conn, space)?.is_some() {
        return Ok(());
    }
    let names: Vec<String> = store::list_spaces(ctx.conn)?.into_iter().map(|s| s.name).collect();
    if names.is_empty() {
        return Ok(());
    }
    Err(format!("There is no space called \"{}\". Spaces: {}. Use one of them, or add --new-space to make it.", space.trim(), names.join(", ")))
}

fn cmd_new(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let space = a.flag("space").ok_or("Give the space: --space <name>.")?;
    let title = a.flag("title").ok_or("Give the title: --title <title>.")?;
    known_space(ctx, a, space)?;
    // Read before the task is made, so a mistyped option leaves nothing behind.
    let ask = if a.pos.len() > 1 { written(ctx, a, 1)? } else { title.trim().to_string() };
    let rec = store::create_task(ctx.conn, space, title)?;
    store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Ask, body: &ask, why: None, replaces: None, source_id: a.flag("source"), answer_to: None, session_id: None },
    )?;
    // A new session reads the ask in its brief, so it is not handed over a second time as news.
    store::take_undelivered(ctx.conn, Side::Task, std::slice::from_ref(&rec.task.id))?;
    stamp_desk(ctx, &rec.task.id)?;
    let mut text = format!("{}  {}", rec.slug, rec.task.id);
    let mut session = None;
    if !a.has("later") {
        store::want_start(ctx.conn, &rec.task.id)?;
        let line = start_now(ctx, &rec.task.id);
        text = format!("{text}\n{line}");
        session = Some(line);
    }
    Ok(Reply::new(text, json!({"slug": rec.slug, "id": rec.task.id, "space": space, "session": session})))
}

/// One try at once for a task just made. It never fails the command: what did not start now is tried again by the app.
fn start_now(ctx: &Ctx, task_id: &str) -> String {
    let tried = store::resolve_task(ctx.conn, task_id).and_then(|rec| session::start_one(ctx.conn, ctx.herdr, &ctx.data_dir, chrono::Utc::now(), &rec));
    match tried {
        Ok(session::AutoStart::Started) => "Session: started.".to_string(),
        Ok(session::AutoStart::NoHerdr(_)) => "Session: starts as soon as Herdr is running.".to_string(),
        Ok(session::AutoStart::Skipped) => "Session: starting.".to_string(),
        Ok(session::AutoStart::Failed(e)) | Err(e) => format!("Session: not started yet ({e}). Unpack tries again."),
    }
}

fn cmd_find(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let found = find_tasks(ctx.conn, &a.text(1)?, 5)?;
    if found.is_empty() {
        return Ok(Reply::new("No task matches. Create one with: unpack new --space <space> --title <title>", json!({"tasks": []})));
    }
    let text = found.iter().map(task_line).collect::<Vec<_>>().join("\n");
    Ok(Reply::new(text, json!({"tasks": found})))
}

fn cmd_search(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let hits = search(ctx.conn, &a.text(1)?, 10)?;
    if hits.is_empty() {
        return Ok(Reply::new("Nothing in the record matches.", json!({"hits": []})));
    }
    let text = hits
        .iter()
        .map(|h| {
            let place = if h.task_title.is_empty() { String::new() } else { format!("  {} › {}", h.space, h.task_title) };
            format!("{} {}{}\n    {}", h.kind, &h.when[..h.when.len().min(10)], place, h.snippet)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Reply::new(text, json!({"hits": hits})))
}

fn cmd_status(ctx: &Ctx) -> Result<Reply, String> {
    tidy(ctx);
    let records: Vec<TaskRecord> = store::list_records(ctx.conn, false)?.into_iter().filter(|r| r.archived_at.is_none()).collect();
    let sessions = session_states(ctx);
    let mut by_space: Vec<(String, Vec<&TaskRecord>)> = Vec::new();
    for rec in &records {
        let name = rec.space.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| "(no space)".to_string());
        match by_space.iter_mut().find(|(n, _)| *n == name) {
            Some((_, list)) => list.push(rec),
            None => by_space.push((name, vec![rec])),
        }
    }
    by_space.sort_by_key(|x| x.0.to_lowercase());
    let mut lines = Vec::new();
    for (name, list) in &by_space {
        lines.push(name.clone());
        for rec in list {
            let stands = if rec.stands.is_empty() { String::new() } else { format!(" — {}", rec.stands) };
            lines.push(format!("  {}  [{}]  {}{}", rec.slug, state_word(rec, sessions.get(&rec.task.id).copied()), rec.task.title, stands));
        }
    }
    if lines.is_empty() {
        lines.push("No open tasks.".to_string());
    }
    Ok(Reply::new(lines.join("\n"), json!({"tasks": records})))
}

fn cmd_show(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = match a.pos.get(1) {
        Some(reference) => store::resolve_task(ctx.conn, reference)?,
        None => task_of(ctx, a)?,
    };
    let full = a.has("full");
    let id = &rec.task.id;
    let questions = store::open_questions(ctx.conn, Some(id))?;
    let watches = store::list_watches(ctx.conn, Some(id))?;
    let files = store::list_files(ctx.conn, id)?;
    let entries = store::list_entries(ctx.conn, id, if full { None } else { Some(10) })?;

    let mut out = vec![format!("{}  [{}]", label(&rec), state_word(&rec, None)), format!("id {}  slug {}", id, rec.slug)];
    if !rec.stands.is_empty() {
        out.push(format!("Where it stands: {}", rec.stands));
    }
    if !rec.next_step.is_empty() {
        out.push(format!("Next: {}", rec.next_step));
    }
    if !questions.is_empty() {
        out.push("Open questions:".to_string());
        out.extend(questions.iter().map(|q| format!("  {}  {}", short(&q.id), q.body)));
    }
    let drafts = store::open_drafts(ctx.conn, Some(id))?;
    if !drafts.is_empty() {
        out.push("Drafts waiting for the owner:".to_string());
        out.extend(drafts.iter().map(|d| format!("  {}  {}", short(&d.id), draft_line(d))));
    }
    if !watches.is_empty() {
        out.push("Waiting on:".to_string());
        out.extend(watches.iter().map(|w| format!("  {}  {} (since {})", short(&w.id), w.what, &w.since[..10])));
    }
    if !files.is_empty() {
        out.push("Files:".to_string());
        out.extend(files.iter().map(|f| format!("  {} — {}{}", f.path, f.title, if f.summary.is_empty() { String::new() } else { format!(": {}", f.summary) })));
    }
    if !entries.is_empty() {
        out.push(if full { "Entries, newest first:".to_string() } else { "Latest entries:".to_string() });
        for e in &entries {
            out.push(format!("  {} {}  {}", &e.created_at[..16], e.kind.as_str(), e.body));
            if full {
                out.extend(e.why.iter().map(|w| format!("      why: {w}")));
                out.extend(e.replaces.iter().map(|r| format!("      before: {r}")));
            }
        }
    }
    Ok(Reply::new(out.join("\n"), json!({"task": rec, "questions": questions, "drafts": drafts, "watches": watches, "files": files, "entries": entries})))
}

// ---- what a session writes ----

fn cmd_note(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let kind = match a.at(1, "the kind (decision, finding, progress or checkpoint)")? {
        "decision" => EntryKind::Decision,
        "finding" => EntryKind::Finding,
        "progress" => EntryKind::Progress,
        "checkpoint" => EntryKind::Checkpoint,
        other => return Err(format!("Unknown kind {other:?}; use decision, finding, progress or checkpoint.")),
    };
    let rec = task_of(ctx, a)?;
    let body = written(ctx, a, 2)?;
    let session = own_session(ctx, &rec)?;
    let (why, replaces) = (written_flag(ctx, a, "why"), written_flag(ctx, a, "replaces"));
    let e = store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind, body: &body, why: why.as_deref(), replaces: replaces.as_deref(), source_id: None, answer_to: None, session_id: session.as_deref() },
    )?;
    Ok(Reply::new("Saved.", json!({"entry": e})))
}

/// Brings the tasks an old session wrote down (a JSON file) into the record. Starts nothing.
/// `--session` keeps the old conversation searchable from each task; `--skip 2,5` leaves those entries out.
fn cmd_import(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let path = a.at(1, "the file to import")?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not read {path}: {e}"))?;
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{path} is not JSON: {e}"))?;
    let skip: Vec<usize> = a.flag("skip").unwrap_or("").split(',').filter_map(|n| n.trim().parse().ok()).collect();
    let text_of = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
    let mut lines = Vec::new();
    for (i, t) in doc["tasks"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
        let (space, title) = (text_of(&t["space"]), text_of(&t["title"]));
        if skip.contains(&(i + 1)) || title.is_empty() {
            continue;
        }
        let space = if space.is_empty() { "General".to_string() } else { space };
        // The same task from the same file twice is left as it is.
        if store::list_records(ctx.conn, true)?.iter().any(|r| r.task.title.eq_ignore_ascii_case(&title) && r.space.as_ref().is_some_and(|s| s.name.eq_ignore_ascii_case(&space))) {
            lines.push(format!("{title}: already there, left as it is"));
            continue;
        }
        let rec = store::create_task(ctx.conn, &space, &title)?;
        let id = rec.task.id.as_str();
        fn entry<'a>(task_id: &'a str, kind: EntryKind, body: &'a str, why: Option<&'a str>) -> NewEntry<'a> {
            NewEntry { task_id, kind, body, why, replaces: None, source_id: None, answer_to: None, session_id: None }
        }
        let ask = text_of(&t["ask"]);
        if !ask.is_empty() {
            store::add_entry(ctx.conn, &entry(id, EntryKind::Ask, &ask, None))?;
        }
        for d in t["decisions"].as_array().into_iter().flatten() {
            let (what, why) = (text_of(&d["what"]), text_of(&d["why"]));
            if !what.is_empty() {
                store::add_entry(ctx.conn, &entry(id, EntryKind::Decision, &what, Some(why.as_str()).filter(|w| !w.is_empty())))?;
            }
        }
        for f in t["findings"].as_array().into_iter().flatten().map(text_of).filter(|f| !f.is_empty()) {
            store::add_entry(ctx.conn, &entry(id, EntryKind::Finding, &f, None))?;
        }
        for w in t["waiting_on"].as_array().into_iter().flatten().map(text_of).filter(|w| !w.is_empty()) {
            store::add_watch(ctx.conn, id, &w, "other", None)?;
        }
        for f in t["files"].as_array().into_iter().flatten() {
            let file = text_of(&f["path"]);
            if !file.is_empty() {
                let name = file.rsplit(['/', '\\']).next().unwrap_or(&file).to_string();
                store::add_file(ctx.conn, id, &file, &name, &text_of(&f["summary"]))?;
            }
        }
        let next = text_of(&t["next"]);
        store::set_stands(ctx.conn, id, &text_of(&t["stands"]), Some(next.as_str()).filter(|n| !n.is_empty()))?;
        if let Some(old) = a.flag("session").filter(|s| !s.is_empty()) {
            let session = store::insert_session(ctx.conn, id, old, a.flag("account").unwrap_or(""), "", "", "")?;
            store::end_session(ctx.conn, &session, "moved in")?;
        }
        lines.push(format!("{}  {}  ({space})", rec.slug, title));
    }
    Ok(Reply::new(if lines.is_empty() { "Nothing to import.".to_string() } else { lines.join("\n") }, json!({"imported": lines})))
}

fn cmd_stand(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    store::set_stands(ctx.conn, &rec.task.id, &written(ctx, a, 1)?, written_flag(ctx, a, "next").as_deref())?;
    Ok(Reply::new("Saved.", json!({})))
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Checks a question the way the owner needs it. Returns the answer buttons and the recommended one, as stored.
pub(crate) fn check_ask(question: &str, context: Option<&str>, options: Option<&str>, recommend: Option<&str>, open: bool) -> Result<(Vec<String>, Option<String>), String> {
    let options: Vec<String> = options.unwrap_or("").split('|').map(str::trim).filter(|o| !o.is_empty()).map(String::from).collect();
    if options.is_empty() && !open {
        return Err("Add --options \"Yes | No\" (or your choices). For a question with no fixed answers add --open.".to_string());
    }
    if chars(question.trim()) > QUESTION_MAX {
        return Err("Too long for a question. Ask it in one or two sentences and put the background in --context \"<text>\".".to_string());
    }
    if context.is_some_and(|c| chars(c.trim()) > CONTEXT_MAX) {
        return Err("Too much for --context. Put the detail in a file, register it with `unpack file add <path>`, and keep --context to a few sentences that name the file.".to_string());
    }
    if options.len() > OPTIONS_MAX {
        return Err(format!("At most {OPTIONS_MAX} options. Is it two decisions? Ask them one at a time, or use --open."));
    }
    if let Some(long) = options.iter().find(|o| chars(o) > OPTION_MAX) {
        return Err(format!("An option is at most {OPTION_MAX} characters; {long:?} is longer. Put the detail in --context."));
    }
    let recommend = match recommend.map(str::trim).filter(|r| !r.is_empty()) {
        None => None,
        Some(r) => match options.iter().find(|o| o.eq_ignore_ascii_case(r)) {
            Some(o) => Some(o.clone()),
            None if options.is_empty() => return Err("--recommend needs --options: say the choices, then which one you would pick.".to_string()),
            None => return Err(format!("--recommend must be one of the options: {}.", options.join(" | "))),
        },
    };
    Ok((options, recommend))
}

fn cmd_ask(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let question = written(ctx, a, 1)?;
    let context = written_flag(ctx, a, "context").filter(|c| !c.trim().is_empty());
    let sends = |o: &str| o.trim().to_lowercase().starts_with("send");
    if rules_number(ctx.rules_env.as_deref()) >= DRAFT_RULES && a.flag("options").unwrap_or("").split('|').any(sends) {
        return Err("To show a message for the owner to approve, use unpack draft. It shows who it goes to, the message and its files. See: unpack draft --help".to_string());
    }
    let (options, recommend) = if legacy(ctx) {
        loose_ask(a.flag("options"), a.flag("recommend"))
    } else {
        check_ask(&question, context.as_deref(), a.flag("options"), a.flag("recommend"), a.has("open"))?
    };
    let session = own_session(ctx, &rec)?;
    let e = store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Question, body: question.trim(), why: None, replaces: None, source_id: None, answer_to: None, session_id: session.as_deref() },
    )?;
    store::set_entry_options(ctx.conn, &e.id, &options)?;
    store::set_entry_context(ctx.conn, &e.id, context.as_deref().map(str::trim), recommend.as_deref())?;
    let e = store::get_entry(ctx.conn, &e.id)?.unwrap_or(e);
    let said = if legacy(ctx) { ASKED_V1 } else { "Asked. You are told when the answer arrives; then run `unpack wait --timeout 1`." };
    Ok(Reply::new(said, json!({"entry": e})))
}

/// A question as 0.6.0 took it: any options (or none), never refused. A `--recommend` that is one of the options is kept.
pub(crate) fn loose_ask(options: Option<&str>, recommend: Option<&str>) -> (Vec<String>, Option<String>) {
    let options: Vec<String> = options.unwrap_or("").split('|').map(str::trim).filter(|o| !o.is_empty()).map(String::from).collect();
    let recommend = recommend.map(str::trim).and_then(|r| options.iter().find(|o| o.eq_ignore_ascii_case(r)).cloned());
    (options, recommend)
}

/// A file a session names, made full. A legacy session is not refused for a path that is not there (0.6.0 took any path).
fn named_file(ctx: &Ctx, given: &str) -> Result<PathBuf, String> {
    match full_path(&ctx.cwd, given) {
        Err(_) if legacy(ctx) && !given.trim().is_empty() => {
            let p = PathBuf::from(given.trim());
            Ok(if p.is_absolute() { p } else { ctx.cwd.join(p) })
        }
        other => other,
    }
}

fn cmd_report(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let body = written(ctx, a, 1)?;
    if chars(body.trim()) > REPORT_MAX && !legacy(ctx) {
        return Err("Too long. Say the result in 2-4 sentences. Put detail in a file and add --file <path>.".to_string());
    }
    let files = a.all("file").into_iter().map(|f| named_file(ctx, f)).collect::<Result<Vec<_>, _>>()?;
    let report = report_info(ctx, a, &files)?;
    let data = report.map(|r| json!({"report": r}));
    let session = own_session(ctx, &rec)?;
    let e = store::add_entry_with(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Result, body: body.trim(), why: None, replaces: None, source_id: None, answer_to: None, session_id: session.as_deref() },
        data.as_ref(),
    )?;
    for f in &files {
        store::add_file(ctx.conn, &rec.task.id, &f.to_string_lossy(), &file_title(f), "")?;
    }
    Ok(Reply::new("Reported.", json!({"entry": e, "files": files})))
}

fn file_title(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string())
}

fn named(path: &std::path::Path) -> store::NamedFile {
    store::NamedFile { path: path.to_string_lossy().to_string(), name: file_title(path), exists: true }
}

/// The parts of a result beyond its paragraph; `None` for a plain `unpack report "..."`.
fn report_info(ctx: &Ctx, a: &Args, files: &[PathBuf]) -> Result<Option<store::ReportInfo>, String> {
    let outcome = a.flag("outcome").map(|o| o.trim().to_lowercase());
    if let Some(o) = &outcome
        && !matches!(o.as_str(), "done" | "partly" | "blocked")
    {
        return Err(format!("--outcome is done, partly or blocked; got {o:?}."));
    }
    let list = |name: &str, max: usize| -> Result<Vec<String>, String> {
        let lines: Vec<String> = a.all(name).into_iter().map(|l| absolutize(l.trim(), &ctx.cwd)).filter(|l| !l.is_empty()).collect();
        if lines.len() > max {
            return Err(format!("At most {max} --{name}. Keep the ones the owner needs."));
        }
        if let Some(long) = lines.iter().find(|l| chars(l) > REPORT_LINE_MAX) {
            return Err(format!("A --{name} is at most {REPORT_LINE_MAX} characters. Shorten: {:?}", long.chars().take(60).collect::<String>()));
        }
        Ok(lines)
    };
    let (did, check) = (list("did", DID_MAX)?, list("check", CHECK_MAX)?);
    let mut links = Vec::new();
    for given in a.all("link") {
        let (title, url) = given.split_once('|').map(|(t, u)| (t.trim(), u.trim())).unwrap_or(("", given.trim()));
        let lower = url.to_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err(format!("A --link is \"<title> | <url>\" with an http or https address; got {given:?}."));
        }
        links.push(store::ReportLink { title: if title.is_empty() { url } else { title }.to_string(), url: url.to_string() });
    }
    if outcome.is_none() && did.is_empty() && check.is_empty() && links.is_empty() && files.is_empty() {
        return Ok(None);
    }
    Ok(Some(store::ReportInfo { outcome, did, check, links, files: files.iter().map(|f| named(f)).collect() }))
}

/// A draft in one line: how it goes, to whom, and how it begins.
pub(crate) fn draft_line(e: &Entry) -> String {
    let Some(d) = &e.draft else { return e.body.clone() };
    let first = e.body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let start: String = first.chars().take(100).collect();
    let cut = if chars(first) > 100 { "…" } else { "" };
    format!("{} to {}: {start}{cut}", d.via, d.to.join(", "))
}

/// A message the owner approves before it leaves in their name.
fn cmd_draft(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let via = a.flag("via").map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).ok_or("Say how it goes out: --via teams|email|c2c|jira (or another word).")?;
    let to: Vec<String> = a.all("to").into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    if to.is_empty() {
        return Err("Say who it goes to: --to \"<name>\" (once for each).".to_string());
    }
    let body = match a.flag("body-file") {
        Some(_) if a.pos.len() > 1 => return Err("Give the message once: --body-file <path> or \"<message>\", not both.".to_string()),
        Some(path) => {
            let path = full_path(&ctx.cwd, path)?;
            std::fs::read_to_string(&path).map_err(|e| format!("Could not read {} as UTF-8 text: {e}", path.display()))?
        }
        None => {
            // The message is sent as written, so paths in it are left as they are.
            let text = a.text(1).map_err(|_| "Give the message: --body-file <path>, or \"<message>\" for one line.".to_string())?;
            if text.trim_start().starts_with("--") {
                return Err(format!("The message starts with an option `draft` does not know.\n{}", verb_help(Some("draft"))));
            }
            text
        }
    };
    let body = body.trim_start_matches('\u{feff}').replace("\r\n", "\n").trim().to_string();
    if body.is_empty() {
        return Err("The message is empty.".to_string());
    }
    if chars(&body) > DRAFT_MAX {
        return Err(format!("The message is at most {DRAFT_MAX} characters. Shorten it, or put the detail in a file and add --file <path>."));
    }
    let mut files = Vec::new();
    for given in a.all("file") {
        let path = full_path(&ctx.cwd, given)?;
        if !crate::record_view::file_exists(&path.to_string_lossy()) || !path.is_file() {
            return Err(format!("{given:?} is not a file on this computer."));
        }
        files.push(named(&path));
    }
    let files_by = a.flag("files-by").map(|v| v.trim().to_lowercase()).unwrap_or_else(|| "owner".to_string());
    if !matches!(files_by.as_str(), "owner" | "session") {
        return Err("--files-by is owner or session.".to_string());
    }
    let one_line = |name: &str| a.flag(name).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let info = store::DraftInfo { via, to, place: one_line("where"), subject: one_line("subject"), files, files_by, about: one_line("about"), stage: "review".to_string() };
    let session = own_session(ctx, &rec)?;
    let e = store::add_entry_with(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Draft, body: &body, why: None, replaces: None, source_id: None, answer_to: None, session_id: session.as_deref() },
        Some(&json!({"draft": info})),
    )?;
    store::index_draft(ctx.conn, &e)?;
    Ok(Reply::new("Sent to the owner to approve. Do not send it yet: you are told what they decide; then run `unpack wait --timeout 1`.", json!({"entry": e})))
}

/// The steps of `unpack guide`, from `--step`, `--cmd` and `--link` in the order given.
pub(crate) fn guide_steps(order: &[(&str, String)]) -> Result<Vec<GuideStep>, String> {
    let mut steps: Vec<GuideStep> = Vec::new();
    for (name, value) in order {
        let value = value.trim();
        match *name {
            "step" => steps.push(GuideStep { text: value.to_string(), cmd: None, link: None, done: false }),
            "cmd" | "link" => {
                let Some(step) = steps.last_mut() else { return Err(format!("--{name} belongs to a step: put --step \"<one action>\" before it.")) };
                let slot = if *name == "cmd" { &mut step.cmd } else { &mut step.link };
                if slot.is_some() {
                    return Err(format!("A step takes one --{name}. Split it into two steps."));
                }
                *slot = Some(value.to_string()).filter(|v| !v.is_empty());
            }
            _ => {}
        }
    }
    if steps.is_empty() || steps.len() > GUIDE_STEPS_MAX {
        return Err(format!("A guide has 1 to {GUIDE_STEPS_MAX} steps: --step \"<one action>\" for each. Got {}.", steps.len()));
    }
    if steps.iter().any(|s| s.text.is_empty()) {
        return Err("A step is empty. Say the one action, then its --cmd.".to_string());
    }
    if let Some(long) = steps.iter().find(|s| chars(&s.text) > STEP_MAX) {
        return Err(format!("A step is at most {STEP_MAX} characters, one action each. Split this one: {:?}", long.text.chars().take(60).collect::<String>()));
    }
    Ok(steps)
}

fn cmd_guide(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let title = written(ctx, a, 1).map_err(|e| if e == "Give the text." { "Give the guide a title: unpack guide \"<title>\" --step \"<one action>\" ...".to_string() } else { e })?;
    let order: Vec<(&str, String)> = a.order.iter().map(|(n, v)| (n.as_str(), if n == "step" { absolutize(v, &ctx.cwd) } else { v.clone() })).collect();
    let steps = guide_steps(&order)?;
    let session = own_session(ctx, &rec)?;
    let e = store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Guide, body: title.trim(), why: None, replaces: None, source_id: None, answer_to: None, session_id: session.as_deref() },
    )?;
    store::set_guide_steps(ctx.conn, &e.id, &steps)?;
    Ok(Reply::new(format!("Sent to the owner as a checklist of {} steps. You are told when they have done them.", steps.len()), json!({"entry_id": e.id, "steps": steps})))
}

/// A task's steps (its sub-tasks): `step add`, `step done`, `step list`.
fn cmd_step(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let list = |rec: &TaskRecord| -> Result<String, String> {
        let steps = store::list_steps(ctx.conn, &rec.task.id)?;
        if steps.is_empty() {
            return Ok("No steps yet. Add one with: unpack step add \"<step>\"".to_string());
        }
        Ok(steps.iter().enumerate().map(|(i, s)| format!("{}. [{}] {}", i + 1, if s.status == Status::Done { "x" } else { " " }, s.title)).collect::<Vec<_>>().join("\n"))
    };
    match a.pos.get(1).map(String::as_str) {
        Some("add") => {
            let step = store::add_step(ctx.conn, &rec.task.id, &a.text(2)?)?;
            Ok(Reply::new(format!("Added.\n{}", list(&rec)?), json!({"step": step})))
        }
        Some("done") => {
            let step = store::done_step(ctx.conn, &rec.task.id, &a.text(2).map_err(|_| "Say which step: its number or its text.".to_string())?)?;
            Ok(Reply::new(format!("Done: {}\n{}", step.title, list(&rec)?), json!({"step": step})))
        }
        Some("list") => {
            let steps = store::list_steps(ctx.conn, &rec.task.id)?;
            Ok(Reply::new(list(&rec)?, json!({"steps": steps})))
        }
        _ => Err(verb_help(Some("step"))),
    }
}

fn cmd_hold(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let said = session::hold(ctx.conn, ctx.herdr, &rec, !a.has("off"))?;
    Ok(Reply::new(said, json!({"task": rec.slug, "on_hold": !a.has("off")})))
}

fn cmd_move(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let space = a.flag("space").ok_or("Give the space: --space <name>.")?;
    known_space(ctx, a, space)?;
    let space = store::move_task(ctx.conn, &rec.task.id, space)?;
    Ok(Reply::new(format!("Moved to {}. An open tab stays where it is.", space.name), json!({"task": rec.slug, "space": space.name})))
}

fn cmd_space(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    match a.pos.get(1).map(String::as_str) {
        Some("list") => {
            let open = store::list_records(ctx.conn, false)?;
            let spaces = store::list_spaces(ctx.conn)?;
            let lines: Vec<String> = spaces
                .iter()
                .map(|s| {
                    let n = open.iter().filter(|r| r.archived_at.is_none() && r.space.as_ref().is_some_and(|x| x.id == s.id)).count();
                    format!("{}  ({n} open)", s.name)
                })
                .collect();
            let text = if lines.is_empty() { "No spaces yet.".to_string() } else { lines.join("\n") };
            Ok(Reply::new(text, json!({"spaces": spaces})))
        }
        Some("rename") => {
            let old = a.at(2, "the space's name")?;
            let new = a.text(3).map_err(|_| "Give the new name.".to_string())?;
            store::rename_space(ctx.conn, old, &new)?;
            Ok(Reply::new(format!("Renamed {old} to {}.", new.trim()), json!({"old": old, "new": new.trim()})))
        }
        _ => Err(verb_help(Some("space"))),
    }
}

/// What the owner wrote about how they work; a front desk adds what the owner tells it that lasts.
fn cmd_profile(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    match a.pos.get(1).map(String::as_str) {
        Some("show") => {
            let notes = crate::record::brief::owner_notes(ctx.conn).unwrap_or_default();
            let text = if notes.is_empty() { "No notes about how the owner works yet.".to_string() } else { notes.clone() };
            Ok(Reply::new(text, json!({"owner_notes": notes})))
        }
        Some("add") => {
            let notes = crate::profile::add_note(ctx.conn, &written(ctx, a, 2)?)?;
            Ok(Reply::new("Kept.", json!({"owner_notes": notes})))
        }
        _ => Err(verb_help(Some("profile"))),
    }
}

fn cmd_file(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    if a.pos.get(1).map(String::as_str) != Some("add") {
        return Err("Use: unpack file add <path> --title <title> [--summary <one line>]".to_string());
    }
    let rec = task_of(ctx, a)?;
    let path = named_file(ctx, a.at(2, "the file path")?)?;
    let title = a.flag("title").ok_or("Give the title: --title <title>.")?;
    store::add_file(ctx.conn, &rec.task.id, &path.to_string_lossy(), title, a.flag("summary").unwrap_or(""))?;
    Ok(Reply::new("Saved.", json!({"path": path})))
}

fn cmd_watch(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    match a.pos.get(1).map(String::as_str) {
        Some("add") => {
            let rec = task_of(ctx, a)?;
            let id = store::add_watch(ctx.conn, &rec.task.id, &a.text(2)?, a.flag("kind").unwrap_or("other"), a.flag("ref"))?;
            Ok(Reply::new(format!("{}  watching", short(&id)), json!({"id": id})))
        }
        Some("done") => {
            store::close_watch(ctx.conn, a.at(2, "the watch id")?, if a.has("dropped") { "dropped" } else { "arrived" })?;
            Ok(Reply::new("Closed.", json!({})))
        }
        Some("checked") => {
            store::mark_watches_checked(ctx.conn)?;
            Ok(Reply::new("Marked.", json!({})))
        }
        Some("list") => {
            let only = match a.flag("task") {
                Some(reference) => Some(store::resolve_task(ctx.conn, reference)?.task.id),
                None => None,
            };
            let watches = store::list_watches(ctx.conn, only.as_deref())?;
            if watches.is_empty() {
                return Ok(Reply::new("Nothing is being waited on.", json!({"watches": []})));
            }
            let mut lines = Vec::new();
            for w in &watches {
                let rec = store::resolve_task(ctx.conn, &w.task_id)?;
                let reference = w.reference.as_ref().map(|r| format!(" [{r}]")).unwrap_or_default();
                lines.push(format!("{}  {}{}  ({}, {}, since {})", short(&w.id), w.what, reference, label(&rec), w.kind, &w.since[..10]));
            }
            Ok(Reply::new(lines.join("\n"), json!({"watches": watches})))
        }
        _ => Err("Use: unpack watch add <what> [--kind K] [--ref R] | watch done <id> [--dropped] | watch list [--task ref] | watch checked".to_string()),
    }
}

fn cmd_achieve(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let id = goals::add_win(ctx.conn, &rec.task.id, &a.text(1)?, a.flag("background").unwrap_or(""), a.flag("value").unwrap_or(""))?;
    Ok(Reply::new("Noted as a win for this task.", json!({"id": id})))
}

// ---- goals and achievements: a front desk's and the owner's ----

fn cmd_goal(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    const USE: &str = "Use: unpack goal add \"<title>\" --aim \"<what it will help>\" [--task <t>]... [--started YYYY-MM-DD] [--active] | goal list [--all] | goal link <goal> --task <t>... | goal done <goal> | goal drop <goal>";
    let tasks = |a: &Args| a.all("task").into_iter().map(|t| store::resolve_task(ctx.conn, t)).collect::<Result<Vec<_>, _>>();
    match a.pos.get(1).map(String::as_str) {
        Some("add") => {
            let linked = tasks(a)?;
            let state = if a.has("active") { "active" } else { "suggested" };
            let id = goals::add_goal(ctx.conn, &a.text(2)?, a.flag("aim").unwrap_or(""), a.flag("started").unwrap_or(""), state)?;
            for rec in &linked {
                goals::link_task(ctx.conn, &id, &rec.task.id)?;
            }
            let text = if state == "active" { "Added as an active goal." } else { "Suggested. The owner decides whether to keep it." };
            Ok(Reply::new(text, json!({"id": id, "state": state})))
        }
        Some("list") => {
            let all = goals::list_goals(ctx.conn, a.has("all"))?;
            let text = if all.is_empty() {
                "No goals.".to_string()
            } else {
                all.iter()
                    .map(|g| {
                        let mut lines = vec![format!("{}  {} ({}, since {}{}, {} win{})", short(&g.id), g.title, g.state, g.started_on, g.finished_on.as_ref().map(|f| format!(", finished {f}")).unwrap_or_default(), g.wins, if g.wins == 1 { "" } else { "s" })];
                        if !g.aim.is_empty() {
                            lines.push(format!("  Aim: {}", g.aim));
                        }
                        lines.extend(g.tasks.iter().map(|t| format!("  - {} ({}, updated {})", t.slug, t.status, t.updated_at.get(..10).unwrap_or(&t.updated_at))));
                        for w in goals::wins_for_goal(ctx.conn, &g.id).unwrap_or_default() {
                            let more = [w.background.as_str(), w.value.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" / ");
                            lines.push(format!("  win ({}): {}{}", w.happened_on, w.title, if more.is_empty() { String::new() } else { format!(" ({more})") }));
                        }
                        lines.join("\n")
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Reply::new(text, json!({"goals": serde_json::to_value(&all).unwrap_or(Value::Null)})))
        }
        Some("link") => {
            let id = goals::find_goal(ctx.conn, a.at(2, "the goal")?)?;
            let linked = tasks(a)?;
            if linked.is_empty() {
                return Err("Say which task: --task <task>.".to_string());
            }
            for rec in &linked {
                goals::link_task(ctx.conn, &id, &rec.task.id)?;
            }
            Ok(Reply::new(format!("Linked {}.", linked.iter().map(|r| r.slug.as_str()).collect::<Vec<_>>().join(", ")), json!({"id": id})))
        }
        Some(verb @ ("done" | "drop")) => {
            let id = goals::find_goal(ctx.conn, a.at(2, "the goal")?)?;
            goals::set_goal_state(ctx.conn, &id, if verb == "done" { "done" } else { "dropped" })?;
            Ok(Reply::new(if verb == "done" { "Marked done." } else { "Dropped." }, json!({"id": id})))
        }
        _ => Err(USE.to_string()),
    }
}

/// `--metric "<label>=<value> <unit> [before=<n>]"`.
fn parse_metric(text: &str) -> Result<goals::Metric, String> {
    let bad = || format!("A number is written \"<label>=<value> <unit> [before=<n>]\", for example \"Hours saved=120 hours before=200\"; got {text:?}.");
    let (label, rest) = text.split_once('=').ok_or_else(bad)?;
    let mut words = rest.split_whitespace();
    let value: f64 = words.next().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
    let (mut unit, mut before) = (Vec::new(), None);
    for word in words {
        match word.strip_prefix("before=") {
            Some(n) => before = Some(n.parse::<f64>().map_err(|_| bad())?),
            None => unit.push(word),
        }
    }
    Ok(goals::Metric { label: label.trim().to_string(), value, unit: unit.join(" "), before, note: String::new() })
}

fn cmd_achievement(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    const USE: &str = "Use: unpack achievement draft --title \"<one line>\" --summary \"<2-3 sentences>\" [--goal <g>] [--problem ...] [--did \"<line>\"]... [--result ...] [--helped ...] [--metric \"<label>=<value> <unit> [before=<n>]\"]... [--link \"<title> | <url>\"]... [--from date] [--to date] | unpack achievement import <file.json> [--keep]";
    match a.pos.get(1).map(String::as_str) {
        Some("draft") => {
            let goal_id = a.flag("goal").map(|g| goals::find_goal(ctx.conn, g)).transpose()?;
            let metrics = a.all("metric").into_iter().map(parse_metric).collect::<Result<Vec<_>, _>>()?;
            let links = a
                .all("link")
                .into_iter()
                .map(|l| match l.split_once('|') {
                    Some((title, url)) => goals::EvidenceLink { title: title.trim().to_string(), url: url.trim().to_string() },
                    None => goals::EvidenceLink { title: String::new(), url: l.trim().to_string() },
                })
                .collect();
            let input = goals::AchievementInput {
                id: None,
                goal_id,
                title: a.flag("title").ok_or("Give the title: --title \"<one line>\".")?.to_string(),
                summary: a.flag("summary").unwrap_or("").to_string(),
                background: a.flag("problem").unwrap_or("").to_string(),
                did: a.all("did").join("\n"),
                value: a.flag("result").unwrap_or("").to_string(),
                helped: a.flag("helped").unwrap_or("").to_string(),
                metrics,
                links,
                started_on: a.flag("from").map(String::from),
                happened_on: a.flag("to").unwrap_or("").to_string(),
            };
            let id = goals::draft_achievement(ctx.conn, &input, "suggested")?;
            Ok(Reply::new("Drafted. The owner keeps or drops it on the Achievements screen.", json!({"id": id})))
        }
        Some("import") => {
            let path = a.at(2, "the file to import")?;
            let text = std::fs::read_to_string(ctx.cwd.join(path)).map_err(|e| format!("Could not read {path}: {e}"))?;
            let status = if a.has("keep") { "kept" } else { "suggested" };
            let n = goals::import_achievements(ctx.conn, text.trim_start_matches('\u{feff}'), status)?;
            Ok(Reply::new(format!("Imported {n} ({status})."), json!({"count": n, "status": status})))
        }
        _ => Err(USE.to_string()),
    }
}

// ---- what the front desk writes ----

fn cmd_source(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    if a.pos.get(1).map(String::as_str) != Some("add") {
        return Err("Use: unpack source add --kind <chat|email|transcript|typed> [--sender S] (--file P | --text T)".to_string());
    }
    let kind = a.flag("kind").unwrap_or("typed");
    let (body, file) = match (a.flag("text"), a.flag("file")) {
        (Some(text), _) => (text.to_string(), None),
        (None, Some(path)) => (std::fs::read_to_string(path).map_err(|e| format!("Could not read {path}: {e}"))?, Some(path)),
        (None, None) => return Err("Give the message: --text <text> or --file <path>.".to_string()),
    };
    let id = store::add_source(ctx.conn, kind, a.flag("sender"), &body, file)?;
    Ok(Reply::new(format!("{id}  saved"), json!({"id": id})))
}

fn cmd_tell(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let body = a.text(2)?;
    let e = store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &rec.task.id, kind: EntryKind::Ask, body: &body, why: None, replaces: None, source_id: a.flag("source"), answer_to: None, session_id: None },
    )?;
    stamp_desk(ctx, &rec.task.id)?;
    let delivery = hand_over(ctx, &rec);
    Ok(Reply::new(format!("Recorded for {}. {delivery}", label(&rec)), json!({"entry": e, "delivery": delivery})))
}

fn cmd_answer(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    answer_question(ctx, a.at(1, "the question id")?, || a.text(2))
}

/// Answers the one open question whose id starts with `prefix` and hands the answer to its session.
pub(crate) fn answer_question(ctx: &Ctx, prefix: &str, text: impl FnOnce() -> Result<String, String>) -> Result<Reply, String> {
    let open = store::open_questions(ctx.conn, None)?;
    // A short first word is far more likely the start of the answer than a question id.
    let matching: Vec<&Entry> = open.iter().filter(|q| prefix.len() >= 6 && q.id.starts_with(prefix)).collect();
    let [question] = matching.as_slice() else {
        let list = open.iter().map(|q| format!("  {}  {}", short(&q.id), q.body)).collect::<Vec<_>>().join("\n");
        return Err(format!("No single open question matches {prefix:?}. Open questions:\n{list}"));
    };
    let body = text()?;
    store::add_entry(
        ctx.conn,
        &NewEntry { task_id: &question.task_id, kind: EntryKind::Answer, body: &body, why: None, replaces: None, source_id: None, answer_to: Some(&question.id), session_id: None },
    )?;
    stamp_desk(ctx, &question.task_id)?;
    let delivery = hand_over(ctx, &store::resolve_task(ctx.conn, &question.task_id)?);
    Ok(Reply::new(format!("Answered. {delivery}"), json!({"task_id": question.task_id, "delivery": delivery})))
}

fn cmd_inbox(ctx: &Ctx) -> Result<Reply, String> {
    tidy(ctx);
    let questions = store::open_questions(ctx.conn, None)?;
    let results: Vec<Entry> = store::peek_undelivered(ctx.conn, Side::Desk, &[])?.into_iter().filter(|e| matches!(e.kind, EntryKind::Result | EntryKind::Guide)).collect();
    let stuck: Vec<String> = session_states(ctx).into_iter().filter(|(_, state)| *state == "blocked").map(|(task, _)| task).collect();
    let drafts = store::open_drafts(ctx.conn, None)?;
    if questions.is_empty() && drafts.is_empty() && results.is_empty() && stuck.is_empty() {
        return Ok(Reply::new("Nothing is waiting for you.", json!({"questions": [], "drafts": [], "results": [], "stuck": []})));
    }
    let mut lines = Vec::new();
    for q in &questions {
        let rec = store::resolve_task(ctx.conn, &q.task_id)?;
        lines.push(format!("Question  {}  ({})\n{}    answer with: unpack answer {} \"<answer>\"", label(&rec), short(&q.id), question_lines(q), short(&q.id)));
    }
    for d in &drafts {
        let rec = store::resolve_task(ctx.conn, &d.task_id)?;
        let step = if d.draft.as_ref().is_some_and(|x| x.stage == "attach") { "sent; the files are still to be attached" } else { "approve it in the Unpack app" };
        lines.push(format!("Draft     {}  ({})\n    {}\n    ({step})", label(&rec), rec.slug, draft_line(d)));
    }
    for r in &results {
        let rec = store::resolve_task(ctx.conn, &r.task_id)?;
        let kind = if r.kind == EntryKind::Guide { "Steps   " } else { "Result  " };
        lines.push(format!("{kind}  {}  ({})\n    {}", label(&rec), rec.slug, r.body));
    }
    for task in &stuck {
        let rec = store::resolve_task(ctx.conn, task)?;
        lines.push(format!("Stuck     {}  ({})\n    The session is waiting for you in its terminal.", label(&rec), rec.slug));
    }
    Ok(Reply::new(lines.join("\n"), json!({"questions": questions, "drafts": drafts, "results": results, "stuck": stuck})))
}

/// A question as a front desk reads it: the question, its background, the choices and the one the session would pick.
fn question_lines(q: &Entry) -> String {
    let mut text = format!("    {}\n", q.body);
    if let Some(context) = &q.context {
        text.push_str(&format!("    Context: {context}\n"));
    }
    if !q.options.is_empty() {
        let pick = q.recommend.as_ref().map(|r| format!(" (it would pick: {r})")).unwrap_or_default();
        text.push_str(&format!("    Options: {}{pick}\n", q.options.join(" | ")));
    }
    text
}

// ---- waiting ----

fn describe(ctx: &Ctx, side: Side, e: &Entry) -> Result<String, String> {
    Ok(match (side, e.kind) {
        (Side::Task, EntryKind::Answer) => {
            let question = match &e.answer_to {
                Some(id) => store::get_entry(ctx.conn, id)?,
                None => None,
            };
            match question.as_ref().and_then(|q| q.draft.as_ref()) {
                Some(d) => format!("The owner's decision on your draft ({} to {}):\n  {}", d.via, d.to.join(", "), e.body),
                None => format!("Answer to your question \"{}\":\n  {}", question.map(|q| q.body).unwrap_or_default(), e.body),
            }
        }
        (Side::Task, _) => {
            let mut text = format!("New from the front desk:\n  {}", e.body);
            if let Some(source) = e.source_id.as_deref().map(|id| store::get_source(ctx.conn, id)).transpose()?.flatten() {
                text.push_str(&format!("\n  Original message ({}, {}):\n  {}", source.kind, source.sender.as_deref().unwrap_or("unknown sender"), source.body));
            }
            text
        }
        (Side::Desk, kind) => {
            let rec = store::resolve_task(ctx.conn, &e.task_id)?;
            match kind {
                EntryKind::Question => format!("{} ({}) has a question [{}]:\n{}", label(&rec), rec.slug, short(&e.id), question_lines(e).trim_end()),
                EntryKind::Draft => format!("{} ({}) has a draft for the owner to approve in the Unpack app: {}", label(&rec), rec.slug, draft_line(e)),
                EntryKind::Guide => {
                    let steps: Vec<String> = e.steps.iter().enumerate().map(|(i, s)| format!("  {}. {}{}", i + 1, s.text, s.cmd.as_ref().map(|c| format!("\n     {c}")).unwrap_or_default())).collect();
                    format!("{} ({}) has steps for the owner: {}\n{}", label(&rec), rec.slug, e.body, steps.join("\n"))
                }
                _ => format!("{} ({}) reports:\n  {}", label(&rec), rec.slug, e.body),
            }
        }
    })
}

/// How long `unpack wait` may wait. A task session is told when something arrives, so its wait is a short read.
pub(crate) fn wait_limit(desk: bool, asked: Option<u64>) -> Duration {
    if desk { Duration::from_secs(asked.unwrap_or(12 * 3600)) } else { Duration::from_secs(asked.unwrap_or(TASK_WAIT_MAX).min(TASK_WAIT_MAX)) }
}

/// As `wait_limit`; a waiter of a session opened by 0.6.0 (`old_waiter`) waits as long as it did then: 12 hours, or what it asked.
pub(crate) fn wait_limit_for(old_waiter: bool, desk: bool, asked: Option<u64>) -> Duration {
    if old_waiter { asked.map(Duration::from_secs).unwrap_or(WAIT_V1) } else { wait_limit(desk, asked) }
}

/// Prints what has arrived for this side and returns. A task session runs it when told something arrived;
/// it waits at most a few seconds. A front desk in a terminal (`--desk`) keeps its long wait.
fn cmd_wait(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let asked = a.flag("timeout").map(|t| t.parse::<u64>().map_err(|_| "--timeout takes seconds.".to_string())).transpose()?;
    // A session opened by 0.6.0 keeps its waiter running in the background, as its rules say: it waits as long as it did then.
    let old_waiter = legacy(ctx) && !a.has("desk");
    let timeout = wait_limit_for(old_waiter, a.has("desk"), asked);
    let (side, ids) = if a.has("desk") {
        let ids = a.pos[1..].iter().map(|r| store::resolve_task(ctx.conn, r).map(|t| t.task.id)).collect::<Result<Vec<_>, _>>()?;
        (Side::Desk, ids)
    } else {
        (Side::Task, vec![task_of(ctx, a)?.task.id])
    };
    let started = Instant::now();
    let mut stamped: Option<Instant> = None;
    loop {
        // An old waiter tells the app it is alive, so the app leaves the hand-over to it instead of typing into the terminal.
        if old_waiter
            && stamped.is_none_or(|at| at.elapsed() >= STAMP_EVERY)
            && let Some(session) = store::live_session(ctx.conn, &ids[0])?
        {
            store::set_session(ctx.conn, &session.id, "waiter_seen_at", Some(&crate::models::now_iso()))?;
            stamped = Some(Instant::now());
        }
        tidy(ctx);
        let arrived = store::take_undelivered(ctx.conn, side, &ids)?;
        if !arrived.is_empty() {
            let text = arrived.iter().map(|e| describe(ctx, side, e)).collect::<Result<Vec<_>, _>>()?.join("\n\n");
            return Ok(Reply::new(text, json!({"arrived": arrived})));
        }
        let waited = started.elapsed();
        if waited >= timeout {
            let text = if side == Side::Task && !old_waiter { NOTHING_NEW } else { "" };
            return Ok(Reply::new(text, json!({"arrived": []})));
        }
        std::thread::sleep(POLL.min(timeout - waited));
    }
}

// ---- the brief, the session hooks, digging ----

fn cmd_brief(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = match a.pos.get(1) {
        Some(reference) => store::resolve_task(ctx.conn, reference)?,
        None => task_of(ctx, a)?,
    };
    let brief = build_brief_for(ctx.conn, &rec, legacy(ctx))?;
    Ok(Reply::new(brief.clone(), json!({"brief": brief})))
}

/// Called by Claude Code itself (see `task-settings.json`); the event arrives on stdin.
fn cmd_hook(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let input = ctx.stdin.as_deref().unwrap_or("");
    let text = match a.at(1, "the hook name")? {
        "session-start" => hooks::session_start_for(ctx.conn, ctx.task_env.as_deref(), input, legacy(ctx))?,
        "stop" => hooks::stop_for(ctx.conn, ctx.task_env.as_deref(), input, legacy(ctx))?.unwrap_or_default(),
        other => return Err(format!("Unknown hook {other:?}; use session-start or stop.")),
    };
    Ok(Reply::new(text, json!({})))
}

fn cmd_recall(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    let found = hooks::recall(ctx.conn, &rec, &a.pos[1..], &hooks::projects_dirs(), 8)?;
    if found.is_empty() {
        return Ok(Reply::new("Nothing in this task's earlier sessions has all of those words.", json!({"found": []})));
    }
    Ok(Reply::new(found.join("\n\n"), json!({"found": found})))
}

// ---- sessions ----

/// Hands what was just written to the task's session and says, in words, what happened.
pub(crate) fn hand_over(ctx: &Ctx, rec: &TaskRecord) -> String {
    match session::deliver(ctx.conn, ctx.herdr, rec, &ctx.data_dir, chrono::Utc::now()) {
        Ok(how) => format!("Session: {how}."),
        Err(e) => format!("Not handed over yet ({e}); it is in the record and the session gets it when it opens."),
    }
}

/// Parks idle sessions now and then. Every command that looks at the whole board calls it; failures do not matter here.
fn tidy(ctx: &Ctx) {
    let _ = session::sweep(ctx.conn, ctx.herdr, chrono::Utc::now(), false);
}

/// Offers a task to the owner; the app asks them whether to add it.
fn cmd_suggest(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let title = a.flag("title").ok_or("Give the title: --title <title>.")?;
    let body = a.pos[1..].join(" ");
    let id = crate::record::offers::suggest(ctx.conn, a.flag("space").unwrap_or(""), title, &body, a.flag("source"), ctx.desk_env.as_deref())?;
    Ok(Reply::new("Suggested. The owner decides whether to add it; nothing is added until then.", json!({"id": id})))
}

/// `listen suggest` offers to watch for messages (the app asks the owner); `listen list` shows what there is.
fn cmd_listen(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    use crate::record::{listeners, schedules};
    match a.pos.get(1).map(String::as_str) {
        Some("suggest") => {
            let source = a.flag("source").ok_or("Say where to look: --source teams|email.")?.trim().to_lowercase();
            let all = |name: &str| a.all(name).into_iter().map(String::from).collect();
            let draft = listeners::ListenerDraft {
                id: None,
                title: a.flag("title").ok_or("Give the name: --title <short name>.")?.to_string(),
                source,
                desk_id: ctx.desk_env.clone(),
                people: all("person"),
                words: all("word"),
                note: a.pos.get(2..).unwrap_or(&[]).join(" "),
                base_minutes: a.flag("every").map(schedules::parse_every).transpose()?.unwrap_or(listeners::DEFAULT_MINUTES),
                config: Default::default(),
                on: false,
            };
            let id = listeners::suggest(ctx.conn, &draft, chrono::Utc::now())?;
            Ok(Reply::new("Suggested. The owner decides whether to switch it on; nothing is watched until then.", json!({"id": id})))
        }
        Some("list") => {
            let all = listeners::list(ctx.conn)?;
            let text = if all.is_empty() {
                "No message watches.".to_string()
            } else {
                all.iter()
                    .map(|l| {
                        let only: Vec<&str> = l.people.iter().chain(&l.words).map(String::as_str).collect();
                        let only = if only.is_empty() { "everything".to_string() } else { only.join(", ") };
                        format!("{} ({}): {}, {only}", l.title, l.state, l.source)
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Reply::new(text, json!({"listeners": all})))
        }
        _ => Err(verb_help(Some("listen"))),
    }
}

/// `schedule suggest` offers something to happen regularly (the app asks the owner); `schedule list` shows what there is.
fn cmd_schedule(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    use crate::record::schedules;
    match a.pos.get(1).map(String::as_str) {
        Some("suggest") => {
            let (every, daily) = (a.flag("every"), a.flag("daily"));
            let weekdays = a.has("weekdays");
            let title = a.flag("title").ok_or("Give the name: --title <short name>.")?;
            let prompt = a.pos.get(2..).unwrap_or(&[]).join(" ");
            let checked = match (every, daily) {
                (Some(_), Some(_)) => return Err("Give one of --every or --daily, not both.".to_string()),
                (None, None) => return Err("Say when: --every 30m|2h, or --daily 08:30 [--weekdays].".to_string()),
                (Some(_), None) if weekdays => return Err("--weekdays goes with --daily.".to_string()),
                (Some(every), None) => schedules::check(title, &prompt, "every", Some(schedules::parse_every(every)?), None, &[])?,
                (None, Some(daily)) => schedules::check(title, &prompt, "daily", None, Some(&schedules::parse_daily(daily)?), if weekdays { &[1, 2, 3, 4, 5] } else { &[] })?,
            };
            let id = schedules::suggest(ctx.conn, ctx.desk_env.as_deref(), &checked)?;
            Ok(Reply::new("Suggested. The owner decides whether to add it; nothing runs until then.", json!({"id": id})))
        }
        Some("list") => {
            let all = schedules::list(ctx.conn)?;
            let text = if all.is_empty() {
                "No schedules.".to_string()
            } else {
                all.iter().map(|s| format!("{} ({}): {}, {}", s.title, s.state, s.when, s.desk_name.as_deref().unwrap_or("whichever desk was used last"))).collect::<Vec<_>>().join("\n")
            };
            Ok(Reply::new(text, json!({"schedules": serde_json::to_value(&all).unwrap_or(Value::Null)})))
        }
        _ => Err("Use: unpack schedule suggest --title \"<short name>\" (--every 30m|2h | --daily 08:30 [--weekdays]) \"<what to do each time>\", or unpack schedule list.".to_string()),
    }
}

fn cmd_open(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let earlier = match a.flag("resume") {
        Some(wanted) => Some(
            store::sessions_for_task(ctx.conn, &rec.task.id)?
                .into_iter()
                .find(|s| s.id == wanted || s.claude_session_id.as_deref() == Some(wanted))
                .ok_or("This task has no such earlier conversation.")?,
        ),
        None => None,
    };
    let text = match session::open_from(ctx.conn, ctx.herdr, &rec, a.flag("account"), &ctx.data_dir, chrono::Utc::now(), earlier.as_ref())? {
        Opened::Focused => "It is already open; brought to the front.",
        Opened::Starting => "It is being started right now.",
        Opened::Started { fresh: true } => "Started a new session from the brief.",
        Opened::Started { fresh: false } => "Started; it carries on its last conversation.",
    };
    Ok(Reply::new(text, json!({"task": rec.slug})))
}

/// Moves the task's open session to another login, in place. Takes up to a few minutes while Claude Code copies the conversation.
fn cmd_account(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let to = a.flag("to").ok_or("Say which login: --to <login>.")?;
    let text = crate::record::switch::switch_account(ctx.conn, ctx.herdr, &ctx.data_dir, &rec.task.id, to, chrono::Utc::now())?;
    Ok(Reply::new(text.clone(), json!({"task": rec.slug, "outcome": text})))
}

fn cmd_park(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    session::park(ctx.conn, ctx.herdr, &rec)?;
    Ok(Reply::new("Parked.", json!({"task": rec.slug})))
}

fn cmd_close(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = store::resolve_task(ctx.conn, a.at(1, "the task")?)?;
    let warnings = session::close(ctx.conn, ctx.herdr, &rec, a.has("dropped"), &ctx.data_dir)?;
    Ok(Reply::new(closed_text(&warnings), json!({"task": rec.slug, "warnings": warnings})))
}

/// What `close` prints: "Closed." and then each warning on its own line.
pub(crate) fn closed_text(warnings: &[String]) -> String {
    std::iter::once("Closed.".to_string()).chain(warnings.iter().cloned()).collect::<Vec<_>>().join("\n")
}

fn cmd_sweep(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let lines = session::sweep(ctx.conn, ctx.herdr, chrono::Utc::now(), a.has("force"))?;
    let text = if lines.is_empty() { "Nothing to tidy.".to_string() } else { lines.join("\n") };
    Ok(Reply::new(text, json!({"done": lines})))
}

fn cmd_tree(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let rec = task_of(ctx, a)?;
    match a.pos.get(1).map(String::as_str) {
        Some("add") => {
            let given = PathBuf::from(a.at(2, "the repository folder")?);
            let repo = if given.is_absolute() { given } else { ctx.cwd.join(given) };
            let root = crate::folders::trees_root(ctx.conn, &repo);
            let path = trees::add(ctx.conn, &rec, &repo, a.flag("branch"), &root)?;
            Ok(Reply::new(path.display().to_string(), json!({"path": path})))
        }
        Some("done") => {
            let warnings = trees::done_all(ctx.conn, &rec, &ctx.data_dir.join("salvage"))?;
            let text = if warnings.is_empty() { "Removed. Anything unsaved is under the task's files.".to_string() } else { warnings.join("\n") };
            Ok(Reply::new(text, json!({"warnings": warnings})))
        }
        _ => Err("Use: unpack tree add <repository folder> [--branch B] | unpack tree done".to_string()),
    }
}

// ---- settings ----

fn cmd_config(ctx: &Ctx, a: &Args) -> Result<Reply, String> {
    let key = a.at(2, "the key")?;
    if !key.starts_with("record.") {
        return Err("Only keys that start with record. can be read or set here.".to_string());
    }
    match a.at(1, "get or set")? {
        "get" => {
            let value = cfg_get(ctx.conn, key).unwrap_or_default();
            Ok(Reply::new(value.clone(), json!({"key": key, "value": value})))
        }
        "set" => {
            cfg_set(ctx.conn, key, &a.text(3)?)?;
            Ok(Reply::new("Saved.", json!({"key": key})))
        }
        "unset" => {
            ctx.conn.execute("DELETE FROM settings WHERE key = ?1", [key]).map_err(|e| e.to_string())?;
            Ok(Reply::new("Cleared.", json!({"key": key})))
        }
        other => Err(format!("Unknown config action {other:?}; use get, set or unset.")),
    }
}

/// A consistent copy of the database as it is now, taken without adding the new tables to it.
pub fn backup(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    if !from.is_file() {
        return Err(format!("There is no database at {}", from.display()));
    }
    if to.exists() {
        return Err(format!("{} already exists; a backup is never overwritten.", to.display()));
    }
    let conn = Connection::open(from).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [to.to_string_lossy()]).map(|_| ()).map_err(|e| format!("Could not back up the database: {e}"))
}

/// Entry point of the console program: opens the database and runs one command.
pub fn main_from_env() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = crate::headless::data_dir();
    if args.first().map(String::as_str) == Some("backup") {
        // Before the database is opened the usual way, which would upgrade it.
        let done = args.get(1).ok_or("Give the file to write the backup to.".to_string()).and_then(|to| backup(&dir.join("tasks.db"), std::path::Path::new(to)));
        return match done {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    let conn = match std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| crate::db::open(&dir.join("tasks.db")).map_err(|e| e.to_string())) {
        Ok(conn) => conn,
        Err(e) => {
            eprintln!("Could not open the database in {}: {e}", dir.display());
            return 1;
        }
    };
    let stdin = (args.first().map(String::as_str) == Some("hook")).then(|| std::io::read_to_string(std::io::stdin()).unwrap_or_default());
    let herdr = crate::record::herdr_tui::pick_herdr(&conn);
    let ctx = Ctx {
        conn: &conn,
        herdr: herdr.as_ref(),
        task_env: std::env::var("UNPACK_TASK").ok().filter(|v| !v.trim().is_empty()),
        desk_env: std::env::var("UNPACK_DESK").ok().filter(|v| !v.trim().is_empty()),
        rules_env: std::env::var("UNPACK_RULES").ok().filter(|v| !v.trim().is_empty()),
        data_dir: dir,
        cwd: std::env::current_dir().unwrap_or_default(),
        stdin,
    };
    let out = run(&ctx, &args);
    if out.code == 0 {
        if !out.text.is_empty() {
            println!("{}", out.text);
        }
    } else {
        eprintln!("{}", out.text);
    }
    out.code
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
