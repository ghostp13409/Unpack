# Unpack for other people (v0.8.0): build contract

Unpack was built on one laptop for one person. This round makes it a stand-alone app a colleague can install from the
repo with their own Claude Code and their own Herdr, without any folder layout, name or tool of the first owner.

**The rule:** Unpack needs three things on a machine: itself, Claude Code (signed in), and Herdr (the desktop app or the
terminal version). Nothing else may be assumed: no folder, no account name, no project layout, no company tool.

Global rules as in `2026-12-15-refinements.md` (made-up names only, plain words, tests never touch real data, builders
do not commit / install / start the app, small targeted tests only).

## 1. Name and data folder

- App identifier `app.unpack.desktop` (`tauri.conf.json`, `lib.rs::IDENTIFIER`). `Cargo.toml` authors: `["Unpack contributors"]`.
- One function decides the data folder, used by the window and by the console command:
  1. env `UNPACK_DATA_DIR`;
  2. the folder named in the pointer file `<local app data>/Unpack/data-dir.txt` (first line, trimmed), when that folder exists;
  3. `<roaming app data>/Unpack` (Windows `%APPDATA%\Unpack`; macOS `~/Library/Application Support/Unpack`).
  The pointer file is how an older install keeps its data where it is; nothing in the code names an old folder.
- `support/install.ps1` writes the pointer file when it finds exactly one older data folder (`%APPDATA%\*unpack*` holding a
  `tasks.db`) and no `%APPDATA%\Unpack\tasks.db`. It never moves or copies a database.

## 2. Unpack's own folders

- `unpack_home()`: setting `record.home`, else `<user home>/Unpack`. Created the first time it is needed.
- A session's folder: the earlier conversation's folder (resume) → the space's folder → `record.default_folder` →
  `<unpack_home>/work/<space slug>` (created). The process's current folder is never used.
- A front desk's folder: `record.default_folder` → `unpack_home()`.
- Git working copies: `record.trees_root` → `<unpack_home>/trees`.
- Unpack writes nothing into a person's project folders by itself. Attachments, salvage and temp files stay under the data folder.
- `CLAUDE_CODE_SUBAGENT_MODEL` is set for a session only when setting `record.subagent_model` is set (no forced value).
- The default account is "" (the plain `claude` command and the default Claude config folder), not a named one.

## 3. Where sessions run

Setting `record.terminal`: `herdr-app` | `herdr` | unset = find out (the desktop app when its program exists and answers,
else the terminal version when `herdr` exists).

- `record/herdr.rs` keeps the `Herdr` trait. `RealHerdr` becomes `HerdrApp`; new `HerdrTui` drives the terminal version
  through its own commands (`herdr workspace|tab|agent|pane ...`; run `herdr --skill` and `herdr api schema` to get the exact
  shapes; prefer JSON output). Mapping: space = workspace, tab = tab, terminal = the pane/agent id; statuses map to
  `working` | `idle` | `blocked`; `read`, `keys`, `send` (as a submitted prompt), `focus`, close. `forget_on_restart` does
  whatever keeps a tab from re-running its start command, or nothing.
- `pick_herdr(conn) -> Box<dyn Herdr>` is used everywhere `RealHerdr` was.
- Programs are found on PATH first, then in their usual install folders; settings `record.herdr_app_path`, `record.hc_path`,
  `record.herdr_path` win when set.
