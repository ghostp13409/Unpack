use super::*;
use crate::db::open_memory;
use chrono::NaiveDate;

/// A local time in December 2026: the 14th is a Monday, the 19th a Saturday, the 21st a Monday.
fn at(day: u32, hm: &str) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_time(NaiveTime::parse_from_str(hm, "%H:%M").unwrap())
}

fn daily(hm: &str, days: &[u8]) -> Kind {
    Kind::Daily { at: NaiveTime::parse_from_str(hm, "%H:%M").unwrap(), days: days.to_vec() }
}

fn timing(kind: Kind, last_run: Option<NaiveDateTime>, next: Option<NaiveDateTime>, created: NaiveDateTime) -> Timing {
    Timing { kind, last_run, next, created }
}

#[test]
fn an_interval_runs_when_its_planned_time_comes() {
    let start = at(14, "08:00");
    let t = timing(Kind::Every(60), Some(at(14, "09:00")), Some(at(14, "10:00")), at(14, "07:00"));
    assert!(!is_due(&t, at(14, "09:59"), start));
    assert!(is_due(&t, at(14, "10:00"), start));
    assert!(is_due(&t, at(14, "13:00"), start), "late is still due, once");
}

#[test]
fn an_interval_after_a_restart_counts_from_the_app_start() {
    let start = at(14, "09:00");
    // Planned for 08:00 while the app was closed: no catch-up run at the start.
    let t = timing(Kind::Every(30), Some(at(14, "07:30")), Some(at(14, "08:00")), at(13, "10:00"));
    assert!(!is_due(&t, at(14, "09:00"), start));
    assert!(!is_due(&t, at(14, "09:29"), start));
    assert!(is_due(&t, at(14, "09:30"), start));
    // Planned for after the start (the app was closed and reopened within the interval): keeps its time.
    let kept = timing(Kind::Every(120), Some(at(14, "08:30")), Some(at(14, "10:30")), at(13, "10:00"));
    assert!(!is_due(&kept, at(14, "10:29"), start) && is_due(&kept, at(14, "10:30"), start));
}

#[test]
fn an_interval_without_a_planned_time_counts_from_its_last_run_or_creation() {
    let start = at(14, "09:00");
    let never_run = timing(Kind::Every(60), None, None, at(14, "09:30"));
    assert!(!is_due(&never_run, at(14, "10:29"), start) && is_due(&never_run, at(14, "10:30"), start));
    let old = timing(Kind::Every(60), Some(at(10, "09:00")), None, at(1, "09:00"));
    assert!(!is_due(&old, at(14, "09:59"), start), "the app start is the floor");
    assert!(is_due(&old, at(14, "10:00"), start));
}

#[test]
fn a_daily_time_runs_once_when_it_passes() {
    let start = at(14, "07:00");
    let t = timing(daily("08:30", &[]), Some(at(13, "08:30")), Some(at(14, "08:30")), at(1, "09:00"));
    assert!(!is_due(&t, at(14, "08:29"), start), "not yet");
    assert!(is_due(&t, at(14, "08:30"), start));
    assert!(is_due(&t, at(14, "17:00"), start), "still due later the same day");
    let ran = timing(daily("08:30", &[]), Some(at(14, "08:30")), Some(at(15, "08:30")), at(1, "09:00"));
    assert!(!is_due(&ran, at(14, "17:00"), start), "never twice in a day");
    assert!(!is_due(&ran, at(15, "08:29"), start), "the day changed but the time has not come");
    assert!(is_due(&ran, at(15, "08:30"), start), "the next day");
}

#[test]
fn a_daily_time_missed_while_the_app_was_closed_runs_once_after_start() {
    // Last run Friday 08:30; the app was closed over the weekend and opened Monday at 10:00.
    let t = timing(daily("08:30", &[1, 2, 3, 4, 5]), Some(at(18, "08:30")), Some(at(21, "08:30")), at(1, "09:00"));
    assert!(is_due(&t, at(21, "10:00"), at(21, "10:00")));
    // Opened Monday at 07:00: it waits for 08:30.
    assert!(!is_due(&t, at(21, "07:00"), at(21, "07:00")));
    assert!(is_due(&t, at(21, "08:30"), at(21, "07:00")));
    // Closed for days: still one run, whatever the planned time was.
    let long = timing(daily("08:30", &[]), Some(at(14, "08:30")), Some(at(15, "08:30")), at(1, "09:00"));
    assert!(is_due(&long, at(21, "09:00"), at(21, "09:00")));
}

