import { describe, expect, it } from "vitest";
import {
  activeSchedules,
  deskWords,
  draftFromFields,
  emptyFields,
  fieldsFromSchedule,
  forDesk,
  lastRunWords,
  schedulePopup,
  suggestionText,
  timeWords,
  validateFields,
  whenWords,
} from "./schedules";
import type { Schedule } from "./types";

const sched = (over: Partial<Schedule> = {}): Schedule => ({
  id: "s1",
  desk_id: "desk-1",
  desk_name: "Morning updates",
  title: "Morning check",
  prompt: "Check my chat and email.",
  kind: "daily",
  every_minutes: null,
  at: "08:30",
  days: [1, 2, 3, 4, 5],
  state: "on",
  last_run_at: null,
  last_status: null,
  next_run_at: null,
  when: "Weekdays at 8:30",
  ...over,
});

const ok = { ...emptyFields("desk-1"), title: "Hourly look", prompt: "Look at my chat." };

describe("sheet to draft and back", () => {
  it("makes an every-hours draft", () => {
    expect(draftFromFields({ ...ok, n: "2", unit: "hours" })).toEqual({
      id: null,
      desk_id: "desk-1",
      title: "Hourly look",
      prompt: "Look at my chat.",
      kind: "every",
      every_minutes: 120,
      at: null,
      days: [],
      on: true,
    });
  });
  it("makes minutes, daily and weekday drafts", () => {
    expect(draftFromFields({ ...ok, n: "45", unit: "minutes" }).every_minutes).toBe(45);
    const daily = draftFromFields({ ...ok, mode: "daily", at: "07:15" }, "s9");
    expect(daily).toMatchObject({ id: "s9", kind: "daily", every_minutes: null, at: "07:15", days: [] });
    expect(draftFromFields({ ...ok, mode: "weekdays", at: "08:30" }).days).toEqual([1, 2, 3, 4, 5]);
  });
  it("sends no desk for whichever I used last, and trims the words", () => {
    const d = draftFromFields({ ...ok, deskId: "", title: "  Name  ", prompt: " Do it " });
    expect(d.desk_id).toBeNull();
    expect(d.title).toBe("Name");
    expect(d.prompt).toBe("Do it");
  });
  it("reads a schedule back into the sheet", () => {
    expect(fieldsFromSchedule(sched())).toMatchObject({ mode: "weekdays", at: "08:30", deskId: "desk-1", on: true });
    expect(fieldsFromSchedule(sched({ days: [], when: "Every day at 8:30" })).mode).toBe("daily");
    expect(fieldsFromSchedule(sched({ kind: "every", every_minutes: 180, at: null, days: [], desk_id: null, state: "off" }))).toMatchObject({
      mode: "every",
      n: "3",
      unit: "hours",
      deskId: "",
      on: false,
    });
    expect(fieldsFromSchedule(sched({ kind: "every", every_minutes: 45, at: null, days: [] }))).toMatchObject({ n: "45", unit: "minutes" });
  });
  it("round trips", () => {
    for (const s of [sched(), sched({ days: [] }), sched({ kind: "every", every_minutes: 90, at: null, days: [] })]) {
      const d = draftFromFields(fieldsFromSchedule(s), s.id);
      expect(d).toMatchObject({ kind: s.kind, every_minutes: s.every_minutes, at: s.at, days: s.days, desk_id: s.desk_id });
    }
  });
});

