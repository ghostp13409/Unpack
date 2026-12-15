/** Pure helpers for schedules: the sheet's fields to a draft and back, checks, words. No React. */
import { whenShort } from "./record";
import type { Schedule, ScheduleDraft } from "./types";

export const MIN_MINUTES = 5;
export const WEEKDAYS = [1, 2, 3, 4, 5];
/** The select value for "Whichever I used last" (the draft then has no desk). */
export const LAST_USED = "";

export type WhenMode = "every" | "daily" | "weekdays";

/** What the sheet edits. Numbers and times stay text until saved. */
export interface ScheduleFields {
  title: string;
  prompt: string;
  mode: WhenMode;
  /** Mode "every": the number, and what it counts. */
  n: string;
  unit: "minutes" | "hours";
  /** Modes "daily" and "weekdays": "HH:MM". */
  at: string;
  /** A desk id, or LAST_USED. */
  deskId: string;
  on: boolean;
}

export function emptyFields(deskId: string = LAST_USED): ScheduleFields {
  return { title: "", prompt: "", mode: "every", n: "1", unit: "hours", at: "08:30", deskId, on: true };
}

export function fieldsFromSchedule(s: Schedule): ScheduleFields {
  const base = { title: s.title, prompt: s.prompt, deskId: s.desk_id ?? LAST_USED, on: s.state !== "off" };
  if (s.kind === "every") {
    const m = s.every_minutes ?? 60;
    const hours = m >= 60 && m % 60 === 0;
    return { ...base, mode: "every", n: String(hours ? m / 60 : m), unit: hours ? "hours" : "minutes", at: "08:30" };
  }
  const weekdays = s.days.length === 5 && WEEKDAYS.every((d) => s.days.includes(d));
  return { ...base, mode: weekdays ? "weekdays" : "daily", n: "1", unit: "hours", at: s.at ?? "08:30" };
}

const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

/** The minutes the "Every n ..." choice stands for, or null when it is not a whole number of 1 or more. */
function everyMinutes(f: ScheduleFields): number | null {
  const n = Number(f.n.trim());
  if (!f.n.trim() || !Number.isInteger(n) || n < 1) return null;
  return f.unit === "hours" ? n * 60 : n;
}

/** The first thing wrong with the sheet, in plain words, or null when it can be saved. */
export function validateFields(f: ScheduleFields): string | null {
  if (!f.title.trim()) return "Give it a name.";
  if (!f.prompt.trim()) return "Say what to do each time.";
  if (f.mode === "every") {
    const m = everyMinutes(f);
    if (m === null) return "Use a whole number, 1 or more.";
    if (m < MIN_MINUTES) return `The shortest is every ${MIN_MINUTES} minutes.`;
  } else if (!TIME.test(f.at)) {
    return "Pick a time.";
  }
  return null;
}

/** Sheet to draft. Call only when `validateFields` is null. `id` is null for a new schedule. */
export function draftFromFields(f: ScheduleFields, id: string | null = null): ScheduleDraft {
  const common = { id, desk_id: f.deskId === LAST_USED ? null : f.deskId, title: f.title.trim(), prompt: f.prompt.trim(), on: f.on };
  if (f.mode === "every") return { ...common, kind: "every", every_minutes: everyMinutes(f), at: null, days: [] };
  return { ...common, kind: "daily", every_minutes: null, at: f.at, days: f.mode === "weekdays" ? [...WEEKDAYS] : [] };
}

const DAY_NAMES = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** "08:30" is "8:30". */
export function timeWords(at: string | null): string {
  if (!at) return "";
  const [h, m] = at.split(":");
  return `${Number(h)}:${m ?? "00"}`;
}

/** "Every hour", "Every 2 hours", "Every 45 minutes", "Every day at 8:30", "Weekdays at 8:30", "Mon, Wed at 9:00". */
export function whenWords(s: Pick<Schedule, "kind" | "every_minutes" | "at" | "days">): string {
  if (s.kind === "every") {
    const m = s.every_minutes ?? 0;
    if (m >= 60 && m % 60 === 0) return m === 60 ? "Every hour" : `Every ${m / 60} hours`;
    return m === 1 ? "Every minute" : `Every ${m} minutes`;
  }
  const time = timeWords(s.at);
  if (s.days.length === 0 || s.days.length === 7) return `Every day at ${time}`;
  if (s.days.length === 5 && WEEKDAYS.every((d) => s.days.includes(d))) return `Weekdays at ${time}`;
  const names = s.days
    .slice()
    .sort((a, b) => a - b)
    .map((d) => DAY_NAMES[d - 1])
    .filter(Boolean)
    .join(", ");
  return `${names} at ${time}`;
}

/** The last run as a short time, or "Not run yet". */
export function lastRunWords(s: Pick<Schedule, "last_run_at">, now: Date = new Date()): string {
  return s.last_run_at ? whenShort(s.last_run_at, now) || "Not run yet" : "Not run yet";
}

/** Which front desk, for a row. */
export function deskWords(s: Pick<Schedule, "desk_id" | "desk_name">): string {
  return s.desk_id && s.desk_name ? s.desk_name : "Whichever I used last";
}

/** The ones the owner can see in the list: not the suggested ones. */
export const activeSchedules = (list: Schedule[]): Schedule[] => list.filter((s) => s.state !== "suggested");
export const suggestedSchedules = (list: Schedule[]): Schedule[] => list.filter((s) => s.state === "suggested");
/** The schedules that send to one desk. */
export const forDesk = (list: Schedule[], deskId: string): Schedule[] => activeSchedules(list).filter((s) => s.desk_id === deskId);

/** "New schedule: Morning check, Weekdays at 8:30" for the pop-up and the drawer. */
export function suggestionText(s: Pick<Schedule, "title" | "when">): string {
  return `New schedule: ${s.title}, ${s.when}`;
}

/** The oldest suggested schedule not closed in this run of the app; one at a time. */
export function schedulePopup(list: Schedule[], closed: ReadonlySet<string>): { current: Schedule; index: number; total: number } | null {
  const left = list.filter((s) => !closed.has(s.id));
  return left.length ? { current: left[0], index: 1, total: left.length } : null;
}
