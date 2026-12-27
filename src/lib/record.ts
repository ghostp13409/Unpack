/** Small pure helpers for the record screens (Home, task page). */
import type { Home, HomeSpace, HomeTask, Life, NeedsYou, OverviewTask, SessionState, Status, Task, WorkState } from "./types";

export type Tone = "you" | "run" | "park" | "done" | "new" | "idle";

/** What a card or row says about a task. Only the fields that matter, so a plain to-do can use it too. */
export interface StateInput {
  status: Status;
  work_state: WorkState;
  open_questions?: number;
  blocked?: boolean;
  on_hold?: boolean;
  life?: Life;
  starting?: boolean;
}

export function taskState(t: StateInput): { label: string; tone: Tone } {
  if (t.status === "done") return { label: "Done", tone: "done" };
  if (t.status === "dropped") return { label: "Dropped", tone: "done" };
  if (t.work_state === "needs_you" || (t.open_questions ?? 0) > 0 || t.blocked) return { label: "Needs you", tone: "you" };
  if (t.starting) return { label: "Starting", tone: "run" };
  if (t.on_hold || t.life === "on_hold") return { label: "On hold", tone: "park" };
  if (t.life === "abandoned") return { label: LIFE_LABEL.abandoned, tone: "idle" };
  if (t.work_state === "running") return { label: "Running", tone: "run" };
  if (t.work_state === "parked") return { label: "Parked", tone: "park" };
  if (t.status === "todo") return { label: "Not started", tone: "new" };
  return { label: "No session", tone: "idle" };
}

/**
 * Whether a task offers the Start button: it was never started, or the last try failed.
 * While a start is under way with nothing wrong, there is nothing to press.
 */
export function canStart(t: { status: Status; work_state: WorkState; starting: boolean; start_error: string | null }): boolean {
  if (t.status === "done" || t.status === "dropped") return false;
  if (t.start_error) return true;
  return !t.starting && t.status === "todo" && t.work_state === "none";
}

/** Plain names for the life of a task. */
export const LIFE_LABEL: Record<Life, string> = {
  active: "Active",
  waiting: "Waiting",
  on_hold: "On hold",
  done: "Done",
  abandoned: "Not touched for a week",
  dropped: "Dropped",
};

const LIFE_TONE: Record<Life, Tone> = { active: "run", waiting: "you", on_hold: "park", done: "done", abandoned: "idle", dropped: "done" };

/** The chip for a life, for rows that only know the life (All work, archived tasks). */
export function lifeChip(life: Life): { label: string; tone: Tone } {
  return { label: LIFE_LABEL[life], tone: LIFE_TONE[life] };
}

/** The task needs the owner: a question, or a session stuck in its terminal. */
export function needsYou(t: HomeTask): boolean {
  return t.status !== "done" && t.status !== "dropped" && (t.work_state === "needs_you" || t.open_questions > 0 || t.blocked);
}

/** A session is working on it and it does not need the owner. */
export function isRunning(t: HomeTask): boolean {
  return t.status !== "done" && t.status !== "dropped" && !needsYou(t) && !t.on_hold && t.work_state === "running";
}

/** Not finished: the work still counts. */
export function isOpenTask(t: { status: Status }): boolean {
  return t.status !== "done" && t.status !== "dropped";
}

/** The count line of a space card: "2 running · 1 needs you · 5 open"; "Nothing open" when there is none. */
export function spaceCountLine(tasks: HomeTask[]): string {
  const open = tasks.filter(isOpenTask).length;
  if (open === 0) return "Nothing open";
  const running = tasks.filter(isRunning).length;
  const needs = tasks.filter(needsYou).length;
  return [running ? `${running} running` : null, needs ? `${needs} needs you` : null, `${open} open`].filter(Boolean).join(" \u00b7 ");
}

/** The dot of a space card: something needs you, else something runs, else quiet. */
export function spaceTone(tasks: HomeTask[]): "you" | "run" | "idle" {
  if (tasks.some(needsYou)) return "you";
  if (tasks.some(isRunning)) return "run";
  return "idle";
}

