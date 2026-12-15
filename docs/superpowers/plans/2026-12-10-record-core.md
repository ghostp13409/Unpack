# Record Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn Unpack's database into a durable record of every task (asks, decisions, findings, files, questions) and add a console command, `unpack`, that reads and writes it and opens, parks and closes one Claude Code session per task in the Herdr desktop app.

**Architecture:** New tables are added to the existing SQLite file by an idempotent schema v2 migration. A new `record` module holds the storage, search, brief, session and worktree logic. A second, console-subsystem binary (`unpack-cli`, installed as `unpack.exe` in its own `bin` folder) exposes it; the window and the MCP server are untouched. Herdr is reached through a small trait so the session rules are tested against a fake. Task sessions get their hooks through `claude --settings <file>`, so no global Claude settings change.

**Tech Stack:** Rust 2024, rusqlite 0.41 (bundled, FTS5), serde_json, chrono, uuid. No new dependencies. Hand-rolled argument parsing, like `mcp.rs`.

**Spec:** kept outside this repo (the owner's planning workspace, "New workflow" design and builder notes, 2026-12-10; section 13 and 14 of the builder notes win). This plan restates every decision it needs.

## Global Constraints

- No company context in the repo: fixtures use Sam, Alex Morgan, Jordan; spaces Platform, Observability, Pricing; projects Atlas, Beacon. No real paths, people or products in code, tests or docs.
- No new crates. `cargo clippy --all-targets -- -D warnings` stays clean. Existing 108 lib tests keep passing.
- The installed app is v0.4.3 and keeps running against the same database. Its `migrate()` rewrites `schema_version` to 1 on every open. Schema v2 must therefore be safe to run again and again.
- Data folder: `%APPDATA%\Unpack` (or where an older install keeps it), overridden by the environment variable `UNPACK_DATA_DIR` (tests and trials use this; never touch the live database from tests).
- Command output: plain text by default, short; `--json` gives one JSON object. Exit code 0 on success, 1 on error with one line on stderr.
- New non-test code for commands, Herdr wrapper and hooks stays under 1,500 lines. Cut order if over: worktree salvage → refuse-and-report; fold sources and achievements into entry kinds; drop the timed sweep.
- Nothing here posts to any outside service. Git work is local only: `worktree add/remove`, `bundle`, `diff`.
- Herdr commands are spawned with an argument list (`Command::args`), never through a shell string.
- Start one Claude session at a time; never type into a terminal that is starting, working or blocked.

## Review Focus

1. **Old binary resets the schema version.** After v2, set `schema_version` to 1 and open again: no error, no duplicate spaces, data intact. (Task 1)
2. **Two writers at once.** A `wait` poll and a `note` write overlap: neither fails with "database is locked"; every write is one short transaction. (Task 3)
3. **Task reference typed loosely.** `show`, `tell`, `open` accept a full id, a unique id prefix of 6+ characters, or a slug; an ambiguous or unknown reference lists the candidates and exits 1, and never picks one silently. (Task 2)
4. **Herdr missing or its window closed.** `open`, `park`, `close`, `sweep` report "Herdr is not running" in one line and leave the record unchanged, except `close`, which still marks the task done. (Task 5)
5. **Search text with quotes, dashes or FTS operators** (`"`, `-`, `OR`, `*`, `:`): `find` treats them as plain words and never returns an SQL or FTS syntax error. (Task 2)

---

## File Structure

| File | Responsibility |
|---|---|
| `src-tauri/src/db.rs` (modify) | `SCHEMA_VERSION = 2`; call `record::schema::migrate_v2` |
| `src-tauri/src/record/mod.rs` | module list, shared `RecError = String` helpers |
| `src-tauri/src/record/schema.rs` | v2 tables, columns, category → space backfill |
| `src-tauri/src/record/store.rs` | spaces, task record fields, entries, files, sources, watches, achievements, sessions rows |
| `src-tauri/src/record/search.rs` | `find_tasks`, `search` |
| `src-tauri/src/record/brief.rs` | the brief text and the fixed session rules |
| `src-tauri/src/record/herdr.rs` | `Herdr` trait, `RealHerdr`, `FakeHerdr` (test only) |
| `src-tauri/src/record/session.rs` | open, deliver, park, close, sweep, launch argv, task settings file |
| `src-tauri/src/record/trees.rs` | working copies |
| `src-tauri/src/record/hooks.rs` | `hook session-start`, `hook stop`, `recall` |
| `src-tauri/src/cli.rs` | argument parsing, dispatch, output |
| `src-tauri/src/bin/unpack-cli.rs` | console entry point |
| `src-tauri/src/headless.rs` (modify) | `data_dir` honours `UNPACK_DATA_DIR` |
| `support/skills/unpack-front-desk/SKILL.md`, `support/skills/right-size/SKILL.md` | skills, generic wording |
| `support/install-cli.ps1` | build, rename-then-copy install, PATH, skills |

---

### Task 1: Schema v2

**Files:** Modify `src-tauri/src/db.rs`, `src-tauri/src/lib.rs` (add `pub mod record; pub mod cli;`), `src-tauri/src/headless.rs`. Create `src-tauri/src/record/mod.rs`, `src-tauri/src/record/schema.rs`.

**Interfaces — Produces:** `record::schema::migrate_v2(conn: &Connection) -> rusqlite::Result<()>`; `headless::data_dir(identifier)` returns `UNPACK_DATA_DIR` when set.

Tables (all `CREATE TABLE IF NOT EXISTS`; ids are UUID text; times are `now_iso()` text):

- `spaces(id PK, name TEXT NOT NULL UNIQUE COLLATE NOCASE, folder TEXT, account TEXT, herdr_space TEXT, created_at, archived INTEGER DEFAULT 0)`
- `tasks` gains (each only if missing, checked with `PRAGMA table_info`): `space_id TEXT`, `work_state TEXT NOT NULL DEFAULT 'none'`, `stands TEXT NOT NULL DEFAULT ''`, `next_step TEXT NOT NULL DEFAULT ''`, `slug TEXT`
- `sessions(id PK, task_id, claude_session_id, account, terminal, pane, tab, started_at, last_active_at, last_stop_at, last_write_at, transcript_offset INTEGER DEFAULT 0, waiter_seen_at, park_requested_at, ended_at, end_reason)`
- `entries(id PK, task_id, session_id, kind, body, why, replaces, source_id, answer_to, state, delivered_at, created_at)` + index on `(task_id, created_at)`
- `sources(id PK, kind, sender, received_at, body, file_path, created_at)`
- `files(id PK, task_id, path, title, summary, added_at, UNIQUE(task_id, path))`
- `watches(id PK, task_id, what, kind, ref, since, last_checked, state DEFAULT 'open')`
- `achievements(id PK, task_id, title, background, value, happened_on, status DEFAULT 'suggested')`
- `worktrees(id PK, task_id, repo, path, branch, created_at, removed_at)`
- `record_fts` — `CREATE VIRTUAL TABLE IF NOT EXISTS record_fts USING fts5(kind UNINDEXED, ref_id UNINDEXED, task_id UNINDEXED, text)`

Backfill (idempotent): one space per distinct non-empty `category`; `tasks.space_id` set where it is NULL and the category matches; `slug` set for top-level tasks where NULL (see Task 2 `make_slug`).

- [ ] Tests in `schema.rs`: `v2_adds_tables_and_columns`; `v2_is_safe_after_version_reset` (run v2, set `schema_version` to '1', call `db::migrate` twice, assert no error, one space per category, entries kept); `backfill_makes_one_space_per_category` (tasks in Atlas ×2, Beacon ×1, none ×1 → 2 spaces, 3 tasks with `space_id`); `fts5_is_available`; `data_dir_honours_override`.
- [ ] Run `cargo test --lib record::schema` → fail. Implement. Run → pass. Run the whole suite and clippy.
- [ ] Commit `feat: schema v2 for the record`.

### Task 2: Store and search

**Files:** Create `src-tauri/src/record/store.rs`, `src-tauri/src/record/search.rs`.

**Interfaces — Produces** (errors are `String`, ready to print):

```rust
pub enum WorkState { None, Running, Parked, NeedsYou }            // as_str: none|running|parked|needs_you
pub enum EntryKind { Ask, Decision, Finding, Progress, Checkpoint, Question, Answer, Result }
pub enum Side { Task, Desk }                                       // Task receives ask+answer; Desk receives question+result
pub struct Space { pub id, pub name, pub folder: Option<String>, pub account: Option<String>, pub herdr_space: Option<String> }
pub struct TaskRecord { pub task: Task, pub space: Option<Space>, pub work_state: WorkState, pub stands: String, pub next_step: String, pub slug: String }
pub struct Entry { pub id, pub task_id, pub session_id: Option<String>, pub kind: EntryKind, pub body, pub why: Option<String>, pub replaces: Option<String>, pub source_id: Option<String>, pub answer_to: Option<String>, pub state: Option<String>, pub created_at }
pub struct NewEntry<'a> { pub task_id: &'a str, pub kind: EntryKind, pub body: &'a str, pub why: Option<&'a str>, pub replaces: Option<&'a str>, pub source_id: Option<&'a str>, pub answer_to: Option<&'a str>, pub session_id: Option<&'a str> }
pub struct SessionRow { /* columns of `sessions` */ }

pub fn make_slug(title: &str) -> String                           // lowercase, a-z0-9 and '-', max 4 words
pub fn ensure_space(conn, name: &str) -> Result<Space, String>
pub fn list_spaces(conn) -> Result<Vec<Space>, String>
pub fn set_space(conn, id: &str, folder: Option<&str>, account: Option<&str>, herdr_space: Option<&str>) -> Result<(), String>
pub fn create_task(conn, space: &str, title: &str) -> Result<TaskRecord, String>   // top-level; category = space name; slug unique (suffix -2, -3)
pub fn resolve_task(conn, reference: &str) -> Result<TaskRecord, String>          // id | unique 6+ char id prefix | slug
pub fn list_records(conn, include_done: bool) -> Result<Vec<TaskRecord>, String>  // top-level tasks only
pub fn set_stands(conn, task_id, stands: &str, next: Option<&str>) -> Result<(), String>
pub fn set_work_state(conn, task_id, state: WorkState) -> Result<(), String>
pub fn add_entry(conn, new: &NewEntry) -> Result<Entry, String>
pub fn list_entries(conn, task_id: &str, limit: Option<usize>) -> Result<Vec<Entry>, String>   // newest first
pub fn open_questions(conn, task_id: Option<&str>) -> Result<Vec<Entry>, String>
pub fn take_undelivered(conn, side: Side, task_ids: &[String]) -> Result<Vec<Entry>, String>   // empty slice = all tasks; marks delivered_at
pub fn add_file(conn, task_id, path, title, summary) -> Result<(), String>        // upsert on (task_id, path)
pub fn list_files(conn, task_id) -> Result<Vec<FileRow>, String>
pub fn add_source(conn, kind, sender: Option<&str>, body: &str, file_path: Option<&str>) -> Result<String, String>
pub fn add_watch(conn, task_id, what, kind, reference: Option<&str>) -> Result<String, String>
pub fn close_watch(conn, id_prefix: &str, state: &str) -> Result<(), String>      // arrived | dropped
pub fn list_watches(conn, task_id: Option<&str>) -> Result<Vec<WatchRow>, String> // open only
pub fn suggest_achievement(conn, task_id, title, background, value) -> Result<String, String>
pub fn live_session(conn, task_id) -> Result<Option<SessionRow>, String>          // ended_at IS NULL
pub fn insert_session / update_session_field / end_session(conn, id, reason)
// search.rs
pub struct Hit { pub kind: String, pub task_id: Option<String>, pub task_title: String, pub space: String, pub snippet: String, pub when: String }
pub fn find_tasks(conn, query: &str, limit: usize) -> Result<Vec<TaskRecord>, String>   // open tasks first, then done in the last 30 days
pub fn search(conn, query: &str, limit: usize) -> Result<Vec<Hit>, String>
```

Rules the tests pin:
- `add_entry` with `Question` sets `state = 'open'` and the task's `work_state = needs_you`. With `Answer` and `answer_to`, the question becomes `answered`; when no open question is left, `work_state` returns to `running` if a live session exists, else `parked`.
- `add_entry`, `add_file`, `add_source`, `set_stands` and `create_task` write the FTS row in the same transaction; `add_entry` also sets the live session's `last_write_at`.
- Queries are turned into FTS by splitting on anything that is not a letter or digit, quoting each word, joining with `OR`. A query with no words returns nothing.
- `find_tasks` scores: words in the title count 3, in `stands` 2, in an entry or file 1.

- [ ] Tests: `make_slug_basic`; `create_task_makes_space_and_unique_slug`; `resolve_task_by_id_prefix_and_slug`; `resolve_task_ambiguous_lists_candidates`; `question_sets_needs_you_and_answer_clears_it`; `take_undelivered_is_once_only_and_sided`; `add_file_upserts`; `find_tasks_ranks_title_over_entry`; `search_survives_operators` (queries `"`, `a - b`, `x OR`, `foo:*`, empty); `watch_open_then_arrived`.
- [ ] Fail, implement, pass, clippy. Commit `feat: record store and search`.

### Task 3: The `unpack` command (record side)

**Files:** Create `src-tauri/src/cli.rs`, `src-tauri/src/bin/unpack-cli.rs`. Modify `src-tauri/Cargo.toml` (`default-run = "unpack"`).

**Interfaces — Produces:**

```rust
pub struct Ctx<'a> { pub conn: &'a Connection, pub herdr: &'a dyn Herdr, pub task_env: Option<String>, pub data_dir: PathBuf, pub json: bool }
pub struct Out { pub code: i32, pub text: String }
pub fn run(ctx: &Ctx, args: &[String]) -> Out           // args without the program name
pub fn main_from_env() -> i32                           // opens the db, builds Ctx, prints, returns the code
```

Commands in this task (the task is `--task <ref>`, else `UNPACK_TASK`):

| Command | Behaviour |
|---|---|
| `new --space S --title T` | creates; prints `<slug>  <id>` |
| `find <words…>` | top 5 from `find_tasks`: `Space › Title  [state]  slug` and the stands line |
| `search <words…>` | top 10 hits across everything |
| `status` | spaces with their open tasks, one line each |
| `show <ref> [--full]` | header, stands, next, open questions, watches, files, last 10 entries (`--full`: all, with why/replaces) |
| `note <kind> <text> [--why W] [--replaces R] [--task ref]` | kinds: decision, finding, progress, checkpoint |
| `stand <text> [--next N]` | |
| `ask <text>` / `report <text>` | question / result entry |
| `answer <question-id-prefix> <text>` | |
| `tell <ref> <text> [--source ID]` | ask entry; delivery is added in Task 5 |
| `inbox` | open questions and results not yet delivered to a desk, without marking them |
| `wait [--desk] [<ref>…] [--timeout SECS]` | polls every 2 s; prints what arrived and exits 0; on timeout prints nothing and exits 0. Without `--desk` it waits for the task side and refreshes `sessions.waiter_seen_at` on every poll. |
| `file add <path> --title T [--summary S]` · `source add --kind K [--sender S] (--file P \| --text T)` · `watch add <what> [--kind K] [--ref R]` · `watch done <id-prefix>` · `watch list` · `achieve <title> --background B --value V` | |
| `config get <key>` / `config set <key> <value>` | keys under `record.`: `default_folder`, `idle_minutes` (240), `account_default` (a), `account_override`, `account_cmd.<name>` |

- [ ] Tests call `run` with an in-memory db and `FakeHerdr`: `new_then_find_round_trip`; `note_without_task_is_an_error`; `ask_then_answer_round_trip` (inbox shows it, answer clears it, the task side's `wait --timeout 0` prints the answer once); `wait_desk_filters_by_task`; `unknown_command_lists_commands`; `json_flag_gives_one_object`; `concurrent_wait_and_note` (two connections to one temp file db, 50 notes while a poll loop runs, no error).
- [ ] Fail, implement, pass. `cargo build --bin unpack-cli` succeeds. Commit `feat: unpack command for the record`.

### Task 4: Brief, hooks, recall

**Files:** Create `src-tauri/src/record/brief.rs`, `src-tauri/src/record/hooks.rs`. Modify `cli.rs`.

**Interfaces — Produces:**

```rust
pub const SESSION_RULES: &str;                                   // the fixed rules below
pub fn build_brief(conn, task: &TaskRecord) -> Result<String, String>
pub fn session_start(conn, task_env: Option<&str>, stdin_json: &str) -> Result<String, String>   // "" when no task
pub fn stop(conn, task_env: Option<&str>, stdin_json: &str) -> Result<Option<String>, String>    // Some(json) = block
pub fn recall(conn, task: &TaskRecord, words: &[String], projects_dirs: &[PathBuf], limit: usize) -> Result<Vec<String>, String>
```

Brief order: title and space; the asks (all, oldest first, with sender); where it stands; next; decisions (all, with why and replaces); open questions; waiting on; findings (latest 15); files (path + summary); latest 8 other entries; "Where to dig" (the `show --full`, `search`, `recall` commands and the ids of earlier sessions); then `SESSION_RULES`.

`SESSION_RULES` (fixed copy):

```text
You are working one task for the owner. The record is the memory, not this conversation.
- After each real step: `unpack stand "<where it stands>" --next "<next step>"` and `unpack note finding|decision|progress "<text>" [--why "<reason>"] [--replaces "<what it was before>"]`.
- Register every file you produce: `unpack file add <path> --title "<title>" --summary "<one line>"`.
- Need the owner? `unpack ask "<question with the options>"`. Do not use the built-in question prompt.
- Blocked on something outside? `unpack watch add "<what you are waiting on>"`.
- Keep `unpack wait` running in the background at all times. When it prints something, act on it and start it again.
- Finished? `unpack report "<result in plain words>"`, then `unpack achieve` if it is worth remembering, then stop.
- Task facts go to the record, not to memory files. Need more than the brief? `unpack show <task> --full`, `unpack search <words>`, `unpack recall <words>`.
```

`session_start`: reads `session_id` from the hook JSON, stores it on the live session row, sets `last_active_at`, returns the brief.
`stop`: returns `None` when `stop_hook_active` is true or there is no task. Otherwise sets `last_active_at`; reads the transcript at `transcript_path` from `transcript_offset`; if that part contains 5 or more `"type":"tool_use"` and `last_write_at` is older than `last_stop_at` (or empty), returns `{"decision":"block","reason":"Save a checkpoint first: `unpack stand` and `unpack note` (2-5 lines). Make sure `unpack wait` is running in the background."}`. Always stores the new offset and `last_stop_at`.
`recall`: for each of the task's sessions, finds `<dir>/**/<claude_session_id>.jsonl`, returns up to `limit` text snippets (300 characters around the match) from user and assistant text that contain every word, newest first.

- [ ] Tests: `brief_has_sections_in_order`; `brief_includes_why_and_replaces`; `session_start_without_task_is_empty`; `session_start_records_session_id`; `stop_blocks_once_after_tool_use_without_notes`; `stop_passes_when_note_written`; `stop_passes_when_hook_active`; `recall_finds_text_in_transcript` (temp dir with a small jsonl).
- [ ] Commands `brief [<ref>]`, `hook session-start`, `hook stop` (stdin), `recall <words…>`. Fail, implement, pass. Commit `feat: brief, session hooks and recall`.

### Task 5: Herdr and the session life cycle

**Files:** Create `src-tauri/src/record/herdr.rs`, `src-tauri/src/record/session.rs`. Modify `cli.rs`.

**Interfaces — Produces:**

```rust
pub struct HTerm { pub terminal: String, pub pane: String, pub status: Option<String>, pub app: Option<String> }
pub struct HTab { pub id: String, pub name: String, pub terminals: Vec<HTerm> }
pub struct HSpace { pub id: String, pub name: String, pub tabs: Vec<HTab> }
pub struct Started { pub pane: String, pub terminal: String }
pub trait Herdr {
    fn list(&self) -> Result<Vec<HSpace>, String>;                                   // `herdr-app ls`
    fn new_space(&self, name: &str, folder: &str, tab: &str, argv: &[String]) -> Result<Started, String>;
    fn new_tab(&self, space_id: &str, name: &str, folder: &str, argv: &[String]) -> Result<Started, String>;
    fn close_tab(&self, tab_id: &str) -> Result<(), String>;                         // `do tab.close --id X --confirmed true`
    fn close_space(&self, space_id: &str) -> Result<(), String>;
    fn focus(&self, terminal: &str) -> Result<(), String>;                           // `do agent.focus --terminal T`
    fn send(&self, terminal: &str, text: &str) -> Result<(), String>;                // `hc send T text`
}
pub struct RealHerdr;                                                                // finds herdr-app.exe and hc.exe under %LOCALAPPDATA%\Programs, else PATH
pub enum Opened { Focused, Started { fresh: bool } }
pub fn launch_argv(rec: &TaskRecord, account_cmd: &str, claude_session_id: &str, resume: bool, settings_file: &Path) -> Vec<String>
pub fn open(conn, herdr: &dyn Herdr, rec: &TaskRecord, account: Option<&str>, data_dir: &Path, now: DateTime<Utc>) -> Result<Opened, String>
pub fn deliver(conn, herdr, rec, data_dir, now) -> Result<&'static str, String>      // "waiting session will pick it up" | "nudged" | "opened"
pub fn park(conn, herdr, rec, now) -> Result<(), String>
pub fn close(conn, herdr, rec, dropped: bool) -> Result<Vec<String>, String>         // returns warnings
pub fn sweep(conn, herdr, now) -> Result<Vec<String>, String>                        // lines describing what it did
```

Rules the tests pin:
- `launch_argv` = `["powershell","-NoLogo","-NoExit","-Command", S]` where `S` sets `$env:UNPACK_TASK`, `$env:CLAUDE_CODE_SUBAGENT_MODEL='sonnet'`, then runs `<account_cmd> --settings '<file>' -n '<Space> · <Title>' (--session-id <uuid> | --resume <id>) '<first prompt>'`. Single quotes inside values are doubled. First prompt: `Read your brief above and carry on from "Next".`
- The task settings file (`<data_dir>/task-settings.json`, rewritten on every open) holds the two hooks, pointing at `std::env::current_exe()`, and `permissions.allow: ["Bash(unpack:*)"]`.
- `open`: live session whose terminal is still listed with `app == "claude-code"` → `focus`, `Focused`. Otherwise end the stale row, then start. Resume the previous Claude session only if its `last_active_at` is under 60 minutes old; else fresh. Space: reuse the Herdr space with the same name, else `new_space`; then the tab is named from the slug with dashes as spaces. Store `herdr_space`, terminal, pane, tab. Set `work_state = running` unless a question is open. Folder: space folder, else `record.default_folder`, else the current folder.
- Account: argument, else `record.account_override`, else the space's account, else `record.account_default`. Command name from `record.account_cmd.<name>`, default `claude`.
- `deliver`: live session with `waiter_seen_at` under 10 s old → nothing. Live, terminal status `idle`, no fresh waiter → `send` one line: `New item in your record. Run: unpack wait --timeout 1`. Live but `working`/`blocked` → nothing (the stop hook will insist on the waiter). No live session → `open`.
- `park`: only when the terminal status is `idle` or the terminal is gone; working → error "still working". Closes the tab, ends the row with reason `parked`, `work_state = parked` unless needs_you.
- `sweep` (at most once per 10 minutes unless `--force`; time kept in `settings` key `record.last_sweep_at`): a live row whose terminal is gone, or no longer runs claude-code → end it (`gone`), close its tab if it still exists, `work_state = parked`. A live idle row with `last_active_at` older than `idle_minutes` → first pass sets `park_requested_at` and sends `Save your checkpoint now, then stop.`; a later pass at least 60 s after closes the tab and ends the row (`idle`). It never touches tabs that have no session row.
- `close`: needs a `result` entry unless `dropped`; sets status done/dropped and `work_state = none`; closes the tab; closes the Herdr space when no other open task of that space has a live session and the space has no tabs left that it did not create (i.e. only when the space's tab list is empty after closing).
- When `list()` fails: `open`, `park`, `sweep` return `Herdr is not running`; `close` still marks the task and returns that line as a warning.

- [ ] Tests with `FakeHerdr`: `launch_argv_quotes_and_resume`; `open_creates_space_then_reuses_it`; `open_focuses_live_session`; `open_resumes_within_the_hour_else_fresh`; `deliver_three_cases`; `park_refuses_working`; `sweep_marks_gone_and_two_phase_idle`; `sweep_ignores_foreign_tabs`; `close_needs_result_unless_dropped`; `herdr_down_messages`. `RealHerdr::list` parses a captured `ls` sample (fixture with made-up names).
- [ ] Commands `open <ref> [--account A]`, `park <ref>`, `close <ref> [--dropped]`, `sweep [--force]`; `tell` and `answer` call `deliver`. Fail, implement, pass. Commit `feat: sessions in Herdr`.

### Task 6: Working copies

**Files:** Create `src-tauri/src/record/trees.rs`. Modify `cli.rs`, `session.rs` (`close` calls `trees::done_all`).

**Interfaces — Produces:**

```rust
pub fn add(conn, rec: &TaskRecord, repo_dir: &Path, branch: Option<&str>, trees_root: &Path) -> Result<PathBuf, String>
pub fn done_all(conn, rec: &TaskRecord, salvage_dir: &Path) -> Result<Vec<String>, String>   // warnings
```

`add`: `git -C <repo> worktree add <trees_root>/<repo name>/<slug> -b <branch or task/<slug>>`; records the row. `trees_root` from `record.trees_root`, default the repo's parent folder plus `_trees`.
`done_all`: for each open row: if `git status --porcelain` is non-empty, write `git diff HEAD` to `<salvage_dir>/<slug>-<repo>.patch`; if commits exist that are on no remote branch, `git bundle create <salvage_dir>/<slug>-<repo>.bundle <branch> --not --remotes`; index both as files of the task; then `git worktree remove --force` and `git worktree prune`. `salvage_dir` = `<data_dir>/salvage`.

- [ ] Tests with a temp repo made by `git init`: `add_creates_worktree_and_row`; `done_removes_clean_tree`; `done_saves_patch_for_dirty_tree`.
- [ ] Commands `tree add <repo-path> [--branch B]`, `tree done`. Commit `feat: working copies per task`.

### Task 7: Skills and install script

**Files:** Create `support/skills/unpack-front-desk/SKILL.md`, `support/skills/right-size/SKILL.md`, `support/install-cli.ps1`. Modify `README.md` (a "Record and sessions" section), `docs/superpowers/HANDOFF.md`.

- Front desk skill: routing rules (search first; ongoing → `tell`; new → `new` then `open`; unsure → one short question; quick lookup → answer from `show`), "you do not do the work", "create a task only from what the owner hands over or confirms", start with `unpack inbox`, after each hand-off keep `unpack wait --desk <ref>` in the background, language rules (short, plain, few acronyms, give background when needed), "check for updates" procedure (connectors + `unpack watch list`, answer in four groups: passed on / needs your yes / looks like a new task / still quiet).
- Right-size skill: the three-row table (lookups → haiku; routine well-described work → sonnet; hard design, debugging, security review → the session's own model).
- `install-cli.ps1`: `cargo build --release --bin unpack-cli`; target `%LOCALAPPDATA%\Unpack\bin\unpack.exe`; if it exists, rename it to `unpack.old-<timestamp>.exe` (a running exe can be renamed, not overwritten), copy the new one, delete old copies that are not locked; add the folder to the user PATH if missing; copy the two skills to `~/.claude/skills`; back up `tasks.db` to `tasks.backup-<timestamp>.db` before the first run. No Defender exclusions, no registry Run keys.

- [ ] Commit `feat: front desk and right-size skills, CLI installer`.

### Task 8: Verify

- [ ] `cargo test --lib`, `cargo clippy --all-targets -- -D warnings`, `npm test`, `npm run build`.
- [ ] Trial on a copy: copy the live `tasks.db` to a temp folder, set `UNPACK_DATA_DIR`, run `status`, `new`, `note`, `find`, `brief`; confirm the copy opens in the installed v0.4.3 app's headless `--list-tasks` afterwards.
- [ ] Live Herdr trial with a clearly named test space: `open` a test task, see the tab, confirm the brief arrives, `ask` from the session and `answer` it, `park`, `open` again (fresh), `close`. Remove the test space and task.
- [ ] One fresh whole-branch review; fix Critical and Important findings.
