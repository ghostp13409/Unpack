/** Folds a front desk's events into what the conversation shows. Pure; no React. */
import type { DeskEvent, DeskStatus, PermissionDecision, UpdateBody } from "../types";

export interface ToolResult {
  text: string;
  is_error: boolean;
  /** Set when the text was shortened: the stored event that holds all of it. */
  seq?: number;
}

/** An `unpack new|tell|answer` call: shown as a card naming the task. */
export interface TaskAction {
  verb: "new" | "tell" | "answer";
  /** Task id or slug (`tell`, `new` once its result is in); question id for `answer`. */
  ref: string | null;
  text: string | null;
  space: string | null;
  title: string | null;
}

export type ChatItem =
  | { kind: "user"; key: string; text: string; at: string; /** The title of the schedule or message watch that sent it. */ scheduled?: string; listener?: boolean }
  | { kind: "text"; key: string; text: string; streaming: boolean }
  | { kind: "tool"; key: string; id: string; name: string; input: Record<string, unknown>; result: ToolResult | null; task: TaskAction | null }
  | { kind: "update"; key: string; update: UpdateBody; at: string }
  | { kind: "permission"; key: string; id: string; tool: string; input: unknown; decision: PermissionDecision | null }
  | { kind: "error"; key: string; text: string };

export interface Conversation {
  items: ChatItem[];
  /** The last live status, or null when none came in (history only). */
  status: DeskStatus | null;
}

export function fold(events: DeskEvent[]): Conversation {
  const { items, status, stream } = foldSettled(events);
  return { items: withStream(items, stream), status };
}

const withStream = (items: ChatItem[], stream: string): ChatItem[] => (stream ? [...items, { kind: "text", key: "stream", text: stream, streaming: true }] : items);

/**
 * `fold` that remembers its last answer: while text streams in, only the piece being written is made again,
 * and every earlier item is the same object as before.
 */
export function makeFolder(): (events: DeskEvent[]) => Conversation {
  let head: DeskEvent[] = [];
  let done: ReturnType<typeof foldSettled> | null = null;
  return (events) => {
    let end = events.length;
    while (end > 0 && events[end - 1].kind === "delta") end--;
    if (!done || head.length !== end || head.some((e, i) => e !== events[i])) {
      head = events.slice(0, end);
      done = foldSettled(head);
    }
    let stream = done.stream;
    for (let i = end; i < events.length; i++) {
      const e = events[i];
      if (e.kind === "delta") stream += e.body.text;
    }
    return { items: withStream(done.items, stream), status: done.status };
  };
}

/** The items, and the text still being written after the last of them. */
function foldSettled(events: DeskEvent[]): Conversation & { stream: string } {
  const items: ChatItem[] = [];
  const seen = new Set<number>();
  const tools = new Map<string, Extract<ChatItem, { kind: "tool" }>>();
  const perms = new Map<string, Extract<ChatItem, { kind: "permission" }>>();
  let stream = "";
  let status: DeskStatus | null = null;
  let live = 0;

  /** Text written so far that no finished message replaced: keep it, no longer streaming. */
  const settle = () => {
    if (stream) items.push({ kind: "text", key: `s${live++}`, text: stream, streaming: false });
    stream = "";
  };

  for (const e of events) {
    if (e.seq > 0) {
      if (seen.has(e.seq)) continue;
      seen.add(e.seq);
    }
    const key = `e${e.seq}`;
    switch (e.kind) {
      case "user":
        settle();
        items.push({ kind: "user", key, text: e.body.text, at: e.created_at, ...(e.body.scheduled ? { scheduled: e.body.scheduled } : {}), ...(e.body.listener ? { listener: true } : {}) });
        break;
      case "delta":
        stream += e.body.text;
        break;
      case "assistant":
        stream = "";
        e.body.content.forEach((b, i) => {
          if (b.type === "text") {
            if (b.text.trim()) items.push({ kind: "text", key: `${key}-${i}`, text: b.text, streaming: false });
          } else if (b.type === "tool_use") {
            const input = b.input ?? {};
            const command = isShell(b.name) && typeof input.command === "string" ? input.command : null;
            const item = { kind: "tool" as const, key: `${key}-${i}`, id: b.id, name: b.name, input, result: null, task: command ? parseUnpackCommand(command) : null };
            tools.set(b.id, item);
            items.push(item);
          }
        });
        break;
      case "tool_result": {
        const t = tools.get(e.body.tool_use_id);
        if (!t) break;
        t.result = { text: e.body.text, is_error: e.body.is_error, ...(e.body.cut ? { seq: e.seq } : {}) };
        if (t.task?.verb === "new" && !e.body.is_error) {
          const m = /^\s*(\S+)\s+(\S+)/.exec(e.body.text);
          if (m) t.task = { ...t.task, ref: m[2] };
        }
        break;
      }
      case "result":
        settle();
        if (e.body.is_error) items.push({ kind: "error", key, text: e.body.text?.trim() || "The answer stopped with an error." });
        if (status === "working" || status === "starting") status = "idle";
        break;
      case "status":
        status = e.body.state;
        if (e.body.state === "error") {
          settle();
          items.push({ kind: "error", key: `s${live++}`, text: e.body.message?.trim() || "The front desk stopped with an error." });
        }
        break;
      case "update":
        items.push({ kind: "update", key, update: e.body, at: e.created_at });
        break;
      case "permission": {
        const p = { kind: "permission" as const, key, id: e.body.id, tool: e.body.tool, input: e.body.input, decision: null };
        perms.set(e.body.id, p);
        items.push(p);
        break;
      }
      case "permission_done": {
        const p = perms.get(e.body.id);
        if (p) p.decision = e.body.decision;
        break;
      }
    }
  }
  return { items, status, stream };
}

