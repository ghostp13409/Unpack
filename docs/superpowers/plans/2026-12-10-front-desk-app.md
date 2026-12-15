# Front desk in the app (step 2): build contract

**Goal:** Unpack's window becomes the front desk: a Home dashboard, a chat screen per front desk (like a desktop chat app), a task page, and a file panel.

**Shape:** the Rust side owns one long-lived `claude -p` streaming process per front desk and forwards its events to React. The record (step 1) stays the single source of truth; the app reads it with new commands and never invents state. Two builders work in parallel against this contract: one in `src-tauri/`, one in `src/`. Neither commits; the lead integrates.

## Global rules

- **No company context in the repo.** Mock data, fixtures, tests and docs use only made-up names: people Sam, Alex Morgan, Jordan; Example Org; spaces Platform, Observability, Pricing, Cloud, Admin; projects Atlas, Beacon; folders `C:/projects/...`; accounts `one`, `two`.
- Plain short words in every label and message. No jargon ("orchestrator" is "front desk"; "session" is fine).
- Tests never touch the real database: Rust tests use `open_memory()` or a temp dir; nothing reads `%APPDATA%`.
- No new background service, no registry writes, nothing that starts with Windows.
- The Claude login is the owner's own. Build nothing that shares or exports it.
- Keep it small. No abstraction that has one user.
- TDD for logic (Rust: `cargo test --lib`; TS: `npm test`). Views need no unit tests; pure logic does.
- Existing checks stay green: `cargo test --lib`, `cargo clippy --all-targets -- -D warnings`, `npm test`, `npm run build`.

## Data added (in `record/schema.rs::migrate_v2_steps`, all `IF NOT EXISTS` / column-if-missing)

```
desks(id TEXT PRIMARY KEY, name TEXT NOT NULL, account TEXT NOT NULL DEFAULT '', claude_session_id TEXT NOT NULL,
      started INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, last_used_at TEXT NOT NULL, closed_at TEXT)
desk_events(id INTEGER PRIMARY KEY AUTOINCREMENT, desk_id TEXT NOT NULL, kind TEXT NOT NULL, body TEXT NOT NULL, created_at TEXT NOT NULL)
desk_permissions(id TEXT PRIMARY KEY, desk_id TEXT, tool TEXT NOT NULL, input TEXT NOT NULL,
      state TEXT NOT NULL DEFAULT 'pending', created_at TEXT NOT NULL, answered_at TEXT)   -- pending|allowed|denied
tasks.desk_id TEXT        -- the in-app front desk that last handed this task something
```

The console command stamps `tasks.desk_id` from env `UNPACK_DESK` in `new`, `tell`, `answer` (when the variable is set).

## Commands (Tauri `invoke`, arguments camelCase as in the existing commands)

| Command | Arguments | Returns |
|---|---|---|
| `record_home` | – | `Home` |
| `record_task` | `id` | `TaskPage` |
| `record_answer` | `questionId`, `text` | – (same effect as `unpack answer`, then hands over to the session) |
| `record_seen` | `entryId` | – (marks a result as delivered to the owner) |
| `record_session` | `taskId`, `action`: `open`\|`park`\|`done`\|`drop` | `string` (the line `unpack open/park/close` would print) |
| `read_file` | `path` | `FileView` |
| `desk_list` | – | `Desk[]` (open ones, newest use first) |
| `desk_create` | `name?`, `account?` | `Desk` (name defaults to "Front desk N") |
| `desk_rename` | `id`, `name` | – |
| `desk_close` | `id` | – (stops its process, sets `closed_at`) |
| `desk_history` | `id` | `DeskEvent[]` (stored events, oldest first) |
| `desk_send` | `id`, `text` | – (starts the process if needed; returns once the turn is written) |
| `desk_stop` | `id` | – (interrupts the running turn) |
| `desk_permission` | `id` (permission id), `decision`: `allow`\|`always`\|`deny` | – |