#[test]
fn weekdays_do_not_run_on_a_weekend() {
    let t = timing(daily("08:30", &WEEKDAYS), Some(at(18, "08:30")), Some(at(19, "08:30")), at(1, "09:00"));
    assert!(!is_due(&t, at(19, "12:00"), at(19, "07:00")), "Saturday");
    assert!(!is_due(&t, at(20, "12:00"), at(20, "07:00")), "Sunday");
    assert!(is_due(&t, at(21, "08:30"), at(20, "07:00")), "Monday");
    let friday_only = timing(daily("16:00", &[5]), None, Some(at(18, "16:00")), at(14, "09:00"));
    assert!(!is_due(&friday_only, at(17, "16:30"), at(17, "07:00")), "Thursday");
    assert!(is_due(&friday_only, at(18, "16:00"), at(18, "07:00")), "Friday");
}

#[test]
fn a_new_daily_schedule_does_not_run_for_a_time_that_passed_before_it_was_made() {
    let start = at(14, "07:00");
    // Made at 10:00 for 08:30: the plan is tomorrow.
    let t = timing(daily("08:30", &[]), None, Some(at(15, "08:30")), at(14, "10:00"));
    assert!(!is_due(&t, at(14, "10:01"), start));
    assert!(!is_due(&t, at(15, "08:29"), start) && is_due(&t, at(15, "08:30"), start));
    // No planned time stored: made after today's time, the same.
    let bare = timing(daily("08:30", &[]), None, None, at(14, "10:00"));
    assert!(!is_due(&bare, at(14, "10:01"), start));
}

#[test]
fn next_times() {
    assert_eq!(next_run(&Kind::Every(90), at(14, "10:00")), at(14, "11:30"));
    assert_eq!(next_run(&daily("08:30", &[]), at(14, "08:29")), at(14, "08:30"));
    assert_eq!(next_run(&daily("08:30", &[]), at(14, "08:30")), at(15, "08:30"), "strictly after");
    assert_eq!(next_run(&daily("08:30", &WEEKDAYS), at(18, "09:00")), at(21, "08:30"), "Friday evening to Monday");
    assert_eq!(next_run(&daily("16:00", &[5]), at(18, "16:00")), at(25, "16:00"), "next Friday");
}

#[test]
fn words_for_when() {
    let w = |kind: &str, m: Option<i64>, at: Option<&str>, days: &[u8]| when_words(kind, m, at, days);
    assert_eq!(w("every", Some(60), None, &[]), "Every hour");
    assert_eq!(w("every", Some(120), None, &[]), "Every 2 hours");
    assert_eq!(w("every", Some(45), None, &[]), "Every 45 minutes");
    assert_eq!(w("every", Some(90), None, &[]), "Every 90 minutes");
    assert_eq!(w("daily", None, Some("08:30"), &[]), "Every day at 8:30");
    assert_eq!(w("daily", None, Some("08:30"), &[1, 2, 3, 4, 5, 6, 7]), "Every day at 8:30");
    assert_eq!(w("daily", None, Some("08:30"), &[5, 4, 3, 2, 1]), "Weekdays at 8:30");
    assert_eq!(w("daily", None, Some("09:00"), &[3, 1]), "Mon, Wed at 9:00");
    assert_eq!(w("daily", None, Some("16:00"), &[5]), "Fri at 16:00");
}

fn draft(title: &str) -> ScheduleDraft {
    ScheduleDraft { id: None, desk_id: None, title: title.into(), prompt: "Check my chat and email.".into(), kind: "every".into(), every_minutes: Some(60), at: None, days: vec![], on: true }
}

fn utc(day: u32, hm: &str) -> DateTime<Utc> {
    at(day, hm).and_utc()
}

#[test]
fn saving_checks_the_sheet() {
    let conn = open_memory().unwrap();
    conn.execute("DELETE FROM schedules", []).unwrap(); // the "Look for achievements" offer made when the database was first opened
    let now = utc(14, "10:00");
    let try_save = |f: &dyn Fn(&mut ScheduleDraft)| {
        let mut d = draft("Look at chat and email");
        f(&mut d);
        save(&conn, &d, now).unwrap_err()
    };
    assert_eq!(try_save(&|d| d.title = "  ".into()), "Give it a name.");
    assert_eq!(try_save(&|d| d.prompt = "".into()), "Say what to do each time.");
    assert_eq!(try_save(&|d| d.every_minutes = Some(4)), "The shortest is every 5 minutes.");
    assert_eq!(try_save(&|d| { d.kind = "daily".into(); d.at = Some("8:30".into()) }), "Pick a time.");
    assert_eq!(try_save(&|d| { d.kind = "daily".into(); d.at = Some("08:30".into()); d.days = vec![0] }), "Pick days from Monday to Sunday.");
    assert_eq!(try_save(&|d| d.desk_id = Some("nope".into())), "That front desk does not exist.");
    assert_eq!(try_save(&|d| d.id = Some("nope".into())), "That schedule is gone.");
    assert!(list(&conn).unwrap().is_empty());
}

