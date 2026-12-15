/** Pure helpers for the list of front desks. */
import type { Desk } from "./types";

export interface DeskGroup {
  label: "Today" | "Yesterday" | "Earlier";
  desks: Desk[];
}

function dayIndex(d: Date): number {
  return Math.round(new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 86_400_000);
}

const byUse = (a: Desk, b: Desk) => Date.parse(b.last_used_at) - Date.parse(a.last_used_at);

/** Today, Yesterday and Earlier by last use, newest first; empty groups are left out. */
export function groupDesks(desks: Desk[], now: Date = new Date()): DeskGroup[] {
  const today = dayIndex(now);
  const groups: DeskGroup[] = [
    { label: "Today", desks: [] },
    { label: "Yesterday", desks: [] },
    { label: "Earlier", desks: [] },
  ];
  for (const d of desks.slice().sort(byUse)) {
    const age = today - dayIndex(new Date(d.last_used_at));
    groups[age <= 0 ? 0 : age === 1 ? 1 : 2].desks.push(d);
  }
  return groups.filter((g) => g.desks.length > 0);
}

/** The most recently used desk, or null when none is open. */
export function latestDesk(desks: Desk[]): Desk | null {
  return desks.length ? desks.slice().sort(byUse)[0] : null;
}