Errors are plain strings (as today).

### Types (Rust `serde` snake_case fields; mirrored in `src/lib/types.ts`)

```ts
type WorkState = "none" | "running" | "parked" | "needs_you";   // "done" is the task's status, not a work state
interface Home { needs_you: NeedsYou[]; spaces: HomeSpace[]; herdr_up: boolean }
interface NeedsYou { kind: "question" | "result"; entry_id: string; task_id: string; slug: string; space: string; title: string; body: string; created_at: string }
interface HomeSpace { id: string; name: string; tasks: HomeTask[] }
interface HomeTask { id: string; slug: string; title: string; status: Status; work_state: WorkState; stands: string | null; next_step: string | null;
  updated_at: string; session: "working" | "idle" | "blocked" | "starting" | null; waiting_on: string[]; open_questions: number }
interface TaskPage { task: Task; slug: string; space: string | null; work_state: WorkState; stands: string | null; next_step: string | null;
  question: RecordEntry | null; entries: RecordEntry[]; files: RecordFile[]; watches: Watch[]; sessions: SessionInfo[]; subtasks: Task[] }
interface RecordEntry { id: string; kind: string; body: string; why: string | null; replaces: string | null; replaced_body: string | null;
  source: RecordSource | null; answer_to: string | null; answered: boolean; from_session: boolean; created_at: string }
interface RecordSource { id: string; kind: string; sender: string | null; received_at: string | null; body: string; file_path: string | null }
interface RecordFile { id: string; path: string; title: string; summary: string; created_at: string; exists: boolean }
interface Watch { id: string; what: string; kind: string; ref: string | null; since: string; last_checked: string | null; state: string }
interface SessionInfo { id: string; account: string; started_at: string; ended_at: string | null; end_reason: string | null; live: boolean }
interface FileView { path: string; name: string; kind: "markdown" | "code" | "html" | "image" | "text" | "other"; language: string | null;
  text: string | null; data_url: string | null; size: number; truncated: boolean }
interface Desk { id: string; name: string; account: string; state: "idle" | "working" | "needs_you" | "stopped"; created_at: string; last_used_at: string; preview: string }
interface DeskEvent { desk_id: string; seq: number; kind: DeskEventKind; body: unknown; created_at: string }
```

Home lists only top-level tasks that have a space. Simple shows tasks that are not done; Detailed also shows parked and tasks done in the last 7 days (the back end returns all of those; the screen filters). `read_file` reads text up to 1 MB (`truncated` beyond), images up to 5 MB as a data URL, anything else is `other` with no content.

### Events to the screen

One Tauri event, `desk-event`, payload `DeskEvent`. `seq` is the `desk_events.id` for stored kinds and `0` for `delta` and `status` (not stored).

| kind | body | stored |
|---|---|---|
| `user` | `{text}` what the owner typed | yes |
| `delta` | `{text}` a chunk of the answer being written | no |
| `assistant` | `{content: Block[]}` a finished message; `Block` is `{type:"text",text}` or `{type:"tool_use",id,name,input}` | yes |
| `tool_result` | `{tool_use_id, text, is_error}` (text cut at 20,000 characters) | yes |
| `result` | `{is_error, text?, duration_ms}` the turn ended | yes |
| `status` | `{state: "starting"\|"working"\|"idle"\|"stopped"\|"error", message?}` | no |
| `update` | `{task_id, slug, space, title, entry_id, entry_kind: "question"\|"report", body}` something arrived in the record for a task this desk handed off | yes |
| `permission` | `{id, tool, input}` the desk wants to use a tool that is not allowed yet | yes |
| `permission_done` | `{id, decision}` | yes |

