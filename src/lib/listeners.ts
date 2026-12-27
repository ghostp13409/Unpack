/** Pure helpers for the message watch: the sheet's fields to a draft and back, and the words on screen. No React. */
import { LAST_USED } from "./schedules";
import type { Listener, ListenerDraft, ListenerSource } from "./types";

export const SOURCE_LABEL: Record<ListenerSource, string> = { teams: "Teams", email: "Email", connector: "Connector", command: "Command" };

export const MIN_EVERY = 2;
export const MAX_EVERY = 240;

/** What the sheet edits. Lists and numbers stay text until saved. */
export interface ListenerFields {
  source: ListenerSource;
  /** Names, separated by commas. */
  people: string;
  deskId: string;
  title: string;
  words: string;
  every: string;
  /** Active hours as "HH:MM", both empty for all day. */
  from: string;
  to: string;
  note: string;
  name: string;
  tools: string;
  command: string;
  on: boolean;
}

export function emptyListenerFields(): ListenerFields {
  return { source: "teams", people: "", deskId: LAST_USED, title: "", words: "", every: "5", from: "", to: "", note: "", name: "", tools: "", command: "", on: true };
}

export function fieldsFromListener(l: Listener): ListenerFields {
  const [from = "", to = ""] = (l.config.hours ?? "").split("-");
  return {
    source: l.source,
    people: l.people.join(", "),
    deskId: l.desk_id ?? LAST_USED,
    title: l.title,
    words: l.words.join(", "),
    every: String(l.base_minutes),
    from,
    to,
    note: l.note,
    name: l.config.name ?? "",
    tools: (l.config.tools ?? []).join(", "),
    command: l.config.command ?? "",
    on: l.state !== "off",
  };
}

export const listOf = (text: string): string[] => [...new Set(text.split(/[,\n]/).map((x) => x.trim()).filter(Boolean))];

/** A name for a watch the owner did not name. */
export function defaultTitle(f: Pick<ListenerFields, "source" | "people" | "name">): string {
  const base = f.source === "teams" ? "Teams messages" : f.source === "email" ? "Email" : f.source === "connector" ? f.name.trim() || "Connector" : "Command";
  const people = listOf(f.people);
  if (people.length === 0) return base;
  return `${base} from ${people.length > 2 ? `${people.length} people` : people.join(" and ")}`;
}

/** The first thing wrong with the sheet, in plain words, or null when it can be saved. */
export function validateListener(f: ListenerFields): string | null {
  if (f.source === "connector" && listOf(f.tools).length === 0) return "Under More, name the connector tools it may use.";
  if (f.source === "command" && !f.command.trim()) return "Under More, write the command line.";
  const every = f.every.trim() ? Number(f.every) : 5;
  if (!Number.isInteger(every) || every < MIN_EVERY || every > MAX_EVERY) return `How often: ${MIN_EVERY} to ${MAX_EVERY} minutes.`;
  if (!f.from !== !f.to) return "Give both ends of the active hours, or neither.";
  return null;
}

/** Sheet to draft. Call only when `validateListener` is null. */
export function draftFromListener(f: ListenerFields, id: string | null = null): ListenerDraft {
  const config: ListenerDraft["config"] = {};
  if (f.source === "connector") {
    config.tools = listOf(f.tools);
    if (f.name.trim()) config.name = f.name.trim();
  }
  if (f.source === "command") config.command = f.command.trim();
  if (f.from && f.to) config.hours = `${f.from}-${f.to}`;
  return {
    id,
    title: f.title.trim() || defaultTitle(f),
    source: f.source,
    desk_id: f.deskId === LAST_USED ? null : f.deskId,
    people: listOf(f.people),
    words: listOf(f.words),
    note: f.note.trim(),
    base_minutes: f.every.trim() ? Number(f.every) : 5,
    config,
    on: f.on,
  };
}

export function costLine(free: boolean): string {
  return free ? "Free while nothing is new. Something new costs about a cent to read." : "Uses a small Claude check, about a cent each time.";
}

/** Who and what it is limited to. */
export function limitWords(l: Pick<Listener, "people" | "words">): string {
  const parts = [l.people.length ? `Only from ${l.people.join(", ")}` : null, l.words.length ? `Words: ${l.words.join(", ")}` : null].filter(Boolean);
  return parts.length ? parts.join(" or ") : "Everything";
}

const span = (ms: number) => {
  const min = Math.round(ms / 60_000);
  if (min < 60) return `${min} min`;
  const h = Math.round(min / 60);
  return h < 48 ? `${h} h` : `${Math.round(h / 24)} days`;
};

/** "Last looked 2 min ago · nothing new · next in 5 min". A problem takes the place of the middle part. */
export function lookedWords(l: Pick<Listener, "state" | "last_check_at" | "last_news_at" | "next_check_at" | "last_status">, now: number = Date.now()): string {
  const parts: string[] = [];
  if (!l.last_check_at) parts.push("Not looked yet");
  else {
    const ago = now - Date.parse(l.last_check_at);
    parts.push(ago < 60_000 ? "Last looked just now" : `Last looked ${span(ago)} ago`);
    if (!l.last_status) parts.push(l.last_news_at && Date.parse(l.last_news_at) >= Date.parse(l.last_check_at) ? "something new" : "nothing new");
  }
  if (l.last_status) parts.push(l.last_status);
  if (l.state === "off") parts.push("off");
  else if (l.next_check_at) {
    const left = Date.parse(l.next_check_at) - now;
    parts.push(left < 60_000 ? "next in a moment" : `next in ${span(left)}`);
  }
  return parts.join(" \u00b7 ");
}

export const listenerSuggestionText = (l: Pick<Listener, "title">) => `New message watch: ${l.title}`;
/** The line under a suggestion: where it looks, for whom, and what to do. */
export const listenerDetail = (l: Pick<Listener, "source" | "people" | "words" | "note">) => [SOURCE_LABEL[l.source], limitWords(l), l.note].filter(Boolean).join(" \u00b7 ");

/** The oldest suggestion not closed in this run of the app; one at a time. */
export function listenerPopup(list: Listener[], closed: ReadonlySet<string>): { current: Listener; index: number; total: number } | null {
  const left = list.filter((l) => !closed.has(l.id));
  return left.length ? { current: left[0], index: 1, total: left.length } : null;
}
