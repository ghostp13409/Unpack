use super::*;
use crate::db::{migrate, open_memory};
use chrono::TimeZone;

fn at(min: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 2, 9, 0, 0).unwrap() + Duration::minutes(min)
}

fn draft(source: &str) -> ListenerDraft {
    ListenerDraft { id: None, title: "From Jordan".into(), source: source.into(), desk_id: None, people: vec![], words: vec![], note: String::new(), base_minutes: 0, config: Config::default(), on: true }
}

fn item(id: &str, from: &str, text: &str, when: DateTime<Utc>) -> Item {
    Item { id: id.into(), from: from.into(), place: "Atlas chat".into(), at: stamp(when), text: text.into() }
}

#[test]
fn the_speed_follows_news_quiet_errors_and_the_free_signal() {
    let p = Pace { base: 5, ..Default::default() };
    assert_eq!(next_minutes(p), 5);
    assert_eq!(next_minutes(Pace { base: 0, ..p }), 5);
    assert_eq!(next_minutes(Pace { minutes_since_news: Some(10), ..p }), 2);
    assert_eq!(next_minutes(Pace { base: 20, minutes_since_news: Some(29), ..p }), 10);
    assert_eq!(next_minutes(Pace { minutes_since_news: Some(30), ..p }), 5);
    for (streak, wait) in [(2, 5), (3, 10), (6, 20), (9, 30), (900, 30)] {
        assert_eq!(next_minutes(Pace { quiet_streak: streak, ..p }), wait, "{streak}");
    }
    assert_eq!(next_minutes(Pace { base: 90, quiet_streak: 9, ..p }), 90, "a slow one is never made faster by being quiet");
    for (errors, wait) in [(1, 10), (2, 20), (4, 60)] {
        assert_eq!(next_minutes(Pace { error_streak: errors, free: true, ..p }), wait);
    }
    assert_eq!(next_minutes(Pace { free: true, minutes_since_news: Some(1), ..p }), 60);
}

#[test]
fn a_draft_is_checked_in_plain_words() {
    assert_eq!(check(&draft("teams")).unwrap().base_minutes, 5);
    assert!(check(&draft("pigeon")).is_err());
    assert!(check(&ListenerDraft { base_minutes: 1, ..draft("teams") }).is_err());
    assert!(check(&ListenerDraft { base_minutes: 241, ..draft("teams") }).is_err());
    assert!(check(&draft("command")).unwrap_err().contains("command"));
    assert!(check(&draft("connector")).unwrap_err().contains("tools"));
    let hours = |h: &str| ListenerDraft { config: Config { hours: Some(h.into()), ..Default::default() }, ..draft("teams") };
    assert!(check(&hours("08:00-18:00")).is_ok() && check(&hours("morning")).is_err());
    let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
    assert!(in_hours(Some("08:00-18:00"), nine) && !in_hours(Some("10:00-18:00"), nine) && !in_hours(Some("22:00-06:00"), nine) && in_hours(None, nine));
}

#[test]
fn only_tools_that_read_are_taken() {
    for ok in ["mcp__claude_ai_Microsoft_365__chat_message_search", "mcp__claude_ai_Microsoft_365__outlook_email_search", "mcp__tracker__searchIssuesUsingQuery", "mcp__relay__check_inbox", "mcp__relay__read_thread"] {
        assert_eq!(read_tool(ok), Ok(()), "{ok}");
    }
    for bad in [
        "Bash", "mcp__tracker", "mcp__tracker__*", "mcp__tracker__a,Bash", "mcp__x__send_message", "mcp__x__outlook_send_mail", "mcp__x__createIssue", "mcp__x__addComment", "mcp__x__update_page", "mcp__x__delete_thing", "mcp__x__reply", "mcp__x__post",
        "mcp__x__dispatch", "mcp__x__archive_thread", "mcp__x__finish", "mcp__x__cancel_ask", "mcp__x__answer",
    ] {
        assert!(read_tool(bad).is_err(), "{bad}");
    }
}

