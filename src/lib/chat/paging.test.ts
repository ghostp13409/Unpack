import { describe, expect, it } from "vitest";
import type { DeskEvent } from "../types";
import { fold, makeFolder } from "./model";
import { appendEvent, groupRuns, mergeNewest, prependPage, runIsOpen, sameItem, toggleRun, trimEvents, type RunBlock } from "./paging";

const D = "desk-1";
const at = "2026-12-20T10:00:00Z";
let n = 0;
const ev = (e: Omit<DeskEvent, "desk_id" | "created_at" | "seq"> & { seq?: number }): DeskEvent =>
  ({ desk_id: D, created_at: at, seq: e.seq ?? ++n, ...e }) as DeskEvent;
const user = (text: string, scheduled?: string) => ev({ kind: "user", body: { text, scheduled } });
const said = (text: string) => ev({ kind: "assistant", body: { content: [{ type: "text", text }] } });
const delta = (text: string) => ev({ kind: "delta", body: { text }, seq: 0 });
const ask = (id: string) => ev({ kind: "permission", body: { id, tool: "WebFetch", input: {} } });
const answered = (id: string) => ev({ kind: "permission_done", body: { id, decision: "allow" } });
const chat = (turns: number) => Array.from({ length: turns }, (_, i) => [user(`q${i}`), said(`a${i}`), said(`b${i}`)]).flat();

describe("trimEvents", () => {
  it("leaves a short list as it is", () => {
    const list = chat(3);
    expect(trimEvents(list, 200)).toBe(list);
  });
  it("cuts from the top to the owner's turn nearest the size wanted", () => {
    const list = chat(200);
    const out = trimEvents(list, 200);
    expect(out[0].kind).toBe("user");
    expect(out.length).toBeLessThanOrEqual(200);
    expect(out.length).toBeGreaterThan(195);
    expect(out[out.length - 1]).toBe(list[list.length - 1]);
  });
  it("keeps the whole of a very long last answer", () => {
    const list = [...chat(2), user("go"), ...Array.from({ length: 30 }, (_, i) => said(`s${i}`))];
    expect(trimEvents(list, 10)).toHaveLength(31);
  });
  it("never drops an unanswered permission request", () => {
    const list = [...chat(5), user("go"), ask("p1"), ...chat(100)];
    const out = trimEvents(list, 50);
    expect(out.some((e) => e.kind === "permission")).toBe(true);
    expect(out[0]).toMatchObject({ kind: "user", body: { text: "go" } });
    const done = [...list, answered("p1")];
    expect(trimEvents(done, 50).some((e) => e.kind === "permission")).toBe(false);
  });
});

describe("live events and pages", () => {
  it("joins text pieces and drops them for the finished message", () => {
    let list: DeskEvent[] = [user("hi")];
    for (const t of ["He", "llo", " there"]) list = appendEvent(list, delta(t));
    expect(list).toHaveLength(2);
    expect(list[1]).toMatchObject({ kind: "delta", body: { text: "Hello there" } });
    list = appendEvent(list, said("Hello there"));
    expect(list.map((e) => e.kind)).toEqual(["user", "assistant"]);
  });
  it("does not double an event the history already had, and drops its text pieces", () => {
    const done = said("Hello");
    const list = [user("hi"), done, delta("Hello")];
    expect(appendEvent(list, done).map((e) => e.kind)).toEqual(["user", "assistant"]);
    const plain = [done];
    expect(appendEvent(plain, done)).toBe(plain);
  });
  it("keeps what came in while the newest page loaded, once", () => {
    const old = user("long ago");
    const a = user("a");
    const b = said("b");
    const later = said("later");
    const merged = mergeNewest([a, b], [old, b, delta("x"), later]);
    expect(merged.map((e) => e.seq)).toEqual([a.seq, b.seq, 0, later.seq]);
  });
  it("puts an earlier page in front, unless the list moved on", () => {
    const older = chat(1);
    const list = chat(1);
    const before = list[0].seq;
    expect(prependPage(older, list, before)).toEqual([...older, ...list]);
    expect(prependPage(older, list.slice(1), before)).toBeNull();
  });
});

describe("makeFolder", () => {
  it("gives the same answer as fold and keeps earlier items while text streams", () => {
    const folder = makeFolder();
    let list: DeskEvent[] = [user("hi"), said("Sure."), user("more")];
    list = appendEvent(list, delta("One"));
    const first = folder(list);
    list = appendEvent(list, delta(" two"));
    const second = folder(list);
    expect(second).toEqual(fold(list));
    expect(second.items[0]).toBe(first.items[0]);
    expect(second.items[1]).toBe(first.items[1]);
    expect(second.items[3]).toMatchObject({ kind: "text", text: "One two", streaming: true });
  });
  it("tells an unchanged item from a changed one after a full refold", () => {
    const list = [user("hi"), said("Sure.")];
    const a = fold(list).items;
    const b = fold([...list, said("Done.")]).items;
    expect(sameItem(a[1], b[1], true, false)).toBe(true);
    expect(sameItem(a[1], b[2], true, true)).toBe(false);
  });
});

describe("groupRuns", () => {
  const check = (answer: string) => [user("Check.", "5 minute check"), said(answer)];
  const shape = (list: DeskEvent[]) => groupRuns(fold(list).items).map((b) => (b.type === "run" ? `${b.title}:${b.count}` : b.item.kind));

  it("folds earlier runs and keeps the newest", () => {
    expect(shape([...check("1"), ...check("2"), ...check("3")])).toEqual(["5 minute check:2", "user", "text"]);
  });
  it("keeps a run that holds an update, a request or an error", () => {
    const update = ev({ kind: "update", body: { task_id: "t", slug: "atlas", space: "Platform", title: "Atlas", entry_id: "e", entry_kind: "report", body: "Done." } });
    const failed = ev({ kind: "result", body: { is_error: true, text: "Stopped.", duration_ms: 0 } });
    expect(shape([...check("1"), update, ...check("2"), ...check("3"), failed, ...check("4"), ...check("5")])).toEqual([
      "user", "text", "update",
      "5 minute check:1",
      "user", "text", "error",
      "5 minute check:1",
      "user", "text",
    ]);
  });
  it("keeps an opened fold open when the run grows or its top is cut off", () => {
    const list = [...check("1"), ...check("2"), ...check("3"), ...check("4")];
    const runOf = (l: DeskEvent[]) => groupRuns(fold(l).items).find((b) => b.type === "run") as RunBlock;
    const open = toggleRun(runOf(list.slice(2)), new Set());
    for (const other of [list, [...list, ...check("5")], list.slice(4)]) {
      expect(runIsOpen(runOf(other), open)).toBe(true);
      expect(runOf(other).key).toBe(runOf(list.slice(2)).key);
    }
    expect(runIsOpen(runOf(list), toggleRun(runOf(list), open))).toBe(false);
  });
  it("folds a message watch the same way, apart from a schedule of the same name", () => {
    const watch = (text: string) => [ev({ kind: "user", body: { text, scheduled: "5 minute check", listener: true } }), said("ok")];
    expect(shape([...check("1"), ...watch("a"), ...watch("b")])).toEqual(["user", "text", "5 minute check:1", "user", "text"]);
  });
  it("does not fold across the owner's own turns or another schedule", () => {
    expect(shape([...check("1"), user("hello"), ...check("2"), user("Check.", "Morning")])).toEqual(["user", "text", "user", "user", "text", "user"]);
  });
});
