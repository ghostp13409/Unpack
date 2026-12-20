use super::*;
use crate::db::open_memory;
use crate::record::store::{add_source, list_entries, resolve_task, EntryKind};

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