/** Spaces for Home: Simple leaves out a space with nothing open. */
export function homeSpaces(spaces: HomeSpace[], detailed: boolean): HomeSpace[] {
  return spaces.filter((s) => detailed || s.tasks.some(isOpenTask));
}

/** Titles of what is running in a space, for Detailed. */
export function runningTitles(tasks: HomeTask[]): string[] {
  return tasks.filter(isRunning).map((t) => t.title);
}

/** The newest update among a space's tasks (ISO), or null. */
export function lastUpdate(tasks: HomeTask[]): string | null {
  let best: string | null = null;
  for (const t of tasks) if (!best || Date.parse(t.updated_at) > Date.parse(best)) best = t.updated_at;
  return best;
}

/** What waits for the owner: items, "looks like a task" suggestions and suggested schedules. */
export function needsYouCount(home: Pick<Home, "needs_you" | "suggestions" | "schedule_suggestions" | "listener_suggestions"> | null | undefined): number {
  return home ? home.needs_you.length + home.suggestions.length + (home.schedule_suggestions?.length ?? 0) + (home.listener_suggestions?.length ?? 0) : 0;
}

/** Entry ids of the cards that have waited more than a week: what "Clear older than a week" dismisses. */
export function olderThanAWeek(items: Pick<NeedsYou, "entry_id" | "created_at">[], now: number = Date.now()): string[] {
  return items.filter((x) => now - Date.parse(x.created_at) > 7 * 86_400_000).map((x) => x.entry_id);
}

/** "3 things need you" / "1 thing needs you". */
export function needsYouLine(n: number): string {
  return n === 1 ? "1 thing needs you" : `${n} things need you`;
}

/** The quiet line under the space cards: "12 active · 3 waiting · ..."; zero counts are left out. */
export function allWorkLine(counts: Record<Life, number> | undefined): string {
  if (!counts) return "";
  const order: Life[] = ["active", "waiting", "on_hold", "done", "abandoned"];
  const text: Record<Life, string> = { active: "active", waiting: "waiting", on_hold: "on hold", done: "done", abandoned: "not touched for a week", dropped: "dropped" };
  return order.filter((l) => counts[l] > 0).map((l) => `${counts[l]} ${text[l]}`).join(" \u00b7 ");
}

/** "3 of 5" and the share done, for the thin steps bar; null when the task has no steps. */
export function stepsOf(t: { steps_done: number; steps_total: number }): { text: string; share: number } | null {
  if (t.steps_total <= 0) return null;
  return { text: `${t.steps_done} of ${t.steps_total}`, share: Math.min(1, t.steps_done / t.steps_total) };
}

export interface SpaceSections {
  /** Needs you first, then running, then the rest by last update. */
  main: HomeTask[];
  /** On hold and not touched for a week. */
  quiet: HomeTask[];
  /** Done in the last day. */
  doneLately: HomeTask[];
}

const DAY_MS = 86_400_000;
const newest = (a: HomeTask, b: HomeTask) => Date.parse(b.updated_at) - Date.parse(a.updated_at);

/** The order of task cards on a space page. Dropped and older done tasks are left out. */
export function spaceSections(tasks: HomeTask[], now: Date): SpaceSections {
  const main: HomeTask[] = [];
  const quiet: HomeTask[] = [];
  const doneLately: HomeTask[] = [];
  for (const t of tasks) {
    if (t.status === "dropped") continue;
    if (t.status === "done") {
      if (now.getTime() - Date.parse(t.updated_at) <= DAY_MS) doneLately.push(t);
      continue;
    }
    if (!needsYou(t) && (t.life === "on_hold" || t.life === "abandoned" || t.on_hold)) quiet.push(t);
    else main.push(t);
  }
  const rank = (t: HomeTask) => (needsYou(t) ? 0 : isRunning(t) ? 1 : 2);
  main.sort((a, b) => rank(a) - rank(b) || newest(a, b));
  quiet.sort(newest);
  doneLately.sort(newest);
  return { main, quiet, doneLately };
}

