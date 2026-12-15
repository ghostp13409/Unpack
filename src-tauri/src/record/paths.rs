//! File paths a session writes: made full before they are stored, so the owner's app can open them.

use std::path::{Component, Path, PathBuf};

/// True for a path on another machine (`\\host\share` or `//host/share`); such a path is never looked at.
fn is_network(path: &str) -> bool {
    path.starts_with("\\\\") || path.starts_with("//")
}

/// Already a full path, or something that is not ours to change (`/x`, `\x`, `~/x`).
fn rooted(path: &str) -> bool {
    Path::new(path).is_absolute() || path.starts_with(['/', '\\', '~'])
}

/// `cwd` joined with a relative path, `.` and `..` worked out, in the separator of the machine.
pub fn join_clean(cwd: &Path, relative: &str) -> PathBuf {
    let mut out = cwd.to_path_buf();
    for part in relative.split(['/', '\\']).filter(|p| !p.is_empty()) {
        match part {
            "." => {}
            ".." => {
                if !matches!(out.components().next_back(), Some(Component::Prefix(_) | Component::RootDir) | None) {
                    out.pop();
                }
            }
            part => out.push(part),
        }
    }
    out
}

/// The full path of a file a session names. A relative path is looked for in `cwd`; a path that is not there is an error
/// that names the folder it was looked for in. Paths on another machine are taken as they are.
pub fn full_path(cwd: &Path, given: &str) -> Result<PathBuf, String> {
    let given = given.trim();
    if given.is_empty() {
        return Err("Give the file path.".to_string());
    }
    if is_network(given) {
        return Ok(PathBuf::from(given));
    }
    let (full, folder) = if rooted(given) {
        let p = PathBuf::from(given);
        let folder = p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone());
        (p, folder)
    } else {
        (join_clean(cwd, given), cwd.to_path_buf())
    };
    if full.exists() {
        Ok(full)
    } else {
        Err(format!("Could not find {given:?} in {}. Give the full path of the file.", folder.display()))
    }
}

const WILDCARDS: [char; 5] = ['*', '?', '[', ']', '{'];
const WRAPPERS: [char; 6] = ['`', '"', '\'', '(', '<', '\u{201C}'];
const TRAILERS: [char; 13] = ['`', '"', '\'', ')', '>', '.', ',', ';', ':', '!', '?', '\u{201D}', ']'];

/// True when a bare word looks like a file: it has a folder part, or ends in a short file ending such as `.md`.
fn looks_like_a_path(core: &str) -> bool {
    if core.contains(['/', '\\']) {
        return true;
    }
    match core.rsplit_once('.') {
        Some((stem, ext)) => !stem.is_empty() && (1..=6).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) && ext.chars().any(|c| c.is_ascii_alphabetic()),
        None => false,
    }
}

/// One word, made full when it is a relative path to something that exists under `cwd`. Anything else comes back as it was.
fn absolutize_word(word: &str, cwd: &Path) -> String {
    let start = word.len() - word.trim_start_matches(WRAPPERS).len();
    let end = word.trim_end_matches(TRAILERS).len().max(start);
    let core = &word[start..end];
    let leave = core.is_empty()
        || core.contains("://")
        || core.starts_with("www.")
        || core.starts_with('-')
        || core.contains(WILDCARDS)
        || rooted(core)
        || is_network(core)
        || !looks_like_a_path(core);
    if leave {
        return word.to_string();
    }
    let full = join_clean(cwd, core);
    if !full.exists() {
        return word.to_string();
    }
    format!("{}{}{}", &word[..start], full.display(), &word[end..])
}

/// Makes every relative file path in `text` that exists under `cwd` full. Leaves everything else exactly as it was,
/// spaces and line breaks included. Links, full paths and words with wildcards are never touched.
pub fn absolutize(text: &str, cwd: &Path) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for c in text.chars() {
        if c.is_whitespace() {
            if !word.is_empty() {
                out.push_str(&absolutize_word(&word, cwd));
                word.clear();
            }
            out.push(c);
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        out.push_str(&absolutize_word(&word, cwd));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("unpack-paths-{}", crate::models::new_id()));
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("docs").join("plan.md"), "# plan").unwrap();
        std::fs::write(dir.join("notes.md"), "notes").unwrap();
        std::fs::write(dir.join("README"), "read me").unwrap();
        dir
    }

    #[test]
    fn relative_paths_that_exist_are_made_full() {
        let dir = folder();
        let plan = dir.join("docs").join("plan.md").display().to_string();
        let notes = dir.join("notes.md").display().to_string();
        assert_eq!(absolutize("See docs/plan.md for the plan.", &dir), format!("See {plan} for the plan."));
        assert_eq!(absolutize("Wrote `notes.md`, then \"./docs/plan.md\".", &dir), format!("Wrote `{notes}`, then \"{plan}\"."));
        assert_eq!(absolutize("Files:\n  docs\\plan.md\n  notes.md", &dir), format!("Files:\n  {plan}\n  {notes}"));
        assert_eq!(absolutize("(docs/plan.md)", &dir), format!("({plan})"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn everything_else_is_left_alone() {
        let dir = folder();
        for text in [
            "Nothing to change here.",
            "https://example.org/docs/plan.md and www.example.org/notes.md",
            "docs/*.md and note?.md and docs/{a,b}.md",
            "missing/file.md and other.md",
            "README has no ending, so it stays.",
            "Version 1.2 and e.g. this.",
            "--file notes.md.bak",
            "",
            "  two  spaces\tand a tab  ",
        ] {
            assert_eq!(absolutize(text, &dir), text, "{text:?}");
        }
        let full = dir.join("notes.md").display().to_string();
        assert_eq!(absolutize(&full, &dir), full, "already full");
        assert_eq!(absolutize("~/notes.md /notes.md \\\\host\\share\\notes.md", &dir), "~/notes.md /notes.md \\\\host\\share\\notes.md");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_named_file_must_be_there() {
        let dir = folder();
        assert_eq!(full_path(&dir, "docs/plan.md").unwrap(), dir.join("docs").join("plan.md"));
        assert_eq!(full_path(&dir, "./docs/../notes.md").unwrap(), dir.join("notes.md"));
        let err = full_path(&dir, "docs/gone.md").unwrap_err();
        assert!(err.contains("docs/gone.md") && err.contains(&dir.display().to_string()), "{err}");
        let full = dir.join("notes.md");
        assert_eq!(full_path(&dir, &full.display().to_string()).unwrap(), full);
        let err = full_path(&dir, &dir.join("gone.md").display().to_string()).unwrap_err();
        assert!(err.contains(&dir.display().to_string()), "the folder it was looked for in: {err}");
        assert_eq!(full_path(&dir, "\\\\host\\share\\a.md").unwrap(), PathBuf::from("\\\\host\\share\\a.md"), "never reaches out to another machine");
        assert!(full_path(&dir, "  ").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
