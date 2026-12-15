# Refinements (v0.7.0): build contract

What the owner asked for after a week of use. Rust lives in `src-tauri/`, screens in `src/`. Argument names are the Rust
names; `invoke` takes them in camelCase. The types below are already in `src/lib/types.ts` and the calls in `src/lib/api.ts`.

The one idea behind every screen change: **show little, open to see more.** Home shows spaces. A space opens to its tasks.
A task opens to its page. Nothing lists everything at once. Do not add a section that is always open when a badge that
opens would do.

## Global rules (unchanged from the earlier contracts)

- No company context in the repo. Made-up names only: Sam, Alex Morgan, Jordan; Example Org; spaces Platform, Observability,
  Pricing, Cloud, Admin; projects Atlas, Beacon; folders `C:/projects/...`; accounts `one`, `two`.
- Plain short words in every label and message.
- Tests never touch the real database (`open_memory()` or a temp dir; nothing reads `%APPDATA%`).
- No new background service. Keep it small. No abstraction with one user.
- Builders do not commit, do not install, do not start the real app, do not run `unpack` against the real data
  (set `UNPACK_DATA_DIR` to a temp folder if a command must run).
- Builders test only what they changed (see "Checks" at the end).

## 1. Sessions stop waiting in the background

Today every task session keeps `unpack wait` running, so Herdr shows every session as active for hours. Messages already
reach a session three other ways; those become the only ways:

- idle session: `deliver` pastes the nudge into its terminal (`herdr.send`);
- busy session: the stop hook hands the item over when the turn ends;
- missed: the sweep (the app tries it once a minute) nudges an idle session that still has an undelivered item.

Changes:

- `SESSION_RULES` (brief.rs) and `CHECKPOINT` (hooks.rs) no longer mention keeping `unpack wait` running. New line:
  "Do not keep anything running in the background to wait for the owner. When something arrives you are told; then run
  `unpack wait --timeout 1` to read it."
- `unpack wait` (without `--desk`) never waits longer than 5 seconds, whatever `--timeout` says, and when nothing arrived it
  prints "Nothing new. Do not wait in the background any more; you are told when something arrives." Old sessions that
  restart their waiter, or wake every hour to restart it, then go quiet and the idle rule can park them. (Seen in the live
  data: each restart was a full turn that reset the idle clock, so sessions stayed open for 20 to 100 hours.)
  `unpack wait --desk` (a front desk in a terminal) keeps its long wait.
- `unpack status`, `unpack inbox` and `state_word` say what a live session is really doing when Herdr answers:
  "working", "idle", "stuck in its terminal" (blocked), instead of "running" for all three.
- `deliver`, the stop hook and the sweep keep the `waiter_seen_at` check (an old waiter may still be alive) but work without it.

## 2. One standard way to ask, report, give steps, name files

All four are checked by the command, so a session cannot do them badly. An error message says exactly how to redo it.

**Ask**

```
unpack ask "<the question, one or two sentences>" [--context "<what the owner needs to know to answer>"]
           [--options "A | B | C"] [--recommend "A"]
```

- Seen in the live data: questions had a median of 379 characters (up to 1,367), with the choices buried in the prose, two
  decisions in one question, and 15 of the last 40 without buttons. Twice `unpack ask --help` was stored as a question.
- `--help` or `-h` on any verb prints that verb's usage and writes nothing. A body that starts with `--` → error.
- neither `--options` nor `--open` → error: `Add --options "Yes | No" (or your choices). For a question with no fixed answers add --open.`
- question over 280 characters → error: `Too long for a question. Ask it in one or two sentences and put the background in --context "<text>".`
- `--context` over 1,200 characters → error asking for a file plus a short context.
- more than 5 options, or an option over 60 characters → error. `--recommend` must be one of the options.
- New column `entries.context TEXT`, `entries.recommend TEXT`.

**Report**

```
unpack report "<2-4 sentences: what was done, what the owner should look at or do next>" [--file <path>]...
```

- over 700 characters → error: `Too long. Say the result in 2-4 sentences. Put detail in a file and add --file <path>.`
- each `--file` is registered like `unpack file add` (title = file name when none given).

**Steps for the owner to do by hand (a guide)**

```
unpack guide "<title>" --step "<one action>" [--cmd "<exact command>"] [--link "<url>"] --step "..." ...
```