export interface OverviewFilter {
  /** One life, or null for all. */
  life: Life | null;
  /** Include archived tasks. */
  archived: boolean;
  query: string;
}

/** The rows the All work page lists, newest work first. */
export function filterOverview(rows: OverviewTask[], f: OverviewFilter): OverviewTask[] {
  const q = f.query.trim().toLowerCase();
  return rows
    .filter((r) => (f.archived || !r.archived) && (!f.life || r.life === f.life))
    .filter((r) => !q || `${r.title} ${r.space} ${r.stands ?? ""}`.toLowerCase().includes(q))
    .sort((a, b) => Date.parse(b.last_worked_at) - Date.parse(a.last_worked_at));
}

/** How many tasks there are in each life, among the rows the archived switch lets in. */
export function overviewCounts(rows: OverviewTask[], archived: boolean): Record<Life, number> {
  const counts: Record<Life, number> = { active: 0, waiting: 0, on_hold: 0, done: 0, abandoned: 0, dropped: 0 };
  for (const r of rows) if (archived || !r.archived) counts[r.life] += 1;
  return counts;
}

export interface TodoRow {
  task: Task;
  chip: { label: string; tone: Tone };
  done: number;
  total: number;
  /** Running, or needs the owner. */
  hot: boolean;
}

export interface TodoGroup {
  key: string;
  label: string;
  rows: TodoRow[];
  /** Open at first: something in it runs or needs the owner. */
  open: boolean;
}

export const OTHER_TODOS = "Other to-dos";

const STATUS_CHIP: Record<Status, { label: string; tone: Tone }> = {
  todo: { label: "To do", tone: "new" },
  in_progress: { label: "In progress", tone: "idle" },
  done: { label: "Done", tone: "done" },
  dropped: { label: "Dropped", tone: "done" },
};

/**
 * The Tasks screen: top-level tasks grouped by space (the order Home has them), then "Other to-dos" for tasks with
 * no space. Done tasks are left out unless `showDone` (or just ticked, in `keep`). A group is open at first only when
 * something in it runs or needs the owner.
 */
export function groupTodos(
  tasks: Task[],
  spaces: HomeSpace[],
  overview: OverviewTask[] | null,
  opts: { showDone: boolean; query: string; keep?: string[] },
): TodoGroup[] {
  const q = opts.query.trim().toLowerCase();
  const homeTask = new Map<string, HomeTask>();
  const spaceOf = new Map<string, string>();
  for (const s of spaces)
    for (const t of s.tasks) {
      homeTask.set(t.id, t);
      spaceOf.set(t.id, s.name);
    }
  const overviewOf = new Map<string, OverviewTask>();
  for (const o of overview ?? []) {
    overviewOf.set(o.id, o);
    spaceOf.set(o.id, o.space);
  }

  const order = spaces.map((s) => s.name);
  for (const o of overview ?? []) if (!order.includes(o.space)) order.push(o.space);
  const byGroup = new Map<string, TodoRow[]>();

  for (const task of tasks) {
    if (task.parent_id !== null || task.status === "dropped") continue;
    if (task.status === "done" && !opts.showDone && !opts.keep?.includes(task.id)) continue;
    const space = spaceOf.get(task.id) ?? OTHER_TODOS;
    if (q && !`${task.title} ${space}`.toLowerCase().includes(q)) continue;
    const kids = tasks.filter((k) => k.parent_id === task.id && k.status !== "dropped");
    const home = homeTask.get(task.id);
    const over = overviewOf.get(task.id);
    const chip = task.status === "done" ? STATUS_CHIP.done : home ? taskState(home) : over ? lifeChip(over.life) : STATUS_CHIP[task.status];
    const row: TodoRow = { task, chip, done: kids.filter((k) => k.status === "done").length, total: kids.length, hot: chip.tone === "run" || chip.tone === "you" };
    byGroup.set(space, [...(byGroup.get(space) ?? []), row]);
  }

  const groups: TodoGroup[] = [];
  for (const name of [...order, OTHER_TODOS]) {
    const rows = byGroup.get(name);
    if (!rows?.length) continue;
    groups.push({ key: name, label: name, rows, open: rows.some((r) => r.hot) });
  }
  return groups;
}

