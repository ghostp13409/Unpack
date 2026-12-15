import { describe, expect, it } from "vitest";
import type { DeskEvent } from "../types";
import { dropDeltas, nextState } from "./deskState";
import { fold } from "./model";

const D = "desk-1";
const at = "2026-12-10T10:00:00Z";
let n = 0;
const ev = (e: Omit<DeskEvent, "desk_id" | "created_at" | "seq"> & { seq?: number }): DeskEvent =>
  ({ desk_id: D, created_at: at, seq: e.seq ?? ++n, ...e }) as DeskEvent;
const delta = (text: string) => ev({ kind: "delta", body: { text }, seq: 0 });
const assistant = (text: string) => ev({ kind: "assistant", body: { content: [{ type: "text", text }] } });
const update = ev({
  kind: "update",
  body: { task_id: "t1", slug: "atlas-importer", space: "Platform", title: "Atlas importer", entry_id: "e1", entry_kind: "report", body: "Done for Alex Morgan." },
});

describe("nextState", () => {
  it("marks a desk that is not open as needing the owner when an update arrives", () => {
    expect(nextState("idle", update, [update], false)).toBe("needs_you");
    expect(nextState("working", update, [update], false)).toBe("needs_you");
  });

  it("leaves a desk that is open as it was when an update arrives", () => {
    expect(nextState("idle", update, [update], true)).toBe("idle");
    expect(nextState("working", update, [update], true)).toBe("working");
  });

  it("still follows permissions and results", () => {
    const perm = ev({ kind: "permission", body: { id: "p1", tool: "WebFetch", input: {} } });
    expect(nextState("idle", perm, [perm], true)).toBe("needs_you");
    const result = ev({ kind: "result", body: { is_error: false, duration_ms: 1000 } });
    expect(nextState("working", result, [perm, result], true)).toBe("needs_you");
    expect(nextState("working", result, [result], true)).toBe("idle");
  });
});

describe("dropDeltas", () => {
  it("drops the live text and keeps everything else", () => {
    const list = [ev({ kind: "user", body: { text: "Hi" } }), delta("Hel"), delta("lo"), assistant("Hello there.")];
    const kept = dropDeltas(list);
    expect(kept.map((e) => e.kind)).toEqual(["user", "assistant"]);
  });

  it("gives the same conversation before and after", () => {
    const list = [
      ev({ kind: "user", body: { text: "Hi" } }),
      delta("Hel"),
      delta("lo"),
      assistant("Hello there."),
      ev({ kind: "result", body: { is_error: false, duration_ms: 1000 } }),
    ];
    expect(fold(dropDeltas(list)).items).toEqual(fold(list).items);
  });

  it("is not used for text that ends with a result and no finished message", () => {
    // The store only drops on `assistant`; the fold itself keeps such text.
    const list = [ev({ kind: "user", body: { text: "Hi" } }), delta("Half an answer"), ev({ kind: "result", body: { is_error: true, text: "Stopped.", duration_ms: 0 } })];
    expect(fold(list).items.some((i) => i.kind === "text" && i.text === "Half an answer")).toBe(true);
  });
});
