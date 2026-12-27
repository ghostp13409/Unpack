//! The brief a fresh session starts from. It has to beat a compacted
//! conversation: every ask and decision in full, and pointers to dig further.

use super::store::{self, Entry, EntryKind, TaskRecord};
use rusqlite::Connection;

pub const SESSION_RULES: &str = "You are working one task for the owner. The record is the memory, not this conversation.
- After each real step: `unpack stand \"<where it stands>\" --next \"<next step>\"` and `unpack note finding|decision|progress \"<text>\" [--why \"<reason>\"] [--replaces \"<what it was before>\"]`.
- When the work has parts, keep its steps current: `unpack step add \"<step>\"`, `unpack step done \"<step>\"`.
- Register every file you produce: `unpack file add <path> --title \"<title>\" --summary \"<one line>\"`.
- Write every file path in full, one per line. Never a folder followed by bare file names.
- The owner does not see this terminal. Anything you need from them goes through `unpack ask`: a question, a choice, and also a go-ahead before something that cannot be undone or that other people will see (sending a message, deleting, pushing, deploying). Put exactly what will happen in `--context`. Never end a turn asking in the terminal.
- Ask: `unpack ask \"<the question, one or two sentences>\" --context \"<what the owner needs to know to answer>\" --options \"<first answer> | <second answer>\" --recommend \"<first answer>\"`. Use `--open` instead of `--options` only when there are no fixed answers. Do not use the built-in question prompt.
- One decision per question; two decisions are two asks. Give `--options` whenever the answer is a yes/no or a choice, and say which you would pick with `--recommend`.
- Anything that leaves in the owner's name (a chat message, an email, a ticket comment) goes through `unpack draft --via teams|email|c2c|jira --to \"<name>\" --body-file <path>` (or `\"<message>\"` for one line), with `--where`, `--subject`, `--file` and `--about` as they apply. Never paste a draft into `ask`. Send it only after the owner says so, exactly as approved. See `unpack draft --help`.
- Write every question for someone who has forgotten this task: background first, no acronyms or code names of your own.
- Steps the owner must do by hand: `unpack guide \"<title>\" --step \"<one action>\" --cmd \"<exact command>\" --step \"...\"`. One action per step, the exact command in `--cmd`.
- Come across work that is a separate task? `unpack suggest --space <space> --title \"<title>\" \"<the ask>\"`; the owner decides whether to add it.
- Blocked on something outside? `unpack watch add \"<what you are waiting on>\"`.
- Do not keep anything running in the background to wait for the owner. When something arrives you are told; then run `unpack wait --timeout 1` to read it.
- Finished? `unpack report \"<2-4 sentences: what was done, what the owner should look at or do next>\" --outcome done|partly|blocked --did \"<one thing done>\" --check \"<what the owner should look at or do>\" [--link \"<title> | <url>\"] [--file <path>]`, then `unpack achieve` if it is worth remembering, then stop.
- Task facts go to the record, not to memory files. Need more than the brief? `unpack show <task> --full`, `unpack search <words>`, `unpack recall <words>`.";

/// The rules version 0.6.0 briefed its sessions with, word for word. A session it opened (no `UNPACK_RULES`, see
/// `cli::legacy_session`) keeps getting these after an update, so the rules of work already running never change under it.
pub const SESSION_RULES_V1: &str = "You are working one task for the owner. The record is the memory, not this conversation.
- After each real step: `unpack stand \"<where it stands>\" --next \"<next step>\"` and `unpack note finding|decision|progress \"<text>\" [--why \"<reason>\"] [--replaces \"<what it was before>\"]`.
- Register every file you produce: `unpack file add <path> --title \"<title>\" --summary \"<one line>\"`.
- Need the owner? `unpack ask \"<question>\" --options \"<first answer> | <second answer>\"` (leave `--options` out for an open question). Do not use the built-in question prompt.\n- Come across work that is a separate task? `unpack suggest --space <space> --title \"<title>\" \"<the ask>\"`; the owner decides whether to add it.
- Blocked on something outside? `unpack watch add \"<what you are waiting on>\"`.
- Keep `unpack wait` running in the background at all times. When it prints something, act on it and start it again.
- Finished? `unpack report \"<result in plain words>\"`, then `unpack achieve` if it is worth remembering, then stop.
- Task facts go to the record, not to memory files. Need more than the brief? `unpack show <task> --full`, `unpack search <words>`, `unpack recall <words>`.";

