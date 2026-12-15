import { describe, expect, it } from "vitest";
import { dayMonth, daysBetween, formatDue, formatDateTime } from "./dates";

describe("daysBetween", () => {
  it("counts whole days from a to b", () => {
    expect(daysBetween("2026-11-01", "2026-11-04")).toBe(3);
    expect(daysBetween("2026-11-04", "2026-11-01")).toBe(-3);
    expect(daysBetween("2026-10-30", "2026-11-01")).toBe(2);
  });
});

describe("formatDue", () => {
  const today = "2026-11-01";
  it("overdue", () => {
    expect(formatDue("2026-10-30", today)).toEqual({ label: "Overdue 2d", tone: "overdue" });
  });
  it("today and tomorrow", () => {
    expect(formatDue("2026-11-01", today)).toEqual({ label: "Today", tone: "today" });
    expect(formatDue("2026-11-02", today)).toEqual({ label: "Tomorrow", tone: "soon" });
  });
  it("within the week is soon, later is a short date", () => {
    expect(formatDue("2026-11-05", today)).toEqual({ label: "Nov 5", tone: "soon" });
    expect(formatDue("2026-11-20", today)).toEqual({ label: "Nov 20", tone: "normal" });
  });
});

describe("formatDateTime", () => {
  it("renders an ISO timestamp as a short local string", () => {
    const out = formatDateTime("2026-11-01T17:12:00Z");
    expect(out).toMatch(/Nov 1/);
    expect(out).toMatch(/\d{1,2}:\d{2}/);
  });
});

describe("dayMonth", () => {
  const now = new Date("2026-12-11T10:00:00");
  it("writes the day first, without a year in the current year", () => {
    expect(dayMonth("2026-12-09", now)).toBe("9 Dec");
    expect(dayMonth("2026-12-07T23:30:00Z", now)).toMatch(/^(7|8) Dec$/);
  });
  it("adds the year for other years", () => {
    expect(dayMonth("2025-03-02", now)).toBe("2 Mar 2025");
  });
  it("is empty for nonsense", () => {
    expect(dayMonth("", now)).toBe("");
  });
});
