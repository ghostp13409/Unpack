# Schedules (v0.9.0): build contract

Things a front desk does by itself at set times: "every morning check for updates", "every hour look at my chat and email".
Schedules run only while Unpack is open. That is accepted; do not build anything that runs with the app closed.

Global rules as in `2026-12-15-refinements.md`.

## Data

```
schedules(id TEXT PRIMARY KEY, desk_id TEXT, title TEXT NOT NULL, prompt TEXT NOT NULL,
          kind TEXT NOT NULL,            -- 'every' | 'daily'
          every_minutes INTEGER,         -- kind 'every': 5 or more
          at TEXT,                       -- kind 'daily': 'HH:MM' local time
          days TEXT NOT NULL DEFAULT '', -- kind 'daily': '' = every day, else ISO weekday numbers '1,2,3,4,5'
          state TEXT NOT NULL DEFAULT 'on',   -- 'on' | 'off' | 'suggested'
          last_run_at TEXT, last_status TEXT, next_run_at TEXT, created_at TEXT NOT NULL)
```

## Console (for front desks)

```
unpack schedule suggest --title "<short name>" (--every 30m|2h | --daily 08:30 [--weekdays]) "<what to do each time>"
unpack schedule list
```

`suggest` stores it as `suggested` for the desk in env `UNPACK_DESK`; the app then asks the owner (a pop-up like
"looks like a task": "New schedule: <title>, <when in words>" with Add and No). Nothing runs before the owner's yes.
Front desk rule added: "When the owner asks for something to happen regularly (every morning, every hour, after each
meeting), offer it with `unpack schedule suggest`. Do not promise to remember it yourself."

## Running

- The app's two-second look checks for due schedules at most every 20 seconds: `state = 'on'` and `next_run_at <= now`.
- A run sends one turn to the schedule's front desk: the text `<prompt>`, stored as a `user` event whose body also carries
  `scheduled: "<title>"` so the chat can mark it. The desk's own rules and approvals apply as for a typed message.
- The desk is closed or gone → the most recently used open desk; none → a new desk named "Schedules".
- The desk is working → try again on the next check (do not skip, do not queue twice).
- The desk is open in Herdr → paste the prompt into its terminal when it is idle.
- After sending: `last_run_at = now`, `last_status = "sent"` (or the error text), `next_run_at` = the next time.
- `next_run` (pure function, tested): `every` → last run (or now) + minutes; `daily` → the next local `at` on an allowed day.
- When the app starts: an `every` schedule runs next at now + its minutes (no burst of missed runs); a `daily` one whose
  time has passed today and that has not run today runs once now.

## Commands and types

```ts
interface Schedule { id: string; desk_id: string | null; desk_name: string | null; title: string; prompt: string;
  kind: "every" | "daily"; every_minutes: number | null; at: string | null; days: number[];
  state: "on" | "off" | "suggested"; last_run_at: string | null; last_status: string | null; next_run_at: string | null;
  when: string }                      // in words: "Every hour", "Weekdays at 8:30"
interface ScheduleDraft { id: string | null; desk_id: string | null; title: string; prompt: string;
  kind: "every" | "daily"; every_minutes: number | null; at: string | null; days: number[]; on: boolean }
```

| Command | Arguments | Returns |
|---|---|---|
| `schedule_list` | – | `Schedule[]` (suggested ones included) |
| `schedule_save` | `draft` | `Schedule` |
| `schedule_delete` | `id` | – |
| `schedule_decide` | `id`, `add` | – (a suggested one becomes `on`, or is removed) |
| `schedule_run` | `id` | – (run it now) |

`record-changed` fires when schedules change. `Home` gains `schedule_suggestions: Schedule[]`.

## Screens

- **Schedules** on the rail (clock icon): one row per schedule: title, when in words, which front desk, last run, an on/off
  switch, and on hover Run now / Edit / Delete. "New schedule" opens a small form: name, what to do each time (a text box),
  when ("Every [n] [minutes | hours]" / "Every day at [time]" / "Weekdays at [time]"), which front desk. A quiet line under
  the title: "Schedules run while Unpack is open."
- **Front desks screen:** a small clock button in the desk's header with the count of its schedules; it opens a fold that
  lists them (title, when, switch) with "Add". Closed by default.
- **Chat:** a turn that came from a schedule shows a small "Scheduled: <title>" label instead of looking typed.
- **Pop-up** for a suggested schedule, and the same item in the Needs you drawer.
- What's new gains the 0.9.0 entry.
