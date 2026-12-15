/** Pure helpers for the Achievements screen. */
import { dayMonth } from "./dates";
import type { Achievement } from "./types";

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** "December 2026" from YYYY-MM-DD. */
export function monthLabel(day: string): string {
  const [y, m] = day.split("-").map(Number);
  return `${MONTHS[(m || 1) - 1]} ${y}`;
}

export interface MonthGroup {
  key: string;
  label: string;
  items: Achievement[];
}

/** Newest month first; inside a month, newest day first. */
export function groupByMonth(items: Achievement[]): MonthGroup[] {
  const sorted = items.slice().sort((a, b) => b.happened_on.localeCompare(a.happened_on));
  const groups: MonthGroup[] = [];
  for (const a of sorted) {
    const key = a.happened_on.slice(0, 7);
    let g = groups[groups.length - 1];
    if (!g || g.key !== key) {
      g = { key, label: monthLabel(a.happened_on), items: [] };
      groups.push(g);
    }
    g.items.push(a);
  }
  return groups;
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** "2 files · 1 message as proof"; "" when there is no proof. */
export function proofLine(a: Achievement): string {
  const parts = [a.files.length ? plural(a.files.length, "file", "files") : "", a.messages ? plural(a.messages, "message", "messages") : ""].filter(Boolean);
  return parts.length ? `${parts.join(" · ")} as proof` : "";
}

/** Kept achievements as plain text, grouped by month, to paste into a review. */
export function reviewText(items: Achievement[], now: Date = new Date()): string {
  const blocks = groupByMonth(items.filter((a) => a.status === "kept")).map((g) => {
    const lines = [g.label, ""];
    g.items.forEach((a, i) => {
      if (i > 0) lines.push("");
      lines.push(a.title);
      if (a.background.trim()) lines.push(`Background: ${a.background.trim()}`);
      if (a.value.trim()) lines.push(`Value: ${a.value.trim()}`);
      lines.push([a.space, dayMonth(a.happened_on, now)].filter(Boolean).join(" · "));
    });
    return lines.join("\n");
  });
  return blocks.join("\n\n");
}
