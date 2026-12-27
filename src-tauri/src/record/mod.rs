//! The record: what every task was asked, decided, found and produced, kept in
//! the same database as the tasks so any session can pick a task up again.

pub mod brief;
pub mod explain;
pub mod goals;
pub mod herdr;
pub mod herdr_tui;
pub mod import;
pub mod listeners;
pub mod hooks;
pub mod offers;
pub mod paths;
pub mod schedules;
pub mod schema;
pub mod search;
pub mod session;
pub mod shell;
pub mod store;
pub mod switch;
pub mod trees;

use rusqlite::{Connection, OptionalExtension};

pub(crate) fn db_err(e: rusqlite::Error) -> String {
    format!("Database error: {e}")
}

/// A setting under the `record.` prefix, or `None` when unset or blank.
pub fn cfg_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .filter(|v| !v.trim().is_empty())
}

pub fn cfg_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
    .map(|_| ())
    .map_err(db_err)
}

/// Lowercase words joined by dashes, at most four, for tab names and references.
pub fn make_slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(4)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() { "task".to_string() } else { words.join("-") }
}

/// `base`, or `base-2`, `base-3`… when another task already has it.
pub(crate) fn unique_slug(conn: &Connection, base: &str) -> rusqlite::Result<String> {
    let taken = |s: &str| conn.query_row("SELECT 1 FROM tasks WHERE slug = ?1", [s], |_| Ok(())).optional().map(|r| r.is_some());
    if !taken(base)? {
        return Ok(base.to_string());
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base}-{n}");
        if !taken(&candidate)? {
            return Ok(candidate);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_slug_basic() {
        assert_eq!(make_slug("Review the 47 hotspots, please!"), "review-the-47-hotspots");
        assert_eq!(make_slug("  Atlas: move   pricing  "), "atlas-move-pricing");
        assert_eq!(make_slug("???"), "task");
    }
}