- `--cmd` and `--link` belong to the step before them. 1 to 8 steps, each at most 200 characters, one action per step.
- Stored as an entry of kind `guide`: `body` = title, new column `entries.data TEXT` = JSON `{"steps":[{"text","cmd","link","done"}]}`.
- It goes to the owner like a result (desk card, Needs you). `guide_tick(entryId, index, done)` ticks a step.
  When the last step is ticked the task gets an ask from the owner: `The owner finished the steps in "<title>".` and it is delivered.

**Files**

- `unpack file add`, `--file`: a relative path is made absolute against the current folder before it is stored. A path that
  does not exist → error naming the folder it was looked for in.
- Every text a session writes with `stand`, `note`, `ask`, `report`, `guide` goes through `absolutize(text, cwd)`: a token
  (backticks, quotes and trailing punctuation stripped) that is not absolute, contains `/` or `\` or ends in a file extension,
  and exists under `cwd`, is replaced by its absolute path. Pure function with tests; leaves everything else alone.
- `read_file` on a path that is not absolute first tries: the folder of each file registered for `taskId`, the task's space
  folder, `record.default_folder`. Only then the error, which now reads `Could not find "<path>". Sessions should write full paths.`

**Rules text** (`SESSION_RULES`), added lines:

- "The owner does not see this terminal. Anything you need from them goes through `unpack ask`: a question, a choice, and
  also a go-ahead before something that cannot be undone or that other people will see (sending a message, deleting,
  pushing, deploying). Put exactly what will happen in `--context`. Never end a turn asking in the terminal."
- "One decision per question; two decisions are two asks. Give `--options` whenever the answer is a yes/no or a choice, and say which you would pick with `--recommend`."
- "Steps the owner must do by hand: `unpack guide`. One action per step, the exact command in `--cmd`."
- "Write every file path in full, one per line. Never a folder followed by bare file names."
- "The owner's computer runs {Windows; commands are for PowerShell | macOS; commands are for zsh}." (from the build target;
  setting `record.os` = `windows` | `mac` wins when set)
- "When the work has parts, keep its steps current: `unpack step add \"<step>\"`, `unpack step done \"<step>\"`."

**Stop hook safety net** (hooks.rs): when a turn ends, nothing was written to the record this turn, there is no open
question, and the last assistant text in the transcript ends its last paragraph with a question mark or contains
"go ahead", "confirm", "approve", "shall I", "should I", "let me know" → block once with:
"The owner does not see this terminal. Need an answer or a go-ahead? `unpack ask`. Finished? `unpack report`. Otherwise `unpack stand`."
(`stop_hook_active` already stops a second block.)

## 3. A session stuck in its terminal shows in the app

Herdr reports a terminal as `blocked` when Claude Code waits for a key press (a permission prompt, a typed go-ahead).
Seen in the live data: 25 chat-send tool calls sat on a permission prompt for 1.5 to 48 minutes with nothing in the app,
and 68 turns ended with "Should I send this?" typed in the terminal and no `unpack ask`.

- `Herdr` trait gains `read(terminal) -> Result<String, String>` (`hc read <t>`, keep the last 40 lines, strip ANSI codes)
  and `keys(terminal, keys: &[&str])` (`hc keys <t> <keys...>`). FakeHerdr gets both.
- `record_home`: a live session whose terminal is `blocked` gives a `NeedsYou` of kind `session` (entry_id = `session:<task id>`,
  body = "The session is waiting for you in its terminal.").
