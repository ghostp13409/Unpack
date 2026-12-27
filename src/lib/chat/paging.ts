/** Keeping a front desk's event list small, and grouping what it shows. Pure; no React, no store. */
import type { DeskEvent } from "../types";
import { dropDeltas } from "./deskState";
import type { ChatItem } from "./model";

/** A chat longer than this is cut from the top... */
export const TRIM_AT = 400;
/** ...down to about this many. */
export const TRIM_TO = 200;
/** One page of history, as the back end serves it. */
export const PAGE = 150;

/** An answer may only be cut before the owner's turn or an update, so it never starts in the middle. */
const isBoundary = (e: DeskEvent) => e.kind === "user" || e.kind === "update";

/** Where the oldest unanswered permission request is, or -1. */
function firstPending(list: DeskEvent[]): number {
  const done = new Set<string>();
  for (const e of list) if (e.kind === "permission_done") done.add(e.body.id);
  return list.findIndex((e) => e.kind === "permission" && !done.has(e.body.id));
}

/**
 * The newest ~`keep` events, starting at a boundary. Returns the same list when there is nothing to drop.
 * An unanswered permission request is never dropped.
 */
export function trimEvents(list: DeskEvent[], keep: number = TRIM_TO): DeskEvent[] {
  if (list.length <= keep) return list;
  const from = list.length - keep;
  let cut = -1;
  for (let i = from; i < list.length; i++)
    if (isBoundary(list[i])) {
      cut = i;
      break;
    }
  // One very long last answer: keep all of it.
  if (cut < 0) for (let i = from - 1; i >= 0 && cut < 0; i--) if (isBoundary(list[i])) cut = i;
  const pending = firstPending(list);
  if (pending >= 0 && pending < cut) {
    cut = pending;
    while (cut > 0 && !isBoundary(list[cut])) cut--;
  }
  return cut > 0 ? list.slice(cut) : list;
}

/**
 * Adds a live event. Text pieces in a row become one, so a long answer does not grow the list;
 * a finished message replaces them. A repeat of a stored event is left out.
 */
export function appendEvent(list: DeskEvent[], e: DeskEvent): DeskEvent[] {
  if (e.seq > 0 && list.some((x) => x.seq === e.seq)) {
    // The history already had the finished message: the text pieces still go.
    return e.kind === "assistant" && list.some((x) => x.kind === "delta") ? dropDeltas(list) : list;
  }
  if (e.kind === "assistant") return [...dropDeltas(list), e];
  const last = list[list.length - 1];
  if (e.kind === "delta" && last?.kind === "delta") {
    const merged: DeskEvent = { ...last, body: { text: last.body.text + e.body.text } };
    return [...list.slice(0, -1), merged];
  }
  return [...list, e];
}

/** The newest stored page together with what came in live while it loaded. */
export function mergeNewest(stored: DeskEvent[], live: DeskEvent[]): DeskEvent[] {
  let last = 0;
  for (const e of stored) if (e.seq > last) last = e.seq;
  // Stored rows are numbered in order, so a live one that is not newer is in the page or older than it.
  return [...stored, ...live.filter((e) => e.seq === 0 || e.seq > last)];
}

/** Puts an older page in front. Null when the list no longer starts where the page was asked from. */
export function prependPage(page: DeskEvent[], list: DeskEvent[], before: number): DeskEvent[] | null {
  if (firstSeq(list) !== before) return null;
  return [...page.filter((e) => e.seq < before), ...list];
}

/** The seq of the oldest stored event in the list. */
export function firstSeq(list: DeskEvent[]): number | undefined {
  return list.find((e) => e.seq > 0)?.seq;
}

// ---------- runs of scheduled turns ----------

export type Block =
  | { type: "item"; key: string; item: ChatItem }
  | RunBlock;

export interface RunBlock {
  type: "run";
  key: string;
  title: string;
  /** Sent by a message watch, not a schedule. */
  listener: boolean;
  count: number;
  /** The owner-side item of each folded turn: what an opened fold is remembered by. */
  turns: string[];
  items: ChatItem[];
}

