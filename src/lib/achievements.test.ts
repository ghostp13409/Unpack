import { describe, expect, it } from "vitest";
import { achievementText, barWidths, cleanLinks, dateRange, didLines, formatNumber, groupByMonth, inputFrom, isWebLink, metricChip, metricRows, metricsFromRows, monthLabel, reviewText, valueUnit } from "./achievements";
import type { Achievement, Metric } from "./types";

const NOW = new Date("2026-12-20T12:00:00");

function ach(over: Partial<Achievement>): Achievement {
  return {
    id: "a",
    goal_id: null,
    goal_title: null,
    title: "Title",
    summary: "",
    background: "",
    did: "",
    value: "",
    helped: "",
    metrics: [],
    links: [],
    started_on: null,
    happened_on: "2026-12-09",
    status: "kept",
    tasks: [],
    ...over,
  };
}
const metric = (over: Partial<Metric> = {}): Metric => ({ label: "Time saved", value: 120, unit: "hours", before: null, note: "", ...over });

describe("monthLabel", () => {
  it("writes the full month and year", () => {
    expect(monthLabel("2026-12-09")).toBe("December 2026");
    expect(monthLabel("2026-01-31")).toBe("January 2026");
  });
});

describe("groupByMonth", () => {
  it("groups newest month first and newest day first inside", () => {
    const groups = groupByMonth([ach({ id: "1", happened_on: "2026-11-30" }), ach({ id: "2", happened_on: "2026-12-02" }), ach({ id: "3", happened_on: "2026-12-09" })]);
    expect(groups.map((g) => g.label)).toEqual(["December 2026", "November 2026"]);
    expect(groups[0].items.map((a) => a.id)).toEqual(["3", "2"]);
  });
  it("gives nothing for nothing", () => {
    expect(groupByMonth([])).toEqual([]);
  });
});

describe("numbers", () => {
  it("formats the same way everywhere", () => {
    expect(formatNumber(1180)).toBe("1,180");
    expect(formatNumber(2.5)).toBe("2.5");
    expect(formatNumber(Number.NaN)).toBe("");
  });
  it("joins a value and its unit", () => {
    expect(valueUnit(120, "hours")).toBe("120 hours");
    expect(valueUnit(40, "%")).toBe("40%");
    expect(valueUnit(7, "")).toBe("7");
    expect(metricChip(metric({ value: 1180, unit: "rows" }))).toBe("1,180 rows");
  });
  it("scales the before and after bars to the larger", () => {
    expect(barWidths(metric({ value: 1, before: 4 }))).toEqual({ before: 100, after: 25 });
    expect(barWidths(metric({ value: 90, before: 30 }))).toEqual({ before: (30 / 90) * 100, after: 100 });
  });
  it("has no bars without a before, or with nothing to compare", () => {
    expect(barWidths(metric({ before: null }))).toBeNull();
    expect(barWidths(metric({ value: 0, before: 0 }))).toBeNull();
  });
});

describe("dates and lines", () => {
  it("shows one day or a range", () => {
    expect(dateRange({ started_on: null, happened_on: "2026-12-09" }, NOW)).toBe("9 Dec");
    expect(dateRange({ started_on: "2026-12-09", happened_on: "2026-12-09" }, NOW)).toBe("9 Dec");
    expect(dateRange({ started_on: "2026-11-20", happened_on: "2026-12-09" }, NOW)).toBe("20 Nov to 9 Dec");
  });
  it("splits what I did into lines", () => {
    expect(didLines("Built the reader\n\n  Listed the odd rows  \n")).toEqual(["Built the reader", "Listed the odd rows"]);
  });
});

