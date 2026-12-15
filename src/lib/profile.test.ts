import { describe, expect, it } from "vitest";
import { composeNotes, fixDefault, hasLoginChoice, loginOptions, needsHerdr, OWNER_NOTES_MAX, pickedLine, terminalLines, validateLogins } from "./profile";
import type { TerminalCheck } from "./types";

const tool = (found: boolean, running: boolean, detail = "") => ({ found, running, detail });
const check = (over: Partial<TerminalCheck> = {}): TerminalCheck => ({
  herdr_app: tool(true, true),
  herdr: tool(false, false),
  claude: tool(true, true, "2.1.0"),
  picked: "herdr-app",
  ...over,
});

describe("terminalLines", () => {
  it("says what was found in plain words", () => {
    const lines = terminalLines(check());
    expect(lines.map((l) => `${l.label}: ${l.text}`)).toEqual([
      "Herdr desktop app: found and running",
      "Herdr terminal version: not found",
      "Claude Code: found and running (2.1.0)",
    ]);
    expect(lines.map((l) => l.mark)).toEqual(["ok", "no", "ok"]);
  });
  it("tells found but not running, with the reason", () => {
    const [app] = terminalLines(check({ herdr_app: tool(true, false, "Open Herdr first") }));
    expect(app.text).toBe("found, not running (Open Herdr first)");
    expect(app.mark).toBe("warn");
  });
});

describe("needsHerdr and pickedLine", () => {
  it("needs Herdr only when neither is found", () => {
    expect(needsHerdr(check())).toBe(false);
    expect(needsHerdr(check({ herdr_app: tool(false, false), picked: null }))).toBe(true);
    expect(needsHerdr(check({ herdr_app: tool(false, false), herdr: tool(true, true), picked: "herdr" }))).toBe(false);
  });
  it("names where sessions will open", () => {
    expect(pickedLine(check(), "")).toContain("desktop app");
    expect(pickedLine(check(), "herdr")).toContain("terminal version");
    expect(pickedLine(check({ herdr_app: tool(false, false), picked: null }), "")).toBe("Herdr is needed to run sessions.");
    expect(pickedLine(check({ herdr_app: tool(true, false), picked: null }), "")).toBe("Open Herdr, then check again.");
  });
});

describe("validateLogins", () => {
  it("drops empty rows and trims", () => {
    const r = validateLogins([
      { name: " one ", command: " claude-one ", config_dir: "" },
      { name: "", command: "", config_dir: "" },
    ]);
    expect(r.errors).toEqual([]);
    expect(r.accounts).toEqual([{ name: "one", command: "claude-one", config_dir: "" }]);
  });
  it("needs a name when anything else is filled", () => {
    const r = validateLogins([{ name: "", command: "claude-two", config_dir: "" }]);
    expect(r.errors).toEqual(["Row 1: give the login a name."]);
    expect(r.accounts).toEqual([]);
  });
  it("refuses odd names and repeated names", () => {
    const r = validateLogins([
      { name: "one", command: "", config_dir: "" },
      { name: "ONE", command: "", config_dir: "" },
      { name: "my login", command: "", config_dir: "" },
    ]);
    expect(r.errors).toEqual(['Row 2: "ONE" is used twice.', "Row 3: use letters, numbers, - or _ in the name."]);
    expect(r.accounts.map((a) => a.name)).toEqual(["one"]);
  });
});

describe("logins and the picker", () => {
  const accounts = [
    { name: "one", command: "", config_dir: "" },
    { name: "two", command: "", config_dir: "C:/Users/sam/.claude-two" },
  ];
  it("keeps the default only while it exists", () => {
    expect(fixDefault(accounts, "two")).toBe("two");
    expect(fixDefault(accounts, "three")).toBe("");
  });
  it("offers a choice only with more than one login", () => {
    expect(hasLoginChoice({ accounts: [] })).toBe(false);
    expect(hasLoginChoice({ accounts: accounts.slice(0, 1) })).toBe(false);
    expect(hasLoginChoice({ accounts })).toBe(true);
  });
  it("marks the default one", () => {
    expect(loginOptions({ accounts, account_default: "two" })).toEqual([
      { value: "one", label: "one" },
      { value: "two", label: "two (default)" },
    ]);
    expect(loginOptions({ accounts, account_default: "" })[0]).toEqual({ value: "", label: "Standard login (default)" });
  });
});

describe("composeNotes", () => {
  it("adds the two answers under what is there", () => {
    expect(composeNotes("I like short answers.", "VS Code, projects in C:/projects", "Never push without asking")).toBe(
      "I like short answers.\nI run my work with: VS Code, projects in C:/projects\nAlways or never: Never push without asking",
    );
  });
  it("leaves empty answers out and respects the limit", () => {
    expect(composeNotes("", "", "")).toBe("");
    expect(composeNotes("", "x".repeat(OWNER_NOTES_MAX + 50), "").length).toBe(OWNER_NOTES_MAX);
  });
});