#[test]
fn a_saved_schedule_comes_back_with_its_words_and_next_time() {
    let conn = open_memory().unwrap();
    let desk = crate::desk::store::create(&conn, Some("Morning updates"), None).unwrap();
    let mut d = draft(" Morning check ");
    d.kind = "daily".into();
    d.every_minutes = None;
    d.at = Some("08:30".into());
    d.days = vec![5, 4, 3, 2, 1, 1];
    d.desk_id = Some(desk.id.clone());
    let s = save(&conn, &d, utc(14, "10:00")).unwrap();
    assert_eq!((s.title.as_str(), s.when.as_str(), s.state.as_str()), ("Morning check", "Weekdays at 8:30", "on"));
    assert_eq!((s.desk_name.as_deref(), s.days.clone(), s.at.as_deref()), (Some("Morning updates"), vec![1, 2, 3, 4, 5], Some("08:30")));
    assert!(s.next_run_at.is_some() && s.last_run_at.is_none());
    let json = serde_json::to_value(&s).unwrap();
    for key in ["id", "desk_id", "desk_name", "title", "prompt", "kind", "every_minutes", "at", "days", "state", "last_run_at", "last_status", "next_run_at", "when"] {
        assert!(json.get(key).is_some(), "{key}");
    }
    assert!(json.get("created_at").is_none(), "only what the screen declares");
    let hourly = save(&conn, &draft("Every hour"), utc(14, "10:00")).unwrap();
    assert_eq!((hourly.when.as_str(), hourly.next_run_at.as_deref()), ("Every hour", Some("2026-12-14T11:00:00Z")));
    crate::desk::store::close(&conn, &desk.id).unwrap();
    assert_eq!(get(&conn, &s.id).unwrap().unwrap().desk_name, None, "a closed desk has no name to show");
}

#[test]
fn editing_keeps_the_last_run_and_the_switch_turns_it_off_and_on() {
    let conn = open_memory().unwrap();
    conn.execute("DELETE FROM schedules", []).unwrap(); // the "Look for achievements" offer made when the database was first opened
    let s = save(&conn, &draft("Look at chat and email"), utc(14, "10:00")).unwrap();
    mark_run(&conn, &s.id, utc(14, "11:00"), "sent").unwrap();
    let mut d = draft("Look at chat and mail");
    d.id = Some(s.id.clone());
    d.every_minutes = Some(30);
    d.on = false;
    let off = save(&conn, &d, utc(14, "11:10")).unwrap();
    assert_eq!((off.title.as_str(), off.state.as_str(), off.next_run_at.clone()), ("Look at chat and mail", "off", None));
    assert_eq!((off.last_run_at.as_deref(), off.last_status.as_deref(), off.when.as_str()), (Some("2026-12-14T11:00:00Z"), Some("sent"), "Every 30 minutes"));
    d.on = true;
    let on = save(&conn, &d, utc(14, "12:00")).unwrap();
    assert_eq!((on.state.as_str(), on.next_run_at.as_deref(), on.last_run_at.as_deref()), ("on", Some("2026-12-14T12:30:00Z"), Some("2026-12-14T11:00:00Z")));
    assert_eq!(list(&conn).unwrap().len(), 1);
    delete(&conn, &s.id).unwrap();
    assert!(list(&conn).unwrap().is_empty());
}

#[test]
fn a_suggestion_waits_for_a_yes() {
    let conn = open_memory().unwrap();
    conn.execute("DELETE FROM schedules", []).unwrap(); // the "Look for achievements" offer made when the database was first opened
    let c = check("Friday pricing check", "Look at the Pricing tasks and tell me what is still open.", "daily", None, Some("16:00"), &[5]).unwrap();
    let id = suggest(&conn, Some("desk-x"), &c).unwrap();
    assert_eq!(suggest(&conn, Some("desk-x"), &c).unwrap(), id, "the same offer twice is one");
    let s = get(&conn, &id).unwrap().unwrap();
    assert_eq!((s.state.as_str(), s.next_run_at.clone(), s.when.as_str()), ("suggested", None, "Fri at 16:00"));
    assert_eq!(suggestions(&conn).unwrap().len(), 1);
    assert!(due(&conn, utc(18, "17:00"), utc(18, "07:00")).unwrap().is_empty(), "nothing runs before the owner's yes");

    decide(&conn, &id, true, utc(14, "10:00")).unwrap();
    let on = get(&conn, &id).unwrap().unwrap();
    assert_eq!((on.state.as_str(), on.when.as_str()), ("on", "Fri at 16:00"));
    assert!(on.next_run_at.is_some() && suggestions(&conn).unwrap().is_empty());
    assert_eq!(decide(&conn, &id, true, utc(14, "10:00")).unwrap_err(), "That suggestion is gone.", "only a suggestion can be decided");

    let no = suggest(&conn, None, &check("Wrap up the day", "List what moved on Atlas.", "every", Some(60), None, &[]).unwrap()).unwrap();
    decide(&conn, &no, false, utc(14, "10:00")).unwrap();
    assert!(get(&conn, &no).unwrap().is_none());
}