/// Which computer the owner's commands are for: the setting `record.os` (`windows` or `mac`) when set, else the build.
pub fn computer_line(os_setting: Option<&str>) -> &'static str {
    let mac = match os_setting.map(|s| s.trim().to_lowercase()) {
        Some(s) if s == "mac" || s == "macos" => true,
        Some(s) if s == "windows" => false,
        _ => cfg!(target_os = "macos"),
    };
    if mac { "The owner's computer runs macOS; commands are for zsh." } else { "The owner's computer runs Windows; commands are for PowerShell." }
}

/// The standing rules for a task session, with the line about the owner's computer.
pub fn session_rules(os_setting: Option<&str>) -> String {
    format!("{SESSION_RULES}\n- {}", computer_line(os_setting))
}

const FINDINGS_SHOWN: usize = 15;
const OTHERS_SHOWN: usize = 8;
const SOURCE_CHARS: usize = 1500;

fn day(stamp: &str) -> &str {
    &stamp[..stamp.len().min(10)]
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max { text.to_string() } else { format!("{}… (cut; the full text is in the record)", text.chars().take(max).collect::<String>()) }
}

fn section(out: &mut Vec<String>, title: &str, lines: Vec<String>) {
    if !lines.is_empty() {
        out.push(format!("\n## {title}"));
        out.extend(lines);
    }
}

/// The owner's own notes about how they work, as a brief or a front desk's rules carry them (at most `OWNER_NOTES_MAX` characters).
pub fn owner_notes(conn: &Connection) -> Option<String> {
    let notes = super::cfg_get(conn, "record.owner_notes")?;
    Some(notes.trim().chars().take(OWNER_NOTES_MAX).collect())
}

/// The longest the owner's notes may be.
pub const OWNER_NOTES_MAX: usize = 3000;
/// How a brief and a front desk's rules introduce the owner's notes.
pub const OWNER_NOTES_HEAD: &str = "About the owner and how they work (their own words):";

/// What a session started outside Unpack (brought in from Herdr) must add, since it has no `UNPACK_TASK` and no hooks.
pub fn outside_line(slug: &str) -> String {
    format!("This session was not started by Unpack, so the unpack command cannot tell which task it is: add `--task {slug}` to every unpack command (stand, note, ask, report, wait, file, step, guide...). When you are told something arrived, run `unpack wait --timeout 1 --task {slug}`.")
}

/// The brief under the current rules.
pub fn build_brief(conn: &Connection, task: &TaskRecord) -> Result<String, String> {
    build_brief_for(conn, task, false)
}

