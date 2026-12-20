use super::*;
use crate::db::open_memory;
use crate::record::store::create_task;

fn input(title: &str) -> AchievementInput {
    AchievementInput { title: title.into(), happened_on: "2026-03-02".into(), ..Default::default() }
}

#[test]
fn a_goal_is_offered_linked_decided_and_finished() {
    let conn = open_memory().unwrap();
    let t1 = create_task(&conn, "Platform", "Fix the importer").unwrap();
    let t2 = create_task(&conn, "Platform", "Move the Atlas pricing page").unwrap();
    let id = add_goal(&conn, "Atlas move", "Customers reach pricing without a call", "2026-02-01", "suggested").unwrap();
    assert!(add_goal(&conn, "  ", "", "", "suggested").is_err());
    assert!(add_goal(&conn, "x", "", "February", "suggested").is_err(), "the day is YYYY-MM-DD");
    assert!(add_goal(&conn, "x", "", "", "someday").is_err());
    assert_eq!(add_goal(&conn, "atlas MOVE", "", "", "suggested").unwrap(), id, "the same title is not offered twice");

    link_task(&conn, &id, &t1.task.id).unwrap();
    link_task(&conn, &id, &t2.task.id).unwrap();
    link_task(&conn, &id, &t2.task.id).unwrap();
    assert!(link_task(&conn, "nope", &t1.task.id).is_err());
    add_win(&conn, &t1.task.id, "Importer fixed", "It dropped rows", "No lost data").unwrap();

    let goals = list_goals(&conn, false).unwrap();
    assert_eq!(goals.len(), 1);
    let g = &goals[0];
    assert_eq!((g.title.as_str(), g.aim.as_str(), g.state.as_str(), g.started_on.as_str(), g.finished_on.as_deref(), g.wins, g.tasks.len()), ("Atlas move", "Customers reach pricing without a call", "suggested", "2026-02-01", None, 1, 2));
    assert_eq!((g.tasks[0].slug.as_str(), g.tasks[0].title.as_str(), g.tasks[0].status.as_str()), ("fix-the-importer", "Fix the importer", "todo"));
    assert_eq!(waiting_goals(&conn).unwrap(), 1);
    assert_eq!(wins_for_goal(&conn, &id).unwrap().len(), 1);

    assert_eq!(find_goal(&conn, "move").unwrap(), id, "a part of the title is enough");
    assert_eq!(find_goal(&conn, &id).unwrap(), id);
    assert!(find_goal(&conn, "nothing like it").is_err());

    decide_goal(&conn, &id, true).unwrap();
    assert!(decide_goal(&conn, &id, true).is_err(), "decided once");
    assert_eq!(waiting_goals(&conn).unwrap(), 0);
    set_goal_state(&conn, &id, "done").unwrap();
    let g = list_goals(&conn, true).unwrap().remove(0);
    assert_eq!((g.state.as_str(), g.finished_on.as_deref()), ("done", Some(today().as_str())));
    assert!(list_goals(&conn, false).unwrap().is_empty(), "a finished goal is closed");
    assert_eq!(goals_page(&conn).unwrap().len(), 1, "a goal finished today is still shown");
    assert!(set_goal_state(&conn, "nope", "done").is_err());
    assert!(set_goal_state(&conn, &id, "someday").is_err());

    let other = add_goal(&conn, "Beacon alerts", "", "", "suggested").unwrap();
    decide_goal(&conn, &other, false).unwrap();
    assert_eq!(list_goals(&conn, true).unwrap().len(), 2);
    assert!(goals_page(&conn).unwrap().iter().all(|g| g.id != other), "a dropped goal is not shown");
}

#[test]
fn an_old_finished_goal_leaves_the_screen() {
    let conn = open_memory().unwrap();
    let id = add_goal(&conn, "Atlas move", "", "2025-01-01", "active").unwrap();
    set_goal_state(&conn, &id, "done").unwrap();
    conn.execute("UPDATE goals SET finished_on = '2025-06-01' WHERE id = ?1", [&id]).unwrap();
    assert!(goals_page(&conn).unwrap().is_empty());
}

#[test]
fn a_win_is_a_note_and_not_an_achievement() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Platform", "Fix the importer").unwrap();
    add_win(&conn, &t.task.id, "Importer fixed", "", "").unwrap();
    assert!(add_win(&conn, &t.task.id, " ", "", "").is_err());
    assert!(list_achievements(&conn).unwrap().is_empty());
    assert_eq!(waiting_achievements(&conn).unwrap(), 0);
}