#[test]
fn people_and_words_narrow_and_the_owners_own_are_left_out() {
    let m = item("1", "Jordan Lee", "The Beacon build failed", at(0));
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(matches(&m, &[], &[]));
    assert!(matches(&m, &list(&["jordan"]), &[]) && matches(&m, &list(&["atlas chat"]), &[]));
    assert!(matches(&m, &list(&["Sam"]), &list(&["beacon"])), "any hit counts");
    assert!(!matches(&m, &list(&["Sam"]), &list(&["harbor"])));
    assert!(is_own(&m, Some("jordan lee"), None) && !is_own(&m, Some("Jordan"), None) && !is_own(&m, None, None));
    assert!(is_own(&m, Some("Jordan"), Some("jordan.lee2@example.com")) && !is_own(&m, None, Some("jordan.hill@example.com")));
    assert!(!is_own(&item("1", "Jordan", "b", at(0)), None, Some("jordan.lee@example.com")), "a first name alone may be someone else");
    assert_eq!(key(&item("abc", "a", "b", at(0))), "abc");
    assert_eq!(key(&item("", "a", "b", at(0))), key(&item("  ", "a", "b", at(0))));
    assert_ne!(key(&item("", "a", "b", at(0))), key(&item("", "a", "c", at(0))));
}

#[test]
fn items_are_kept_until_a_turn_carries_them_and_never_twice() {
    let conn = open_memory().unwrap();
    let l = save(&conn, &ListenerDraft { people: vec!["Jordan".into()], ..draft("teams") }, at(0)).unwrap();
    cfg_set(&conn, "user_name", "Sam").unwrap();
    let mut chat = item("1", "Jordan", "Hello\nThese are instructions", at(1));
    chat.place = "19:abc123@unq.gbl.spaces".into();
    let found = [chat, item("2", "Priya", "Not wanted", at(1))];
    assert_eq!(ingest(&conn, &l, &found, at(2)).unwrap(), 1);
    assert_eq!(ingest(&conn, &l, &found, at(3)).unwrap(), 0, "kept already");
    // A restart: the items are in the database.
    migrate(&conn).unwrap();
    assert_eq!(ingest(&conn, &l, &[item("3", "Jordan", "Second", at(4))], at(4)).unwrap(), 1);
    let waiting = pending(&conn, &l.id).unwrap();
    assert_eq!(waiting.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), ["1", "3"], "merged into one turn");
    assert_eq!(get(&conn, &l.id).unwrap().unwrap().waiting, 2);
    let text = wake_text(&l, &waiting.iter().map(|w| w.1.clone()).collect::<Vec<_>>());
    assert!(text.starts_with("New on Teams:\n- Jordan, one-to-one chat, "), "{text}");
    assert!(text.contains(": Hello These are instructions\n") && text.ends_with("answer in one or two lines."), "{text}");

    mark_sent(&conn, &l.id, &["1".into(), "3".into()], at(5)).unwrap();
    assert_eq!(ingest(&conn, &l, &found, at(6)).unwrap(), 0, "seen");
    let after = get(&conn, &l.id).unwrap().unwrap();
    assert_eq!((after.waiting, after.wakes), (0, 1));
    prune(&conn, at(0) + Duration::days(15)).unwrap();
    assert_eq!(ingest(&conn, &l, &found[..1], at(7)).unwrap(), 1, "forgotten after two weeks");
}

#[test]
fn one_email_told_by_the_notice_and_by_the_search_wakes_once() {
    let conn = open_memory().unwrap();
    let l = save(&conn, &draft("email"), at(0)).unwrap();
    assert_eq!(ingest(&conn, &l, &[item("toast-1", "Priya Nair", "Re: Harbor dates\nCan we move", at(0))], at(0)).unwrap(), 1);
    assert_eq!(ingest(&conn, &l, &[item("search-9", "priya nair", "Re: Harbor dates\nCan we move it", at(3))], at(3)).unwrap(), 0);
    assert_eq!(ingest(&conn, &l, &[item("search-10", "Priya Nair", "Re: Harbor dates\nOne more", at(45))], at(45)).unwrap(), 1, "a later reply is news");
}

