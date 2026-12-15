# Unpack — session handoff (2026-11-01, after the rename and Claude Code provider)

Written so a fresh Claude Code session can pick this up without the previous conversation.

## What this is

A Tauri 2 (Rust + React/TypeScript) desktop task tracker named **Unpack** (v0.1.0 shipped under the old name; see the README). The user drops context (Teams .vtt transcripts, .eml emails, .docx, .pdf, .md/.txt, or pasted text) and Claude proposes task operations (create / update / complete / add note) which the user reviews and applies. A deterministic "Up next" ranking drives the Focus view. Two providers reach Claude: **Claude Code** run headlessly (the user's Claude subscription; the default when it is signed in) and an **API key**.

Read these first, in order:
1. `docs/overview.md` — the user's original brief.
2. `docs/superpowers/specs/2026-11-01-unpack-v1-design.md` — the v0.1.0 design.
3. `docs/superpowers/specs/2026-11-01-unpack-rename-and-claude-code-design.md` — the rename, the Claude Code provider, the custom title bar, headless modes, and (addendum) the GitHub, install and task-loading requests.
4. `docs/superpowers/plans/2026-11-01-unpack-rename-and-claude-code.md` — the 12-task plan (9 code tasks, then review, then operational tasks 10–12).
5. `README.md` — how to run, test, build; providers; command line; where data lives.

Process used: superpowers skills (`executing-plans` inline, TDD per task, one fresh whole-branch review at the end). Branch: `feat/v1`, started from `master` at the docs-only commit `98bcfe5`; the v1 work and this work are both on it, unmerged. The git-ignored execution ledger lives under `.superpowers/sdd/`; `git log` is the durable record.

## Hard rule: no company context in the repo

The user's instruction: anything learned from their work context stays in the installed app's database only. Mock data, test fixtures and docs use fictional names (Sam, Alex Morgan, Jordan; Example Org; categories Platform, Observability, Pricing, Cloud, Admin; projects Atlas, Beacon). A denylist and two check scripts live **outside** the repo in the session scratchpad; the final-review and the GitHub steps run them. GitHub receives a single clean snapshot commit, never the local history.

## State

Code tasks 1–9 of the plan are done. Verification at HEAD: `cargo test --lib` 108 passed · `cargo clippy --all-targets -- -D warnings` clean · `npm test` 25 passed · `npm run build` passes. Verified by hand: the Claude Code provider against the real signed-in CLI (gated test `real_cli_test_connection_when_signed_in` and `unpack --probe`), the custom title bar in the real window (no native chrome; close control exits), the Settings provider section in the browser mock.

Done after the final review (2026-11-01 evening): the review's Critical and Important findings fixed as minimal edits (the user asked for no test ceremony after the review); version 0.2.0 built and installed for the current user at `%LOCALAPPDATA%\Unpack\unpack.exe`; the installed app's `--probe` reports the Claude Code provider ready with the user's work Claude account; a clean single-commit snapshot of the tree pushed to a private GitHub repo named Unpack under the user's personal account (default branch `main`; the local branch `snapshot` tracks it; the full history stays local on `feat/v1`); the user's real tasks loaded into the installed app's database from the planning workspace through `unpack --import` (97 tasks, 8 done, 14 in progress) with the proposal files kept outside the repo. Not verified in the installed build: the title bar double-click (handled by Tauri's drag script after the review fix). `feat/v1` is still unmerged into `master`; that decision is the user's.

## MCP server (v0.3.0, 2026-11-02, branch `feat/mcp`)

`unpack --mcp` serves the Model Context Protocol over stdin/stdout (newline-delimited JSON-RPC, hand-written in `src-tauri/src/mcp.rs`, no new dependencies). It exposes every app feature except setting or clearing the API key (secrets stay out of chat) and opening the data folder (a window action): tasks, notes, categories, up next, capture/apply/discard, `apply_operations` (Claude Code's own proposal recorded as an undoable capture, built on `headless::import_response`), activity, undo, settings and the provider check. Shared logic moved out of the Tauri commands into `task_detail`, `run_capture`, `apply_selected`, `capture_summaries` and `headless::probe`. `db::open` sets a 5 s busy timeout because the window and the MCP server write the same database, and the window reloads tasks and settings on focus. Registered for the user with `claude mcp add --scope user unpack -- <exe> --mcp`.

## Rulings worth knowing

- reqwest uses `native-tls` plus `system-proxy` (Windows cert store and proxy settings).
- Claude Code is spawned with `-p --output-format json --json-schema … --system-prompt … --tools "" --no-session-persistence --disable-slash-commands --permission-prompts none --strict-mcp-config`, the user prompt on stdin, `ANTHROPIC_API_KEY`/`ANTHROPIC_AUTH_TOKEN`/`ANTHROPIC_BASE_URL` removed, `CREATE_NO_WINDOW`, 300 s timeout. Never `--bare` (it disables OAuth). PDFs are copied to `<data>/tmp/<uuid>/` and exposed with `--tools Read --add-dir`; the folder is removed after the call and `<data>/tmp` is wiped at launch.
- "Ready" = `claude auth status` with `loggedIn: true` and `authMethod == "claude.ai"`. An npm `claude.cmd` shim is resolved to `node <cli.js>` and node is spawned directly, because Windows cannot pass the quoted schema argument to a batch file (any other batch file fails with a message to set the path to `claude.exe`); the native `claude.exe` is what this PC has.
- `compute_status(settings, has_key)` takes a settings snapshot so no DB lock is held across the probe.
- Headless modes write JSON to `--out` because the release exe is a GUI-subsystem binary with no console.
- Browser mock mode (`src/lib/mockApi.ts`) is active only when `__TAURI_INTERNALS__` is absent.
- Keyboard: pure logic in `src/hooks/shortcuts.ts`, DOM glue in `useShortcuts.ts`; J/K cursor is `cursorId` in the store.

## How to run

```
npm install
npm run dev            # browser preview with mock data (no Rust needed)
npm run tauri dev      # real app; kill anything on port 5173 first (strictPort)
npm test               # vitest
cd src-tauri && cargo test --lib && cargo clippy --all-targets -- -D warnings
npm run tauri build    # installers under src-tauri/target/release/bundle/
```

Gotchas learned: the Bash tool in this harness truncates long heredocs (roughly >6 KB) and Python heredocs choke on backslash escapes, so patch scripts are written with the Write tool (raw strings) and run from the scratchpad. `keyring` 4 uses feature `windows-native-keyring-store`; `reqwest` 0.13 needs `system-proxy` listed explicitly when `default-features = false`. httpmock 0.9 renamed `json_body_partial` to `json_body_includes`. Taking `&lock(&state)?` needs `&*lock(&state)?`. Vite binds `[::1]:5173` only, so use `http://localhost:5173`. Stopping a background `npm run dev` task does not kill node; kill the PID on port 5173. A screen capture of the real window works from PowerShell (`CopyFromScreen`) and the PNG can be viewed with the Read tool.

## Rewards and autostart (v0.4.0, 2026-11-08, branch `feat/rewards-autostart`)

Spec `docs/superpowers/specs/2026-11-08-rewards-and-autostart-design.md`, plan `docs/superpowers/plans/2026-11-08-rewards-and-autostart.md`.

- Tiered celebrations (subtask tick, task confetti + chime, big task balloons + chord) with 10s combos; one store path, `toggleDone(id, origin?, next?)`, used by every user completion (list checkbox, `D`, detail sub-task checkbox, detail Status select). Pure logic in `src/lib/celebrate/decide.ts`; effects in `fx.ts` (canvas) and `sound.ts` (Web Audio, no files).
- Finishing the last open subtask auto-completes the parent; un-checking a subtask reopens a done parent. UI-only rule: AI/MCP changes neither celebrate nor cascade.
- Stats chip in the title bar (`StatsChip.tsx`, `src/store/stats.ts`): workday streak (weekends skipped), today, best, Mon–Fri week chart; weekly recap line in Activity. All derived from `completed_at`, no schema change.
- Settings: `sounds`, `animations` (default true, stored as "true"/"false"); "Start Unpack when Windows starts" via `tauri-plugin-autostart`, registered with no args, state read from the plugin.
- Verified: unit tests, headless browser run against the mock API, and the dev build's real window over the WebView2 debug port (autostart adds/removes the HKCU Run entry).
- Known: the Focus strip's "done this week" counts the last 7 days while the stats popover counts Mon–Sun.

**v0.4.1 (2026-11-08): in-app autostart removed.** The installed v0.4.0 exe was quarantined by Microsoft Defender as `Behavior:Win32/Persistence.A!ml`. That is an ML behaviour detection on an unsigned exe writing the HKCU Run key. Defender also killed every `unpack.exe` (including the `--mcp` servers), removed the Start menu and Desktop shortcuts, and removed the uninstall entry. `tauri-plugin-autostart` is reverted, and Settings → Startup now tells the user to add a shortcut in `shell:startup` themselves. Only bring an in-app toggle back if the exe is code-signed or allowed by IT. Never add Defender exclusions on the user's behalf.

**v0.4.2 (2026-11-13): visible tick and a pitch ceiling.** Open-only lists (Focus, Tasks without Show done) used to drop a completed row at once, so the checkbox's tick was never seen. The store now keeps ids completed from the UI in `lingering` for `LINGER_MS` (1 s); the lists keep showing them, and the row fades out from 700 ms. Up next is not refreshed while a row lingers (not by `patchTask`, nor by the window-focus `loadAll`); the linger timer refreshes it afterwards. The tick is an inline SVG drawn in with a stroke-dash animation, and done rows dim their text, not the checkbox. Combo pitch now tops out at +5 semitones (`MAX_CHIME_LIFT` in `sound.ts`).

**v0.4.3 (2026-11-13): subtasks celebrate too.** The user's real data is mostly subtasks (they appear as ordinary rows in Focus and Tasks), and the subtask tier used to play only a quiet tick with no visuals, so completions looked uncelebrated. Now a subtask gets a smaller confetti burst (45 pieces, power 0.85) plus the task chime, and the combo label shows for every tier. The tick sound is gone. Tests in `src/lib/celebrate/index.test.ts`.

## The record and the `unpack` command (2026-12-10, branch `feat/record`)

Step 1 of making Unpack the home of all work, not only a to-do list. Plan: `docs/superpowers/plans/2026-12-10-record-core.md`. **This branch is local only; do not push it.**

- **Schema v2** (`record/schema.rs`): new tables `spaces`, `sessions`, `entries`, `sources`, `files`, `watches`, `achievements`, `worktrees`, search table `record_fts`; new task columns `space_id`, `work_state`, `stands`, `next_step`, `slug`. The migration runs on every open and is safe to repeat, because an older installed app writes `schema_version` back to 1.
- **Console command** `unpack` = `src/bin/unpack-cli.rs` → `cli.rs`. Installed by `support/install-cli.ps1` to `%LOCALAPPDATA%\Unpack\bin\unpack.exe` (rename-then-copy, because sessions keep it running).
- **Sessions** (`record/session.rs`, `record/herdr.rs`): one Herdr tab per task, started with `claude --settings <data>/task-settings.json`, which carries the two hooks (`unpack hook session-start` hands over the brief; `unpack hook stop` asks for a checkpoint after 5+ tool calls with nothing saved, and hands over a waiting message). No global Claude settings are changed. `Herdr` is a trait; tests use `FakeHerdr`.
- **No background service.** Idle sessions are parked by a throttled sweep (every 10 minutes at most) that runs inside `status`, `inbox` and every `wait` loop.
- **Skills** in `support/skills` (front desk, right-size), copied to `~/.claude/skills` by the installer.
- Tests never touch the real database: in-memory, or `UNPACK_DATA_DIR`.
- Next: step 2, the front desk inside the app (chat screen, Home row of front desks, task page, Simple/Detailed switch). It gets its own plan.

## The front desk in the app (v0.5.0, 2026-12-10, branch `feat/front-desk`)

Step 2. Contract both halves were built against: `docs/superpowers/plans/2026-12-10-front-desk-app.md`. **Local only; do not push.**

- **One `claude -p` streaming process per front desk** (`desk/host.rs`, arguments in `desk/launch.rs`): `--input-format stream-json --output-format stream-json`, `--session-id` first, `--resume` after, so a chat survives an app restart. Events are stored in `desk_events` and sent to the screen as `desk-event`. Stop is the stream's interrupt request.
- **Permissions** go through `unpack.exe --mcp-desk` (`desk/mcp_desk.rs`, one tool, `approve`), named with `--permission-prompt-tool`. It parks a row in `desk_permissions` and polls it; the chat shows a card and writes the answer. A command line made only of `unpack` commands is allowed at once (`permission::only_unpack`); a shell tool is never allowed for good.
- **Updates cost no turn.** A 2-second poller (`desk/poll.rs`) takes undelivered desk-side entries for tasks whose `desk_id` is an open desk and shows them as cards; their text goes at the top of the owner's next turn. The same poller fires `record-changed` when the database changed and runs the throttled sweep.
- **Read side** in `record_view.rs` (`record_home`, `record_task`, `read_file`, …). Screens: `HomeView`, `DesksView`, `TaskPage`, `FilePanel`; the event → conversation fold is `src/lib/chat/model.ts` (pure, tested).
- **Trials:** the window honours `UNPACK_DATA_DIR` too. To drive the real window, start it with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` and talk to that port.
- **Installing a new exe:** Claude Code sessions keep `unpack.exe --mcp` running from the install folder, so rename the old exe and copy the new one in; do not run the installer over it.
- Claude Code on Windows runs commands through either shell tool, so every allow rule exists for `Bash` and `PowerShell`.
- Next: step 3 (move the open sessions into the record, needs the owner's go-ahead on the day), step 4 (suggested-task pop-up, saved proof), step 5 (achievements, search screen).
