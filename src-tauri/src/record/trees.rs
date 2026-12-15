//! A working copy (git worktree) per code task, and saving what is in it before it is removed.

use super::db_err;
use super::store::{self, TaskRecord};
use crate::models::{new_id, now_iso};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use super::herdr::run_for;

const REMOVE_TRIES: u32 = 5;
/// Long enough for a working copy of a big repository.
const GIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let dir_text = dir.to_string_lossy();
    let all: Vec<&str> = ["-C", dir_text.as_ref()].into_iter().chain(args.iter().copied()).collect();
    run_for(PathBuf::from("git"), &all, GIT_LIMIT).map_err(|e| format!("git {}: {e}", args.first().unwrap_or(&"")))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fate {
    Delete,
    Keep,
    KeepAndBundle,
}

/// What happens to the task's branch once its working copy is gone. Not knowing is not "nothing to save".
pub fn branch_fate(own_commits: &Result<bool, String>) -> Fate {
    match own_commits {
        Ok(false) => Fate::Delete,
        Ok(true) => Fate::KeepAndBundle,
        Err(_) => Fate::Keep,
    }
}

/// Makes a working copy of `repo_dir` for the task, on its own branch. Returns where it is.
pub fn add(conn: &Connection, rec: &TaskRecord, repo_dir: &Path, branch: Option<&str>, trees_root: &Path) -> Result<PathBuf, String> {
    git(repo_dir, &["rev-parse", "--git-dir"]).map_err(|e| format!("{} is not a git repository ({e})", repo_dir.display()))?;
    let repo_name = repo_dir.file_name().map(|n| n.to_string_lossy().to_string()).ok_or("Give the repository folder.")?;
    let path = trees_root.join(&repo_name).join(&rec.slug);
    let branch = branch.map(String::from).unwrap_or_else(|| format!("task/{}", rec.slug));
    git(repo_dir, &["worktree", "add", &path.to_string_lossy(), "-b", &branch])?;
    conn.execute(
        "INSERT INTO worktrees (id, task_id, repo, path, branch, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![new_id(), rec.task.id, repo_dir.to_string_lossy(), path.to_string_lossy(), branch, now_iso()],
    )
    .map_err(db_err)?;
    Ok(path)
}

/// Saves what one working copy holds that exists nowhere else, then removes it. `Ok(false)` = could not remove yet.
fn done_one(conn: &Connection, rec: &TaskRecord, repo: &Path, path: &Path, branch: &str, salvage_dir: &Path) -> Result<bool, String> {
    let repo_name = repo.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // `<task>-<repo>.patch`, then `-2`, `-3`… so a later salvage never overwrites an earlier one.
    let saved = |ext: &str| {
        let named = |n: u32| salvage_dir.join(if n == 1 { format!("{}-{repo_name}.{ext}", rec.slug) } else { format!("{}-{repo_name}-{n}.{ext}", rec.slug) });
        (1..).map(named).find(|p| !p.exists()).unwrap_or_else(|| named(1))
    };
    let make_dir = || std::fs::create_dir_all(salvage_dir).map_err(|e| format!("Could not create {}: {e}", salvage_dir.display()));

    if path.is_dir() && !git(path, &["status", "--porcelain"])?.is_empty() {
        make_dir()?;
        let patch = saved("patch");
        git(path, &["add", "-A"])?;
        git(path, &["diff", "--cached", "--binary", "HEAD", &format!("--output={}", patch.display())])?;
        store::add_file(conn, &rec.task.id, &patch.to_string_lossy(), &format!("Unsaved changes from {repo_name}"), "Not committed when the working copy was removed. Bring back with: git apply <file>")?;
    }

    // Work committed on no branch at all (a detached HEAD) would be unreachable once the copy is removed: give it a branch.
    if path.is_dir()
        && let Ok(at) = git(path, &["rev-parse", "HEAD"])
        && git(repo, &["for-each-ref", "--count=1", "--contains", &at, "refs/heads", "refs/remotes"]).is_ok_and(|held| held.is_empty())
    {
        git(repo, &["branch", &format!("salvage/{}-{}", rec.slug, &at[..at.len().min(7)]), &at])?;
    }

    // Commits that are on no remote and on no other local branch would be easy to lose.
    let head = format!("refs/heads/{branch}");
    let others = git(repo, &["for-each-ref", "--format=%(refname)", "refs/heads"])?;
    let mut range = vec![head.as_str(), "--not", "--remotes"];
    range.extend(others.lines().filter(|r| *r != head));
    let fate = branch_fate(&git(repo, &[&["rev-list", "--count"], range.as_slice()].concat()).map(|n| n != "0"));
    if fate == Fate::KeepAndBundle {
        make_dir()?;
        let bundle = saved("bundle");
        let bundle_text = bundle.to_string_lossy().to_string();
        git(repo, &[&["bundle", "create", bundle_text.as_str()], range.as_slice()].concat())?;
        store::add_file(conn, &rec.task.id, &bundle_text, &format!("Commits from {repo_name} ({branch})"), "Commits that were on no remote. Bring back with: git fetch <file> <branch>")?;
    }

    for attempt in 1..=REMOVE_TRIES {
        if !path.exists() || git(repo, &["worktree", "remove", "--force", &path.to_string_lossy()]).is_ok() {
            break;
        }
        if attempt == REMOVE_TRIES {
            return Ok(false); // usually a program that still has the folder open
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let _ = git(repo, &["worktree", "prune"]);
    if fate == Fate::Delete {
        let _ = git(repo, &["branch", "-D", branch]);
    }
    Ok(true)
}

/// Removes every working copy of the task, saving first. Returns warnings.
pub fn done_all(conn: &Connection, rec: &TaskRecord, salvage_dir: &Path) -> Result<Vec<String>, String> {
    let rows: Vec<(String, String, String, String)> = conn
        .prepare("SELECT id, repo, path, branch FROM worktrees WHERE task_id = ?1 AND removed_at IS NULL ORDER BY created_at")
        .and_then(|mut s| s.query_map([&rec.task.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect())
        .map_err(db_err)?;
    let mut warnings = Vec::new();
    for (id, repo, path, branch) in rows {
        match done_one(conn, rec, Path::new(&repo), Path::new(&path), &branch, salvage_dir) {
            Ok(true) => {
                conn.execute("UPDATE worktrees SET removed_at = ?1 WHERE id = ?2", params![now_iso(), id]).map_err(db_err)?;
            }
            Ok(false) => warnings.push(format!("Could not remove {path} yet (something still has it open). Run later: unpack tree done --task {}", rec.slug)),
            Err(e) => warnings.push(format!("{path} was left in place: {e}")),
        }
    }
    Ok(warnings)
}

#[cfg(test)]
#[path = "trees_tests.rs"]
mod tests;
