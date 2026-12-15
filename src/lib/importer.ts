/** Logic for the bring-in screen: what is ticked, what the names are, the line after bringing in. */
import type { ImportCandidate, ImportDone, ImportItem, ImportName } from "./types";

export type NameMode = "keep" | "tidy";

/** Everything is ticked to start with. */
export const allTerminals = (list: ImportCandidate[]): string[] => list.map((c) => c.terminal);

/** Keeps the ticks that still point at a session in the list (after the list is read again). */
export const stillThere = (ticked: string[], list: ImportCandidate[]): string[] =>
  ticked.filter((t) => list.some((c) => c.terminal === t));

export const toggle = (ticked: string[], terminal: string): string[] =>
  ticked.includes(terminal) ? ticked.filter((t) => t !== terminal) : [...ticked, terminal];

/** The names as Herdr has them: its space and its tab. */
export const keepNames = (c: ImportCandidate): ImportItem => ({ terminal: c.terminal, space: c.herdr_space, title: c.tab });

/** What was asked of the model: the ticked sessions, named as Herdr names them. */
export const toNameRequest = (list: ImportCandidate[], ticked: string[]): ImportItem[] =>
  list.filter((c) => ticked.includes(c.terminal)).map(keepNames);

/** The tidy names by terminal; empty answers fall back to Herdr's own name. */
export function mergeTidy(list: ImportCandidate[], tidy: ImportName[], edited: Record<string, ImportItem> = {}): Record<string, ImportItem> {
  const out: Record<string, ImportItem> = { ...edited };
  for (const n of tidy) {
    const c = list.find((x) => x.terminal === n.terminal);
    if (!c) continue;
    const base = keepNames(c);
    out[n.terminal] = { terminal: n.terminal, space: n.space.trim() || base.space, title: n.title.trim() || base.title };
  }
  return out;
}

/** What is sent to bring in: the ticked sessions, with the tidy (or edited) names when that mode is on. */
export function buildItems(list: ImportCandidate[], ticked: string[], mode: NameMode, tidy: Record<string, ImportItem>): ImportItem[] {
  return list
    .filter((c) => ticked.includes(c.terminal))
    .map((c) => {
      const base = keepNames(c);
      if (mode === "keep") return base;
      const t = tidy[c.terminal];
      return t ? { terminal: c.terminal, space: t.space.trim() || base.space, title: t.title.trim() || base.title } : base;
    });
}

/** True when a ticked session has no tidy name yet. */
export const needsTidy = (list: ImportCandidate[], ticked: string[], tidy: Record<string, ImportItem>): boolean =>
  list.some((c) => ticked.includes(c.terminal) && !tidy[c.terminal]);

/** "Brought in 6. 2 are still working and were left open: loader fix, alerts" */
export function doneLine(done: ImportDone): string {
  const head = `Brought in ${done.added}.`;
  const n = done.left_working.length;
  if (n === 0) return head;
  const verb = n === 1 ? "is still working and was left open" : "are still working and were left open";
  return `${head} ${n} ${verb}: ${done.left_working.join(", ")}`;
}

export const statusWord = (s: ImportCandidate["status"]): string => (s === "working" ? "Working" : s === "blocked" ? "Stuck" : "Idle");
export const statusTone = (s: ImportCandidate["status"]): string => (s === "working" ? "run" : s === "blocked" ? "you" : "idle");
