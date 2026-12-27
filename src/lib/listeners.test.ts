import { describe, expect, it } from "vitest";
import { draftFromListener, emptyListenerFields, fieldsFromListener, limitWords, lookedWords, validateListener } from "./listeners";
import type { Listener } from "./types";

describe("listener sheet", () => {
  it("saves with nothing filled in: everyone, the latest front desk, a plain title", () => {
    const f = emptyListenerFields();
    expect(validateListener(f)).toBeNull();
    expect(draftFromListener(f)).toEqual({ id: null, title: "Teams messages", source: "teams", desk_id: null, people: [], words: [], note: "", base_minutes: 5, config: {}, on: true });
  });
  it("names a limited watch after its people and keeps the hours", () => {
    const d = draftFromListener({ ...emptyListenerFields(), source: "email", people: "Jordan, Sam, Jordan", from: "08:00", to: "18:00" });
    expect(d).toMatchObject({ title: "Email from Jordan and Sam", people: ["Jordan", "Sam"], config: { hours: "08:00-18:00" } });
  });
  it("asks for what a connector or command needs", () => {
    expect(validateListener({ ...emptyListenerFields(), source: "connector" })).toContain("tools");
    expect(validateListener({ ...emptyListenerFields(), source: "command" })).toContain("command");
    expect(validateListener({ ...emptyListenerFields(), every: "1" })).toContain("2 to 240");
  });
  it("comes back from a saved one unchanged", () => {
    const l = { id: "l1", title: "Team relay", source: "connector", state: "on", desk_id: "desk-1", people: ["Priya"], words: ["harbor"], note: "Pass it on.", base_minutes: 10, config: { name: "Relay", tools: ["mcp__relay__inbox"], hours: "09:00-17:00" } } as unknown as Listener;
    const { state: _state, desk_id, ...same } = l;
    expect(draftFromListener(fieldsFromListener(l), "l1")).toEqual({ ...same, desk_id, on: true });
  });
});

describe("row words", () => {
  const now = Date.parse("2026-12-27T12:00:00Z");
  const l = { state: "on" as const, last_check_at: "2026-12-27T11:58:00Z", last_news_at: null, next_check_at: "2026-12-27T12:05:00Z", last_status: null };
  it("says when it looked, what came of it and when it looks next", () => {
    expect(lookedWords(l, now)).toBe("Last looked 2 min ago \u00b7 nothing new \u00b7 next in 5 min");
    expect(lookedWords({ ...l, last_status: "Claude did not answer." }, now)).toBe("Last looked 2 min ago \u00b7 Claude did not answer. \u00b7 next in 5 min");
  });
  it("says who it is limited to", () => {
    expect(limitWords({ people: ["Jordan", "Sam"], words: [] })).toBe("Only from Jordan, Sam");
    expect(limitWords({ people: [], words: [] })).toBe("Everything");
  });
});
