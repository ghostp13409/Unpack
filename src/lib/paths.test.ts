import { describe, expect, it } from "vitest";
import { baseName, breadcrumbs, findPaths, isAbsPath, splitPaths } from "./paths";

describe("findPaths", () => {
  it("finds Windows paths with either slash", () => {
    expect(findPaths("Saved to C:/projects/atlas/notes.md today").map((p) => p.path)).toEqual(["C:/projects/atlas/notes.md"]);
    expect(findPaths("See C:\\projects\\beacon\\plan.txt").map((p) => p.path)).toEqual(["C:\\projects\\beacon\\plan.txt"]);
  });

  it("drops trailing punctuation but keeps the extension", () => {
    expect(findPaths("The file is C:/projects/atlas/notes.md.").map((p) => p.path)).toEqual(["C:/projects/atlas/notes.md"]);
    expect(findPaths("(see C:/projects/atlas/notes.md),").map((p) => p.path)).toEqual(["C:/projects/atlas/notes.md"]);
  });

  it("finds Unix paths", () => {
    expect(findPaths("at /home/sam/atlas/run.sh now").map((p) => p.path)).toEqual(["/home/sam/atlas/run.sh"]);
  });

  it("finds network share paths", () => {
    expect(findPaths("on \\\\files\\shared\\report.xlsx").map((p) => p.path)).toEqual(["\\\\files\\shared\\report.xlsx"]);
    expect(findPaths("on //files/shared/report.xlsx.").map((p) => p.path)).toEqual(["//files/shared/report.xlsx"]);
    expect(findPaths("(\\\\files\\shared\\a.md) and //files/shared/b.md").map((p) => p.path)).toEqual(["\\\\files\\shared\\a.md", "//files/shared/b.md"]);
  });

  it("finds folders as well as files", () => {
    expect(findPaths("Look in C:/projects/atlas and C:\\projects\\beacon\\out, then stop").map((p) => p.path)).toEqual(["C:/projects/atlas", "C:\\projects\\beacon\\out"]);
    expect(findPaths("the folder is /home/sam/atlas/").map((p) => p.path)).toEqual(["/home/sam/atlas/"]);
    expect(findPaths("open /tmp now").map((p) => p.path)).toEqual(["/tmp"]);
  });

  it("finds paths that start with ~", () => {
    expect(findPaths("saved in ~/atlas/out.csv.").map((p) => p.path)).toEqual(["~/atlas/out.csv"]);
    expect(findPaths("(~/projects)").map((p) => p.path)).toEqual(["~/projects"]);
    expect(findPaths("a~/b is not one")).toEqual([]);
  });

  it("keeps trailing punctuation out of a folder path", () => {
    expect(findPaths("Is it C:/projects/atlas?").map((p) => p.path)).toEqual(["C:/projects/atlas"]);
    expect(findPaths("see \"C:/projects/atlas\"; ok").map((p) => p.path)).toEqual(["C:/projects/atlas"]);
  });

  it("ignores words with slashes and web addresses", () => {
    expect(findPaths("and/or the 2026/12 plan")).toEqual([]);
    expect(findPaths("open https://example.com/a/b")).toEqual([]);
    expect(findPaths("a single /word and a // comment")).toEqual([]);
  });

  it("returns where each path sits in the text", () => {
    const text = "one C:/a/b.md two C:/c/d.md";
    const found = findPaths(text);
    expect(found.map((p) => text.slice(p.start, p.end))).toEqual(["C:/a/b.md", "C:/c/d.md"]);
  });
});

describe("splitPaths", () => {
  it("splits text around paths", () => {
    expect(splitPaths("read C:/a/b.md please")).toEqual(["read ", { path: "C:/a/b.md" }, " please"]);
    expect(splitPaths("nothing here")).toEqual(["nothing here"]);
  });
});

describe("isAbsPath / baseName", () => {
  it("tells absolute paths apart", () => {
    expect(isAbsPath("C:/projects/x.md")).toBe(true);
    expect(isAbsPath("D:\\x")).toBe(true);
    expect(isAbsPath("/home/sam/x")).toBe(true);
    expect(isAbsPath("notes.md")).toBe(false);
    expect(isAbsPath("~/atlas/x.md")).toBe(true);
    expect(isAbsPath("\\\\files\\shared\\x.md")).toBe(true);
    expect(isAbsPath("//files/shared/x.md")).toBe(true);
    expect(isAbsPath("https://example.com/x")).toBe(false);
  });

  it("takes the last part of a path", () => {
    expect(baseName("C:/projects/atlas/notes.md")).toBe("notes.md");
    expect(baseName("C:\\projects\\atlas\\")).toBe("atlas");
  });
});

describe("breadcrumbs", () => {
  it("lists the folders on the way, each with its own path", () => {
    expect(breadcrumbs("C:/projects/atlas/out")).toEqual([
      { name: "C:", path: "C:/" },
      { name: "projects", path: "C:/projects" },
      { name: "atlas", path: "C:/projects/atlas" },
      { name: "out", path: "C:/projects/atlas/out" },
    ]);
  });

  it("keeps the slash style and ignores a trailing slash", () => {
    expect(breadcrumbs("C:\\projects\\beacon\\")).toEqual([
      { name: "C:", path: "C:\\" },
      { name: "projects", path: "C:\\projects" },
      { name: "beacon", path: "C:\\projects\\beacon" },
    ]);
  });

  it("handles Unix, home and network paths", () => {
    expect(breadcrumbs("/home/sam")).toEqual([
      { name: "/", path: "/" },
      { name: "home", path: "/home" },
      { name: "sam", path: "/home/sam" },
    ]);
    expect(breadcrumbs("~/atlas")).toEqual([
      { name: "~", path: "~" },
      { name: "atlas", path: "~/atlas" },
    ]);
    expect(breadcrumbs("\\\\files\\shared\\atlas")).toEqual([
      { name: "\\\\files\\shared", path: "\\\\files\\shared" },
      { name: "atlas", path: "\\\\files\\shared\\atlas" },
    ]);
  });
});
