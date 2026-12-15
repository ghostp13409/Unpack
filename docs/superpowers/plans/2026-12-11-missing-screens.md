# Missing screens: contract between the Rust side and the screens

Adds what the approved screen design showed and the app lacks: Search, Achievements, the type-box on Home,
answer buttons, the "looks like a task" pop-up, "Ask about this", reopening an earlier conversation.

Rust lives in `src-tauri/`, screens in `src/`. Argument names below are the Rust names; `invoke` takes them in camelCase,
as the existing calls in `src/lib/api.ts` do.

## Changed types

```ts
interface Home {            // record_home
  // ...existing fields
  last_checked: string | null;      // ISO time "Check for updates" was last sent, by any front desk
  suggestions: Suggestion[];        // open ones, oldest first
  achievements_waiting: number;     // suggested achievements waiting for a yes
}
interface NeedsYou   { /* existing */ options: string[] }   // answer buttons for a question; [] when none
interface RecordEntry { /* existing */ options: string[] }
interface SessionInfo { /* existing */ can_resume: boolean } // an ended conversation that can be reopened
// desk "update" event body: gains `options?: string[]` (missing on older events)
```

## New types and commands

```ts
interface Suggestion {
  id: string; space: string; title: string; body: string;
  sender: string | null;        // who the item came from, when known
  source_kind: string | null;   // "chat" | "email" | "transcript" | "typed" | null
  created_at: string;
}
suggestion_decide(id: string, add: boolean): string | null   // the new task's slug when added; null when dismissed

type SearchKind = "task" | "ask" | "decision" | "finding" | "progress" | "result" | "question" | "answer" | "checkpoint" | "file" | "source";
interface SearchHit {
  kind: SearchKind; ref_id: string;
  task_id: string | null; slug: string | null; task_title: string; space: string;   // "" when it belongs to no task
  text: string;                 // the matching part, or the whole line when short
  why: string | null;           // decisions
  replaced: string | null;      // the decision this one replaced
  path: string | null;          // files, and messages kept as a file
  sender: string | null;        // messages
  when: string;                 // ISO
}
record_search(query: string, kinds: string[], limit: number): SearchHit[]
// kinds = [] means every kind. An empty query returns the latest items of those kinds (with kinds = [] : decisions and findings).

interface Achievement {
  id: string; task_id: string | null; slug: string | null; task_title: string; space: string;
  title: string; background: string; value: string;
  happened_on: string;          // YYYY-MM-DD
  status: "suggested" | "kept";
  files: RecordFile[];          // the task's files, at most 5: the proof
  messages: number;             // messages kept with the task
}
achievements_list(): Achievement[]                      // newest first; removed ones are not returned
achievement_save(id: string | null, title: string, background: string, value: string, happened_on: string): Achievement
                                                        // id null = add one by hand (kept at once)
achievement_decide(id: string, keep: boolean): void     // keep a suggestion, or remove one (suggested or kept)

record_session(task_id: string, action: "open" | "park" | "done" | "drop" | "resume", session_id?: string): string
// "resume" reopens the earlier conversation `session_id` (a SessionInfo.id with can_resume) in Herdr
```

The `record-changed` event already fires when any of this changes; screens reload on it.

## Behaviour the Rust side adds (no screen work)

- A front desk still called "Front desk N" is renamed from its first message (first line, at most 40 characters);
  "Check for updates" gives "Updates, 11 Dec". Reload the desk list after the first send.
- `unpack ask "<question>" --options "A | B"` gives a question answer buttons.
- `unpack suggest --space S --title T "<the ask>"` makes a suggestion; front desks use it for things the owner did not hand over himself.
- Text constants a front desk understands: "Check for updates" (exists) and "Look for achievements" (new: it suggests achievements with `unpack achieve`).