const WEEK_MS = 7 * 86_400_000;

/** Simple: open tasks. Detailed: also parked tasks and tasks done in the last 7 days. */
export function homeTasks(tasks: HomeTask[], detailed: boolean, now: Date): HomeTask[] {
  return tasks.filter((t) => {
    if (t.status === "dropped") return false;
    if (t.status === "done") return detailed && now.getTime() - Date.parse(t.updated_at) <= WEEK_MS;
    if (t.work_state === "parked" && t.open_questions === 0) return detailed;
    return true;
  });
}

export function sessionLabel(s: SessionState | null): string {
  return s ? `Session ${s}` : "No session";
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function clock(d: Date): string {
  const h = d.getHours();
  return `${h % 12 === 0 ? 12 : h % 12}:${String(d.getMinutes()).padStart(2, "0")} ${h < 12 ? "AM" : "PM"}`;
}

function daysAgo(d: Date, now: Date): number {
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  return Math.round((day(now) - day(d)) / 86_400_000);
}

/** "9:05 AM" today, "Yesterday 4:30 PM", else "Dec 1". */
export function whenShort(iso: string, now: Date = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const diff = daysAgo(d, now);
  if (diff === 0) return clock(d);
  if (diff === 1) return `Yesterday ${clock(d)}`;
  return `${MONTHS[d.getMonth()]} ${d.getDate()}`;
}

/** Like whenShort but without the time on older days, for tight lists. */
export function whenTiny(iso: string, now: Date = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return daysAgo(d, now) === 1 ? "Yesterday" : whenShort(iso, now);
}

/** One line of plain text from markdown, for previews; the fixed Check for updates text gets its button name. */
export function plainLine(text: string): string {
  if (text.trim() === CHECK_FOR_UPDATES) return "Check for updates";
  const line = text.split("\n").find((l) => l.trim()) ?? "";
  return line
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^\s*(#{1,6}\s+|[-*+]\s+|>\s*|\d+\.\s+)/, "")
    .replace(/(\*\*|__|`)/g, "")
    .trim();
}

/** The short message the Check for updates button sends; the front desk's rules say what to do with it. */
export const CHECK_FOR_UPDATES = "Check for updates";

/** The short message the Look for more button on Achievements sends. */
export const LOOK_FOR_ACHIEVEMENTS = "Look for achievements";

/** "1:10 pm" today, "yesterday 9:30 am", else "1 Dec, 9:30 am"; "" when unknown. */
export function lastCheckedLabel(iso: string | null, now: Date = new Date()): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const h = d.getHours();
  const time = `${h % 12 === 0 ? 12 : h % 12}:${String(d.getMinutes()).padStart(2, "0")} ${h < 12 ? "am" : "pm"}`;
  const diff = daysAgo(d, now);
  if (diff <= 0) return time;
  if (diff === 1) return `yesterday ${time}`;
  return `${d.getDate()} ${MONTHS[d.getMonth()]}, ${time}`;
}

/** The start of a message to a front desk about one task. The owner types the rest. */
export const askAboutText = (title: string, slug: string) => `About "${title}" (${slug}): `;

/** Answer buttons from the back end, tidied: trimmed, no blanks, no repeats. */
export function cleanOptions(options: string[] | undefined | null): string[] {
  const out: string[] = [];
  for (const o of options ?? []) {
    const t = o.trim();
    if (t && !out.includes(t)) out.push(t);
  }
  return out;
}

/** The short line after a message to a task, from what the back end says it did. */
export function tellNotice(done: string): string {
  const d = done.trim().toLowerCase();
  if (d === "nudged") return "Sent. The session has been told.";
  if (d === "opened") return "Sent. A session is opening for it.";
  return done.trim() ? `Sent. ${done.trim()}` : "Sent.";
}