#[test]
fn achievements_are_drafted_kept_edited_and_removed() {
    let conn = open_memory().unwrap();
    let t = create_task(&conn, "Platform", "Fix the importer").unwrap();
    let goal = add_goal(&conn, "Atlas move", "", "2026-02-01", "active").unwrap();
    link_task(&conn, &goal, &t.task.id).unwrap();
    let draft = AchievementInput {
        goal_id: Some(goal.clone()),
        summary: "Atlas moved with no downtime.".into(),
        background: "Pricing sat on an old server.".into(),
        did: "Moved the pages\nChecked every link".into(),
        value: "Customers see prices at once".into(),
        helped: "Sales".into(),
        metrics: vec![Metric { label: "Hours saved".into(), value: 120.0, unit: "hours".into(), before: Some(200.0), note: "per quarter".into() }, Metric { label: " ".into(), value: 1.0, unit: String::new(), before: None, note: String::new() }],
        links: vec![EvidenceLink { title: String::new(), url: "https://example.org/atlas".into() }, EvidenceLink { title: "Empty".into(), url: " ".into() }],
        started_on: Some("2026-02-01".into()),
        ..input("Atlas moved")
    };
    let suggested = draft_achievement(&conn, &draft, "suggested").unwrap();
    let by_hand = save_achievement(&conn, &AchievementInput { happened_on: "2026-03-09".into(), ..input("Beacon went live") }).unwrap();
    assert!(save_achievement(&conn, &input(" ")).is_err());
    assert!(save_achievement(&conn, &AchievementInput { happened_on: "March".into(), ..input("x") }).is_err(), "the day is YYYY-MM-DD");
    assert!(save_achievement(&conn, &AchievementInput { goal_id: Some("nope".into()), ..input("x") }).is_err());
    assert!(draft_achievement(&conn, &input("x"), "win").is_err());

    let a = get_achievement(&conn, &suggested).unwrap();
    assert_eq!((a.status.as_str(), a.goal_title.as_deref(), a.started_on.as_deref(), a.did.as_str(), a.helped.as_str()), ("suggested", Some("Atlas move"), Some("2026-02-01"), "Moved the pages\nChecked every link", "Sales"));
    assert_eq!(a.metrics.len(), 1, "a number with no label is left out");
    assert_eq!((a.metrics[0].value, a.metrics[0].before), (120.0, Some(200.0)));
    assert_eq!((a.links.len(), a.links[0].title.as_str()), (1, "https://example.org/atlas"), "a link with no title shows its address");
    assert_eq!((a.tasks.len(), a.tasks[0].slug.as_str()), (1, "fix-the-importer"));
    assert_eq!(waiting_achievements(&conn).unwrap(), 1);
    assert_eq!(waiting(&conn).unwrap(), 1);

    decide_achievement(&conn, &suggested, true).unwrap();
    save_achievement(&conn, &AchievementInput { id: Some(suggested.clone()), summary: "Edited".into(), happened_on: "2026-03-20".into(), ..input("Atlas moved, no downtime") }).unwrap();
    let all = list_achievements(&conn).unwrap();
    assert_eq!(all[0].id, suggested, "newest first");
    assert_eq!((all[0].status.as_str(), all[0].title.as_str(), all[0].summary.as_str(), all[0].goal_id.as_deref(), all[0].metrics.len()), ("kept", "Atlas moved, no downtime", "Edited", None, 0));
    assert_eq!(all[1].id, by_hand);
    assert_eq!(waiting(&conn).unwrap(), 0);

    decide_achievement(&conn, &by_hand, false).unwrap();
    assert_eq!(list_achievements(&conn).unwrap().len(), 1, "a removed one is not shown");
    assert!(decide_achievement(&conn, "nope", true).is_err());
    assert!(decide_achievement(&conn, &by_hand, true).is_err(), "a removed one stays removed");
    assert!(save_achievement(&conn, &AchievementInput { id: Some("nope".into()), ..input("x") }).is_err());
}

#[test]
fn waiting_counts_suggested_goals_and_achievements() {
    let conn = open_memory().unwrap();
    add_goal(&conn, "Atlas move", "", "", "suggested").unwrap();
    add_goal(&conn, "Beacon alerts", "", "", "active").unwrap();
    draft_achievement(&conn, &input("Atlas moved"), "suggested").unwrap();
    assert_eq!(waiting(&conn).unwrap(), 2);
}

#[test]
fn import_stores_all_or_none() {
    let conn = open_memory().unwrap();
    let json = r#"[
        {"title": "Atlas moved", "summary": "No downtime.", "metrics": [{"label": "Hours saved", "value": 120, "unit": "hours"}], "happened_on": "2026-03-01"},
        {"title": "Beacon alerts", "links": [{"title": "Dashboard", "url": "https://example.org/beacon"}]}
    ]"#;
    assert_eq!(import_achievements(&conn, json, "kept").unwrap(), 2);
    let all = list_achievements(&conn).unwrap();
    assert!(all.iter().all(|a| a.status == "kept"));
    let atlas = all.iter().find(|a| a.title == "Atlas moved").unwrap();
    assert_eq!((atlas.metrics[0].label.as_str(), atlas.metrics[0].value, atlas.metrics[0].before), ("Hours saved", 120.0, None));
    assert_eq!(all.iter().find(|a| a.title == "Beacon alerts").unwrap().happened_on, today(), "no day given means today");

    assert_eq!(import_achievements(&conn, r#"{"title": "Jordan's review"}"#, "suggested").unwrap(), 1, "one object is a list of one");
    assert_eq!(waiting_achievements(&conn).unwrap(), 1);

    let bad = r#"[{"title": "Fine"}, {"title": "Bad day", "happened_on": "March"}]"#;
    let err = import_achievements(&conn, bad, "kept").unwrap_err();
    assert!(err.contains("Achievement 2"), "{err}");
    assert_eq!(list_achievements(&conn).unwrap().len(), 3, "nothing from the bad file was stored");
    assert!(import_achievements(&conn, "not json", "kept").is_err());
    assert!(import_achievements(&conn, "[{\"summary\": \"no title\"}]", "kept").is_err());
}
