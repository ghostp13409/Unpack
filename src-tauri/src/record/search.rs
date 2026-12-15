//! Finding the task an item belongs to, and searching the whole record.

use super::db_err;
use super::store::{list_records, TaskRecord};
use crate::models::Status;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub kind: String,
    pub task_id: Option<String>,
    pub task_title: String,
    pub space: String,
    pub snippet: String,
    pub when: String,
}

fn words(query: &str) -> Vec<String> {
    query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// Every word quoted and joined with OR, so nothing the person types is read as search syntax.
fn fts_query(query: &str) -> Option<String> {
    let w = words(query);
    (!w.is_empty()).then(|| w.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(" OR "))
}

/// The tasks an item most likely belongs to: open ones first, then by how well they match.
/// A word in the title counts 3, in "where it stands" 2, in an entry or file 1.
pub fn find_tasks(conn: &Connection, query: &str, limit: usize) -> Result<Vec<TaskRecord>, String> {
    let Some(fts) = fts_query(query) else { return Ok(Vec::new()) };
    let wanted = words(query);
    let mut inside: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT task_id, count(*) FROM record_fts WHERE record_fts MATCH ?1 AND kind != 'task' AND task_id IS NOT NULL GROUP BY task_id")
            .map_err(db_err)?;
        let rows = stmt.query_map([&fts], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)?;
        for row in rows {
            let (id, n) = row.map_err(db_err)?;
            inside.insert(id, n.min(3));
        }
    }
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(30)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let mut scored: Vec<(bool, i64, TaskRecord)> = Vec::new();
    for rec in list_records(conn, true)? {
        let open = matches!(rec.task.status, Status::Todo | Status::InProgress);
        if !open && rec.task.completed_at.as_deref().unwrap_or("") < cutoff.as_str() {
            continue;
        }
        let title = rec.task.title.to_lowercase();
        let stands = rec.stands.to_lowercase();
        let score = wanted.iter().map(|w| 3 * i64::from(title.contains(w)) + 2 * i64::from(stands.contains(w))).sum::<i64>()
            + inside.get(&rec.task.id).copied().unwrap_or(0);
        if score > 0 {
            scored.push((open, score, rec));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.task.updated_at.cmp(&a.2.task.updated_at)));
    Ok(scored.into_iter().take(limit).map(|s| s.2).collect())
}

/// Searches asks, decisions, findings, files and kept messages. Best match first.
/// One thing found in the record, with enough said about it to show without opening the task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RichHit {
    /// task, file, source, or an entry's own kind (ask, decision, finding, ...).
    pub kind: String,
    pub ref_id: String,
    pub task_id: Option<String>,
    pub slug: Option<String>,
    pub task_title: String,
    pub space: String,
    pub text: String,
    pub why: Option<String>,
    pub replaced: Option<String>,
    pub path: Option<String>,
    pub sender: Option<String>,
    pub when: String,
}

const WHOLE_UP_TO: usize = 320;

/// What a row of the search index points at, filled in from its own table.
fn rich(conn: &Connection, index_kind: &str, ref_id: &str, snippet: Option<String>) -> Result<Option<RichHit>, String> {
    let shown = |whole: String| match &snippet {
        Some(s) if whole.chars().count() > WHOLE_UP_TO => s.clone(),
        _ => whole,
    };
    let mut hit = match index_kind {
        "task" => conn
            .query_row("SELECT id, title, updated_at FROM tasks WHERE id = ?1", [ref_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .optional()
            .map_err(db_err)?
            .map(|(id, title, when)| RichHit { kind: "task".into(), task_id: Some(id), text: title, when, ..blank(ref_id) }),
        "entry" => conn
            .query_row("SELECT task_id, kind, body, why, replaces, created_at FROM entries WHERE id = ?1", [ref_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?))
            })
            .optional()
            .map_err(db_err)?
            .map(|(task_id, kind, body, why, replaces, when)| {
                // `replaces` is an entry id or free text; either way the owner sees words.
                let replaced = replaces.map(|r| conn.query_row("SELECT body FROM entries WHERE id = ?1", [&r], |x| x.get::<_, String>(0)).unwrap_or(r));
                RichHit { kind, task_id: Some(task_id), text: shown(body), why: why.filter(|w| !w.is_empty()), replaced, when, ..blank(ref_id) }
            }),
        "file" => conn
            .query_row("SELECT task_id, path, title, summary, added_at FROM files WHERE id = ?1", [ref_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
            })
            .optional()
            .map_err(db_err)?
            .map(|(task_id, path, title, summary, when)| {
                let text = if summary.is_empty() { title } else { format!("{title}: {summary}") };
                RichHit { kind: "file".into(), task_id: Some(task_id), text, path: Some(path), when, ..blank(ref_id) }
            }),
        "source" => conn
            .query_row(
                "SELECT s.sender, s.body, s.file_path, s.created_at, (SELECT task_id FROM entries WHERE source_id = s.id ORDER BY created_at LIMIT 1) FROM sources s WHERE s.id = ?1",
                [ref_id],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)),
            )
            .optional()
            .map_err(db_err)?
            .map(|(sender, body, path, when, task_id)| RichHit { kind: "source".into(), task_id, text: shown(body), sender, path: path.filter(|p| !p.is_empty()), when, ..blank(ref_id) }),
        _ => None,
    };
    if let Some(h) = &mut hit
        && let Some(task_id) = &h.task_id
    {
        let found = conn
            .query_row("SELECT t.title, COALESCE(t.slug, ''), COALESCE(s.name, '') FROM tasks t LEFT JOIN spaces s ON s.id = t.space_id WHERE t.id = ?1", [task_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            })
            .optional()
            .map_err(db_err)?;
        if let Some((title, slug, space)) = found {
            (h.task_title, h.slug, h.space) = (title, Some(slug).filter(|s| !s.is_empty()), space);
        }
    }
    Ok(hit)
}