describe("checks", () => {
  it("needs a name and what to do", () => {
    expect(validateFields({ ...ok, title: " " })).toBe("Give it a name.");
    expect(validateFields({ ...ok, prompt: "" })).toBe("Say what to do each time.");
    expect(validateFields(ok)).toBeNull();
  });
  it("keeps every to 5 minutes or more", () => {
    expect(validateFields({ ...ok, n: "4", unit: "minutes" })).toBe("The shortest is every 5 minutes.");
    expect(validateFields({ ...ok, n: "5", unit: "minutes" })).toBeNull();
    expect(validateFields({ ...ok, n: "1", unit: "hours" })).toBeNull();
    expect(validateFields({ ...ok, n: "0", unit: "hours" })).toBe("Use a whole number, 1 or more.");
    expect(validateFields({ ...ok, n: "", unit: "hours" })).toBe("Use a whole number, 1 or more.");
    expect(validateFields({ ...ok, n: "1.5", unit: "hours" })).toBe("Use a whole number, 1 or more.");
  });
  it("needs a valid time for daily and weekdays", () => {
    expect(validateFields({ ...ok, mode: "daily", at: "" })).toBe("Pick a time.");
    expect(validateFields({ ...ok, mode: "weekdays", at: "25:00" })).toBe("Pick a time.");
    expect(validateFields({ ...ok, mode: "weekdays", at: "08:30" })).toBeNull();
    // The time is not looked at for "every".
    expect(validateFields({ ...ok, mode: "every", at: "" })).toBeNull();
  });
});

describe("words", () => {
  it("says when in words", () => {
    expect(whenWords({ kind: "every", every_minutes: 60, at: null, days: [] })).toBe("Every hour");
    expect(whenWords({ kind: "every", every_minutes: 120, at: null, days: [] })).toBe("Every 2 hours");
    expect(whenWords({ kind: "every", every_minutes: 30, at: null, days: [] })).toBe("Every 30 minutes");
    expect(whenWords({ kind: "every", every_minutes: 90, at: null, days: [] })).toBe("Every 90 minutes");
    expect(whenWords({ kind: "daily", every_minutes: null, at: "08:30", days: [] })).toBe("Every day at 8:30");
    expect(whenWords({ kind: "daily", every_minutes: null, at: "08:30", days: [1, 2, 3, 4, 5] })).toBe("Weekdays at 8:30");
    expect(whenWords({ kind: "daily", every_minutes: null, at: "17:05", days: [5, 1] })).toBe("Mon, Fri at 17:05");
  });
  it("drops the leading zero of a time", () => {
    expect(timeWords("08:05")).toBe("8:05");
    expect(timeWords("00:00")).toBe("0:00");
    expect(timeWords(null)).toBe("");
  });
  it("says the last run, or that there is none", () => {
    expect(lastRunWords({ last_run_at: null })).toBe("Not run yet");
    const now = new Date(2026, 11, 15, 12, 0);
    expect(lastRunWords({ last_run_at: new Date(2026, 11, 15, 8, 30).toISOString() }, now)).toMatch(/8:30|08:30/);
  });
  it("names the desk", () => {
    expect(deskWords({ desk_id: "d", desk_name: "Morning updates" })).toBe("Morning updates");
    expect(deskWords({ desk_id: null, desk_name: null })).toBe("Whichever I used last");
  });
  it("words a suggestion", () => {
    expect(suggestionText({ title: "Morning check", when: "Weekdays at 8:30" })).toBe("New schedule: Morning check, Weekdays at 8:30");
  });
});

describe("lists", () => {
  const list = [sched(), sched({ id: "s2", desk_id: "desk-2" }), sched({ id: "s3", state: "suggested" }), sched({ id: "s4", state: "off" })];
  it("leaves the suggested ones out of the list and the desk fold", () => {
    expect(activeSchedules(list).map((s) => s.id)).toEqual(["s1", "s2", "s4"]);
    expect(forDesk(list, "desk-1").map((s) => s.id)).toEqual(["s1", "s4"]);
  });
  it("pops up one suggestion at a time, skipping closed ones", () => {
    const sug = [sched({ id: "a", state: "suggested" }), sched({ id: "b", state: "suggested" })];
    expect(schedulePopup(sug, new Set())).toMatchObject({ current: { id: "a" }, index: 1, total: 2 });
    expect(schedulePopup(sug, new Set(["a"]))).toMatchObject({ current: { id: "b" }, total: 1 });
    expect(schedulePopup(sug, new Set(["a", "b"]))).toBeNull();
    expect(schedulePopup([], new Set())).toBeNull();
  });
});