#[test]
fn due_looks_only_at_schedules_that_are_on() {
    let conn = open_memory().unwrap();
    let hourly = save(&conn, &draft("Look at chat and email"), utc(14, "10:00")).unwrap();
    let mut off = draft("Wrap up the day");
    off.on = false;
    save(&conn, &off, utc(14, "10:00")).unwrap();
    let start = utc(14, "09:00");
    // The Local zone shifts both times the same way, so the interval is judged right in any zone.
    assert!(due(&conn, utc(14, "10:59"), start).unwrap().is_empty());
    assert_eq!(due(&conn, utc(14, "11:00"), start).unwrap(), vec![hourly.id.clone()]);
    mark_run(&conn, &hourly.id, utc(14, "11:00"), "sent").unwrap();
    assert!(due(&conn, utc(14, "11:30"), start).unwrap().is_empty());
    let after = get(&conn, &hourly.id).unwrap().unwrap();
    assert_eq!((after.last_run_at.as_deref(), after.last_status.as_deref(), after.next_run_at.as_deref()), (Some("2026-12-14T11:00:00Z"), Some("sent"), Some("2026-12-14T12:00:00Z")));
    assert_eq!(due(&conn, utc(14, "12:00"), start).unwrap(), vec![hourly.id]);
}

#[test]
fn a_manual_run_of_a_schedule_that_is_off_leaves_no_next_time() {
    let conn = open_memory().unwrap();
    let mut d = draft("Wrap up the day");
    d.on = false;
    let s = save(&conn, &d, utc(14, "10:00")).unwrap();
    mark_run(&conn, &s.id, utc(14, "10:05"), "No front desk could be started.").unwrap();
    let after = get(&conn, &s.id).unwrap().unwrap();
    assert_eq!((after.state.as_str(), after.next_run_at, after.last_status.as_deref()), ("off", None, Some("No front desk could be started.")));
}

#[test]
fn home_lists_the_suggested_ones() {
    let conn = open_memory().unwrap();
    conn.execute("DELETE FROM schedules", []).unwrap(); // the "Look for achievements" offer made when the database was first opened
    save(&conn, &draft("Look at chat and email"), utc(14, "10:00")).unwrap();
    let c = check("Friday pricing check", "Look at the Pricing tasks.", "daily", None, Some("16:00"), &[5]).unwrap();
    let id = suggest(&conn, None, &c).unwrap();
    let home = crate::record_view::record_home_with(&conn, Ok(Vec::new()), Utc::now()).unwrap();
    assert_eq!(home.schedule_suggestions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [id.as_str()]);
    assert_eq!(serde_json::to_value(&home).unwrap()["schedule_suggestions"][0]["when"], "Fri at 16:00");
}

#[test]
fn a_scheduled_turn_carries_its_label_and_does_not_name_the_chat() {
    let conn = open_memory().unwrap();
    let desk = crate::desk::store::create(&conn, None, None).unwrap();
    let (event, _) = crate::desk::store::begin_turn(&conn, &desk.id, "Check my chat and email.", Some("Look at chat and email"), false).unwrap();
    assert_eq!(event.body, serde_json::json!({"text": "Check my chat and email.", "scheduled": "Look at chat and email"}));
    assert_eq!(crate::desk::store::get(&conn, &desk.id).unwrap().name, "Front desk 1");
    let (typed, _) = crate::desk::store::begin_turn(&conn, &desk.id, "What is open?", None, false).unwrap();
    assert_eq!(typed.body, serde_json::json!({"text": "What is open?"}));
}

#[test]
fn console_timing_words() {
    assert_eq!(parse_every("30m"), Ok(30));
    assert_eq!(parse_every("2h"), Ok(120));
    assert_eq!(parse_every(" 45M "), Ok(45));
    assert!(parse_every("soon").is_err() && parse_every("30").is_err() && parse_every("h").is_err());
    assert_eq!(parse_daily("8:30"), Ok("08:30".to_string()));
    assert_eq!(parse_daily("17:05"), Ok("17:05".to_string()));
    assert!(parse_daily("25:00").is_err() && parse_daily("noon").is_err());
}