describe("achievementText", () => {
  it("writes the whole story, with no ids", () => {
    const text = achievementText(
      ach({
        id: "secret-id",
        goal_id: "secret-goal",
        title: "Atlas data move",
        summary: "The export now reaches the new database.",
        background: "The export had no way in.",
        did: "Built the readers\nListed the odd rows",
        value: "1,180 rows pass the checks.",
        helped: "The data team",
        started_on: "2026-11-20",
        metrics: [metric({ label: "Rows passing", value: 1180, unit: "rows" }), metric({ label: "Time to see an error", value: 1, unit: "minutes", before: 240, note: "was a customer call" })],
        links: [{ title: "Notes", url: "https://example.com/notes" }],
      }),
      NOW,
    );
    expect(text).toBe(
      [
        "Atlas data move",
        "20 Nov to 9 Dec",
        "",
        "The export now reaches the new database.",
        "",
        "Problem: The export had no way in.",
        "What I did:",
        "- Built the readers",
        "- Listed the odd rows",
        "Result: 1,180 rows pass the checks.",
        "Who it helped: The data team",
        "Numbers:",
        "- Rows passing: 1,180 rows",
        "- Time to see an error: 1 minutes (was 240 minutes) - was a customer call",
        "Evidence:",
        "- Notes: https://example.com/notes",
      ].join("\n"),
    );
    expect(text).not.toContain("secret");
  });
  it("leaves out what is empty", () => {
    expect(achievementText(ach({}), NOW)).toBe(["Title", "9 Dec"].join("\n"));
  });
});

describe("reviewText", () => {
  it("lists kept achievements by month, skipping suggestions", () => {
    const text = reviewText(
      [
        ach({ id: "1", title: "First", happened_on: "2026-12-09", value: "It worked." }),
        ach({ id: "2", title: "Second", happened_on: "2026-11-20", background: "B2" }),
        ach({ id: "3", title: "Not yet", status: "suggested" }),
      ],
      NOW,
    );
    expect(text).toBe(["December 2026", "", "First", "9 Dec", "Result: It worked.", "", "November 2026", "", "Second", "20 Nov", "Problem: B2"].join("\n"));
  });
  it("is empty with nothing kept", () => {
    expect(reviewText([])).toBe("");
  });
});

describe("the edit sheet", () => {
  it("round-trips metrics through the typed rows", () => {
    const metrics = [metric({ before: 200, note: "x" }), metric({ label: "Rows", value: 1180, unit: "rows" })];
    expect(metricsFromRows(metricRows(metrics))).toEqual({ metrics, error: null });
  });
  it("drops empty rows and trims", () => {
    const r = metricsFromRows([
      { label: " Hours saved ", value: "1,200", unit: " hours ", before: "", note: "" },
      { label: "", value: "", unit: "", before: "", note: "" },
    ]);
    expect(r.error).toBeNull();
    expect(r.metrics).toEqual([{ label: "Hours saved", value: 1200, unit: "hours", before: null, note: "" }]);
  });
  it("says what is wrong with a row", () => {
    expect(metricsFromRows([{ label: "", value: "5", unit: "", before: "", note: "" }]).error).toBe("Number 1: say what it measures.");
    expect(metricsFromRows([{ label: "Hours", value: "lots", unit: "", before: "", note: "" }]).error).toBe("Number 1: the value must be a number.");
    expect(metricsFromRows([{ label: "Hours", value: "5", unit: "", before: "many", note: "" }]).error).toBe('Number 1: "before" must be a number, or left empty.');
  });
  it("keeps the links that have an address", () => {
    expect(cleanLinks([{ title: " ", url: " https://example.com/a " }, { title: "Gone", url: "" }])).toEqual([{ title: "https://example.com/a", url: "https://example.com/a" }]);
  });
  it("builds the input without what the back end works out", () => {
    const input = inputFrom(ach({ id: "x", goal_id: "g", goal_title: "Goal", tasks: [{ slug: "s", title: "T" }] }));
    expect(input.id).toBe("x");
    expect(input.goal_id).toBe("g");
    expect(Object.keys(input)).not.toContain("goal_title");
    expect(Object.keys(input)).not.toContain("tasks");
    expect(Object.keys(input)).not.toContain("status");
  });
  it("opens only web links", () => {
    expect(isWebLink("https://example.com")).toBe(true);
    expect(isWebLink("C:/Windows/notepad.exe")).toBe(false);
  });
});
