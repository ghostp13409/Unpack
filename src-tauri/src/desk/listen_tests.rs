use super::*;
use crate::db::open_memory;
use crate::record::listeners::Config;
use chrono::TimeZone;
use std::io::Write;

fn at(min: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 2, 9, 0, 0).unwrap() + Duration::minutes(min)
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-listen-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn append(path: &Path, text: &str) {
    std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
}

fn count_line(n: i64) -> String {
    format!("2026-03-02T09:00:00 <INFO> UserNotificationAction: {{cloud_context: https://teams.example.test, unread notification count: {n}}}\n")
}

#[test]
fn only_a_rising_count_is_news_and_roll_over_keeps_the_last_one() {
    let dir = temp("teams");
    let first = dir.join("MSTeams_2026-03-02_1.log");
    let mut log = TeamsLog::default();
    assert!(!log.poll(&dir), "no log yet");
    append(&first, &count_line(3));
    assert!(!log.poll(&dir), "the first look learns where it stands");
    assert!(!log.poll(&dir), "nothing added");
    append(&first, &format!("unrelated line\n{}", count_line(1)));
    assert!(!log.poll(&dir), "a lower count means read");
    append(&first, count_line(2).trim_end());
    assert!(!log.poll(&dir), "half a line waits");
    append(&first, "\n");
    assert!(log.poll(&dir));

    std::thread::sleep(std::time::Duration::from_millis(30));
    let second = dir.join("MSTeams_2026-03-02_2.log");
    append(&second, &count_line(2));
    assert!(!log.poll(&dir), "the same count after a roll-over");
    append(&second, &count_line(4));
    assert!(log.poll(&dir));
    std::fs::remove_dir_all(dir).ok();
}

fn filetime(t: DateTime<Utc>) -> i64 {
    (t.timestamp() + WINDOWS_EPOCH) * 10_000_000
}

fn toast(id: &str, subject: &str) -> String {
    format!(
        "<toast launch=\"notificationType=NewEmail&amp;itemId={id}%3D&amp;sender=priya%40example.test&amp;upn=sam\"><visual><binding><text>Priya Nair</text><text hint-maxLines=\"1\">{subject}</text><text>Can we move it &amp; keep the room?</text></binding></visual></toast>"
    )
}

#[test]
fn outlook_notices_are_read_and_older_ones_ignored() {
    let dir = temp("toast");
    let path = dir.join("wpndatabase.db");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE NotificationHandler (RecordId INTEGER PRIMARY KEY, PrimaryId TEXT);
             CREATE TABLE Notification (Id INTEGER PRIMARY KEY, HandlerId INTEGER, Type TEXT, Payload BLOB, ArrivalTime INTEGER);
             INSERT INTO NotificationHandler VALUES (1, 'Microsoft.OutlookForWindows_abc!app'), (2, 'Other.App');",
        )
        .unwrap();
        let add = |handler: i64, kind: &str, xml: String, when: DateTime<Utc>| {
            db.execute("INSERT INTO Notification (HandlerId, Type, Payload, ArrivalTime) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![handler, kind, xml.into_bytes(), filetime(when)]).unwrap();
        };
        add(1, "toast", toast("old", "Atlas last week"), at(-100));
        add(1, "toast", toast("new", "Harbor dates"), at(2));
        add(1, "tile", toast("tile", "Not a toast"), at(3));
        add(2, "toast", toast("other", "Another app"), at(3));
        add(1, "toast", "<toast launch=\"notificationType=Reminder\"><text>Standup</text></toast>".to_string(), at(3));
    }
    let items = read_toasts(&path).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[1], Item { id: "new=".into(), from: "Priya Nair".into(), place: "priya@example.test".into(), at: listeners::stamp(at(2)), text: "Harbor dates\nCan we move it & keep the room?".into() });

    let conn = open_memory().unwrap();
    let l = listeners::save(&conn, &draft("email", None), at(0)).unwrap();
    assert!(take_toasts(&conn, std::slice::from_ref(&l), &items, at(4)).unwrap());
    assert!(!take_toasts(&conn, std::slice::from_ref(&l), &items, at(5)).unwrap());
    assert_eq!(listeners::pending(&conn, &l.id).unwrap().len(), 1, "the one before it was switched on is left out");
    std::fs::remove_dir_all(dir).ok();
}

fn draft(source: &str, command: Option<&str>) -> ListenerDraft {
    ListenerDraft { id: None, title: "Watch".into(), source: source.into(), desk_id: None, people: vec![], words: vec![], note: String::new(), base_minutes: 5, config: Config { command: command.map(String::from), ..Default::default() }, on: true }
}

struct Fake(Mutex<Vec<Result<Found, String>>>, Mutex<Vec<Job>>);

impl Fake {
    fn new(answers: Vec<Result<Found, String>>) -> Self {
        Fake(Mutex::new(answers), Mutex::new(vec![]))
    }
}

