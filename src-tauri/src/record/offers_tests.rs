use super::*;
use crate::db::open_memory;
use crate::record::store::{add_source, create_task, list_entries, resolve_task, EntryKind};

#[test]
fn a_suggestion_waits_for_a_yes_and_becomes_a_task() {
    let conn = open_memory().unwrap();
    let source = add_source(&conn, "email", Some("Alex Morgan"), "Can someone price the Beacon plan?", None).unwrap();
    let id = suggest(&conn, "Pricing", "Price the Beacon plan", "Alex Morgan asks for a price by Friday", Some(&source), Some("desk-1")).unwrap();
    let other = suggest(&conn, "Cloud", "Rotate the keys", "Seen in the Atlas channel", None, None).unwrap();
    assert!(suggest(&conn, "Cloud", "  ", "x", None, None).is_err(), "a suggestion needs a title");

    let open = open_suggestions(&conn).unwrap();
    assert_eq!(open.len(), 2);
    assert_eq!((open[0].title.as_str(), open[0].space.as_str(), open[0].sender.as_deref(), open[0].source_kind.as_deref()), ("Price the Beacon plan", "Pricing", Some("Alex Morgan"), Some("email")));
    assert!(resolve_task(&conn, "price-the-beacon-plan").is_err(), "nothing is added until the owner says so");

    assert_eq!(decide_suggestion(&conn, &id, true).unwrap().as_deref(), Some("price-the-beacon-plan"));
    let rec = resolve_task(&conn, "price-the-beacon-plan").unwrap();
    assert_eq!(rec.space.as_ref().unwrap().name, "Pricing");
    let asks: Vec<_> = list_entries(&conn, &rec.task.id, None).unwrap().into_iter().filter(|e| e.kind == EntryKind::Ask).collect();
    assert_eq!((asks[0].body.as_str(), asks[0].source_id.as_deref()), ("Alex Morgan asks for a price by Friday", Some(source.as_str())));
    let desk: Option<String> = conn.query_row("SELECT desk_id FROM tasks WHERE id = ?1", [&rec.task.id], |r| r.get(0)).unwrap();
    assert_eq!(desk.as_deref(), Some("desk-1"), "its results go back to the front desk that found it");

    assert_eq!(decide_suggestion(&conn, &other, false).unwrap(), None);
    assert!(open_suggestions(&conn).unwrap().is_empty());
    assert!(decide_suggestion(&conn, &id, true).is_err(), "decided once");
    assert!(decide_suggestion(&conn, "nope", true).is_err());
}

#[test]
fn achievements_are_suggested_kept_edited_and_removed() {
    let conn = open_memory().unwrap();
    let rec = create_task(&conn, "Platform", "Fix the importer").unwrap();
    let suggested = crate::record::store::suggest_achievement(&conn, &rec.task.id, "Importer handles bad rows", "Imports stopped on the first bad row", "Nightly loads finish").unwrap();
    let by_hand = save_achievement(&conn, None, "Atlas went live", "", "First customer on it", "2026-03-02").unwrap();
    assert!(save_achievement(&conn, None, " ", "", "", "2026-03-02").is_err());
    assert!(save_achievement(&conn, None, "x", "", "", "March").is_err(), "the day is YYYY-MM-DD");

    let all = list_achievements(&conn).unwrap();
    let find = |id: &str| all.iter().find(|a| a.id == id).unwrap().clone();
    assert_eq!((find(&suggested).status.as_str(), find(&suggested).task_id.as_deref()), ("suggested", Some(rec.task.id.as_str())));
    assert_eq!((find(&by_hand).status.as_str(), find(&by_hand).happened_on.as_str(), find(&by_hand).task_id), ("kept", "2026-03-02", None));
    assert_eq!(waiting_achievements(&conn).unwrap(), 1);

    decide_achievement(&conn, &suggested, true).unwrap();
    save_achievement(&conn, Some(&suggested), "Importer survives bad rows", "Before", "After", "2026-02-01").unwrap();
    let all = list_achievements(&conn).unwrap();
    let a = all.iter().find(|a| a.id == suggested).unwrap();
    assert_eq!((a.status.as_str(), a.title.as_str(), a.background.as_str(), a.value.as_str(), a.happened_on.as_str()), ("kept", "Importer survives bad rows", "Before", "After", "2026-02-01"));
    assert_eq!(all[0].id, by_hand, "newest first");
    assert_eq!(waiting_achievements(&conn).unwrap(), 0);

    decide_achievement(&conn, &by_hand, false).unwrap();
    assert_eq!(list_achievements(&conn).unwrap().len(), 1, "a removed one is not shown");
    assert!(decide_achievement(&conn, "nope", true).is_err());
    assert!(save_achievement(&conn, Some("nope"), "x", "", "", "2026-03-02").is_err());
}
