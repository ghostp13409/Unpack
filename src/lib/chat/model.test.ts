import { describe, expect, it } from "vitest";
import type { DeskEvent } from "../types";
import { canAlwaysAllow, fold, parseUnpackCommand, permissionDetail, toolSummary } from "./model";

const D = "desk-1";
const at = "2026-12-10T10:00:00Z";
let n = 0;
const ev = (e: Omit<DeskEvent, "desk_id" | "created_at" | "seq"> & { seq?: number }): DeskEvent =>
  ({ desk_id: D, created_at: at, seq: e.seq ?? ++n, ...e }) as DeskEvent;
const delta = (text: string) => ev({ kind: "delta", body: { text }, seq: 0 });
const status = (state: "starting" | "working" | "idle" | "stopped" | "error", message?: string) =>
  ev({ kind: "status", body: { state, message }, seq: 0 });

describe("fold", () => {
  it("marks an owner turn that a schedule sent", () => {
    const c = fold([
      ev({ kind: "user", body: { text: "Check my chat and email.", scheduled: "Morning check" } }),
      ev({ kind: "user", body: { text: "Hello" } }),
    ]);
    const [a, b] = c.items;
    expect(a).toMatchObject({ kind: "user", text: "Check my chat and email.", scheduled: "Morning check" });
    expect(b).toMatchObject({ kind: "user", text: "Hello" });
    expect(b).not.toHaveProperty("scheduled");
  });
  it("shows the owner's turn and the streamed answer while it is written", () => {
    const c = fold([ev({ kind: "user", body: { text: "Hi" } }), status("working"), delta("Hel"), delta("lo")]);
    expect(c.items.map((i) => i.kind)).toEqual(["user", "text"]);
    expect(c.items[1]).toMatchObject({ kind: "text", text: "Hello", streaming: true });
    expect(c.status).toBe("working");
  });

  it("replaces the deltas with the finished message", () => {
    const c = fold([
      ev({ kind: "user", body: { text: "Hi" } }),
      delta("Hel"),
      delta("lo"),
      ev({ kind: "assistant", body: { content: [{ type: "text", text: "Hello there." }] } }),
    ]);
    const texts = c.items.filter((i) => i.kind === "text");
    expect(texts).toHaveLength(1);
    expect(texts[0]).toMatchObject({ text: "Hello there.", streaming: false });
  });

  it("pairs a tool call with its result by tool_use_id", () => {
    const c = fold([
      ev({ kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "Read", input: { file_path: "C:/projects/atlas/notes.md" } }, { type: "tool_use", id: "t2", name: "Glob", input: { pattern: "*.md" } }] } }),
      ev({ kind: "tool_result", body: { tool_use_id: "t2", text: "a.md", is_error: false } }),
      ev({ kind: "tool_result", body: { tool_use_id: "t1", text: "# Notes", is_error: false } }),
    ]);
    const tools = c.items.filter((i) => i.kind === "tool");
    expect(tools).toHaveLength(2);
    expect(tools[0]).toMatchObject({ id: "t1", result: { text: "# Notes", is_error: false } });
    expect(tools[1]).toMatchObject({ id: "t2", result: { text: "a.md", is_error: false } });
  });

  it("leaves a tool call without a result open, and ignores a result for an unknown call", () => {
    const c = fold([
      ev({ kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "Bash", input: { command: "unpack status" } }] } }),
      ev({ kind: "tool_result", body: { tool_use_id: "nope", text: "x", is_error: false } }),
    ]);
    expect(c.items).toHaveLength(1);
    expect(c.items[0]).toMatchObject({ kind: "tool", result: null });
  });

  it("recognises unpack tell as a task card", () => {
    const c = fold([
      ev({ kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "Bash", input: { command: 'unpack tell atlas-importer "Sam wants the numbers by 4"' } }] } }),
      ev({ kind: "tool_result", body: { tool_use_id: "t1", text: "Recorded for Platform › Atlas importer. Handed over.", is_error: false } }),
    ]);
    expect(c.items[0]).toMatchObject({
      kind: "tool",
      task: { verb: "tell", ref: "atlas-importer", text: "Sam wants the numbers by 4" },
      result: { is_error: false },
    });
  });

  it("recognises unpack new and takes the task id from the result", () => {
    const c = fold([
      ev({ kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "Bash", input: { command: 'unpack new --space Platform --title "Beacon dashboard"' } }] } }),
      ev({ kind: "tool_result", body: { tool_use_id: "t1", text: "beacon-dashboard  4f2a9c10-0000-4000-8000-000000000001", is_error: false } }),
    ]);
    expect(c.items[0]).toMatchObject({
      kind: "tool",
      task: { verb: "new", space: "Platform", title: "Beacon dashboard", ref: "4f2a9c10-0000-4000-8000-000000000001" },
    });
  });

  it("keeps a new-task card without a ref until the result arrives", () => {
    const c = fold([
      ev({ kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "Bash", input: { command: 'unpack new --space Cloud --title "Rotate keys"' } }] } }),
    ]);
    expect(c.items[0]).toMatchObject({ task: { verb: "new", ref: null, title: "Rotate keys" } });
  });

  it("marks a permission card answered when permission_done follows", () => {
    const c = fold([
      ev({ kind: "permission", body: { id: "p1", tool: "WebFetch", input: { url: "https://example.com" } } }),
      ev({ kind: "permission", body: { id: "p2", tool: "Write", input: {} } }),
      ev({ kind: "permission_done", body: { id: "p1", decision: "always" } }),
    ]);
    expect(c.items).toMatchObject([
      { kind: "permission", id: "p1", decision: "always" },
      { kind: "permission", id: "p2", decision: null },
    ]);
  });

  it("ignores a stored event that arrives twice", () => {
    const u = ev({ kind: "user", body: { text: "Hi" }, seq: 41 });
    const a = ev({ kind: "assistant", body: { content: [{ type: "text", text: "Hello." }] }, seq: 42 });
    const c = fold([u, a, u, a]);
    expect(c.items).toHaveLength(2);
  });

  it("never drops deltas as duplicates (they all have seq 0)", () => {
    const c = fold([delta("a"), delta("a")]);
    expect(c.items[0]).toMatchObject({ text: "aa" });
  });

  it("shows a failed turn as an error line", () => {
    const c = fold([
      ev({ kind: "user", body: { text: "Hi" } }),
      ev({ kind: "result", body: { is_error: true, text: "The login has expired.", duration_ms: 20 } }),
    ]);
    expect(c.items[1]).toMatchObject({ kind: "error", text: "The login has expired." });
  });

  it("adds nothing for a turn that ended well, and the desk is idle again", () => {
    const c = fold([status("working"), ev({ kind: "result", body: { is_error: false, duration_ms: 900 } })]);
    expect(c.items).toHaveLength(0);
    expect(c.status).toBe("idle");
  });

  it("keeps the text written so far when a turn ends without a finished message", () => {
    const c = fold([delta("Half an ans"), ev({ kind: "result", body: { is_error: true, text: "Stopped.", duration_ms: 5 } })]);
    expect(c.items).toMatchObject([
      { kind: "text", text: "Half an ans", streaming: false },
      { kind: "error", text: "Stopped." },
    ]);
  });

  it("shows a status error with its message as an error line", () => {
    const c = fold([status("working"), status("error", "The front desk stopped: out of memory")]);
    expect(c.items).toMatchObject([{ kind: "error", text: "The front desk stopped: out of memory" }]);
    expect(c.status).toBe("error");
  });

  it("keeps update cards in place", () => {
    const body = { task_id: "t", slug: "atlas-importer", space: "Platform", title: "Atlas importer", entry_id: "e1", entry_kind: "report" as const, body: "Done." };
    const c = fold([ev({ kind: "user", body: { text: "Hi" } }), ev({ kind: "update", body })]);
    expect(c.items[1]).toMatchObject({ kind: "update", update: body });
  });

  it("keeps the context, the suggested answer and the steps on question and guide cards", () => {
    const base = { task_id: "t", slug: "atlas-importer", space: "Platform", title: "Atlas importer", entry_id: "e1" };
    const question = { ...base, entry_kind: "question" as const, body: "Skip rows with no date?", options: ["Yes", "No"], context: "14 rows have no date.", recommend: "Yes" };
    const guide = {
      ...base,
      entry_id: "e2",
      entry_kind: "guide" as const,
      body: "Set up the Atlas key",
      steps: [{ text: "Open the settings", cmd: "atlas settings", link: "https://example.com/atlas", done: false }],
    };
    const c = fold([ev({ kind: "update", body: question }), ev({ kind: "update", body: guide })]);
    expect(c.items[0]).toMatchObject({ kind: "update", update: { context: "14 rows have no date.", recommend: "Yes" } });
    expect(c.items[1]).toMatchObject({ kind: "update", update: { entry_kind: "guide", steps: [{ cmd: "atlas settings" }] } });
  });

  it("gives every item a unique key", () => {
    const c = fold([
      ev({ kind: "user", body: { text: "a" } }),
      ev({ kind: "assistant", body: { content: [{ type: "text", text: "b" }, { type: "tool_use", id: "t1", name: "Read", input: {} }, { type: "text", text: "c" }] } }),
      delta("d"),
    ]);
    const keys = c.items.map((i) => i.key);
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe("parseUnpackCommand", () => {
  it("reads tell with a quoted message", () => {
    expect(parseUnpackCommand(`unpack tell beacon-alerts "Jordan says the alert fired twice"`)).toEqual({
      verb: "tell",
      ref: "beacon-alerts",
      text: "Jordan says the alert fired twice",
      space: null,
      title: null,
    });
  });

  it("reads answer with a question id", () => {
    expect(parseUnpackCommand(`unpack answer 9f8e7d6c 'Fix it now'`)).toMatchObject({ verb: "answer", ref: "9f8e7d6c", text: "Fix it now" });
  });

  it("accepts unpack.exe with a folder in front and a cd before it", () => {
    expect(parseUnpackCommand(`cd C:/projects/atlas && C:/tools/unpack.exe tell atlas-importer "go"`)).toMatchObject({ verb: "tell", ref: "atlas-importer" });
  });

  it("ignores other unpack commands and other programs", () => {
    expect(parseUnpackCommand("unpack status")).toBeNull();
    expect(parseUnpackCommand("unpack find importer")).toBeNull();
    expect(parseUnpackCommand("git status")).toBeNull();
  });
});

describe("toolSummary", () => {
  it("names the file, pattern or command", () => {
    expect(toolSummary("Read", { file_path: "C:/projects/atlas/notes.md" })).toBe("Read C:/projects/atlas/notes.md");
    expect(toolSummary("Grep", { pattern: "importer" })).toBe("Search for importer");
    expect(toolSummary("Glob", { pattern: "**/*.md" })).toBe("Find files **/*.md");
    expect(toolSummary("Bash", { command: "unpack status\nunpack inbox" })).toBe("unpack status");
    expect(toolSummary("Skill", { skill: "summarise" })).toBe("Use skill summarise");
    expect(toolSummary("mcp__desk__other", {})).toBe("other (desk)");
    expect(toolSummary("Unknown", {})).toBe("Unknown");
  });
});

describe("shell tools other than Bash", () => {
  it("summarises a PowerShell call by its command", () => {
    expect(toolSummary("PowerShell", { command: "unpack status\nmore" })).toBe("unpack status");
  });
  it("names a connector tool in plain words", () => {
    expect(toolSummary("mcp__mail__search_messages", { query: "atlas" })).toBe("search messages (mail)");
  });
  it("shows an unpack tell run through PowerShell as a task card", () => {
    const events: DeskEvent[] = [
      { desk_id: "d", seq: 1, kind: "assistant", body: { content: [{ type: "tool_use", id: "t1", name: "PowerShell", input: { command: 'unpack tell atlas-importer "Numbers by 4"' } }] }, created_at: "2026-01-01T10:00:00Z" },
    ];
    const items = fold(events).items;
    expect(items.some((i) => i.kind === "tool" && i.task?.verb === "tell")).toBe(true);
  });
});

describe("permissionDetail", () => {
  it("shows every line of a shell command", () => {
    const command = "cd C:/projects/atlas\nnpm test\nunpack tell atlas-importer \"Sam is ready\"";
    expect(permissionDetail("Bash", { command })).toBe(command);
    expect(permissionDetail("PowerShell", { command: "Get-ChildItem\nRemove-Item x" })).toBe("Get-ChildItem\nRemove-Item x");
  });

  it("shows the path and the content of a Write", () => {
    const text = permissionDetail("Write", { file_path: "C:/projects/atlas/notes.md", content: "# Notes\nfor Alex Morgan" });
    expect(text).toContain("C:/projects/atlas/notes.md");
    expect(text).toContain("# Notes");
    expect(text).toContain("for Alex Morgan");
    expect(text).toBe(JSON.stringify({ file_path: "C:/projects/atlas/notes.md", content: "# Notes\nfor Alex Morgan" }, null, 2));
  });

  it("cuts a very long input at 6000 characters and says so", () => {
    const text = permissionDetail("Edit", { new_string: "x".repeat(20_000) });
    expect(text.endsWith("\n… cut")).toBe(true);
    expect(text.length).toBe(6000 + "\n… cut".length);
  });

  it("does not cut a short input", () => {
    expect(permissionDetail("WebFetch", { url: "https://example.com/atlas" })).not.toContain("cut");
  });

  it("falls back to JSON when a shell input has no command text", () => {
    expect(permissionDetail("Bash", { other: 1 })).toBe(JSON.stringify({ other: 1 }, null, 2));
    expect(permissionDetail("Bash", null)).toBe("{}");
  });
});

describe("canAlwaysAllow", () => {
  it("allows only web tools and connector tools", () => {
    expect(canAlwaysAllow("WebFetch")).toBe(true);
    expect(canAlwaysAllow("WebSearch")).toBe(true);
    expect(canAlwaysAllow("mcp__Slack__send_message")).toBe(true);
  });

  it("refuses everything else", () => {
    for (const t of ["Bash", "PowerShell", "Write", "Edit", "NotebookEdit", "Mystery", "", "mcp_one"]) expect(canAlwaysAllow(t)).toBe(false);
  });
});