A second event, `record-changed` (no payload), fires when the database changed since the last look (poll `PRAGMA data_version` every 2 s on the app's own connection). Screens reload Home / the open task page on it.

## Back end (`src-tauri/`)

New module `desk` (`src/desk/mod.rs`, `host.rs`, `store.rs`, tests beside them) and `record_view.rs` for the read commands. Register everything in `lib.rs`.

**The process, one per desk, started on first `desk_send`:**

```
claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages
       (--session-id <claude_session_id> | --resume <claude_session_id>  when desks.started = 1)
       --append-system-prompt <FRONT_DESK_RULES>
       --allowedTools "Bash(unpack:*)" Read Glob Grep Skill <each tool in config record.desk_allow>
       --mcp-config <json: {"mcpServers":{"desk":{"command":"<this exe>","args":["--mcp-desk"]}}}>
       --permission-prompt-tool mcp__desk__approve
       [--model <config record.desk_model>]        only when set
env:   UNPACK_DESK=<desk id>; PATH = <%LOCALAPPDATA%\Unpack\bin>;<PATH>; CLAUDE_CONFIG_DIR=<config record.config_dir.<account>> when set
       UNPACK_DATA_DIR passed through when the app itself has it
cwd:   config record.default_folder, else the user's home
```

Find `claude` on PATH, else `~/.local/bin/claude.exe`. Windows: `CREATE_NO_WINDOW`. Owner turn on stdin, one JSON line: `{"type":"user","message":{"role":"user","content":[{"type":"text","text":"..."}]}}`. Lines on stdout: `system` (init), `stream_event` (use `content_block_delta` text deltas → `delta`), `assistant` (→ `assistant`), `user` (tool results → `tool_result`), `result` (→ `result`, set `desks.started = 1`). Keep parsing tolerant: an unknown line is skipped, never an error. If the process dies mid-turn, emit `status error` with the last stderr lines and let the next send start it again with `--resume`. `desk_stop` sends the interrupt control request if the stream protocol supports it (`{"type":"control_request","request_id":"...","request":{"subtype":"interrupt"}}`); if that proves unreliable, kill the process (the next send resumes). Parsing and mapping are pure functions with tests (feed recorded lines, assert events). Check the real line shapes once against the installed `claude` with a one-word prompt before fixing the tests.

**FRONT_DESK_RULES** (constant, plain words): you are the owner's front desk in Unpack; route, never do a task's work yourself; use the `unpack` commands (`status`, `find`, `new`, `tell`, `answer`, `show`, `inbox`, `watch list`, `source add`); do not run `unpack wait` here, the app shows results and questions to the owner itself and puts anything new at the top of the owner's next message; never create a task from a transcript without the owner's yes; short plain answers; when you mention a file give its full path.

**Updates into a chat, without spending a turn:** every 2 s the app takes undelivered desk-side entries (`store::take_undelivered(Side::Desk, ids)`) for tasks whose `desk_id` is an open desk, stores an `update` event for that desk and emits it. The text of those updates is also put at the top of that desk's next owner turn ("Since your last message: …") so the model knows. Tasks with no `desk_id` are left for terminal front desks and for Home's "Needs you".

**Permissions:** `unpack.exe --mcp-desk` serves one MCP tool, `approve` (`{tool_name, input}`), over stdio (reuse the plumbing in `mcp.rs`). It allows at once when `tool_name` is in config `record.desk_allow` (a JSON list); otherwise it inserts a `desk_permissions` row (desk from env `UNPACK_DESK`), polls it every 300 ms for up to 10 minutes, and answers `{"behavior":"allow","updatedInput":<input>}` or `{"behavior":"deny","message":"The owner said no."}` (as the text of the tool result). The app's 2 s poll turns new pending rows into `permission` events; `desk_permission` sets the row (`always` also appends the tool to `record.desk_allow`).

**Also in the 2 s poll (cheap, throttled as today):** `session::sweep(conn, herdr, now, false)` at most once a minute, so parked/idle rules work while only the app is open.

**`record_home` session column:** one `herdr.list()` per call, cached 3 s; when Herdr is not running, `herdr_up = false` and every `session` is null.

## Screens (`src/`)

Look: Unpack's current tokens and components (`src/styles/tokens.css`, `components.css`); the approved mockups are kept outside the repo (the owner has them; read them; follow its layout and tone, not its exact markup; do not copy any real names from it into the repo). Add `react-markdown`, `remark-gfm` and `highlight.js` (highlight only the languages a fenced block names; lazy-load).

- **Rail:** Home (first, the start screen), Front desks (with a dot when any desk needs the owner), then Focus, Tasks, Activity as today.
- **Title bar:** a **Simple | Detailed** switch, remembered in `localStorage` (`unpack.detail`).
- **Home (dashboard only):** a small "Front desks" row: each open desk as a chip with its state (working, needs you, idle), **New front desk**, **Check for updates**. Then "Needs you" (questions with an answer box and Send; results with Open and Got it). Then spaces, each a short list of tasks. Simple: one line per open task (title, where it stands). Detailed: adds last update, session state, what it waits on, and also lists parked and recently done tasks. Clicking a task opens the task page.
- **Front desks screen:** left, the list of front desks (name, state, last line; New; rename; close). Centre, the conversation: owner turns right-aligned plain; answers as rendered markdown (tables, code blocks with Copy); the answer appears as it is written (`delta`), then is replaced by the finished `assistant` message; each tool call is one quiet line (`Read file.md`, `unpack tell …`) that opens to show input and result; `unpack new/tell/answer` calls show as a small card naming the task, which opens the task page; `update` events are cards (a result: body + Open task; a question: body + answer box → `record_answer`); `permission` events are cards with Allow once / Always allow / No. Below: the type box (Enter sends, Shift+Enter new line), Stop while working, and a Check for updates button. Right: the file panel when a file is open; it narrows the chat, it does not cover it.
- **Check for updates** sends the short text "Check for updates" to the current desk (or the most recently used, or a new one). What that means (where to look, the four short lists, no tasks without a yes) is in the front desk's standing rules on the Rust side; the places to look come from the setting `record.update_sources`.
- **Files:** any absolute path in rendered text, in a tool line, or in a task's Results is a clickable chip. Click → right panel: markdown rendered, code highlighted, HTML in a sandboxed frame (`sandbox=""`, `srcdoc`), images shown, anything else "Open with the default app" (opener plugin). The panel also has Open with the default app and Copy path.
- **Task page** (full main area, Back returns to where you came from): title, space, state; two boxes "Where it stands" and "Next"; the open question with an answer box; **Results** (file chips with their one-line summaries). Detailed adds: Steps (sub-tasks with checkboxes, the existing toggle path), Waiting on, the Story (entries oldest first; each line opens in place to show why, what it replaced, who asked and the original message), Sessions. Buttons: Open session, Park, Done (`record_session`). The existing side panel (`TaskDetail`) stays for the Tasks/Focus lists; add an "Open task page" link in it for tasks that have a space.
- **State:** `src/store/useRecord.ts` (home, task page, detail switch, file panel) and `src/store/useDesks.ts` (desk list, events per desk). The event → conversation model is one pure function (`src/lib/chat/model.ts`, tested): it folds `DeskEvent[]` into turns, replaces deltas with the finished message, pairs each tool call with its result, and marks a permission card as answered.
- **Browser preview / tests:** `src/lib/mockApi.ts` gains made-up data for every new command and a scripted desk that answers a send with a short streamed reply (deltas, one `unpack tell` tool call with its result, a file path, a table, a code block, then `result`), so every card can be seen without the Rust side. `api.ts` exposes `onDeskEvent(cb)` and `onRecordChanged(cb)` (Tauri `listen` inside the app, the mock's emitter in the browser).

## Done when

`cargo test --lib`, clippy, `npm test` and `npm run build` pass; in the built app a new front desk answers a typed message with streamed, rendered text; `unpack tell` from the chat opens a task session and its report comes back as a card; a file chip opens in the panel; Simple and Detailed differ as described.