fn blank(ref_id: &str) -> RichHit {
    RichHit { kind: String::new(), ref_id: ref_id.to_string(), task_id: None, slug: None, task_title: String::new(), space: String::new(), text: String::new(), why: None, replaced: None, path: None, sender: None, when: String::new() }
}

/// The search screen: every kind, or only `kinds`; best match first. With no words, the latest
/// items of those kinds (decisions and findings when none are named), newest first.
pub fn search_rich(conn: &Connection, query: &str, kinds: &[String], limit: usize) -> Result<Vec<RichHit>, String> {
    let wanted = |kind: &str| kinds.is_empty() || kinds.iter().any(|k| k == kind);
    let mut hits = Vec::new();
    let Some(fts) = fts_query(query) else {
        let kinds: Vec<String> = if kinds.is_empty() { vec!["decision".to_string(), "finding".to_string()] } else { kinds.to_vec() };
        let ids = |sql: &str, index_kind: &'static str| -> Result<Vec<(&'static str, String)>, String> {
            let mut stmt = conn.prepare(sql).map_err(db_err)?;
            let rows = stmt.query_map([limit as i64], |r| r.get::<_, String>(0)).map_err(db_err)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)?.into_iter().map(|id| (index_kind, id)).collect())
        };
        let mut refs = Vec::new();
        for kind in &kinds {
            match kind.as_str() {
                "task" => refs.extend(ids("SELECT id FROM tasks WHERE slug IS NOT NULL AND slug != '' AND parent_id IS NULL ORDER BY updated_at DESC LIMIT ?1", "task")?),
                "file" => refs.extend(ids("SELECT id FROM files ORDER BY added_at DESC, rowid DESC LIMIT ?1", "file")?),
                "source" => refs.extend(ids("SELECT id FROM sources ORDER BY created_at DESC, rowid DESC LIMIT ?1", "source")?),
                entry_kind if entry_kind.chars().all(|c| c.is_ascii_lowercase()) => {
                    refs.extend(ids(&format!("SELECT id FROM entries WHERE kind = '{entry_kind}' ORDER BY created_at DESC, rowid DESC LIMIT ?1"), "entry")?)
                }
                _ => {}
            }
        }
        for (index_kind, id) in refs {
            hits.extend(rich(conn, index_kind, &id, None)?);
        }
        hits.sort_by(|a, b| b.when.cmp(&a.when));
        hits.truncate(limit);
        return Ok(hits);
    };
    let mut stmt = conn.prepare("SELECT kind, ref_id, snippet(record_fts, 3, '', '', '…', 40) FROM record_fts WHERE record_fts MATCH ?1 ORDER BY rank LIMIT 600").map_err(db_err)?;
    let rows = stmt.query_map([&fts], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(db_err)?;
    for (index_kind, ref_id, snippet) in rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)? {
        if hits.len() >= limit {
            break;
        }
        if let Some(hit) = rich(conn, &index_kind, &ref_id, Some(snippet))?
            && wanted(&hit.kind)
        {
            hits.push(hit);
        }
    }
    Ok(hits)
}

pub fn search(conn: &Connection, query: &str, limit: usize) -> Result<Vec<Hit>, String> {
    let Some(fts) = fts_query(query) else { return Ok(Vec::new()) };
    let mut stmt = conn
        .prepare(
            "SELECT record_fts.kind, record_fts.task_id, snippet(record_fts, 3, '', '', '…', 16),
                    COALESCE(t.title, ''), COALESCE(s.name, ''),
                    COALESCE((SELECT created_at FROM entries WHERE id = record_fts.ref_id),
                             (SELECT added_at FROM files WHERE id = record_fts.ref_id),
                             (SELECT created_at FROM sources WHERE id = record_fts.ref_id),
                             t.updated_at, '')
             FROM record_fts
             LEFT JOIN tasks t ON t.id = record_fts.task_id
             LEFT JOIN spaces s ON s.id = t.space_id
             WHERE record_fts MATCH ?1 ORDER BY rank LIMIT ?2",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map(params![fts, limit as i64], |r| {
            Ok(Hit { kind: r.get(0)?, task_id: r.get(1)?, snippet: r.get(2)?, task_title: r.get(3)?, space: r.get(4)?, when: r.get(5)? })
        })
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}