- When neither answers: every message says what to do ("Herdr is not running. Open Herdr, then try again." / "Herdr is not
  installed. Get it from https://herdr.dev, or pick it in Settings.").
- Testing the terminal version: only against a throwaway named session (`herdr --session unpack-test ...`), never the
  person's own session; stop and delete it afterwards.

## 4. Bring in the sessions a person already has in Herdr

- `herdr_import_list() -> ImportCandidate[]`: every Herdr terminal that runs Claude Code and is not already a task's session.
- `herdr_import_names(items) -> ImportName[]`: asks the model (the existing provider call with a JSON schema) for a tidy
  space and title per session, given each one's Herdr space, tab name, folder and the first and last owner messages of its
  conversation. Sessions that clearly belong together get the same space. Used only when the person picks "tidy the names".
- `herdr_import(items: ImportItem[], closeTabs: boolean) -> ImportDone`: for each item: make (or reuse) the space, with the
  Herdr space's folder and its Herdr space id remembered so later tabs of that space open **there**; make the task; record the
  conversation as an earlier session that can be reopened (`end_reason = "moved in"`, as `unpack import` does). With
  `closeTabs`, an idle tab is closed; a working one is left and reported back as "still working".
- The first time such a task is opened or told something, its earlier conversation is carried on (not a fresh brief),
  however old it is, because the record is still empty.

```ts
interface ImportCandidate { terminal: string; herdr_space: string; herdr_space_id: string; tab: string; folder: string;
  status: "working" | "idle" | "blocked"; conversation: string | null }   // conversation: the Claude session id when it could be found
interface ImportName { terminal: string; space: string; title: string }
interface ImportItem { terminal: string; space: string; title: string }
interface ImportDone { added: number; left_working: string[] }             // tab names left open
```

## 5. About the owner

- Settings `record.owner_notes` (free text, at most 3,000 characters) and `record.update_sources` (exists).
- Front desk rules and the session brief gain: `About the owner and how they work (their own words): <notes>`.
- Console: `unpack profile show`, `unpack profile add "<one lasting fact>"` (appends a line; allowed for front desks).
  Front desk rule: "When the owner tells you something lasting about how they work (a tool, a folder, a habit), keep it:
  `unpack profile add`."
- Commands: `profile_get() -> Profile`, `profile_save(profile)`.

```ts
interface Profile { owner_notes: string; update_sources: string; default_folder: string; home: string; editor_cmd: string;
  terminal: "" | "herdr-app" | "herdr"; subagent_model: string; onboarded: boolean;
  accounts: Account[]; account_default: string }
interface Account { name: string; command: string; config_dir: string }
interface TerminalCheck { herdr_app: ToolState; herdr: ToolState; claude: ToolState; picked: "herdr-app" | "herdr" | null }
interface ToolState { found: boolean; running: boolean; detail: string }   // detail: version or what is wrong, in plain words
```

- `terminal_check() -> TerminalCheck`.
- `record.onboarded`: set by the welcome sheet; treated as set when any space already exists.

## 6. Screens

- **Welcome sheet** (first open only, every step has Skip, plus "Skip all"):
  1. your name; Claude's state (from the existing provider check);
  2. where sessions run (what `terminal_check` found; a link to get Herdr when neither is there);
  3. how you work: three short boxes: "Where do asks reach you?" (→ `update_sources`), "What do you run your work with, and
     where is it?" and "Anything a front desk should always or never do?" (both → `owner_notes`), and an optional folder
     picker "Where are your projects?" (→ `default_folder`);
  4. "Bring in your Herdr sessions?" (opens the bring-in screen).
- **Settings** gains sections: "How I work" (the two texts), "Where sessions run" (the choice, each tool's state, Re-check),
  "Folders" (projects folder, Unpack's own folder, both optional, with what is used when empty), "Editor" (command),
  "Claude logins" (a small table: name, command, config folder; default; all optional), "Bring in my Herdr sessions",
  "Show the welcome again".
- **Bring-in screen**: the list of sessions found (tick boxes; space, tab, state), a choice "Keep my names" / "Tidy the names for me"
  (then an editable table of space and title per session), a switch "Close the old tabs that are idle", and Bring in.
- **New front desk**: when more than one login is set up, a small picker for the login.

## 7. Install by Claude

- `INSTALL.md` at the root, written **to a Claude Code session**: "You are installing Unpack for the person in front of you."
  Check what is there (Windows 10/11, git, Node 20+, Rust, the C++ build tools, WebView2, Claude Code signed in with a Claude
  account, Herdr app or `herdr`); what you may install without asking (through `winget`: git, Node LTS, rustup) and what to
  ask first (the C++ build tools: large download; Herdr: the person's choice); build; run `support/install.ps1`; first open;
  what to tell the person. Then "Updating" (`support/update.ps1`) and "Removing". Every command exact.
- `support/install.ps1` (replaces `install-cli.ps1`, which stays as a thin call to it): pre-flight checks with a plain
  message per missing thing; builds the app and the console command; copies them to `%LOCALAPPDATA%\Unpack` and
  `%LOCALAPPDATA%\Unpack\bin` by rename-then-copy (running sessions hold the old file open); adds `bin` to the user PATH;
  copies the skills; a Start menu shortcut; the pointer file rule in section 1; backs up the database first (keeps five).
  `-SkipBuild` installs what is already built. `support/update.ps1`: `git pull`, then `install.ps1`.
- `README.md`: rewritten top (what Unpack is today: front desks, tasks with a record, sessions in Herdr), requirements,
  "Install: open Claude Code in this folder and say *install Unpack*", then the reference parts kept and corrected
  (data folder, MCP path = `%LOCALAPPDATA%\Unpack\unpack.exe`).
- Scrub: remove every line in tracked files that names the first owner, his email, his folders or his company
  (the sweep found them in `docs/superpowers/specs/2026-11-01-unpack-rename-and-claude-code-design.md`,
  `docs/superpowers/plans/2026-11-01-unpack-rename-and-claude-code.md`, `2026-12-10-record-core.md`,
  `2026-12-10-front-desk-app.md`, `README.md`, `support/install-cli.ps1`). Reword, do not delete whole documents.
- Windows-only code that has a cheap neutral form gets a `cfg` guard now (`taskkill`, the PowerShell launch script) so a
  macOS build is a later, separate job; do not build macOS support in this round.

## Who owns what

| Builder | Owns |
|---|---|
| Rust 3 | sections 1-5 in `src-tauri/**` (+ registering commands) |
| Screens 3 | section 6 in `src/**` (types and API calls are added by the lead first) |
| Docs | section 7: `INSTALL.md`, `support/*.ps1`, `README.md`, the scrub in `docs/**` |
