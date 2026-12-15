//! Schedules: things a front desk does by itself at set times ("every morning check for updates").
//! They run only while the app is open. This file holds the table's reads and writes and the pure decision of when one is due;
//! `desk::schedules` does the sending.

use super::db_err;
use crate::models::{new_id, now_iso};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, NaiveTime, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

/// The shortest interval for an `every` schedule.
pub const MIN_MINUTES: i64 = 5;
const WEEKDAYS: [u8; 5] = [1, 2, 3, 4, 5];
const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// What the screen shows. `when` is the timing in words ("Every hour", "Weekdays at 8:30").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Schedule {
    pub id: String,
    pub desk_id: Option<String>,
    /// The desk's name while it is open; `None` when the schedule has no desk or the desk is closed.
    pub desk_name: Option<String>,
    pub title: String,
    pub prompt: String,
    /// `every` or `daily`.
    pub kind: String,
    pub every_minutes: Option<i64>,
    /// `HH:MM`, local time (kind `daily`).
    pub at: Option<String>,
    /// ISO weekday numbers, Monday = 1; empty means every day.
    pub days: Vec<u8>,
    /// `on`, `off` or `suggested`.
    pub state: String,
    pub last_run_at: Option<String>,
    pub last_status: Option<String>,
    pub next_run_at: Option<String>,
    pub when: String,
    #[serde(skip)]
    pub created_at: String,
}

/// What the sheet sends. `id` is `None` for a new schedule; `on` is the switch.
#[derive(Debug, Clone, Deserialize)]
pub struct ScheduleDraft {
    pub id: Option<String>,
    pub desk_id: Option<String>,
    pub title: String,
    pub prompt: String,
    pub kind: String,
    pub every_minutes: Option<i64>,
    pub at: Option<String>,
    #[serde(default)]
    pub days: Vec<u8>,
    pub on: bool,
}

// ---- words ----

/// "8:30" for "08:30".
fn time_words(at: &str) -> String {
    match at.split_once(':') {
        Some((h, m)) => format!("{}:{m}", h.parse::<u32>().unwrap_or(0)),
        None => at.to_string(),
    }
}

/// "Every hour", "Every 2 hours", "Every 45 minutes", "Every day at 8:30", "Weekdays at 8:30", "Mon, Wed at 9:00".
pub fn when_words(kind: &str, every_minutes: Option<i64>, at: Option<&str>, days: &[u8]) -> String {
    if kind == "every" {
        let m = every_minutes.unwrap_or(0);
        return if m >= 60 && m % 60 == 0 {
            if m == 60 { "Every hour".to_string() } else { format!("Every {} hours", m / 60) }
        } else if m == 1 {
            "Every minute".to_string()
        } else {
            format!("Every {m} minutes")
        };
    }
    let time = time_words(at.unwrap_or(""));
    if days.is_empty() || days.len() == 7 {
        return format!("Every day at {time}");
    }
    if days.len() == 5 && WEEKDAYS.iter().all(|d| days.contains(d)) {
        return format!("Weekdays at {time}");
    }
    let mut sorted = days.to_vec();
    sorted.sort_unstable();
    let names: Vec<&str> = sorted.iter().filter_map(|d| DAY_NAMES.get(usize::from(*d).wrapping_sub(1)).copied()).collect();
    format!("{} at {time}", names.join(", "))
}

// ---- when is it due (pure) ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Every(i64),
    /// Local time of day, and the allowed ISO weekdays (empty = all).
    Daily { at: NaiveTime, days: Vec<u8> },
}

/// What the decision needs about one schedule. All times are local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timing {
    pub kind: Kind,
    pub last_run: Option<NaiveDateTime>,
    /// The time it was planned for last (`next_run_at`).
    pub next: Option<NaiveDateTime>,
    pub created: NaiveDateTime,
}

fn day_allowed(days: &[u8], date: chrono::NaiveDate) -> bool {
    days.is_empty() || days.contains(&(date.weekday().number_from_monday() as u8))
}

/// The next time after `after`: an interval counts on from it, a daily time is the next one on an allowed day.
pub fn next_run(kind: &Kind, after: NaiveDateTime) -> NaiveDateTime {
    match kind {
        Kind::Every(minutes) => after + Duration::minutes(*minutes),
        Kind::Daily { at, days } => {
            for i in 0..=7 {
                let date = after.date() + Duration::days(i);
                let candidate = date.and_time(*at);
                if day_allowed(days, date) && candidate > after {
                    return candidate;
                }
            }
            after + Duration::days(1)
        }
    }
}

