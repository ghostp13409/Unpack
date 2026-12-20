/** Pure helpers for the Achievements screen. */
import { dayMonth } from "./dates";
import type { Achievement, AchievementInput, EvidenceLink, Metric } from "./types";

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

// ---- numbers ----

/** 1180 -> "1,180"; 2.5 -> "2.5". Always the same, whatever the computer's language. */
export function formatNumber(n: number): string {
  return Number.isFinite(n) ? n.toLocaleString("en-US", { maximumFractionDigits: 2 }) : "";
}

/** "120 hours", "40%". The unit may be empty. */
export function valueUnit(value: number, unit: string): string {
  const u = unit.trim();
  const v = formatNumber(value);
  if (!u) return v;
  return u === "%" ? `${v}%` : `${v} ${u}`;
}

/** The short chip on a card: the number and its unit. The label shows on the tile and as a tooltip. */
export const metricChip = (m: Metric): string => valueUnit(m.value, m.unit);

/** Widths (0 to 100) of the before and after bars, scaled to the larger. Null when there is nothing to compare. */
export function barWidths(m: Metric): { before: number; after: number } | null {
  if (m.before === null || !Number.isFinite(m.before) || !Number.isFinite(m.value)) return null;
  const top = Math.max(Math.abs(m.before), Math.abs(m.value));
  if (top === 0) return null;
  return { before: (Math.abs(m.before) / top) * 100, after: (Math.abs(m.value) / top) * 100 };
}

// ---- dates ----

/** "9 Dec", or "3 Dec to 9 Dec" when it ran over days. */
export function dateRange(a: Pick<Achievement, "started_on" | "happened_on">, now: Date = new Date()): string {
  const to = dayMonth(a.happened_on, now);
  if (!a.started_on || a.started_on === a.happened_on) return to;
  return `${dayMonth(a.started_on, now)} to ${to}`;
}

/** The "What I did" lines, one per line, empty ones dropped. */
export const didLines = (did: string): string[] => did.split("\n").map((l) => l.trim()).filter(Boolean);

// ---- copy for a review ----

/** One achievement as plain text to paste into a review. No ids. */
export function achievementText(a: Achievement, now: Date = new Date()): string {
  const lines = [a.title, dateRange(a, now)];
  if (a.summary.trim()) lines.push("", a.summary.trim());
  const put = (label: string, text: string) => {
    if (text.trim()) lines.push(`${label}: ${text.trim()}`);
  };
  if (a.summary.trim() && (a.background.trim() || a.did.trim() || a.value.trim() || a.metrics.length)) lines.push("");
  put("Problem", a.background);
  const did = didLines(a.did);
  if (did.length) lines.push("What I did:", ...did.map((l) => `- ${l}`));
  put("Result", a.value);
  put("Who it helped", a.helped);
  if (a.metrics.length) {
    lines.push("Numbers:");
    for (const m of a.metrics) {
      const was = m.before !== null ? ` (was ${valueUnit(m.before, m.unit)})` : "";
      const note = m.note.trim() ? ` - ${m.note.trim()}` : "";
      lines.push(`- ${m.label.trim() || "Number"}: ${valueUnit(m.value, m.unit)}${was}${note}`);
    }
  }
  if (a.links.length) {
    lines.push("Evidence:");
    for (const l of a.links) lines.push(`- ${l.title.trim() ? `${l.title.trim()}: ` : ""}${l.url}`);
  }
  return lines.join("\n");
}

/** Kept achievements as plain text, grouped by month, to paste into a review. */
export function reviewText(items: Achievement[], now: Date = new Date()): string {
  const blocks = groupByMonth(items.filter((a) => a.status === "kept")).map((g) => [g.label, "", ...g.items.map((a) => achievementText(a, now)).flatMap((t, i) => (i > 0 ? ["", t] : [t]))].join("\n"));
  return blocks.join("\n\n");
}

// ---- the edit sheet ----

/** A metric as typed: numbers stay text until the sheet is saved. */
export interface MetricRow {
  label: string;
  value: string;
  unit: string;
  before: string;
  note: string;
}

export const emptyMetricRow = (): MetricRow => ({ label: "", value: "", unit: "", before: "", note: "" });

export const metricRows = (metrics: Metric[]): MetricRow[] => metrics.map((m) => ({ label: m.label, value: String(m.value), unit: m.unit, before: m.before === null ? "" : String(m.before), note: m.note }));

const isBlank = (r: MetricRow) => !r.label.trim() && !r.value.trim() && !r.unit.trim() && !r.before.trim() && !r.note.trim();

/** Turns the typed rows into metrics. Empty rows are dropped. A row needs a label and a number. */
export function metricsFromRows(rows: MetricRow[]): { metrics: Metric[]; error: string | null } {
  const metrics: Metric[] = [];
  for (const [i, r] of rows.entries()) {
    if (isBlank(r)) continue;
    const where = `Number ${i + 1}`;
    const value = Number(r.value.trim().replace(/,/g, ""));
    if (!r.label.trim()) return { metrics: [], error: `${where}: say what it measures.` };
    if (!r.value.trim() || !Number.isFinite(value)) return { metrics: [], error: `${where}: the value must be a number.` };
    let before: number | null = null;
    if (r.before.trim()) {
      before = Number(r.before.trim().replace(/,/g, ""));
      if (!Number.isFinite(before)) return { metrics: [], error: `${where}: "before" must be a number, or left empty.` };
    }
    metrics.push({ label: r.label.trim(), value, unit: r.unit.trim(), before, note: r.note.trim() });
  }
  return { metrics, error: null };
}

/** Keeps the links that have an address; a link with no title shows its address. */
export function cleanLinks(links: EvidenceLink[]): EvidenceLink[] {
  return links.filter((l) => l.url.trim()).map((l) => ({ title: l.title.trim() || l.url.trim(), url: l.url.trim() }));
}

/** What the sheet starts from, as the input the back end takes. */
export function inputFrom(a: Achievement): AchievementInput {
  return {
    id: a.id,
    goal_id: a.goal_id,
    title: a.title,
    summary: a.summary,
    background: a.background,
    did: a.did,
    value: a.value,
    helped: a.helped,
    metrics: a.metrics.map((m) => ({ ...m })),
    links: a.links.map((l) => ({ ...l })),
    started_on: a.started_on,
    happened_on: a.happened_on,
  };
}

/** A web link only: anything else is not opened from here. */
export const isWebLink = (url: string) => /^https?:\/\//i.test(url.trim());
