/** Pure helpers for "looks like a task" suggestions. */
import type { Suggestion } from "./types";

export interface PopupState {
  current: Suggestion;
  /** 1-based position among those still to show. */
  index: number;
  total: number;
}

/** The suggestion to pop up now: the oldest open one that was not closed in this run of the app. */
export function popupState(suggestions: Suggestion[], closed: ReadonlySet<string>): PopupState | null {
  const left = suggestions.filter((s) => !closed.has(s.id));
  return left.length ? { current: left[0], index: 1, total: left.length } : null;
}

const firstLine = (text: string) => text.split("\n").find((l) => l.trim())?.trim() ?? "";

/** "Platform · first line of the body" */
export function suggestionLine(s: Suggestion): string {
  return [s.space, firstLine(s.body)].filter(Boolean).join(" · ");
}

/** "Platform · from Alex Morgan" */
export function suggestionFrom(s: Suggestion): string {
  return [s.space, s.sender ? `from ${s.sender}` : ""].filter(Boolean).join(" · ");
}