- Commands: `session_screen(taskId) -> string` (the last 40 lines), `session_reply(taskId, how, text?)` where `how` is
  `yes` (keys `enter`), `no` (keys `esc`), `type` (`herdr.send(text)`, the owner's own words typed into the terminal),
  `focus` (shows the tab in Herdr).
- `record_tell(taskId, text)`: the owner's message straight to a task, same effect as `unpack tell` (ask entry from the owner, delivered).

## 4. Life of a task, archive, all work

New columns: `tasks.archived_at TEXT`, `tasks.on_hold INTEGER NOT NULL DEFAULT 0`.

`life` (pure function `life_of`, tested), first match wins:

| life | when |
|---|---|
| `done` / `dropped` | the status |
| `on_hold` | `on_hold = 1` |
| `waiting` | an open question, a blocked session, or an open watch |
| `active` | a live session, or anything written in the last `record.abandoned_days` days (default 7) |
| `abandoned` | none of the above |

"Last worked on" = the newest of: the task's `updated_at`, its newest entry, its newest session activity.

- Archive: `record_archive(taskId, archived)`. The sweep also archives `done`/`dropped` tasks a day after they finished.
  Archived tasks are not in `record_home`; they are in `record_overview`.
- `record_hold(taskId, on)`; console: `unpack hold <task> [--off]`. Holding a task parks its session if it is idle.
- `record_overview() -> OverviewTask[]`: every top-level task that has a space, archived ones included.
- Console: `unpack move <task> --space <space>` (moves the task; its open tab stays where it is), `unpack space rename <old> <new>`,
  `unpack space list`.
- `unpack new --space S`: when no space is called S (case ignored) → error
  `There is no space called "S". Spaces: A, B, C. Use one of them, or add --new-space to make it.`
- `unpack step add "<text>"`, `unpack step done "<text or number>"`, `unpack step list`: sub-tasks of the session's task
  (the same rows the Steps checkboxes use). `done` matches by number, else by text (case ignored, starts-with is enough).

## 5. Front desks

- `desk_list`: each desk gains `tasks: DeskTask[]`: the tasks it handed off that are worth a look right now, and nothing else:
  a session that is working, starting or blocked; an open question; a result or guide the owner has not seen. An idle
  session with nothing new is **not** listed. `record_seen(entryId)` on the result removes it.
- Updates for a task whose desk is closed (or that has none) are not lost: they stay in `Home.needs_you` as today. No change needed
  beyond making sure a closed desk's tasks fall back (test it).
- Front desk rules (launch.rs), added: "A report or a question the app already showed the owner as a card: do not repeat it;
  say in one line what happens next." / "Before `unpack new`, run `unpack space list` and put the task in the space it belongs to.
  Make a new space (`--new-space`) only when none fits. Name a space after the project or topic the owner would say out loud,
  never after a kind of work (not Environment, Fixes, Research). A task title says the outcome that was asked for." /
  "Steps for the owner to follow: a numbered list, one action per step, the exact command in a code block, at most 8 steps." /
  "Write every file path in full, one per line." / the same computer line as sessions.
- **A front desk in the terminal** (second Rust builder): `desk_terminal(id, open)`. `open = true`: stop the desk's process,
  start a Herdr tab (space "Front desks", folder = the desk's folder) running the account's `claude` command with
  `--resume <claude_session_id>` (or `--session-id` when never started), the same rules (`--append-system-prompt`), env `UNPACK_DESK`,
  and store the terminal in new column `desks.terminal TEXT`. `Desk.in_terminal` is true while that terminal is alive (checked
  against the Herdr list; cleared when it is gone). While true, `desk_send` answers
  `This front desk is open in Herdr. Bring it back to chat here.`; updates for its tasks are still stored as events and
  also pasted into the terminal when it is idle. `open = false`: close the tab, clear the column; the next send resumes in the app.

## 6. Files (second Rust builder)

`read_file(path, taskId?) -> FileView`, more kinds:

| kind | what the screen gets |
|---|---|
| `markdown` `code` `html` `text` | `text` as today |
| `table` | `.csv` `.tsv`: `text`; the screen draws a table (first 500 rows) |
| `image` | `data_url` up to 5 MB as today, else `url` |
| `video` `audio` `pdf` | `url` |
| `folder` | `entries: FolderEntry[]` (folders first, then files, by name; at most 500, `truncated` beyond) |
| `other` | nothing; `.docx` gives `text` extracted by the existing ingest code, with kind `text` |

`url`: a link the window can load, served by the app only for paths the owner opened. Register a custom protocol
(`unpackfile`) that maps a random token to a file and answers Range requests (video seeking). `read_file` makes the token.
Tokens live in memory, at most 50, oldest dropped. Extend the CSP in `tauri.conf.json` for it (`media-src`, `frame-src`, `img-src`).
On Windows the address is `http://unpackfile.localhost/<token>`.

`open_in(path, how)`: `default` (as `open_external`), `editor` (setting `record.editor_cmd`, default `code`; error says how to set it),
`explorer` (a file: its folder with the file selected; a folder: the folder), `terminal` (a terminal in that folder: Windows Terminal
when installed, else PowerShell), `herdr` (a new Herdr tab in that folder running a plain shell; for a file, its folder).

## Types (already in `src/lib/types.ts`)

```ts
type Life = "active" | "waiting" | "on_hold" | "done" | "abandoned" | "dropped";

interface NeedsYou {            // + new kinds and fields
  kind: "question" | "result" | "guide" | "session";
  context: string | null; recommend: string | null;   // questions
  steps: GuideStep[];                                  // guides; [] otherwise
  // existing: entry_id, task_id, slug, space, title, body, options, created_at
}
interface GuideStep { text: string; cmd: string | null; link: string | null; done: boolean }
interface HomeTask { /* existing */ life: Life; on_hold: boolean; blocked: boolean; last_result: string | null; steps_done: number; steps_total: number }
interface Home { /* existing */ counts: Record<Life, number>; archived: number }   // counts over every task, archived included
interface RecordEntry { /* existing */ context: string | null; recommend: string | null; steps: GuideStep[] }
interface TaskPage { /* existing */ life: Life; on_hold: boolean; archived: boolean; blocked: boolean; summary: string[] }
   // summary: 1-3 short lines for Simple: the latest result, else the latest progress lines, newest first
interface OverviewTask { id: string; slug: string; title: string; space: string; life: Life; archived: boolean;
  stands: string | null; last_worked_at: string; created_at: string }
interface DeskTask { task_id: string; slug: string; title: string; space: string;
  state: "running" | "needs_you" | "result"; entry_id: string | null }   // entry_id: the unseen result/guide or the open question
interface Desk { /* existing */ tasks: DeskTask[]; in_terminal: boolean }
interface UpdateBody { /* existing */ entry_kind: "question" | "report" | "guide"; context?: string | null; recommend?: string | null; steps?: GuideStep[] }
interface FolderEntry { name: string; path: string; is_dir: boolean; size: number; modified: string | null }
interface FileView { /* existing */ kind: ... | "table" | "video" | "audio" | "pdf" | "folder"; url: string | null; entries: FolderEntry[]; parent: string | null }
```

## Commands added

| Command | Arguments | Returns |
|---|---|---|
| `record_tell` | `taskId`, `text` | `string` (what was done: "nudged", "opened", …) |
| `record_overview` | – | `OverviewTask[]` |
| `record_archive` | `taskId`, `archived` | – |
| `record_hold` | `taskId`, `on` | – |
| `guide_tick` | `entryId`, `index`, `done` | – |
| `session_screen` | `taskId` | `string` |
| `session_reply` | `taskId`, `how`: `yes`\|`no`\|`type`\|`focus`, `text?` | – |
| `read_file` | `path`, `taskId?` | `FileView` |
| `open_in` | `path`, `how`: `default`\|`editor`\|`explorer`\|`terminal`\|`herdr` | – |
| `desk_terminal` | `id`, `open` | – |

## Screens

**Title bar, everywhere:** a **Needs you** button (bell icon, count badge, hidden count when 0). It opens a drawer on the right
that lists everything waiting for the owner: questions (question in bold, context under it in muted text and cut to three
lines with "more", answer buttons with the recommended one marked, and always a "Something else" box), results (short text,
Open, Got it), guides (the checklist, see below), stuck sessions (text, "Show what it says" opens the screen text in a
monospace box, then Yes go ahead / No / type a reply / Open in Herdr), and "looks like a task" suggestions. The drawer
closes with Esc or a click outside. When the count goes up while the window is not in front, the taskbar button flashes
(`getCurrentWindow().requestUserAttention`).

**Home:** greeting line, the type box, the front desk chips, then **space cards** in a grid: name, a state dot, and one
count line ("2 running · 1 needs you · 5 open"). Detailed adds the titles of what is running and the last update.
A space with nothing open is left out in Simple. Clicking a card opens the **space page**. Under the grid one quiet line:
"All work: 12 active · 3 waiting · 2 on hold · 40 done · 6 not touched for a week" → the **All work** page. The old open
"Needs you" section on Home is gone (one line "3 things need you" that opens the drawer replaces it).

**Space page:** Back, the space name, then task cards in this order: needs you (question, stuck session, unseen result),
running, then the rest by last update. A card: title, state chip, where it stands (one line), a thin steps bar when it has
steps ("3 of 5"). Detailed adds next step, waiting on, session state, last update. On hold and not-touched-for-a-week tasks
sit under a closed "Quiet (4)" fold; tasks done in the last day under a closed "Done lately" fold. Clicking a card opens the task page.

**All work page:** counts as filter chips (Active, Waiting, On hold, Done, Not touched for a week, Dropped; and "Archived" as a
switch), a search box, then one compact row per task (title, space, life chip, last worked on). Row buttons on hover:
Open, Archive / Bring back, Hold / Take off hold.

**Task page:** as today, plus: a **message box** at the bottom ("Message this task", Enter sends → `record_tell`); a card when
the session is stuck (same as in the drawer); buttons Hold and Archive beside Park and Done. Simple shows: where it stands,
next, "What was done" (`summary`), the open question, results. Detailed is today's full page.

**Tasks screen (the to-do list):** grouped by space, each group closed unless something in it is running or needs the owner;
a last group "Other to-dos" for tasks with no space. A row is only the title, a state chip and the steps count; opening a row
shows its steps (and their steps). Done tasks are hidden behind a "Show done" switch. No other detail on this screen.

**Front desks screen:** each desk in the list has a small chevron when `tasks` is not empty; open, it lists them (dot, title;
"result" ones in bold). Click → the task page (and `record_seen` for a result). The desk's menu gains "Open in Herdr" /
"Bring back here"; a desk that is in the terminal shows a notice with a "Bring back here" button instead of the type box.

**Chat cards:** a question card shows question, context, buttons (recommended marked), "Something else". A guide card is a
numbered checklist: tick box, the step, the command in a code box with Copy, the link; when every step is ticked it folds to
one line "Done: <title>". Numbered lists in a front desk's own answers keep rendering as markdown.

**File panel:** drag its left edge to resize (min 320 px, max 75% of the window; remembered in `localStorage` `unpack.filePanelWidth`).
New kinds: table, video, audio, pdf (in a frame), folder. A folder shows a breadcrumb and its entries (icon, name, size, date);
a folder entry opens in place, a file entry previews. Header buttons, files: Copy path, Open in editor, Show in folder, Open
with the default app. Folders: Copy path, Open in File Explorer, Open in terminal, Open in Herdr. Folder paths in text are chips too
(any absolute path; the panel finds out which it is). Pass the open task's id to `read_file` when there is one.

**What's new:** a page reached from the bottom of the rail (a dot on it until opened after an update; `localStorage` `unpack.seenVersion`).
Content in `src/lib/whatsNew.ts`: per version, a list of `{title, text}` in plain words.

**Browser preview:** every new command has made-up data in the mocks, so each card and page can be seen with `npm run dev`.

## Who owns what

| Builder | Owns | Must not touch |
|---|---|---|
| Rust 1 | `src-tauri/src/record/**`, `cli.rs`, `record_view.rs` (all but `read_file`), `desk/launch.rs` rules text, `desk/store.rs` + `desk/commands.rs` for `Desk.tasks`, `lib.rs` registration | `src/**` |
| Rust 2 (after Rust 1) | `read_file` and the new files code (new module `src-tauri/src/files.rs`), `open_in`, the protocol, `tauri.conf.json`, `desk_terminal` | `src/**` |
| Screens 1 | `HomeView`, new `SpaceView`, `OverviewView`, `NeedsYouDrawer`, `WhatsNewView`, `TasksView`, `TitleBar`, `Rail`, `App.tsx`, `store/useRecord.ts`, `lib/record.ts`, `lib/whatsNew.ts`, `lib/mockApi.ts`, `lib/mockDesk.ts` | Screens 2's files, `src-tauri/**` |
| Screens 2 | `DesksView`, `components/chat/**`, `lib/chat/**`, `TaskPage`, `FilePanel`, `FileChip`, `PathText`, `lib/paths.ts`, `AnswerBox`, new `GuideCard`, `StuckCard`, `store/useDesks.ts`, new mocks in `lib/mockFiles.ts` | Screens 1's files, `src-tauri/**` |

`types.ts` and `api.ts` are already written by the lead; ask before changing a type. Shared pieces Screens 1 needs from
Screens 2 (`GuideCard`, `StuckCard`, the question card in `AnswerBox`) are exported components with the props named in their files;
Screens 1 imports them. CSS: Screens 1 appends to `styles/record.css`, Screens 2 to `styles/desk.css`.

## Checks

- A builder runs only: the unit tests beside the code it changed (`cargo test --lib <module path>` / `npx vitest run <file>`),
  and one type check (`cargo check` / `npx tsc -b`). Not the full suites, not `cargo clippy`, not `npm run build`, not the app.
- The lead runs everything once at the end: `cargo test --lib`, `cargo clippy --all-targets -- -D warnings`, `npm test`,
  `npm run build`, then the real window on a copy of the data.