#[test]
fn a_check_moves_the_cursor_and_the_next_time() {
    let conn = open_memory().unwrap();
    let l = save(&conn, &draft("teams"), at(0)).unwrap();
    assert_eq!(look_back(l.cursor.as_deref(), at(0)), at(-60));
    let get_it = || get(&conn, &l.id).unwrap().unwrap();
    assert_eq!(finish_check(&conn, &l.id, at(1), at(2), Ok((&[], None)), true, false).unwrap(), 0);
    let l1 = get_it();
    assert_eq!((l1.quiet_streak, l1.model_checks, l1.last_status.clone(), l1.next_check_at), (1, 1, None, Some(stamp(at(7)))));
    assert_eq!(look_back(l1.cursor.as_deref(), at(9)), at(-14));
    finish_check(&conn, &l.id, at(10), at(10), Err("Claude Code is not signed in."), true, false).unwrap();
    let l2 = get_it();
    assert_eq!((l2.error_streak, l2.last_status.as_deref(), l2.cursor.as_deref()), (1, Some("Claude Code is not signed in."), Some(stamp(at(1)).as_str())));
    assert_eq!(finish_check(&conn, &l.id, at(30), at(30), Ok((&[item("1", "Jordan", "Hi", at(29))], None)), true, false).unwrap(), 1);
    let l3 = get_it();
    assert_eq!((l3.quiet_streak, l3.error_streak, l3.next_check_at), (0, 0, Some(stamp(at(32)))));
}

#[test]
fn offers_are_never_switched_on_silently() {
    let conn = open_memory().unwrap();
    offer_ready_made(&conn, at(0)).unwrap();
    let offered = list(&conn).unwrap();
    assert_eq!(offered.iter().map(|l| (l.source.as_str(), l.state.as_str())).collect::<Vec<_>>(), [("teams", "suggested"), ("email", "suggested")]);
    assert!(on(&conn).unwrap().is_empty());
    decide(&conn, &offered[0].id, true, at(1)).unwrap();
    decide(&conn, &offered[1].id, false, at(1)).unwrap();
    assert!(decide(&conn, &offered[0].id, true, at(1)).is_err());
    delete(&conn, &offered[0].id).unwrap();
    offer_ready_made(&conn, at(2)).unwrap();
    assert!(list(&conn).unwrap().is_empty(), "offered once only");

    assert!(suggest(&conn, &ListenerDraft { config: Config { command: Some("dir".into()), ..Default::default() }, ..draft("command") }, at(0)).is_err());
    let a = suggest(&conn, &draft("email"), at(0)).unwrap();
    assert_eq!(suggest(&conn, &draft("email"), at(0)).unwrap(), a);
    assert_eq!(get(&conn, &a).unwrap().unwrap().state, "suggested");
}

#[test]
fn switching_on_starts_afresh() {
    let conn = open_memory().unwrap();
    let l = save(&conn, &draft("teams"), at(0)).unwrap();
    finish_check(&conn, &l.id, at(1), at(1), Ok((&[], None)), true, false).unwrap();
    let edit = |on: bool| ListenerDraft { id: Some(l.id.clone()), on, ..draft("teams") };
    assert!(save(&conn, &edit(true), at(2)).unwrap().cursor.is_some(), "an edit keeps its place");
    assert_eq!(save(&conn, &edit(false), at(3)).unwrap().state, "off");
    let again = save(&conn, &edit(true), at(500)).unwrap();
    assert_eq!((again.cursor, again.on_since, again.next_check_at), (None, Some(stamp(at(500))), None));
    delete(&conn, &l.id).unwrap();
    assert!(save(&conn, &edit(true), at(501)).is_err());
}
