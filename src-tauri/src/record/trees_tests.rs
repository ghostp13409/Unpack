use super::*;
use crate::db::open_memory;
use crate::record::store::{create_task, list_files, TaskRecord};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Fixture {
    root: PathBuf,
    repo: PathBuf,
    trees: PathBuf,
    salvage: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sh(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!("unpack-trees-{}", crate::models::new_id()));
    let repo = root.join("atlas");
    std::fs::create_dir_all(&repo).unwrap();
    sh(&repo, &["init", "-q", "-b", "main"]);
    sh(&repo, &["config", "user.email", "sam@example.org"]);
    sh(&repo, &["config", "user.name", "Sam"]);
    sh(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("readme.md"), "hello\n").unwrap();
    sh(&repo, &["add", "-A"]);
    sh(&repo, &["commit", "-q", "-m", "first"]);
    Fixture { trees: root.join("_trees"), salvage: root.join("salvage"), repo, root }
}

fn open_rows(conn: &rusqlite::Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM worktrees WHERE removed_at IS NULL", [], |r| r.get(0)).unwrap()
}

fn task(conn: &rusqlite::Connection) -> TaskRecord {
    create_task(conn, "Atlas", "Fix the importer").unwrap()
}

#[test]
fn add_creates_worktree_and_row() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    let path = add(&conn, &rec, &f.repo, None, &f.trees).unwrap();
    assert_eq!(path, f.trees.join("atlas").join("fix-the-importer"));
    assert!(path.join("readme.md").is_file());
    assert_eq!(sh(&path, &["branch", "--show-current"]).trim(), "task/fix-the-importer");
    let (repo, branch): (String, String) = conn.query_row("SELECT repo, branch FROM worktrees WHERE task_id = ?1", [&rec.task.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((PathBuf::from(repo), branch.as_str()), (f.repo.clone(), "task/fix-the-importer"));
    assert!(add(&conn, &rec, &f.repo, None, &f.trees).is_err(), "the same working copy twice is refused by git");
    assert!(add(&conn, &rec, &f.root.join("nope"), None, &f.trees).is_err());
    assert_eq!(open_rows(&conn), 1);
}

#[test]
fn done_removes_clean_tree() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    let path = add(&conn, &rec, &f.repo, Some("try/one"), &f.trees).unwrap();
    assert_eq!(done_all(&conn, &rec, &f.salvage).unwrap(), Vec::<String>::new());
    assert!(!path.exists());
    assert_eq!(open_rows(&conn), 0);
    assert!(!f.salvage.exists() || std::fs::read_dir(&f.salvage).unwrap().next().is_none(), "nothing to save from a clean copy");
    assert!(!sh(&f.repo, &["branch", "--list"]).contains("try/one"), "a branch with nothing of its own is removed");
    assert!(done_all(&conn, &rec, &f.salvage).unwrap().is_empty(), "nothing left to do");
}

#[test]
fn done_saves_patch_for_dirty_tree() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    let path = add(&conn, &rec, &f.repo, None, &f.trees).unwrap();
    std::fs::write(path.join("readme.md"), "hello\nchanged line\n").unwrap();
    std::fs::write(path.join("brand-new.txt"), "new file\n").unwrap();
    assert!(done_all(&conn, &rec, &f.salvage).unwrap().is_empty());
    assert!(!path.exists());
    let patch = std::fs::read_to_string(f.salvage.join("fix-the-importer-atlas.patch")).unwrap();
    assert!(patch.contains("changed line") && patch.contains("brand-new.txt"), "{patch}");
    let files = list_files(&conn, &rec.task.id).unwrap();
    assert!(files.len() == 1 && files[0].path.ends_with("fix-the-importer-atlas.patch"), "{files:?}");
    assert!(!f.salvage.join("fix-the-importer-atlas.bundle").exists(), "no commits of its own");
}

#[test]
fn done_saves_commits_that_are_nowhere_else() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    let path = add(&conn, &rec, &f.repo, None, &f.trees).unwrap();
    std::fs::write(path.join("work.txt"), "work\n").unwrap();
    sh(&path, &["add", "-A"]);
    sh(&path, &["commit", "-q", "-m", "work"]);
    assert!(done_all(&conn, &rec, &f.salvage).unwrap().is_empty());
    assert!(!path.exists());
    let bundle = f.salvage.join("fix-the-importer-atlas.bundle");
    assert!(bundle.is_file());
    assert!(sh(&f.repo, &["bundle", "list-heads", bundle.to_str().unwrap()]).contains("task/fix-the-importer"));
    assert!(sh(&f.repo, &["branch", "--list"]).contains("task/fix-the-importer"), "the branch stays, it has work on it");
    assert_eq!(list_files(&conn, &rec.task.id).unwrap().len(), 1);
}

#[test]
fn done_keeps_work_made_on_a_detached_head() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    let path = add(&conn, &rec, &f.repo, None, &f.trees).unwrap();
    sh(&path, &["checkout", "-q", "--detach"]);
    std::fs::write(path.join("loose.txt"), "work on no branch\n").unwrap();
    sh(&path, &["add", "-A"]);
    sh(&path, &["commit", "-q", "-m", "loose work"]);
    let loose = sh(&path, &["rev-parse", "HEAD"]).trim().to_string();

    assert!(done_all(&conn, &rec, &f.salvage).unwrap().is_empty());
    assert!(!path.exists());
    let holders = sh(&f.repo, &["branch", "--contains", &loose]);
    assert!(holders.contains("salvage/fix-the-importer"), "the commit must still be on a branch, got: {holders:?}");
}

#[test]
fn a_branch_is_only_deleted_when_git_says_it_holds_nothing() {
    assert_eq!(branch_fate(&Ok(false)), Fate::Delete);
    assert_eq!(branch_fate(&Ok(true)), Fate::KeepAndBundle);
    assert_eq!(branch_fate(&Err("git rev-list: bad object".to_string())), Fate::Keep, "not knowing is not the same as nothing to save");
}

#[test]
fn a_later_salvage_does_not_overwrite_an_earlier_one() {
    let (conn, f) = (open_memory().unwrap(), fixture());
    let rec = task(&conn);
    for text in ["first try\n", "second try\n"] {
        let path = add(&conn, &rec, &f.repo, None, &f.trees).unwrap();
        std::fs::write(path.join("readme.md"), text).unwrap();
        assert!(done_all(&conn, &rec, &f.salvage).unwrap().is_empty());
    }
    let first = std::fs::read_to_string(f.salvage.join("fix-the-importer-atlas.patch")).unwrap();
    let second = std::fs::read_to_string(f.salvage.join("fix-the-importer-atlas-2.patch")).unwrap();
    assert!(first.contains("first try") && second.contains("second try"));
    assert_eq!(list_files(&conn, &rec.task.id).unwrap().len(), 2);
}
