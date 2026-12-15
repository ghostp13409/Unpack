/** Pure rules for how a front desk's state follows its events. No React, no store. */
import type { DeskEvent, DeskState } from "../types";

export function hasPending(list: DeskEvent[]): boolean {
  const done = new Set(list.flatMap((e) => (e.kind === "permission_done" ? [e.body.id] : [])));
  return list.some((e) => e.kind === "permission" && !done.has(e.body.id));
}

/**
 * The desk's state after `e`, as the list and the rail show it.
 * `open` is true when the owner is looking at this desk on the front desks screen.
 */
export function nextState(state: DeskState, e: DeskEvent, list: DeskEvent[], open: boolean): DeskState {
  switch (e.kind) {
    case "permission":
      return "needs_you";
    case "permission_done":
      return hasPending(list) ? "needs_you" : "working";
    case "status":
      if (e.body.state === "working" || e.body.state === "starting") return "working";
      if (e.body.state === "stopped") return "stopped";
      return hasPending(list) ? "needs_you" : "idle";
    case "result":
      return hasPending(list) ? "needs_you" : "idle";
    case "update":
      // A report or question the owner has not seen yet.
      return open ? state : "needs_you";
    default:
      return state;
  }
}

/** The live text pieces, which a finished message replaces. */
export const dropDeltas = (list: DeskEvent[]): DeskEvent[] => list.filter((e) => e.kind !== "delta");
