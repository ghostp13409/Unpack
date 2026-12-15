import { describe, expect, it } from "vitest";
import { countLabel, emptyLabel, FILTERS, filterKinds, hitMeta, hitTarget, kindLabel, markParts } from "./search";
import type { SearchHit } from "./types";

const now = new Date("2026-12-11T10:00:00");
function hit(over: Partial<SearchHit>): SearchHit {
  return { kind: "decision", ref_id: "r1", task_id: "t1", slug: "atlas-importer", task_title: "Atlas importer", space: "Platform", text: "Read CSV first.", why: null, replaced: null, path: null, sender: null, when: "2026-12-07T09:00:00Z", ...over };
}

describe("filters", () => {
  it("has All first and maps each chip to back end kinds", () => {
    expect(FILTERS[0]).toMatchObject({ id: "all", label: "All", kinds: [] });
    expect(FILTERS.map((f) => f.label)).toEqual(["All", "Decisions", "Findings", "Asks", "Results", "Files", "Messages", "Tasks"]);
    expect(filterKinds("messages")).toEqual(["source"]);
    expect(filterKinds("files")).toEqual(["file"]);
    expect(filterKinds("all")).toEqual([]);
    expect(filterKinds("nonsense")).toEqual([]);
  });
});

describe("labels", () => {
  it("names each kind in plain words", () => {
    expect(kindLabel("source")).toBe("Message");
    expect(kindLabel("decision")).toBe("Decision");
    expect(kindLabel("checkpoint")).toBe("Checkpoint");
  });
  it("counts results", () => {
    expect(countLabel(0)).toBe("No results");
    expect(countLabel(1)).toBe("1 result");
    expect(countLabel(12)).toBe("12 results");
  });
  it("says what an empty box shows", () => {
    expect(emptyLabel("all")).toBe("Latest decisions and findings");
    expect(emptyLabel("files")).toBe("Latest files");
    expect(emptyLabel("messages")).toBe("Latest messages");
  });
});

describe("hitMeta", () => {
  it("joins kind, space and a short date", () => {
    expect(hitMeta(hit({}), now)).toBe("Decision · Platform · 7 Dec");
  });
  it("leaves out a missing space", () => {
    expect(hitMeta(hit({ kind: "source", space: "" }), now)).toBe("Message · 7 Dec");
  });
});

describe("hitTarget", () => {
  it("opens a file for files and for messages kept as a file", () => {
    expect(hitTarget(hit({ kind: "file", path: "C:/a/b.md" }))).toEqual({ type: "file", path: "C:/a/b.md" });
    expect(hitTarget(hit({ kind: "source", path: "C:/a/mail.eml" }))).toEqual({ type: "file", path: "C:/a/mail.eml" });
  });
  it("opens the task page for anything else with a task", () => {
    expect(hitTarget(hit({}))).toEqual({ type: "task", ref: "t1" });
    expect(hitTarget(hit({ task_id: null, slug: "atlas-importer" }))).toEqual({ type: "task", ref: "atlas-importer" });
    expect(hitTarget(hit({ kind: "source", path: null }))).toEqual({ type: "task", ref: "t1" });
  });
  it("does nothing when there is nowhere to go", () => {
    expect(hitTarget(hit({ task_id: null, slug: null }))).toBeNull();
  });
});

describe("markParts", () => {
  it("marks every word of the query, ignoring case", () => {
    expect(markParts("Skip the empty date rows", "Date empty")).toEqual([
      { text: "Skip the ", mark: false },
      { text: "empty", mark: true },
      { text: " ", mark: false },
      { text: "date", mark: true },
      { text: " rows", mark: false },
    ]);
  });
  it("returns the text whole when there is nothing to mark", () => {
    expect(markParts("Hello", "")).toEqual([{ text: "Hello", mark: false }]);
    expect(markParts("Hello", "zzz")).toEqual([{ text: "Hello", mark: false }]);
  });
  it("treats symbols in the query as plain text", () => {
    expect(markParts("cost (usd) is low", "(usd")).toEqual([
      { text: "cost ", mark: false },
      { text: "(usd", mark: true },
      { text: ") is low", mark: false },
    ]);
  });
});
