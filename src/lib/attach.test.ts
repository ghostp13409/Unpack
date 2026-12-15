import { describe, expect, it } from "vitest";
import { mergePaths, withAttachments } from "./attach";

describe("mergePaths", () => {
  it("adds new paths and drops repeats", () => {
    expect(mergePaths(["C:/a.txt"], ["C:/b.txt", "C:/a.txt", "C:/b.txt"])).toEqual(["C:/a.txt", "C:/b.txt"]);
  });
});

describe("withAttachments", () => {
  it("adds one line per file after the text", () => {
    expect(withAttachments("Please read these.", ["C:/work/a.txt", "C:/work/b notes.md"])).toBe(
      "Please read these.\nAttached file: C:/work/a.txt\nAttached file: C:/work/b notes.md",
    );
  });
  it("keeps the text when there is nothing attached", () => {
    expect(withAttachments("  Hello  ", [])).toBe("Hello");
  });
  it("sends just the lines when there is no text", () => {
    expect(withAttachments("   ", ["C:/a.txt"])).toBe("Attached file: C:/a.txt");
  });
});