impl Looker for Fake {
    async fn look(&self, job: &Job) -> Result<Found, String> {
        self.1.lock().unwrap().push(job.clone());
        self.0.lock().unwrap().remove(0)
    }
}

fn run<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(f)
}

#[test]
fn the_runner_asks_keeps_what_is_new_and_records_errors() {
    let conn = open_memory().unwrap();
    let l = listeners::save(&conn, &draft("teams", None), at(0)).unwrap();
    let db = Mutex::new(conn);
    let item = |id: &str, when: DateTime<Utc>| Item { id: id.into(), from: "Jordan".into(), at: listeners::stamp(when), text: "Beacon is ready".into(), ..Default::default() };
    let fake = Fake::new(vec![Ok(Found::Items(vec![item("1", at(-5)), item("2", at(-300))])), Err("Claude Code is not signed in.".into())]);

    assert_eq!(run(run_check(&db, &fake, &l.id, at(0), false)), Ok(1), "older than an hour is not taken");
    assert!(run(run_check(&db, &fake, &l.id, at(5), false)).is_err());
    let conn = db.lock().unwrap();
    let after = listeners::get(&conn, &l.id).unwrap().unwrap();
    assert_eq!((after.model_checks, after.waiting, after.last_status.as_deref()), (2, 1, Some("Claude Code is not signed in.")));
    let jobs = fake.1.lock().unwrap();
    let Job::Ask(q) = &jobs[0] else { panic!("a model check") };
    assert_eq!((q.model.as_str(), q.tools.len()), ("haiku", 1));
    let args = check_args(q);
    let after_flag = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
    assert_eq!(after_flag("--allowedTools"), "ToolSearch,mcp__claude_ai_Microsoft_365__chat_message_search");
    assert_eq!((after_flag("--permission-mode"), after_flag("--max-budget-usd"), after_flag("--setting-sources")), ("dontAsk".into(), "0.10".into(), String::new()));
    let Job::Ask(later) = &jobs[1] else { panic!("a model check") };
    assert!(later.prompt.contains(&listeners::stamp(at(-15))), "from the last good check less 15 minutes: {}", later.prompt);
}

#[test]
fn a_command_wakes_nobody_the_first_time_and_then_only_when_it_changes() {
    let conn = open_memory().unwrap();
    let l = listeners::save(&conn, &draft("command", Some("atlas-status")), at(0)).unwrap();
    let db = Mutex::new(conn);
    let out = |s: &str| Ok(Found::Output(s.to_string()));
    let fake = Fake::new(vec![out("green"), out("green"), out("red")]);
    let found: Vec<usize> = (0..3).map(|i| run(run_check(&db, &fake, &l.id, at(i * 5), false)).unwrap()).collect();
    assert_eq!(found, [0, 0, 1]);
    assert_eq!(listeners::get(&db.lock().unwrap(), &l.id).unwrap().unwrap().model_checks, 0);
    assert_eq!(fake.1.lock().unwrap()[0], Job::Run("atlas-status".into()));
}

#[test]
fn nothing_runs_for_one_that_is_off() {
    let conn = open_memory().unwrap();
    let l = listeners::save(&conn, &ListenerDraft { on: false, ..draft("teams", None) }, at(0)).unwrap();
    let db = Mutex::new(conn);
    let fake = Fake::new(vec![]);
    assert!(run(run_check(&db, &fake, &l.id, at(0), false)).is_err());
    assert!(fake.1.lock().unwrap().is_empty());
    assert!(listeners::on(&db.lock().unwrap()).unwrap().is_empty());
}

#[test]
fn a_signal_is_tried_three_times_and_only_one_check_is_picked() {
    let conn = open_memory().unwrap();
    let a = listeners::save(&conn, &draft("teams", None), at(0)).unwrap();
    let later = |l: &Listener| Listener { next_check_at: Some(listeners::stamp(at(60))), ..l.clone() };
    let mut signals = HashMap::new();
    assert_eq!(due(std::slice::from_ref(&a), &signals, at(0)).map(|l| &l.id), Some(&a.id), "never checked");
    let waiting = [later(&a)];
    assert!(due(&waiting, &signals, at(1)).is_none());
    signals.insert(a.id.clone(), Signal { raised: at(1), due: at(1), retries: 0 });
    let mut looks = 0;
    let mut now = at(1);
    while signals.contains_key(&a.id) {
        assert!(due(&waiting, &signals, now).is_some());
        looks += 1;
        settle(&mut signals, &a.id, now, 0);
        assert!(due(&waiting, &signals, now + Duration::minutes(2)).is_none());
        now += Duration::minutes(3);
    }
    assert_eq!(looks, 3);

    let flag = AtomicBool::new(false);
    let held = Slot::take(&flag);
    assert!(held.is_some() && Slot::take(&flag).is_none());
    drop(held);
    assert!(Slot::take(&flag).is_some());
}