/// Is it time to run this one? A pure function of the schedule, its last run, now and when the app started.
/// - An interval counts from the app start after a restart (no burst of missed runs), else from the time it was planned for.
/// - A daily time that passed while the app was closed runs once after the start, when today is an allowed day and
///   it has not run since today's time; never more than once a day.
pub fn is_due(t: &Timing, now: NaiveDateTime, app_start: NaiveDateTime) -> bool {
    match &t.kind {
        Kind::Every(minutes) => {
            let step = Duration::minutes(*minutes);
            let at = match t.next {
                Some(n) if n > app_start => n,
                Some(_) => app_start + step,
                None => t.last_run.unwrap_or(t.created).max(app_start) + step,
            };
            now >= at
        }
        Kind::Daily { at, days } => {
            let today = now.date();
            let time_today = today.and_time(*at);
            day_allowed(days, today) && now >= time_today && t.last_run.is_none_or(|l| l < time_today) && t.next.unwrap_or(t.created) <= time_today
        }
    }
}

fn to_local(iso: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(iso).ok().map(|d| d.with_timezone(&Local).naive_local())
}

fn to_iso(local: NaiveDateTime) -> String {
    let utc = Local.from_local_datetime(&local).earliest().or_else(|| Local.from_local_datetime(&(local + Duration::hours(1))).earliest()).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|| local.and_utc());
    utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse_time(at: &str) -> Option<NaiveTime> {
    let (h, m) = at.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

impl Schedule {
    fn kind_value(&self) -> Option<Kind> {
        match self.kind.as_str() {
            "every" => self.every_minutes.filter(|m| *m >= 1).map(Kind::Every),
            "daily" => Some(Kind::Daily { at: parse_time(self.at.as_deref()?)?, days: self.days.clone() }),
            _ => None,
        }
    }

    pub fn timing(&self) -> Option<Timing> {
        Some(Timing {
            kind: self.kind_value()?,
            last_run: self.last_run_at.as_deref().and_then(to_local),
            next: self.next_run_at.as_deref().and_then(to_local),
            created: to_local(&self.created_at)?,
        })
    }

    /// The next planned time after `now`, as the stored text.
    fn next_after(&self, now: DateTime<Utc>) -> Option<String> {
        match self.kind_value()? {
            Kind::Every(m) => Some((now + Duration::minutes(m)).format("%Y-%m-%dT%H:%M:%SZ").to_string()),
            kind => Some(to_iso(next_run(&kind, now.with_timezone(&Local).naive_local()))),
        }
    }
}

// ---- the table ----

const SELECT: &str = "SELECT s.id, s.desk_id, d.name, s.title, s.prompt, s.kind, s.every_minutes, s.at, s.days, s.state, s.last_run_at, s.last_status, s.next_run_at, s.created_at
                      FROM schedules s LEFT JOIN desks d ON d.id = s.desk_id AND d.closed_at IS NULL";

fn parse_days(text: &str) -> Vec<u8> {
    text.split(',').filter_map(|d| d.trim().parse().ok()).collect()
}

fn row_to_schedule(r: &Row) -> rusqlite::Result<Schedule> {
    let (kind, every_minutes, at, days): (String, Option<i64>, Option<String>, String) = (r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?);
    let days = parse_days(&days);
    Ok(Schedule {
        id: r.get(0)?,
        desk_id: r.get(1)?,
        desk_name: r.get(2)?,
        title: r.get(3)?,
        prompt: r.get(4)?,
        when: when_words(&kind, every_minutes, at.as_deref(), &days),
        kind,
        every_minutes,
        at,
        days,
        state: r.get(9)?,
        last_run_at: r.get(10)?,
        last_status: r.get(11)?,
        next_run_at: r.get(12)?,
        created_at: r.get(13)?,
    })
}

/// Every schedule, suggested ones included, oldest first.
pub fn list(conn: &Connection) -> Result<Vec<Schedule>, String> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY s.created_at, s.rowid")).map_err(db_err)?;
    let rows = stmt.query_map([], row_to_schedule).map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// The ones a front desk offered that wait for a yes.
pub fn suggestions(conn: &Connection) -> Result<Vec<Schedule>, String> {
    Ok(list(conn)?.into_iter().filter(|s| s.state == "suggested").collect())
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<Schedule>, String> {
    conn.query_row(&format!("{SELECT} WHERE s.id = ?1"), [id], row_to_schedule).optional().map_err(db_err)
}

/// A draft that passed the checks, in the form stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub title: String,
    pub prompt: String,
    pub kind: String,
    pub every_minutes: Option<i64>,
    pub at: Option<String>,
    pub days: Vec<u8>,
}

/// The first thing wrong with a schedule, in plain words.
pub fn check(title: &str, prompt: &str, kind: &str, every_minutes: Option<i64>, at: Option<&str>, days: &[u8]) -> Result<Checked, String> {
    let (title, prompt) = (title.trim(), prompt.trim());
    if title.is_empty() {
        return Err("Give it a name.".to_string());
    }
    if prompt.is_empty() {
        return Err("Say what to do each time.".to_string());
    }
    match kind {
        "every" => {
            let minutes = every_minutes.ok_or("Use a whole number, 1 or more.")?;
            if minutes < MIN_MINUTES {
                return Err(format!("The shortest is every {MIN_MINUTES} minutes."));
            }
            Ok(Checked { title: title.into(), prompt: prompt.into(), kind: "every".into(), every_minutes: Some(minutes), at: None, days: Vec::new() })
        }
        "daily" => {
            let time = at.and_then(parse_time).ok_or("Pick a time.")?;
            if days.iter().any(|d| !(1..=7).contains(d)) {
                return Err("Pick days from Monday to Sunday.".to_string());
            }
            let mut days = days.to_vec();
            days.sort_unstable();
            days.dedup();
            if days.len() == 7 {
                days.clear();
            }
            Ok(Checked { title: title.into(), prompt: prompt.into(), kind: "daily".into(), every_minutes: None, at: Some(time.format("%H:%M").to_string()), days })
        }
        _ => Err("Pick every or daily.".to_string()),
    }
}

fn days_text(days: &[u8]) -> String {
    days.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
}

fn desk_exists(conn: &Connection, id: &str) -> Result<bool, String> {
    conn.query_row("SELECT count(*) FROM desks WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).map(|n| n > 0).map_err(db_err)
}

fn require_desk(conn: &Connection, desk_id: Option<&str>) -> Result<Option<String>, String> {
    match desk_id.map(str::trim).filter(|d| !d.is_empty()) {
        Some(id) if !desk_exists(conn, id)? => Err("That front desk does not exist.".to_string()),
        other => Ok(other.map(String::from)),
    }
}

/// Saves a schedule from the sheet: a new one, or an edit (which keeps its last run). `on` decides on or off; a suggested
/// schedule saved from the sheet becomes one of the two. A schedule that is on gets its next time counted from `now`.
pub fn save(conn: &Connection, draft: &ScheduleDraft, now: DateTime<Utc>) -> Result<Schedule, String> {
    let c = check(&draft.title, &draft.prompt, &draft.kind, draft.every_minutes, draft.at.as_deref(), &draft.days)?;
    let desk = require_desk(conn, draft.desk_id.as_deref())?;
    let state = if draft.on { "on" } else { "off" };
    let id = match &draft.id {
        Some(id) => {
            if get(conn, id)?.is_none() {
                return Err("That schedule is gone.".to_string());
            }
            conn.execute(
                "UPDATE schedules SET desk_id = ?2, title = ?3, prompt = ?4, kind = ?5, every_minutes = ?6, at = ?7, days = ?8, state = ?9 WHERE id = ?1",
                params![id, desk, c.title, c.prompt, c.kind, c.every_minutes, c.at, days_text(&c.days), state],
            )
            .map_err(db_err)?;
            id.clone()
        }
        None => {
            let id = new_id();
            conn.execute(
                "INSERT INTO schedules (id, desk_id, title, prompt, kind, every_minutes, at, days, state, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![id, desk, c.title, c.prompt, c.kind, c.every_minutes, c.at, days_text(&c.days), state, now.format("%Y-%m-%dT%H:%M:%SZ").to_string()],
            )
            .map_err(db_err)?;
            id
        }
    };
    let saved = get(conn, &id)?.ok_or("That schedule is gone.")?;
    let next = if state == "on" { saved.next_after(now) } else { None };
    conn.execute("UPDATE schedules SET next_run_at = ?2 WHERE id = ?1", params![id, next]).map_err(db_err)?;
    get(conn, &id)?.ok_or_else(|| "That schedule is gone.".to_string())
}

pub fn delete(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM schedules WHERE id = ?1", [id]).map(|_| ()).map_err(db_err)
}

/// A front desk's offer. Stored as `suggested`; nothing runs before the owner says yes. Offering the same thing twice
/// returns the first offer.
pub fn suggest(conn: &Connection, desk_id: Option<&str>, c: &Checked) -> Result<String, String> {
    let same: Option<String> = conn
        .query_row(
            "SELECT id FROM schedules WHERE state = 'suggested' AND title = ?1 COLLATE NOCASE AND prompt = ?2 AND coalesce(desk_id, '') = ?3",
            params![c.title, c.prompt, desk_id.unwrap_or("")],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)?;
    if let Some(id) = same {
        return Ok(id);
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO schedules (id, desk_id, title, prompt, kind, every_minutes, at, days, state, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'suggested', ?9)",
        params![id, desk_id.filter(|d| !d.is_empty()), c.title, c.prompt, c.kind, c.every_minutes, c.at, days_text(&c.days), now_iso()],
    )
    .map_err(db_err)?;
    Ok(id)
}

/// The owner's answer to an offer: yes turns it on as it is, no removes it.
pub fn decide(conn: &Connection, id: &str, add: bool, now: DateTime<Utc>) -> Result<(), String> {
    let found = get(conn, id)?.filter(|s| s.state == "suggested").ok_or("That suggestion is gone.")?;
    if !add {
        return delete(conn, id);
    }
    conn.execute("UPDATE schedules SET state = 'on', next_run_at = ?2 WHERE id = ?1", params![id, found.next_after(now)]).map(|_| ()).map_err(db_err)
}

/// The ids of the schedules that are due, with one small query. `now` and `app_start` are when to judge and when the app started.
pub fn due(conn: &Connection, now: DateTime<Utc>, app_start: DateTime<Utc>) -> Result<Vec<String>, String> {
    let local = |t: DateTime<Utc>| t.with_timezone(&Local).naive_local();
    let (now, app_start) = (local(now), local(app_start));
    let on: Vec<Schedule> = list(conn)?.into_iter().filter(|s| s.state == "on").collect();
    Ok(on.into_iter().filter(|s| s.timing().is_some_and(|t| is_due(&t, now, app_start))).map(|s| s.id).collect())
}

/// After a run: when it happened, what came of it (`sent` or the error text) and the next time.
pub fn mark_run(conn: &Connection, id: &str, now: DateTime<Utc>, status: &str) -> Result<(), String> {
    let Some(s) = get(conn, id)? else { return Ok(()) };
    let next = if s.state == "on" { s.next_after(now) } else { None };
    conn.execute(
        "UPDATE schedules SET last_run_at = ?2, last_status = ?3, next_run_at = ?4 WHERE id = ?1",
        params![id, now.format("%Y-%m-%dT%H:%M:%SZ").to_string(), status, next],
    )
    .map(|_| ())
    .map_err(db_err)
}

/// `--every 30m` or `--every 2h` as minutes.
pub fn parse_every(text: &str) -> Result<i64, String> {
    let t = text.trim().to_ascii_lowercase();
    let (digits, unit) = t.split_at(t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len()));
    let n: i64 = digits.parse().map_err(|_| "Use --every like 30m or 2h.".to_string())?;
    match unit {
        "m" | "min" => Ok(n),
        "h" | "hr" => Ok(n * 60),
        _ => Err("Use --every like 30m or 2h.".to_string()),
    }
}

/// `--daily 8:30` as `08:30`.
pub fn parse_daily(text: &str) -> Result<String, String> {
    let (h, m) = text.trim().split_once(':').ok_or("Use --daily like 08:30.")?;
    let padded = format!("{:0>2}:{m}", h);
    parse_time(&padded).map(|t| t.format("%H:%M").to_string()).ok_or_else(|| "Use --daily like 08:30.".to_string())
}

#[cfg(test)]
#[path = "schedules_tests.rs"]
mod tests;