/// The brief; `legacy` gives a session opened by 0.6.0 the rules it was started with.
pub fn build_brief_for(conn: &Connection, task: &TaskRecord, legacy: bool) -> Result<String, String> {
    let id = &task.task.id;
    let mut entries = store::list_entries(conn, id, None)?;
    entries.reverse(); // oldest first
    let of = |kind: EntryKind| entries.iter().filter(move |e| e.kind == kind);

    let space = task.space.as_ref().map(|s| s.name.as_str()).unwrap_or("(no space)");
    let mut out = vec![format!("# Task: {}", task.task.title), format!("Space: {space}   task: {}   id: {id}", task.slug)];

    let mut asks = Vec::new();
    for e in of(EntryKind::Ask) {
        let source = match &e.source_id {
            Some(source_id) => store::get_source(conn, source_id)?,
            None => None,
        };
        match source {
            Some(s) => {
                asks.push(format!("- {} ({}, {}): {}", day(&e.created_at), s.kind, s.sender.as_deref().unwrap_or("unknown sender"), e.body));
                asks.push(format!("  Original message: {}", clip(&s.body, SOURCE_CHARS)));
            }
            None => asks.push(format!("- {}: {}", day(&e.created_at), e.body)),
        }
    }
    section(&mut out, "What was asked", asks);
    // A task made in the app or over MCP says what it is about here, not in an ask.
    if !task.task.description.trim().is_empty() {
        section(&mut out, "Description", vec![clip(task.task.description.trim(), SOURCE_CHARS)]);
    }

    if !task.stands.is_empty() {
        section(&mut out, "Where it stands", vec![task.stands.clone()]);
    }
    if !task.next_step.is_empty() {
        section(&mut out, "Next", vec![task.next_step.clone()]);
    }

    let mut decisions = Vec::new();
    for e in of(EntryKind::Decision) {
        decisions.push(format!("- {}: {}", day(&e.created_at), e.body));
        decisions.extend(e.why.iter().map(|w| format!("  why: {w}")));
        decisions.extend(e.replaces.iter().map(|r| format!("  before: {r}")));
    }
    section(&mut out, "Decisions", decisions);

    let question_of = |answer: &Entry| entries.iter().find(|q| Some(&q.id) == answer.answer_to.as_ref()).map(|q| q.body.clone()).unwrap_or_default();
    let answers = of(EntryKind::Answer).map(|a| format!("- {}: \"{}\" → {}", day(&a.created_at), question_of(a), a.body)).collect();
    section(&mut out, "Answers from the owner", answers);

    let open = store::waiting_for_owner(conn, Some(id))?
        .iter()
        .map(|q| match q.kind {
            EntryKind::Draft => format!("- Draft {} (shown to the owner {}, not decided yet; do not send it)", crate::cli::draft_line(q), day(&q.created_at)),
            _ => format!("- {} (asked {}, not answered yet)", q.body, day(&q.created_at)),
        })
        .collect();
    section(&mut out, "Open questions", open);

    let watches = store::list_watches(conn, Some(id))?
        .iter()
        .map(|w| format!("- {}{} (since {})", w.what, w.reference.as_ref().map(|r| format!(" [{r}]")).unwrap_or_default(), day(&w.since)))
        .collect();
    section(&mut out, "Waiting on", watches);

    let findings: Vec<&Entry> = of(EntryKind::Finding).collect();
    let skipped = findings.len().saturating_sub(FINDINGS_SHOWN);
    let mut lines: Vec<String> = findings[skipped..].iter().map(|e| format!("- {}: {}", day(&e.created_at), e.body)).collect();
    if skipped > 0 {
        lines.insert(0, format!("({skipped} older findings are in `unpack show {} --full`)", task.slug));
    }
    section(&mut out, "Findings", lines);

    let files = store::list_files(conn, id)?
        .iter()
        .map(|f| format!("- {} — {}{}", f.path, f.title, if f.summary.is_empty() { String::new() } else { format!(": {}", f.summary) }))
        .collect();
    section(&mut out, "Files", files);

    let others: Vec<&Entry> = entries.iter().filter(|e| matches!(e.kind, EntryKind::Progress | EntryKind::Checkpoint | EntryKind::Result | EntryKind::Guide)).collect();
    let from = others.len().saturating_sub(OTHERS_SHOWN);
    section(&mut out, "Latest entries", others[from..].iter().map(|e| format!("- {} {}: {}", day(&e.created_at), e.kind.as_str(), e.body)).collect());

    if entries.is_empty() && task.stands.is_empty() {
        out.push("\nNothing is recorded yet. Start by writing down what you were asked and where it stands.".to_string());
    }

    let mut dig = vec![
        format!("- Everything recorded for this task: `unpack show {} --full`", task.slug),
        "- Anything in the whole record: `unpack search <words>`".to_string(),
        "- What earlier sessions of this task said: `unpack recall <words>`".to_string(),
    ];
    let earlier: Vec<String> = store::sessions_for_task(conn, id)?
        .into_iter()
        .filter(|s| s.ended_at.is_some())
        .filter_map(|s| s.claude_session_id.filter(|c| !c.is_empty()).map(|c| format!("{c} (ended {})", day(s.ended_at.as_deref().unwrap_or("")))))
        .collect();
    if !earlier.is_empty() {
        dig.push(format!("- Earlier sessions: {}", earlier.join(", ")));
    }
    section(&mut out, "Where to dig", dig);

    if legacy {
        out.push(format!("\n## How to work\n{SESSION_RULES_V1}"));
        return Ok(out.join("\n"));
    }
    if let Some(notes) = owner_notes(conn) {
        out.push(format!("\n## About the owner\n{OWNER_NOTES_HEAD}\n{notes}"));
    }
    let mut rules = session_rules(super::cfg_get(conn, "record.os").as_deref());
    if store::live_session_brought_in(conn, id)? {
        rules.push_str(&format!("\n- {}", outside_line(&task.slug)));
    }
    out.push(format!("\n## How to work\n{rules}"));
    Ok(out.join("\n"))
}

#[cfg(test)]
#[path = "brief_tests.rs"]
mod tests;
