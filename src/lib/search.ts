/** Pure helpers for the Search screen. */
import { dayMonth } from "./dates";
import type { SearchHit, SearchKind } from "./types";

export interface Filter {
  id: string;
  label: string;
  /** The back end kinds this chip asks for; [] means every kind. */
  kinds: SearchKind[];
}

export const FILTERS: Filter[] = [
  { id: "all", label: "All", kinds: [] },
  { id: "decisions", label: "Decisions", kinds: ["decision"] },
  { id: "findings", label: "Findings", kinds: ["finding"] },
  { id: "asks", label: "Asks", kinds: ["ask"] },
  { id: "results", label: "Results", kinds: ["result"] },
  { id: "files", label: "Files", kinds: ["file"] },
  { id: "messages", label: "Messages", kinds: ["source"] },
  { id: "tasks", label: "Tasks", kinds: ["task"] },
];

export function filterKinds(id: string): SearchKind[] {
  return FILTERS.find((f) => f.id === id)?.kinds ?? [];
}

const KIND_LABEL: Record<SearchKind, string> = {
  task: "Task",
  ask: "Ask",
  decision: "Decision",
  finding: "Finding",
  progress: "Progress",
  result: "Result",
  question: "Question",
  answer: "Answer",
  checkpoint: "Checkpoint",
  file: "File",
  source: "Message",
  draft: "Draft",
};

export const kindLabel = (kind: SearchKind): string => KIND_LABEL[kind] ?? kind;

export function countLabel(n: number): string {
  return n === 0 ? "No results" : n === 1 ? "1 result" : `${n} results`;
}

/** What the list is called when the search box is empty. */
export function emptyLabel(filterId: string): string {
  if (filterId === "all") return "Latest decisions and findings";
  const f = FILTERS.find((x) => x.id === filterId);
  return `Latest ${(f?.label ?? "items").toLowerCase()}`;
}

/** "Decision · Platform · 7 Dec" */
export function hitMeta(hit: SearchHit, now: Date = new Date()): string {
  return [kindLabel(hit.kind), hit.space, dayMonth(hit.when, now)].filter(Boolean).join(" · ");
}

export type HitTarget = { type: "file"; path: string } | { type: "task"; ref: string };

/** Where clicking a result goes: a file (or a message kept as a file) opens in the panel, anything else with a task opens its page. */
export function hitTarget(hit: SearchHit): HitTarget | null {
  if (hit.path && (hit.kind === "file" || hit.kind === "source")) return { type: "file", path: hit.path };
  const ref = hit.task_id ?? hit.slug;
  return ref ? { type: "task", ref } : null;
}

export interface MarkPart {
  text: string;
  mark: boolean;
}

/** Splits `text` so every word of `query` can be shown marked. Case is ignored. */
export function markParts(text: string, query: string): MarkPart[] {
  const words = [...new Set(query.split(/\s+/).filter((w) => w.length > 0))].sort((a, b) => b.length - a.length);
  if (words.length === 0) return [{ text, mark: false }];
  const re = new RegExp(`(${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "gi");
  const out: MarkPart[] = [];
  let at = 0;
  for (const m of text.matchAll(re)) {
    if (m.index > at) out.push({ text: text.slice(at, m.index), mark: false });
    out.push({ text: m[0], mark: true });
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at), mark: false });
  return out.length ? out : [{ text, mark: false }];
}
