import { describe, expect, it } from "vitest";
import { groupByMonth, monthLabel, proofLine, reviewText } from "./achievements";
import type { Achievement } from "./types";

function ach(over: Partial<Achievement>): Achievement {
  return { id: "a", task_id: "t", slug: "atlas-importer", task_title: "Atlas importer", space: "Platform", title: "Title", background: "Why it mattered.", value: "What it gave us.", happened_on: "2026-12-09", status: "kept", files: [], messages: 0, ...over };
}
const file = (n: number) => ({ id: `f${n}`, path: `C:/x/f${n}.md`, title: `f${n}.md`, summary: "", created_at: "2026-12-09T10:00:00Z", exists: true });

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

describe("proofLine", () => {
  it("counts files and messages", () => {
    expect(proofLine(ach({ files: [file(1), file(2)], messages: 1 }))).toBe("2 files · 1 message as proof");
    expect(proofLine(ach({ files: [file(1)], messages: 0 }))).toBe("1 file as proof");
    expect(proofLine(ach({ files: [], messages: 3 }))).toBe("3 messages as proof");
  });
  it("is empty without proof", () => {
    expect(proofLine(ach({}))).toBe("");
  });
});

describe("reviewText", () => {
  it("lists kept achievements by month, skipping suggestions", () => {
    const text = reviewText([
      ach({ id: "1", title: "First", happened_on: "2026-12-09", space: "Platform" }),
      ach({ id: "2", title: "Second", happened_on: "2026-11-20", space: "Cloud", background: "B2", value: "V2" }),
      ach({ id: "3", title: "Not yet", status: "suggested" }),
    ]);
    expect(text).toBe(
      [
        "December 2026",
        "",
        "First",
        "Background: Why it mattered.",
        "Value: What it gave us.",
        "Platform · 9 Dec",
        "",
        "November 2026",
        "",
        "Second",
        "Background: B2",
        "Value: V2",
        "Cloud · 20 Nov",
      ].join("\n"),
    );
  });
  it("leaves out empty background or value lines", () => {
    expect(reviewText([ach({ background: "", value: "" , space: ""})])).toBe(["December 2026", "", "Title", "9 Dec"].join("\n"));
  });
  it("is empty with nothing kept", () => {
    expect(reviewText([])).toBe("");
  });
});
