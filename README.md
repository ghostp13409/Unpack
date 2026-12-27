# Unpack

A desktop app that keeps your work in one place while Claude Code does it.

- **A front desk you talk to.** Type or paste anything (a message, an email, a transcript, a question). The front desk finds
  the task it belongs to and hands it on, or starts a new one. It never does the work itself.
- **Tasks that each keep a record.** What was asked, where it stands, the next step, decisions with their reasons, findings,
  files, open questions, what it waits on. The record outlives any one conversation.
- **One Claude Code session per task, in Herdr.** Each task runs in its own tab. Sessions are disposable: a new one starts
  from the record.
- **Results and questions come back to one place.** The **Needs you** button collects every question to answer, result to
  look at and session stuck on a key press. Schedules let a front desk do things by itself at set times ("every morning,
  check for updates") while Unpack is open.

Built with Tauri 2 (Rust) and React + TypeScript. Runs on Windows. macOS is supported too, but it is new and has not been
tested on many machines.

## Requirements

- Windows 10 or 11, or macOS 13.3 or newer (Apple silicon or Intel)
- Claude Code, signed in with your Claude account
- Herdr, the desktop app or the terminal version (https://herdr.dev)
- To build it: git, Node.js 22.12 or newer, Rust stable (1.90 or newer) via rustup, the Visual Studio C++ build tools, and the
  WebView2 runtime (already on Windows 10 and 11). On a Mac: the Xcode command line tools, git, Node.js 22.12 or newer
  and Rust

## Install

Open Claude Code in this folder and say: **install Unpack**. It follows [INSTALL.md](INSTALL.md): it checks what is
there, installs the small tools, asks before the big ones, builds, and installs. You sign in to Claude Code yourself.

By hand, with everything above in place:

```powershell
powershell -ExecutionPolicy Bypass -File support\install.ps1
```

Then open **Unpack** from the Start menu. To update later: `powershell -ExecutionPolicy Bypass -File support\update.ps1`
(it pulls, builds and installs again, and backs up your database first).

The install puts the window program at `%LOCALAPPDATA%\Unpack\unpack.exe` and the console command at
`%LOCALAPPDATA%\Unpack\bin\unpack.exe` (that folder goes on your user PATH). It adds no Defender exclusions and no start-up entries.

### On a Mac

New, and not tested on many machines. With the tools above in place:

```bash
bash support/install.sh      # builds, then installs ~/Applications/Unpack.app and ~/.local/bin/unpack
bash support/update.sh       # later: pull, back up the database, build and install again
```

Data is in `~/Library/Application Support/Unpack`, the API key (if you use one) in the Keychain, and shortcuts use Cmd
where this page says Ctrl. The desktop app of Herdr needs Apple silicon; on an Intel Mac use the terminal version.
The paths and PowerShell commands below are the Windows ones; [INSTALL.md](INSTALL.md#macos) has the Mac ones.

## Working on it

```
npm install
npm run tauri dev      # the real app; the first Rust build takes several minutes
npm run tauri build -- --no-bundle   # release programs under src-tauri/target/release/
```

`npm run dev` alone starts the UI in a browser with in-memory mock data, which is handy for working on views without the
Rust side. The mock is never active inside the Tauri shell.

Tests:

```
npm test                                   # vitest (frontend logic)
cd src-tauri && cargo test --lib           # Rust: parsers, ranking, apply/undo, API client, record, desk
cd src-tauri && cargo clippy --all-targets -- -D warnings
```

## First open

A welcome sheet asks four short things, each with Skip (and Skip all): your name and whether Claude is ready; where sessions
run (the Herdr app or the terminal version); how you work (where asks reach you, what you run your work with, anything a
front desk should always or never do, where your projects are); and whether to bring in the Herdr sessions you already have.
Settings has all of it again, plus "Show the welcome again".

## Two ways to reach Claude

Settings has a **Provider** choice for turning pasted text and files into task changes:

- **Claude Code** (the default when it is available): Unpack runs the `claude` command on this PC in its print mode, with the
  same prompt and the same JSON schema the API path uses, so your Claude subscription does the work and nothing is billed per
  token. "Ready" means Claude Code is installed and signed in with a Claude account (a Console or API-key login inside Claude
  Code does not count, so the app can never spend API money silently). If the command is not on your `PATH`, set its location
  under **Set the path**.
- **API key**: pay per use through the Anthropic API. The key lives in Windows Credential Manager.

Both providers show their state in Settings with **Re-check** and **Test connection**; the settings badge on the rail turns on
when the selected provider is not ready. There is no automatic fallback from one to the other.

A single short line in the Capture sheet (Ctrl+N) followed by plain Enter creates a task directly without calling the model.

## The screens

- **Home**: a greeting, the type box, your front desks, then one card per space ("2 running, 1 needs you, 5 open"). A space
  opens to its tasks; a task opens to its page. A quiet line under the cards leads to **All work** (every task, with filters
  for active, waiting, on hold, done, not touched for a week, and an Archived switch).
- **Needs you** (bell in the title bar): questions with answer buttons, results, step-by-step guides to tick off, sessions stuck
  in their terminal (see what they say, then Yes, No, type a reply, or open in Herdr), and "looks like a task" suggestions.
- **Front desks**: one chat per front desk; open as many as you like. A desk can also be opened in Herdr and brought back.
  Answers are rendered (tables, code with a Copy button). A task that was created or handed something shows as a card; so does
  a result or a question that comes back.
- **A file or folder** mentioned anywhere is a chip. Click it and it opens in a panel on the right: markdown rendered, code
  coloured, HTML previewed, tables drawn, images, video, audio and PDFs shown, folders listed. Drag its edge to resize it.
- **The task page** shows where a task stands, what is next, its open question and its results, and a box to message the task.
  **Detailed** (the switch in the title bar) adds steps, what it waits on, the story with the reason behind each entry, and its
  sessions. Hold and Archive sit beside Park and Done.
- **Tasks** is your own to-do list, grouped by space.
- **Schedules** (clock on the rail): things a front desk does by itself every n minutes or hours, or every day or weekday at a
  time. They run only while Unpack is open. A front desk can suggest one; nothing runs before you say yes.
- **What's new** lists the changes in each version. **Check for updates** asks the current front desk to look for anything
  new and at everything your tasks are waiting on.

Each front desk is Claude Code running in the background under your own login. `unpack` commands, reading files and searching
run without asking. For anything else the chat shows a card with everything that would run: Allow once, or No. Always allow is
offered only for tools that read (web pages, connector tools); a shell or a file writer is asked about every time. A front
desk cannot change these settings itself.

## Rewards

Finishing things feels like something. Completing a task plays a short chime and a confetti burst; finishing the last subtask
completes its parent and sets off confetti and balloons. The title bar shows your workday streak and today's count (weekends
never break the streak), and Activity opens with a one-line weekly recap. Settings, **Rewards** turns the sound and the
animations off independently, and the animations also stay off when Windows' reduce-motion setting is on.

## Start with Windows

Press Win+R, type `shell:startup`, and paste a shortcut to Unpack into that folder. Unpack then opens when you sign in.

Unpack does not register itself to start with Windows. An early version did, and Microsoft Defender's machine-learning check
flagged the unsigned exe as `Behavior:Win32/Persistence.A!ml` and quarantined it. A shortcut you add yourself avoids that.

## Keyboard

| Keys | Action |
| --- | --- |
| Ctrl+N | Open the Capture sheet |
| Ctrl+K | Jump to Tasks and focus search |
| Ctrl+, | Settings |
| J / K | Move the cursor down / up the visible list |
| Enter | Open the task under the cursor |
| D | Toggle done on the task under the cursor (or the open task) |
| E | Edit the open task's title |
| Esc | Leave a text field, then close the detail panel, drawer or sheet |

Letter shortcuts are ignored while you are typing in a field.

## Use it from Claude Code (MCP)

`unpack --mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server on stdin/stdout, so Claude Code (or
any MCP client) can read and change your tasks. Register it once for all your projects (in PowerShell):

```powershell
claude mcp add --scope user unpack -- "$env:LOCALAPPDATA\Unpack\unpack.exe" --mcp
```

Use the full path to `unpack.exe` if you installed it somewhere else. Then ask Claude Code things like "what should I work on
next?", "mark the runbook task done", or "turn this transcript into tasks". The tools:

| Tool | What it does |
| --- | --- |
| `list_tasks` | Tasks, filtered by status, category, parent or text |
| `get_task` | One task with notes, sub-tasks and the captures that touched it |
| `create_task`, `update_task` | Add a task or change any of its fields (status, priority, due date, pin, snooze, parent...) |
| `add_note`, `delete_note` | Notes on a task |
| `list_categories` | Categories in use |
| `up_next` | The Focus view's ranking, with reasons |
| `apply_operations` | Apply create / update / complete / add-note operations Claude Code worked out itself, recorded as one capture in Activity |
| `capture`, `apply_capture`, `discard_capture` | Run Unpack's own model over text or files, then apply or discard its proposal |
| `list_activity`, `undo_change` | Recent captures and their changes; undo any change |
| `get_settings`, `update_settings`, `check_provider` | Settings and provider readiness |

The API key cannot be set through MCP; enter it in the app. The server uses the same database as the window, and the window
reloads its data when it regains focus. An open detail panel picks up field changes at once and new notes when you reopen it.

## Command line (window program)

The installed `%LOCALAPPDATA%\Unpack\unpack.exe` also works without the window, for scripts and for loading tasks in bulk.
Results are written to the `--out` file as JSON (`{"ok": true, ...}` or `{"ok": false, "error": "..."}`); the exit code is 0 or 1.

```
unpack.exe --probe --out status.json                 # provider readiness
unpack.exe --list-tasks --out tasks.json             # every task, done ones included
unpack.exe --import proposal.json --out r.json       # apply a proposal file
unpack.exe --set-status <task id> in_progress --out r.json
```

A proposal file has the model's response shape, `{"summary": "...", "operations": [...]}`, with every operation field present
(use `null` for the ones that do not apply). It is stored as a capture, resolved against your open tasks exactly like a model
answer, applied in full, and shows up in Activity where each change can be undone. `--as <label>` sets the capture's model label
(default `manual-import`).

## Record and sessions

Unpack keeps a **record** for each top-level task. Claude Code sessions read and write it with the console command `unpack`
(installed in `%LOCALAPPDATA%\Unpack\bin`, on your PATH), so work survives a closed tab, a compacted conversation or a restart.

```powershell
unpack config set record.default_folder C:\projects
```

How it fits together:

- **Space = topic, task = one piece of work.** Each task gets its own Claude Code session in a Herdr tab; the space is the Herdr space.
- **Front desk.** One session (skill `unpack-front-desk`) routes what you hand it: `unpack find`, then `unpack tell <task> "<ask>"` or `unpack new`. It does not do the work.
- **Sessions are disposable.** A task session starts from `unpack brief` (handed over by a start hook), saves as it goes (`unpack stand`, `unpack note`, `unpack step`), asks you through `unpack ask`, and reports with `unpack report`. Idle sessions are parked after four hours and start fresh from the brief next time; a session used in the last hour is carried on instead.
- **Messages.** Nothing waits in the background. When something arrives for an idle session it is pasted into its terminal; a busy session is handed it when its turn ends. `unpack inbox` shows what is waiting for you.
- **Asking is checked.** `unpack ask` needs a short question and either `--options` or `--open`; `unpack report` is 2 to 4 sentences with detail in a file. The error message says how to redo it. `--help` on any verb prints its usage and writes nothing.

| Command | What it does |
|---|---|
| `unpack status` | Open tasks by space |
| `unpack find <words>` / `unpack search <words>` | The task an item belongs to / anything in the record |
| `unpack show <task> [--full]` / `unpack brief <task>` | The task's record / the brief a session starts from |
| `unpack new --space S --title T [--new-space]` | A new task. The space must exist, or add `--new-space` |
| `unpack space list` / `unpack space rename <old> <new>` | The spaces / rename one |
| `unpack move <task> --space <space>` | Move a task to another space (its open tab stays where it is) |
| `unpack tell <task> <text> [--source ID]` | Hand an ask to the task's session (starts one when needed) |
| `unpack ask "<question>" [--context "<background>"] (--options "A \| B" [--recommend "A"] \| --open)` | A question for the owner: at most 280 characters, buttons or an open answer |
| `unpack answer <question> <text>` / `unpack inbox` | Answer a session's question / what waits for you |
| `unpack report "<2-4 sentences>" [--file <path>]...` | A result, with files that are registered with it |
| `unpack guide "<title>" --step "<action>" [--cmd "<command>"] [--link "<url>"] --step ...` | Up to 8 steps the owner does by hand, as a checklist |
| `unpack step add "<text>"` / `done "<text or number>"` / `list` | A task's steps (its sub-tasks) |
| `unpack open` / `park` / `close <task> [--dropped]` | Show, shelve or finish a task's session |
| `unpack hold <task> [--off]` | Put a task on hold (parks an idle session), or take it off hold |
| `unpack note decision\|finding\|progress <text> [--why W] [--replaces R]` / `unpack stand <text> [--next N]` | What a session writes as it works |
| `unpack file add` / `unpack watch add\|done\|list` / `unpack achieve` | Files, things waited on, achievements |
| `unpack tree add <repo> [--branch B]` / `unpack tree done` | A git working copy for the task; removed on close after saving what was not pushed (`salvage` folder) |
| `unpack recall <words>` | Search what earlier sessions of this task said |
| `unpack suggest --space S --title T <the ask>` | Offer a task; the app asks the owner to add it or not |
| `unpack open <task> --resume <session>` | Carry on an earlier conversation of the task |
| `unpack import <file.json> [--session ID] [--account A] [--skip 2,5]` | Bring tasks an older session wrote down into the record; starts nothing |
| `unpack profile show` / `unpack profile add "<one lasting fact>"` | What Unpack knows about how the owner works |
| `unpack schedule suggest --title T (--every 30m \| --daily 08:30 [--weekdays]) "<what to do>"` / `schedule list` | A front desk offers a schedule; it runs only after the owner says yes |
| `unpack config get\|set record.<key>` | Settings, see below |

Add `--json` to any command for one JSON object. `UNPACK_DATA_DIR` points the command at another data folder (trials and tests use it).

### Settings keys

Most of these are in Settings too. From a terminal: `unpack config set <key> <value>`. A front desk cannot change them.

| Key | Meaning |
|---|---|
| `record.default_folder` | the folder front desks and new tasks start in, for your projects |
| `record.home` | Unpack's own folder for work it makes (default `<your user folder>\Unpack`) |
| `record.trees_root` | where git working copies for tasks go (default `<record.home>\trees`) |
| `record.terminal` | `herdr-app` or `herdr`; empty = find out (the desktop app when it answers, else the terminal version) |
| `record.herdr_app_path`, `record.hc_path`, `record.herdr_path` | the Herdr desktop app, its command, and the terminal version, when they are not found on their own |
| `record.editor_cmd` | the command for "Open in editor" (default `code`) |
| `record.owner_notes` | how you work, in your own words (3,000 characters at most); every front desk and session gets it |
| `record.update_sources` | where a front desk looks on Check for updates, in your own words |
| `record.subagent_model` | the model sessions use for their helpers; empty = Claude Code's own choice |
| `record.abandoned_days` | days without work before a task counts as not touched (default 7) |
| `record.idle_minutes` | minutes before an idle session is parked (default 240) |
| `record.os` | `windows` or `mac`; tells sessions which shell the commands are for (found out by default) |
| `record.account_default`, `record.account_override`, `record.account_cmd.<name>`, `record.config_dir.<name>` | more than one Claude login: the default, an override, the command and config folder per name |
| `record.desk_model` | the model for front desks (default: Claude Code's own) |
| `record.desk_allow` | tools you chose "Always allow" for (a JSON list) |

## Where data lives

- Tasks, records, notes, captures and change history are in a SQLite database named `tasks.db`. The folder is, in this order:
  the environment variable `UNPACK_DATA_DIR`; the folder named on the first line of `%LOCALAPPDATA%\Unpack\data-dir.txt`
  (the installer writes it when an older install already keeps its data elsewhere); else `%APPDATA%\Unpack`. Settings,
  **Open folder** takes you there. Back up that one file to keep everything. The installer also makes a backup
  (`tasks.backup-<time>.db`) next to it before each update and keeps the newest five.
- Unpack's own folder, `%USERPROFILE%\Unpack` (setting `record.home`), holds folders for work a session starts without a
  project of its own (`work\<space>`) and git working copies (`trees`). Unpack writes nothing into your own project folders by itself.
- The API key is stored in Windows Credential Manager through the `keyring` crate. It is never written to the database or to
  any file, and Settings only ever shows its last four characters. Unpack never reads Claude Code's own login tokens; it only
  runs the `claude` executable.
- Nothing is sent anywhere except to Claude (through Claude Code or the API). Each request carries the inputs you dropped plus
  a compact list of your open tasks so the model can update existing ones. PDFs on the Claude Code provider are copied into a
  per-capture folder under the data directory and removed afterwards.
- On Windows the window draws its own title bar, with no native chrome. On a Mac it keeps the system's window buttons.

## Layout

```
src/                 React UI (views, components, zustand store, API layer)
src/lib/mockApi.ts   browser-only stand-in for the backend
src-tauri/src/       Rust: models, SQLite repo, ranking, ingest parsers, Claude client + prompt,
                     apply/undo, record and sessions, front desks, Herdr drivers, Tauri commands,
                     command-line modes and the MCP server (mcp.rs)
support/             install.ps1 / install.sh, update.ps1 / update.sh and the skills they copy to ~/.claude/skills
INSTALL.md           the install guide, written for a Claude Code session
docs/                original brief, design specs and build plans
```