interface Turn {
  title: string | null;
  listener: boolean;
  items: ChatItem[];
}

/** What keeps a turn in view: something the owner may have to see or act on. */
const holds = (t: Turn) => t.items.some((i) => i.kind === "update" || i.kind === "permission" || i.kind === "error");

function turns(items: ChatItem[]): Turn[] {
  const out: Turn[] = [];
  for (const item of items) {
    if (item.kind === "user" || out.length === 0) out.push({ title: item.kind === "user" ? (item.scheduled ?? null) : null, listener: item.kind === "user" && !!item.listener, items: [] });
    out[out.length - 1].items.push(item);
  }
  return out;
}

/** Folds earlier turns of the same schedule or watch into one line each run; the newest one of a run stays open. */
export function groupRuns(items: ChatItem[]): Block[] {
  const all = turns(items);
  const same = (a: Turn, b: Turn | undefined) => b !== undefined && a.title === b.title && a.listener === b.listener;
  const out: Block[] = [];
  let run: RunBlock | null = null;
  const flush = () => {
    if (run) out.push(run);
    run = null;
  };
  all.forEach((t, i) => {
    if (t.title === null || !same(t, all[i + 1]) || holds(t)) {
      flush();
      for (const item of t.items) out.push({ type: "item", key: item.key, item });
      return;
    }
    if (run && (run.title !== t.title || run.listener !== t.listener)) flush();
    run ??= { type: "run", key: "", title: t.title, listener: t.listener, count: 0, turns: [], items: [] };
    run.count += 1;
    run.turns.push(t.items[0].key);
    run.items.push(...t.items);
  });
  flush();
  // Named from the newest end, which stays put when an earlier page loads or the top is cut off.
  const seen = new Map<string, number>();
  for (let i = out.length - 1; i >= 0; i--) {
    const b = out[i];
    if (b.type !== "run") continue;
    const n = seen.get(b.title) ?? 0;
    seen.set(b.title, n + 1);
    b.key = `run-${b.listener ? "w" : "s"}-${b.title}-${n}`;
  }
  return out;
}

/** A fold is open while any of its turns was in a fold the owner opened, so it survives growing and trimming. */
export const runIsOpen = (run: RunBlock, open: ReadonlySet<string>): boolean => run.turns.some((k) => open.has(k));

export function toggleRun(run: RunBlock, open: ReadonlySet<string>): Set<string> {
  const next = new Set(open);
  const was = runIsOpen(run, open);
  for (const k of run.turns) was ? next.delete(k) : next.add(k);
  return next;
}

/** True when two items would look the same, so the old one need not be drawn again. */
export function sameItem(a: ChatItem, b: ChatItem, aLive: boolean, bLive: boolean): boolean {
  if (a === b && aLive === bLive) return true;
  if (a.key !== b.key) return false;
  switch (a.kind) {
    case "user":
      return b.kind === "user" && a.text === b.text && a.at === b.at && a.scheduled === b.scheduled && a.listener === b.listener;
    case "text":
      return b.kind === "text" && a.text === b.text && a.streaming === b.streaming;
    case "tool":
      return (
        b.kind === "tool" &&
        a.id === b.id &&
        a.name === b.name &&
        a.input === b.input &&
        a.result?.text === b.result?.text &&
        a.result?.is_error === b.result?.is_error &&
        a.result?.seq === b.result?.seq &&
        !a.result === !b.result &&
        a.task?.ref === b.task?.ref &&
        // Only a call still waiting looks different while the desk answers.
        (b.result !== null || aLive === bLive)
      );
    case "update":
      return b.kind === "update" && a.update === b.update && a.at === b.at;
    case "permission":
      return b.kind === "permission" && a.id === b.id && a.decision === b.decision && a.input === b.input;
    case "error":
      return b.kind === "error" && a.text === b.text;
  }
}
