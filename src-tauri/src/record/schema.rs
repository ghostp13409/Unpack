//! Schema v2: the record's tables. The installed app (schema v1) keeps using the
//! same file and writes `schema_version` back to 1 each time it opens, so every
//! statement here is safe to run again.

use super::{make_slug, unique_slug};
use crate::models::{new_id, now_iso};
use rusqlite::{params, Connection};

const TASK_COLUMNS: [(&str, &str); 6] = [
    ("space_id", "TEXT"),
    ("work_state", "TEXT NOT NULL DEFAULT 'none'"),
    ("stands", "TEXT NOT NULL DEFAULT ''"),
    ("next_step", "TEXT NOT NULL DEFAULT ''"),
    ("slug", "TEXT"),
    // The in-app front desk that last handed this task something.
    ("desk_id", "TEXT"),
];

/// Columns added later, in other tables or after the first ones.
const MORE_COLUMNS: [(&str, &str, &str); 18] = [
    // A session brought in from Herdr: Unpack did not start it, so it has no UNPACK_TASK and no hooks.
    ("sessions", "brought_in", "INTEGER NOT NULL DEFAULT 0"),
    ("desks", "seen_seq", "INTEGER NOT NULL DEFAULT 0"),
    ("entries", "options", "TEXT"),
    // A question's background and the answer the session would pick.
    ("entries", "context", "TEXT"),
    ("entries", "recommend", "TEXT"),
    // A guide's steps, as JSON.
    ("entries", "data", "TEXT"),
    ("tasks", "archived_at", "TEXT"),
    ("tasks", "on_hold", "INTEGER NOT NULL DEFAULT 0"),
    // The Herdr terminal a front desk runs in when it is open there.
    ("desks", "terminal", "TEXT"),
    // An achievement's story: the goal it sums up, a short summary, what was done, numbers and links as JSON.
    ("achievements", "goal_id", "TEXT"),
    ("achievements", "summary", "TEXT NOT NULL DEFAULT ''"),
    ("achievements", "did", "TEXT NOT NULL DEFAULT ''"),
    ("achievements", "metrics", "TEXT NOT NULL DEFAULT '[]'"),
    ("achievements", "links", "TEXT NOT NULL DEFAULT '[]'"),
    ("achievements", "started_on", "TEXT"),
    ("achievements", "helped", "TEXT NOT NULL DEFAULT ''"),
    // A new task that waits for its session: when it was asked for, and why it has not started. Older tasks stay NULL,
    // so none of them starts by itself after an update.
    ("tasks", "start_wanted", "TEXT"),
    ("tasks", "start_error", "TEXT"),
];

pub fn migrate_v2(conn: &Connection) -> rusqlite::Result<()> {
    // One transaction, so two programs opening the database for the first time at once cannot trip over each other.
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    migrate_v2_steps(&tx)?;
    tx.commit()
}

