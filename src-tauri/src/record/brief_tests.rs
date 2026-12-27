use super::*;
use crate::db::open_memory;
use crate::record::store::*;

fn entry<'a>(task_id: &'a str, kind: EntryKind, body: &'a str) -> NewEntry<'a> {
    NewEntry { task_id, kind, body, why: None, replaces: None, source_id: None, answer_to: None, session_id: None }
}

fn full_task(conn: &rusqlite::Connection) -> TaskRecord {
    let t = create_task(conn, "Atlas", "Fix the importer").unwrap();
    let id = t.task.id.clone();
    let src = add_source(conn, "chat", Some("Alex Morgan"), "The importer loses rows, can you look?", None).unwrap();
    let mut ask = entry(&id, EntryKind::Ask, "Find why the importer loses rows");
    ask.source_id = Some(&src);
    add_entry(conn, &ask).unwrap();
    set_stands(conn, &id, "Cause found, fix half written", Some("Finish the batch route")).unwrap();
    let mut d = entry(&id, EntryKind::Decision, "Use the batch route");
    d.why = Some("it keeps the order");
    d.replaces = Some("row by row");
    add_entry(conn, &d).unwrap();
    let q = add_entry(conn, &entry(&id, EntryKind::Question, "Was the old export kept?")).unwrap();
    let mut a = entry(&id, EntryKind::Answer, "Yes, for a year");
    a.answer_to = Some(&q.id);
    add_entry(conn, &a).unwrap();
    add_entry(conn, &entry(&id, EntryKind::Question, "Drop or keep bad rows?")).unwrap();
    add_watch(conn, &id, "Jordan's review", "pull_request", Some("PR 12")).unwrap();
    add_entry(conn, &entry(&id, EntryKind::Finding, "Rows with a dash are dropped")).unwrap();
    add_file(conn, &id, "C:/work/notes/a.md", "Notes", "what was found").unwrap();
    add_entry(conn, &entry(&id, EntryKind::Progress, "Wrote the first half")).unwrap();
    let s = insert_session(conn, &id, "claude-old-1", "a", "t1", "p1", "tb1").unwrap();
    end_session(conn, &s, "parked").unwrap();
    resolve_task(conn, &id).unwrap()
}

#[test]
fn brief_has_sections_in_order() {
    let conn = open_memory().unwrap();
    let brief = build_brief(&conn, &full_task(&conn)).unwrap();
    let marks = [
        "Fix the importer",
        "## What was asked",
        "Alex Morgan",
        "The importer loses rows, can you look?",
        "## Where it stands",
        "Cause found, fix half written",
        "## Next",
        "Finish the batch route",
        "## Decisions",
        "## Answers from the owner",
        "Yes, for a year",
        "## Open questions",
        "Drop or keep bad rows?",
        "## Waiting on",
        "Jordan's review",
        "## Findings",
        "Rows with a dash are dropped",
        "## Files",
        "C:/work/notes/a.md",
        "## Latest entries",
        "Wrote the first half",
        "## Where to dig",
        "claude-old-1",
        "You are working one task for the owner.",
    ];
    let mut at = 0;
    for m in marks {
        let found = brief[at..].find(m).unwrap_or_else(|| panic!("{m:?} is missing or out of order in:\n{brief}"));
        at += found + m.len();
    }
    assert!(brief.ends_with(&session_rules(None)));
}

#[test]
fn brief_includes_why_and_replaces() {
    let conn = open_memory().unwrap();
    let brief = build_brief(&conn, &full_task(&conn)).unwrap();
    assert!(brief.contains("Use the batch route"));
    assert!(brief.contains("why: it keeps the order"), "{brief}");
    assert!(brief.contains("before: row by row"), "{brief}");
}

#[test]
fn brief_of_an_empty_task_still_has_the_rules() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "New thing").unwrap();
    let brief = build_brief(&conn, &t).unwrap();
    assert!(brief.contains("New thing") && brief.contains("Nothing is recorded yet"), "{brief}");
    assert!(!brief.contains("## Decisions"));
    assert!(brief.ends_with(&session_rules(None)));
}

#[test]
fn rules_are_the_fixed_copy() {
    assert!(SESSION_RULES.starts_with("You are working one task for the owner. The record is the memory, not this conversation."));
    assert_eq!(SESSION_RULES.lines().count(), 16);
    for words in ["unpack draft --via", "Never paste a draft into `ask`", "someone who has forgotten this task", "--outcome done|partly|blocked", "--did", "--check"] {
        assert!(SESSION_RULES.contains(words), "{words}");
    }
    for words in [
        "--options",
        "unpack suggest --space",
        "Do not keep anything running in the background to wait for the owner. When something arrives you are told; then run `unpack wait --timeout 1` to read it.",
        "The owner does not see this terminal.",
        "Never end a turn asking in the terminal.",
        "One decision per question; two decisions are two asks.",
        "`--recommend`",
        "unpack guide",
        "Write every file path in full, one per line.",
        "unpack step add",
    ] {
        assert!(SESSION_RULES.contains(words), "{words}");
    }
    assert!(!SESSION_RULES.contains("Keep `unpack wait` running"), "sessions no longer wait in the background");
}

#[test]
fn the_computer_line_follows_the_setting_then_the_build() {
    assert_eq!(computer_line(Some("mac")), "The owner's computer runs macOS; commands are for zsh.");
    assert_eq!(computer_line(Some(" Windows ")), "The owner's computer runs Windows; commands are for PowerShell.");
    let built = if cfg!(target_os = "macos") { "macOS" } else { "Windows" };
    assert!(computer_line(None).contains(built) && computer_line(Some("other")).contains(built));
    let rules = session_rules(Some("mac"));
    assert!(rules.starts_with(SESSION_RULES) && rules.ends_with("- The owner's computer runs macOS; commands are for zsh."));
    let conn = open_memory().unwrap();
    crate::record::cfg_set(&conn, "record.os", "mac").unwrap();
    let t = create_task(&conn, "Atlas", "New thing").unwrap();
    assert!(build_brief(&conn, &t).unwrap().ends_with("commands are for zsh."));
}

#[test]
fn the_brief_carries_the_owners_notes_and_a_brought_in_session_is_told_to_name_its_task() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Atlas", "Fix the loader").unwrap();
    let plain = build_brief(&conn, &t).unwrap();
    assert!(!plain.contains("About the owner") && !plain.contains("--task fix-the-loader"));
    crate::record::cfg_set(&conn, "record.owner_notes", "Alex Morgan reviews every Atlas change.").unwrap();
    let session = crate::record::store::insert_session(&conn, &t.task.id, "conv-1", "", "t1", "t1", "tb1").unwrap();
    crate::record::store::set_brought_in(&conn, &session).unwrap();
    let brief = build_brief(&conn, &t).unwrap();
    assert!(brief.contains("## About the owner\nAbout the owner and how they work (their own words):\nAlex Morgan reviews every Atlas change."), "{brief}");
    assert!(brief.contains("add `--task fix-the-loader` to every unpack command"), "{brief}");
    let old = build_brief_for(&conn, &t, true).unwrap();
    assert!(!old.contains("About the owner"), "a 0.6.0 session's brief stays as it was");
}
