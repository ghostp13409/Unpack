import { describe, expect, it } from "vitest";
import { popupState, suggestionFrom, suggestionLine } from "./suggest";
import type { Suggestion } from "./types";

function sug(id: string, over: Partial<Suggestion> = {}): Suggestion {
  return { id, space: "Platform", title: `Task ${id}`, body: "Line one.\nLine two.", sender: null, source_kind: null, created_at: "2026-12-11T09:00:00Z", ...over };
}

describe("popupState", () => {
  it("shows the oldest open suggestion that was not closed", () => {
    const s = popupState([sug("a"), sug("b"), sug("c")], new Set(["a"]));
    expect(s?.current.id).toBe("b");
    expect(s?.index).toBe(1);
    expect(s?.total).toBe(2);
  });
  it("is null when none are left to show", () => {
    expect(popupState([sug("a")], new Set(["a"]))).toBeNull();
    expect(popupState([], new Set())).toBeNull();
  });
});

describe("suggestionLine", () => {
  it("joins space and the first line of the body", () => {
    expect(suggestionLine(sug("a"))).toBe("Platform · Line one.");
  });
  it("copes with an empty body or space", () => {
    expect(suggestionLine(sug("a", { body: "" }))).toBe("Platform");
    expect(suggestionLine(sug("a", { space: "" }))).toBe("Line one.");
  });
});

describe("suggestionFrom", () => {
  it("names the space and the sender when known", () => {
    expect(suggestionFrom(sug("a", { sender: "Alex Morgan" }))).toBe("Platform · from Alex Morgan");
    expect(suggestionFrom(sug("a"))).toBe("Platform");
  });
});