fn migrate_v2_steps(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS spaces (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE COLLATE NOCASE,
            folder TEXT,
            account TEXT,
            herdr_space TEXT,
            created_at TEXT NOT NULL,
            archived INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            task_id TEXT NOT NULL,
            claude_session_id TEXT,
            account TEXT,
            terminal TEXT,
            pane TEXT,
            tab TEXT,
            started_at TEXT NOT NULL,
            last_active_at TEXT,
            last_stop_at TEXT,
            last_write_at TEXT,
            transcript_offset INTEGER NOT NULL DEFAULT 0,
            waiter_seen_at TEXT,
            park_requested_at TEXT,
            ended_at TEXT,
            end_reason TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_sessions_task ON sessions(task_id);
        CREATE TABLE IF NOT EXISTS entries (
            id TEXT PRIMARY KEY,
            task_id TEXT NOT NULL,
            session_id TEXT,
            kind TEXT NOT NULL,
            body TEXT NOT NULL,
            why TEXT,
            replaces TEXT,
            source_id TEXT,
            answer_to TEXT,
            state TEXT,
            delivered_at TEXT,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_entries_task ON entries(task_id, created_at);
        CREATE TABLE IF NOT EXISTS sources (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            sender TEXT,
            received_at TEXT,
            body TEXT NOT NULL,
            file_path TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS files (
            id TEXT PRIMARY KEY,
            task_id TEXT NOT NULL,
            path TEXT NOT NULL,
            title TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            added_at TEXT NOT NULL,
            UNIQUE(task_id, path)
        );
        CREATE TABLE IF NOT EXISTS watches (
            id TEXT PRIMARY KEY,
            task_id TEXT NOT NULL,
            what TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'other',
            ref TEXT,
            since TEXT NOT NULL,
            last_checked TEXT,
            state TEXT NOT NULL DEFAULT 'open'
        );
        CREATE TABLE IF NOT EXISTS achievements (
            id TEXT PRIMARY KEY,
            task_id TEXT,
            title TEXT NOT NULL,
            background TEXT NOT NULL DEFAULT '',
            value TEXT NOT NULL DEFAULT '',
            happened_on TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'suggested'
        );
        CREATE TABLE IF NOT EXISTS goals (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            aim TEXT NOT NULL DEFAULT '',
            state TEXT NOT NULL DEFAULT 'suggested',
            started_on TEXT NOT NULL,
            finished_on TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS goal_tasks (
            goal_id TEXT NOT NULL,
            task_id TEXT NOT NULL,
            PRIMARY KEY (goal_id, task_id)
        );
        CREATE TABLE IF NOT EXISTS suggestions (
            id TEXT PRIMARY KEY,
            space TEXT NOT NULL,
            title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            source_id TEXT,
            desk_id TEXT,
            state TEXT NOT NULL DEFAULT 'open',
            task_id TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS worktrees (
            id TEXT PRIMARY KEY,
            task_id TEXT NOT NULL,
            repo TEXT NOT NULL,
            path TEXT NOT NULL,
            branch TEXT NOT NULL,
            created_at TEXT NOT NULL,
            removed_at TEXT
        );
        CREATE TABLE IF NOT EXISTS desks (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            account TEXT NOT NULL DEFAULT '',
            claude_session_id TEXT NOT NULL,
            started INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            last_used_at TEXT NOT NULL,
            closed_at TEXT
        );
        CREATE TABLE IF NOT EXISTS desk_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            desk_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_desk_events_desk ON desk_events(desk_id, id);
        CREATE TABLE IF NOT EXISTS desk_permissions (
            id TEXT PRIMARY KEY,
            desk_id TEXT,
            tool TEXT NOT NULL,
            input TEXT NOT NULL,
            state TEXT NOT NULL DEFAULT 'pending',
            created_at TEXT NOT NULL,
            answered_at TEXT
        );
        CREATE TABLE IF NOT EXISTS schedules (
            id TEXT PRIMARY KEY,
            desk_id TEXT,
            title TEXT NOT NULL,
            prompt TEXT NOT NULL,
            kind TEXT NOT NULL,
            every_minutes INTEGER,
            at TEXT,
            days TEXT NOT NULL DEFAULT '',
            state TEXT NOT NULL DEFAULT 'on',
            last_run_at TEXT,
            last_status TEXT,
            next_run_at TEXT,
            created_at TEXT NOT NULL
        );
        -- Message watch: what to look at, what was already seen, and what waits for a busy desk.
        CREATE TABLE IF NOT EXISTS listeners (
            id TEXT PRIMARY KEY,
            desk_id TEXT,
            title TEXT NOT NULL,
            source TEXT NOT NULL,
            people TEXT NOT NULL DEFAULT '[]',
            words TEXT NOT NULL DEFAULT '[]',
            note TEXT NOT NULL DEFAULT '',
            config TEXT NOT NULL DEFAULT '{}',
            base_minutes INTEGER NOT NULL DEFAULT 5,
            state TEXT NOT NULL DEFAULT 'off',
            last_check_at TEXT,
            last_news_at TEXT,
            next_check_at TEXT,
            last_status TEXT,
            quiet_streak INTEGER NOT NULL DEFAULT 0,
            error_streak INTEGER NOT NULL DEFAULT 0,
            cursor TEXT,
            on_since TEXT,
            checks INTEGER NOT NULL DEFAULT 0,
            model_checks INTEGER NOT NULL DEFAULT 0,
            wakes INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS listener_seen (
            listener_id TEXT NOT NULL,
            key TEXT NOT NULL,
            seen_at TEXT NOT NULL,
            PRIMARY KEY (listener_id, key)
        );
        CREATE TABLE IF NOT EXISTS listener_pending (
            listener_id TEXT NOT NULL,
            key TEXT NOT NULL,
            item TEXT NOT NULL,
            added_at TEXT NOT NULL,
            PRIMARY KEY (listener_id, key)
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS record_fts USING fts5(kind UNINDEXED, ref_id UNINDEXED, task_id UNINDEXED, text);
        ",
    )?;

    let columns = TASK_COLUMNS.iter().map(|(name, decl)| ("tasks", *name, *decl)).chain(MORE_COLUMNS);
    for (table, name, decl) in columns {
        let present: i64 = conn.query_row(&format!("SELECT count(*) FROM pragma_table_info('{table}') WHERE name = ?1"), [name], |r| r.get(0))?;
        if present == 0 {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {name} {decl};"))?;
            if (table, name) == ("entries", "context") {
                // Once, when results start being tracked as seen: what was already handed out counts as seen.
                conn.execute_batch("UPDATE entries SET state = 'seen' WHERE kind = 'result' AND delivered_at IS NOT NULL AND state IS NULL;")?;
            }
        }
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tasks_slug ON tasks(slug);
         CREATE INDEX IF NOT EXISTS idx_tasks_start ON tasks(start_wanted) WHERE start_wanted IS NOT NULL;",
    )?;
    achievements_v2(conn)?;
    backfill(conn)
}

/// Once: what front desks and sessions suggested per task before goals existed become wins (notes that back up an
/// achievement); kept ones stay kept. Also offers a regular "Look for achievements" check.
fn achievements_v2(conn: &Connection) -> rusqlite::Result<()> {
    let done: i64 = conn.query_row("SELECT count(*) FROM settings WHERE key = 'record.achievements_v2'", [], |r| r.get(0))?;
    if done > 0 {
        return Ok(());
    }
    conn.execute("UPDATE achievements SET status = 'win' WHERE status = 'suggested' AND task_id IS NOT NULL", [])?;
    let title = "Look for achievements";
    let there: i64 = conn.query_row("SELECT count(*) FROM schedules WHERE title = ?1 COLLATE NOCASE", [title], |r| r.get(0))?;
    if there == 0 {
        let invalid = |e: String| rusqlite::Error::ToSqlConversionFailure(e.into());
        let checked = super::schedules::check(title, "Look for achievements.", "every", Some(ACHIEVEMENTS_EVERY_MINUTES), None, &[]).map_err(invalid)?;
        super::schedules::suggest(conn, None, &checked).map_err(invalid)?;
    }
    conn.execute("INSERT INTO settings(key, value) VALUES ('record.achievements_v2', '1') ON CONFLICT(key) DO UPDATE SET value = excluded.value", [])?;
    Ok(())
}

/// Ten days.
const ACHIEVEMENTS_EVERY_MINUTES: i64 = 14400;

/// Gives older tasks a space (from their category) and a slug. Only fills blanks.
pub(crate) fn backfill(conn: &Connection) -> rusqlite::Result<()> {
    let categories: Vec<String> = conn
        .prepare("SELECT DISTINCT category FROM tasks WHERE category IS NOT NULL AND trim(category) != '' AND space_id IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for name in categories {
        conn.execute(
            "INSERT OR IGNORE INTO spaces (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![new_id(), name.trim(), now_iso()],
        )?;
        conn.execute(
            "UPDATE tasks SET space_id = (SELECT id FROM spaces WHERE name = ?1) WHERE space_id IS NULL AND category = ?2",
            params![name.trim(), name],
        )?;
    }
    let unnamed: Vec<(String, String)> = conn
        .prepare("SELECT id, title FROM tasks WHERE slug IS NULL AND parent_id IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, title) in unnamed {
        let slug = unique_slug(conn, &make_slug(&title))?;
        conn.execute("UPDATE tasks SET slug = ?1 WHERE id = ?2 AND slug IS NULL", params![slug, id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::db::{migrate, open_memory};
    use crate::models::NewTask;
    use crate::repo::tasks::insert_task;
    use rusqlite::Connection;

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn task(conn: &Connection, title: &str, category: Option<&str>) -> String {
        insert_task(conn, &NewTask { title: title.into(), description: String::new(), priority: Default::default(), category: category.map(String::from), due_date: None, parent_id: None }).unwrap().id
    }

    #[test]
    fn v2_adds_tables_and_columns() {
        let conn = open_memory().unwrap();
        let n = count(&conn, "SELECT count(*) FROM sqlite_master WHERE name IN ('spaces','sessions','entries','sources','files','watches','achievements','worktrees','record_fts')");
        assert_eq!(n, 9);
        let cols = count(&conn, "SELECT count(*) FROM pragma_table_info('tasks') WHERE name IN ('space_id','work_state','stands','next_step','slug','desk_id')");
        assert_eq!(cols, 6);
        let desk_tables = count(&conn, "SELECT count(*) FROM sqlite_master WHERE name IN ('desks','desk_events','desk_permissions')");
        assert_eq!(desk_tables, 3);
        let v: String = conn.query_row("SELECT value FROM settings WHERE key='schema_version'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "2");
    }

    #[test]
    fn backfill_makes_one_space_per_category() {
        let conn = open_memory().unwrap();
        task(&conn, "Move pricing page", Some("Atlas"));
        task(&conn, "Fix the importer", Some("Atlas"));
        task(&conn, "Alert rules", Some("Beacon"));
        task(&conn, "Loose end", None);
        migrate(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM spaces"), 2);
        assert_eq!(count(&conn, "SELECT count(*) FROM tasks WHERE space_id IS NOT NULL"), 3);
        assert_eq!(count(&conn, "SELECT count(DISTINCT slug) FROM tasks WHERE slug IS NOT NULL"), 4);
    }

    #[test]
    fn v2_is_safe_after_version_reset() {
        let conn = open_memory().unwrap();
        task(&conn, "Move pricing page", Some("Atlas"));
        migrate(&conn).unwrap();
        conn.execute("INSERT INTO entries (id, task_id, kind, body, created_at) SELECT 'e1', id, 'finding', 'kept', '2026-01-01T00:00:00Z' FROM tasks", []).unwrap();
        conn.execute("INSERT INTO desks (id, name, claude_session_id, created_at, last_used_at) VALUES ('d1', 'Front desk 1', 'c1', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')", []).unwrap();
        // What the installed v1 app does on open.
        conn.execute("UPDATE settings SET value = '1' WHERE key = 'schema_version'", []).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM spaces"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_table_info('tasks') WHERE name = 'desk_id'"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM desks"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM entries"), 1);
    }

    #[test]
    fn refinement_columns_are_added_once_and_old_results_count_as_seen() {
        let conn = open_memory().unwrap();
        let has = |table: &str, col: &str| count(&conn, &format!("SELECT count(*) FROM pragma_table_info('{table}') WHERE name = '{col}'"));
        for (table, col) in [("entries", "context"), ("entries", "recommend"), ("entries", "data"), ("tasks", "archived_at"), ("tasks", "on_hold"), ("desks", "terminal")] {
            assert_eq!(has(table, col), 1, "{table}.{col}");
        }
        // A database from before: the new entry columns are not there yet, and a result was handed out.
        conn.execute_batch("ALTER TABLE entries DROP COLUMN context;").unwrap();
        conn.execute("INSERT INTO entries (id, task_id, kind, body, delivered_at, created_at) VALUES ('r1', 't', 'result', 'Done', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')", []).unwrap();
        conn.execute("INSERT INTO entries (id, task_id, kind, body, created_at) VALUES ('r2', 't', 'result', 'Not handed out', '2026-01-01T00:00:00Z')", []).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let state = |id: &str| conn.query_row("SELECT state FROM entries WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0)).unwrap();
        assert_eq!((state("r1").as_deref(), state("r2")), (Some("seen"), None));
        conn.execute("UPDATE entries SET state = NULL WHERE id = 'r1'", []).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(state("r1"), None, "the backfill runs only when the column is first added");
    }

    #[test]
    fn schedules_table_is_there_and_safe_to_run_again() {
        let conn = open_memory().unwrap();
        conn.execute("INSERT INTO schedules (id, title, prompt, kind, created_at) VALUES ('s1', 'Morning check', 'Check for updates.', 'every', '2026-01-01T00:00:00Z')", []).unwrap();
        conn.execute("UPDATE settings SET value = '1' WHERE key = 'schema_version'", []).unwrap();
        migrate(&conn).unwrap();
        let (state, days): (String, String) = conn.query_row("SELECT state, days FROM schedules WHERE id = 's1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((state.as_str(), days.as_str()), ("on", ""));
    }

    #[test]
    fn goals_and_the_achievement_columns_are_there() {
        let conn = open_memory().unwrap();
        let tables = count(&conn, "SELECT count(*) FROM sqlite_master WHERE name IN ('goals', 'goal_tasks')");
        assert_eq!(tables, 2);
        let cols = count(&conn, "SELECT count(*) FROM pragma_table_info('achievements') WHERE name IN ('goal_id', 'summary', 'did', 'metrics', 'links', 'started_on', 'helped')");
        assert_eq!(cols, 7);
    }

    #[test]
    fn the_achievements_move_happens_once_and_keeps_what_was_kept() {
        let conn = open_memory().unwrap();
        // A database from before goals: suggestions per task, one kept, one by hand with no task, no marker yet.
        conn.execute("DELETE FROM settings WHERE key = 'record.achievements_v2'", []).unwrap();
        conn.execute("DELETE FROM schedules", []).unwrap();
        for (id, task, status) in [("a1", Some("t1"), "suggested"), ("a2", Some("t1"), "kept"), ("a3", None, "suggested"), ("a4", Some("t2"), "removed")] {
            conn.execute("INSERT INTO achievements (id, task_id, title, happened_on, status) VALUES (?1, ?2, 'Importer done', '2026-01-01', ?3)", rusqlite::params![id, task, status]).unwrap();
        }
        migrate(&conn).unwrap();
        let status = |id: &str| conn.query_row("SELECT status FROM achievements WHERE id = ?1", [id], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!((status("a1").as_str(), status("a2").as_str(), status("a3").as_str(), status("a4").as_str()), ("win", "kept", "suggested", "removed"));
        let (title, prompt, every, state): (String, String, i64, String) = conn
            .query_row("SELECT title, prompt, every_minutes, state FROM schedules", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap();
        assert_eq!((title.as_str(), prompt.as_str(), every, state.as_str()), ("Look for achievements", "Look for achievements.", 14400, "suggested"));

        // Again: nothing moves, and a new suggestion that is not a win stays what it is; the offer is not repeated.
        conn.execute("INSERT INTO achievements (id, task_id, title, happened_on, status) VALUES ('a5', 't1', 'Later', '2026-02-01', 'suggested')", []).unwrap();
        conn.execute("DELETE FROM schedules", []).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        assert_eq!((status("a1").as_str(), status("a2").as_str(), status("a5").as_str()), ("win", "kept", "suggested"));
        assert_eq!(count(&conn, "SELECT count(*) FROM schedules"), 0, "an offer the owner removed is not made again");
    }

    #[test]
    fn the_achievements_offer_is_not_added_when_one_with_that_title_exists() {
        let conn = open_memory().unwrap();
        conn.execute("DELETE FROM settings WHERE key = 'record.achievements_v2'", []).unwrap();
        conn.execute("DELETE FROM schedules", []).unwrap();
        conn.execute("INSERT INTO schedules (id, title, prompt, kind, every_minutes, state, created_at) VALUES ('s1', 'look for ACHIEVEMENTS', 'Look.', 'every', 60, 'on', '2026-01-01T00:00:00Z')", []).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM schedules"), 1);
    }

    #[test]
    fn tasks_from_before_the_update_never_ask_to_be_started() {
        let conn = open_memory().unwrap();
        task(&conn, "Move pricing page", Some("Atlas"));
        conn.execute_batch("DROP INDEX idx_tasks_start; ALTER TABLE tasks DROP COLUMN start_wanted; ALTER TABLE tasks DROP COLUMN start_error;").unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_table_info('tasks') WHERE name IN ('start_wanted', 'start_error')"), 2);
        assert_eq!(count(&conn, "SELECT count(*) FROM tasks WHERE start_wanted IS NOT NULL"), 0);
    }

    #[test]
    fn fts5_is_available() {
        let conn = open_memory().unwrap();
        conn.execute("INSERT INTO record_fts (kind, ref_id, task_id, text) VALUES ('entry', 'e1', 't1', 'the importer drops rows')", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM record_fts WHERE record_fts MATCH '\"importer\"'"), 1);
    }
}
