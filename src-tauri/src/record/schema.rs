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
const MORE_COLUMNS: [(&str, &str, &str); 9] = [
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
    conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_tasks_slug ON tasks(slug);")?;
    backfill(conn)
}

/// Gives older tasks a space (from their category) and a slug. Only fills blanks.
fn backfill(conn: &Connection) -> rusqlite::Result<()> {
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
    fn fts5_is_available() {
        let conn = open_memory().unwrap();
        conn.execute("INSERT INTO record_fts (kind, ref_id, task_id, text) VALUES ('entry', 'e1', 't1', 'the importer drops rows')", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM record_fts WHERE record_fts MATCH '\"importer\"'"), 1);
    }
}