/** Splits a command line into words, honouring single and double quotes. */
function words(cmd: string): string[] {
  const out: string[] = [];
  const re = /"((?:[^"\\]|\\.)*)"|'([^']*)'|(\S+)/g;
  for (let m = re.exec(cmd); m; m = re.exec(cmd)) {
    out.push(m[1] !== undefined ? m[1].replace(/\\(.)/g, "$1") : (m[2] ?? m[3]));
  }
  return out;
}

/** Reads `unpack new|tell|answer …` out of a Bash command; null for anything else. */
export function parseUnpackCommand(cmd: string): TaskAction | null {
  const w = words(cmd);
  const at = w.findIndex((x, i) => /^unpack(\.exe)?$/i.test(x.split(/[\\/]/).pop() ?? "") && ["new", "tell", "answer"].includes(w[i + 1]));
  if (at < 0) return null;
  const verb = w[at + 1] as TaskAction["verb"];
  const args = w.slice(at + 2);
  const end = args.findIndex((x) => x === "&&" || x === ";" || x === "|" || x === "||");
  const rest = end < 0 ? args : args.slice(0, end);
  const flag = (name: string) => {
    const i = rest.indexOf(`--${name}`);
    return i >= 0 && i + 1 < rest.length ? rest[i + 1] : null;
  };
  if (verb === "new") return { verb, ref: null, text: null, space: flag("space"), title: flag("title") };
  const positional = rest.filter((x, i) => !x.startsWith("--") && !rest[i - 1]?.startsWith("--"));
  return { verb, ref: positional[0] ?? null, text: positional.slice(1).join(" ") || flag("text"), space: null, title: null };
}

/** The tools that run a command line. */
export const isShell = (name: string) => name === "Bash" || name === "PowerShell";

/** Only web and connector tools may be always allowed; the back end enforces the same rule. */
export const canAlwaysAllow = (tool: string) => tool === "WebFetch" || tool === "WebSearch" || tool.startsWith("mcp__");

const DETAIL_MAX = 6000;

/** Everything that will run, for the approval card: the whole command, or the input as JSON (cut when very long). */
export function permissionDetail(tool: string, input: unknown): string {
  const obj = input && typeof input === "object" ? (input as Record<string, unknown>) : {};
  if (isShell(tool) && typeof obj.command === "string") return obj.command;
  const json = JSON.stringify(obj, null, 2);
  return json.length > DETAIL_MAX ? `${json.slice(0, DETAIL_MAX)}\n… cut` : json;
}

/** One quiet line for a tool call. */
export function toolSummary(name: string, input: Record<string, unknown>): string {
  const s = (k: string) => (typeof input[k] === "string" ? (input[k] as string) : "");
  switch (name) {
    case "Read":
    case "Write":
    case "Edit":
      return `${name} ${s("file_path")}`.trim();
    case "Grep":
      return `Search for ${s("pattern")}`;
    case "Glob":
      return `Find files ${s("pattern")}`;
    case "Bash":
    case "PowerShell":
      return s("command").split("\n")[0].trim() || "Run a command";
    case "Skill":
      return `Use skill ${s("skill")}`.trim();
    case "WebFetch":
      return `Open ${s("url")}`.trim();
    case "WebSearch":
      return `Search the web for ${s("query")}`.trim();
    default: {
      // A connector tool is named mcp__<connector>__<tool>.
      const m = /^mcp__(.+?)__(.+)$/.exec(name);
      return m ? `${m[2].replace(/_/g, " ")} (${m[1].replace(/_/g, " ")})` : name;
    }
  }
}
