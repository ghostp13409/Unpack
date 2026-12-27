/**
 * Small stand-ins for the app's own parts, drawn for the guide. They look like the real thing but only listen
 * to the timeline. A part with an `id` can be pointed at, clicked, shown, lit or zoomed to by a beat.
 */
import {
  ArrowRight,
  ArrowUp,
  Bell,
  Check,
  Clock as ClockIcon,
  FileSpreadsheet,
  FileText,
  Globe,
  History,
  House,
  Lightbulb,
  ListTodo,
  Mail,
  MessageSquare,
  MessagesSquare,
  Minus,
  Paperclip,
  Plus,
  Presentation,
  RefreshCw,
  Search,
  Settings,
  Square,
  Star,
  Target,
  X,
  type LucideIcon,
} from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
import { useFlow, useHover, usePressed, useShown, useTyped, useTyping, useValue } from "./clock";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

// ---------- arriving and leaving ----------

interface InProps {
  id: string;
  children: ReactNode;
  className?: string;
  style?: CSSProperties;
  /** grow: makes room as it comes. pop: is laid on top. side: slides in from the right. fall: drops from above. */
  as?: "grow" | "pop" | "side" | "fall" | "fade";
}

export function In({ id, children, className, style, as = "grow" }: InProps) {
  const p = useShown(id);
  if (as === "grow") {
    return (
      <div className={cx("k-grow", className)} style={{ ...style, gridTemplateRows: `${p}fr`, opacity: p, visibility: p === 0 ? "hidden" : undefined }}>
        <div data-g={id} className="k-grow-in" style={{ overflow: p < 1 ? "hidden" : undefined, transform: p < 1 ? `translateY(${(1 - p) * 10}px)` : undefined }}>
          {children}
        </div>
      </div>
    );
  }
  const move = { pop: `translateY(${(1 - p) * 14}px) scale(${0.96 + p * 0.04})`, side: `translateX(${(1 - p) * 102}%)`, fall: `translateY(${(1 - p) * -34}px)`, fade: "none" }[as];
  return (
    <div data-g={id} className={className} style={{ ...style, opacity: as === "side" ? 1 : p, transform: p < 1 ? move : undefined, visibility: p === 0 ? "hidden" : undefined }}>
      {children}
    </div>
  );
}

// ---------- the window ----------

const RAIL: [string, LucideIcon][] = [
  ["home", House],
  ["desk", MessagesSquare],
  ["focus", Target],
  ["tasks", ListTodo],
  ["schedules", ClockIcon],
  ["activity", History],
  ["achievements", Star],
  ["search", Search],
];

interface WinProps {
  children: ReactNode;
  /** The screen it opens on. */
  start: string;
  /** How many things need the person at the start; the beats change it with the key "bell". */
  bell?: number;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
}

export function Win({ children, start, bell = 0, x = 48, y = 30, w = 864, h = 480 }: WinProps) {
  const at = useValue("screen", start).split(":")[0];
  const n = useValue("bell", bell);
  const drawer = useValue("drawer", false);
  return (
    <div className="k-win" data-g="window" style={{ left: x, top: y, width: w, height: h }}>
      <div className="k-title">
        <span className="k-mark">
          <Check size={9} strokeWidth={3.5} />
        </span>
        <b>Unpack</b>
        <span className="k-gap" />
        <span className={cx("k-bell", n > 0 && "has", drawer && "open")} data-g="bell">
          <Bell size={12} /> Needs you
          {n > 0 && (
            <span className="k-bell-n" key={n}>
              {n}
            </span>
          )}
        </span>
        <span className="k-ctl">
          <Minus size={11} />
          <Square size={9} />
          <X size={12} />
        </span>
      </div>
      <div className="k-body">
        <div className="k-rail">
          {RAIL.map(([name, Icon]) => (
            <RailButton key={name} name={name} Icon={Icon} on={at === name} />
          ))}
          <span className="k-gap" />
          <span className="k-rail-b">
            <Lightbulb size={15} strokeWidth={1.75} />
          </span>
          <span className="k-rail-b">
            <Settings size={15} strokeWidth={1.75} />
          </span>
        </div>
        <div className="k-main">{children}</div>
      </div>
    </div>
  );
}

function RailButton({ name, Icon, on }: { name: string; Icon: LucideIcon; on: boolean }) {
  const id = `rail.${name}`;
  const hover = useHover(id);
  return (
    <span className={cx("k-rail-b", on && "on", hover && "hover")} data-g={id}>
      <Icon size={15} strokeWidth={1.75} />
    </span>
  );
}

/** One screen of the window. The beats switch with set("screen", name). */
export function Screen({ name, start, children, className }: { name: string; start: string; children: ReactNode; className?: string }) {
  const at = useValue("screen", start);
  return (
    <div className={cx("k-screen", className)} data-g={`screen.${name}`} hidden={at !== name}>
      {children}
    </div>
  );
}

// ---------- small things ----------

export function Btn({ id, children, primary, ghost, big }: { id?: string; children: ReactNode; primary?: boolean; ghost?: boolean; big?: boolean }) {
  const down = usePressed(id);
  const hover = useHover(id);
  return (
    <span className={cx("k-btn", primary && "primary", ghost && "ghost", big && "big", hover && "hover", down && "down")} data-g={id}>
      {children}
    </span>
  );
}

const STATES: Record<string, [string, string]> = {
  starting: ["Starting", "run"],
  run: ["Running", "run"],
  you: ["Needs you", "you"],
  done: ["Done", "done"],
  hold: ["On hold", "park"],
  idle: ["No session", "idle"],
};
/** The state chip of a task; the beats change it with set("state:<id>", ...). */
export function State({ id, start = "run" }: { id: string; start?: string }) {
  const now = useValue(`state:${id}`, start);
  const [label, tone] = STATES[now];
  return (
    <span className={cx("k-state", tone)} key={now}>
      {now === "done" && <Check size={10} strokeWidth={3} />}
      {label}
    </span>
  );
}

export function Dot({ tone }: { tone: "you" | "run" | "ok" | "idle" }) {
  return <span className={cx("k-dot", tone)} />;
}

/** The small moving lines of a session at work. */
export function Working({ lines = 3 }: { lines?: number }) {
  return (
    <span className="k-working">
      {Array.from({ length: lines }, (_, i) => (
        <i key={i} />
      ))}
    </span>
  );
}

export const Label = ({ children }: { children: ReactNode }) => <div className="k-label">{children}</div>;

const FILES: Record<string, [LucideIcon, string]> = { xlsx: [FileSpreadsheet, "green"], pptx: [Presentation, "orange"], txt: [FileText, "grey"], docx: [FileText, "blue"], pdf: [FileText, "red"], html: [Globe, "blue"] };
const fileOf = (name: string) => FILES[name.split(".").pop() ?? ""] ?? FILES.txt;

/** A file on the person's own desktop, big enough to pick up. */
export function LooseFile({ id, name, x, y }: { id: string; name: string; x: number; y: number }) {
  const [Icon, tone] = fileOf(name);
  const p = useShown(id);
  return (
    <div className="k-loose" data-g={id} style={{ left: x, top: y, opacity: p, scale: String(0.7 + p * 0.3), visibility: p === 0 ? "hidden" : undefined }}>
      <span className={cx("k-loose-page", tone)}>
        <Icon size={22} strokeWidth={1.6} />
      </span>
      <span className="k-loose-name">{name}</span>
    </div>
  );
}

export function FileChip({ id, name }: { id?: string; name: string }) {
  const [Icon] = fileOf(name);
  const hover = useHover(id);
  return (
    <span className={cx("k-file", hover && "hover")} data-g={id}>
      <Icon size={11} /> {name}
    </span>
  );
}

// ---------- the front desk ----------

/** The typing box. `files` are chips that come in with show("<id>.<n>"). */
export function Composer({ id = "box", hint = "Ask anything, or paste a message", files = [], send = `${id}.send` }: { id?: string; hint?: string; files?: string[]; send?: string }) {
  const text = useTyped(id);
  const busy = useTyping(id);
  const over = useHover(id);
  const down = usePressed(send);
  return (
    <div className={cx("k-composer", busy && "busy", over && "over")} data-g={id}>
      {files.length > 0 && (
        <div className="k-composer-files">
          {files.map((name, i) => (
            <In key={name} id={`${id}.${i}`} className="k-inline">
              <FileChip name={name} />
            </In>
          ))}
        </div>
      )}
      <div className="k-composer-text">
        {text || (!busy && <span className="k-faint">{hint}</span>)}
        {busy && <span className="k-caret" />}
      </div>
      <div className="k-composer-bar">
        <span data-g={`${id}.check`}>
          <RefreshCw size={10} /> Check for updates
        </span>
        <span>
          <Paperclip size={10} /> Attach
        </span>
        <span className="k-gap" />
        <span className={cx("k-send", text && "ready", down && "down")} data-g={send}>
          <ArrowUp size={12} strokeWidth={2.5} />
        </span>
      </div>
    </div>
  );
}

/** A front desk: its name, the conversation (newest at the bottom) and the typing box. */
export function Desk({ name, children, files, hint, side = true, others = ["Morning updates", "Hiring"] }: { name: string; children: ReactNode; files?: string[]; hint?: string; side?: boolean; others?: string[] }) {
  return (
    <div className="k-desk">
      {side && (
        <div className="k-desk-side">
          <span className="k-btn wide">
            <Plus size={11} /> New front desk
          </span>
          <Label>Today</Label>
          <div className="k-desk-row on">
            <Dot tone="run" />
            <b>{name}</b>
          </div>
          {others.map((o) => (
            <div className="k-desk-row" key={o}>
              <Dot tone="idle" />
              {o}
            </div>
          ))}
        </div>
      )}
      <div className="k-desk-main">
        <div className="k-feed">
          <div className="k-feed-in">{children}</div>
        </div>
        <div className="k-desk-foot">
          <Composer files={files} hint={hint} />
        </div>
      </div>
    </div>
  );
}

/** What the person said. */
export function Me({ id, children, files = [], by, watch }: { id: string; children: ReactNode; files?: string[]; /** The schedule or message watch that sent it. */ by?: string; watch?: boolean }) {
  return (
    <In id={id}>
      <div className={cx("k-me", by && "auto")}>
        {by && (
          <span className="k-me-by">
            {watch ? <Bell size={10} /> : <ClockIcon size={10} />} {watch ? "Message watch" : "Scheduled"}: {by}
          </span>
        )}
        {children}
        {files.length > 0 && (
          <span className="k-me-files">
            {files.map((f) => (
              <FileChip key={f} name={f} />
            ))}
          </span>
        )}
      </div>
    </In>
  );
}

/** What the front desk answers. */
export const It = ({ id, children }: { id: string; children: ReactNode }) => (
  <In id={id}>
    <div className="k-it">{children}</div>
  </In>
);

/** "New task" and "Passed to" in the chat, with the state of the task. */
export function TaskCard({ id, title, sub, passed, start = "run" }: { id: string; title: string; sub: string; passed?: boolean; start?: string }) {
  const Icon = passed ? ArrowRight : Plus;
  return (
    <In id={id}>
      <div className="k-task">
        <span className="k-task-i">
          <Icon size={12} />
        </span>
        <span className="k-task-t">
          <b>{passed ? `Passed to ${title}` : `New task: ${title}`}</b>
          <span>{sub}</span>
        </span>
        <State id={id} start={start} />
      </div>
    </In>
  );
}

/** Turns the text of a card into what the person chose, once they have. */
function Decided({ id, children }: { id: string; children: ReactNode }) {
  const said = useValue(`said:${id}`, "");
  if (!said) return <>{children}</>;
  return (
    <div className="k-said">
      <Check size={12} strokeWidth={2.75} /> {said}
    </div>
  );
}

function Head({ kind, tone, from }: { kind: string; tone: "you" | "ok"; from: string }) {
  return (
    <div className="k-card-head">
      <span className={cx("k-kind", tone)}>{kind}</span>
      <b>{from}</b>
    </div>
  );
}

interface AskProps {
  id: string;
  from: string;
  question: string;
  context?: string;
  options: string[];
  suggested?: number;
  /** The panel that "Explain this" opens. */
  explain?: ReactNode;
}
/** A question with its answers: "<id>.0", "<id>.1", "<id>.why" (Explain this) and "<id>.else" (Something else). */
export function Ask({ id, from, question, context, options, suggested, explain }: AskProps) {
  return (
    <div className="k-card ask">
      <Head kind="Question" tone="you" from={from} />
      <div className="k-q">{question}</div>
      {context && <div className="k-muted">{context}</div>}
      <Decided id={id}>
        <div className="k-row">
          {options.map((o, i) => (
            <Btn key={o} id={`${id}.${i}`} primary={i === suggested} big>
              {o}
              {i === suggested && <span className="k-suggested">Suggested</span>}
            </Btn>
          ))}
        </div>
        {explain && (
          <>
            <span className="k-link" data-g={`${id}.why`}>
              Explain this
            </span>
            {explain}
          </>
        )}
        <Else id={`${id}.else`} />
      </Decided>
    </div>
  );
}

function Else({ id }: { id: string }) {
  const text = useTyped(id);
  const busy = useTyping(id);
  return (
    <div className={cx("k-else", busy && "busy")} data-g={id}>
      <span className="k-else-t">
        {text || (!busy && <span className="k-faint">Something else</span>)}
        {busy && <span className="k-caret" />}
      </span>
      <span className={cx("k-send small", text && "ready")}>
        <ArrowUp size={11} strokeWidth={2.5} />
      </span>
    </div>
  );
}

/** A result: "<id>.file" is its file, "<id>.ok" the Got it button. */
export function Result({ id, from, children, did = [], check = [], file, buttons, outcome = "Done" }: { id: string; from: string; children: ReactNode; did?: string[]; check?: string[]; file?: string; buttons?: boolean; outcome?: string }) {
  return (
    <div className="k-card">
      <Head kind="Result" tone="ok" from={from} />
      <span className="k-outcome">{outcome}</span>
      <div className="k-text">{children}</div>
      {did.length > 0 && <Points title="What was done" items={did} />}
      {check.length > 0 && <Points title="For you" items={check} />}
      {file && (
        <div className="k-row tight">
          <FileChip id={`${id}.file`} name={file} />
        </div>
      )}
      {buttons && (
        <Decided id={id}>
          <div className="k-row">
            <Btn>Open</Btn>
            <Btn id={`${id}.ok`} primary>
              Got it
            </Btn>
          </div>
        </Decided>
      )}
    </div>
  );
}

const Points = ({ title, items }: { title: string; items: string[] }) => (
  <div className="k-points">
    <h6>{title}</h6>
    <ul>
      {items.map((i) => (
        <li key={i}>{i}</li>
      ))}
    </ul>
  </div>
);

/** A message for the person to approve. Its words can be changed with type("<id>.edit", ...) after set("edit:<id>", true). */
export function Draft({ id, via, to, subject, about, body, file, compact }: { id: string; via: "Email" | "Teams message"; to: string[]; subject?: string; about: string; body: string[]; file?: string; compact?: boolean }) {
  const stage = useValue(`draft:${id}`, "review");
  const added = useTyped(`${id}.edit`);
  const busy = useTyping(`${id}.edit`);
  const Icon = via === "Email" ? Mail : MessageSquare;
  return (
    <div className="k-card">
      <div className="k-card-head">
        <Icon size={12} />
        <b>{via}</b>
        <span className="k-muted">{about}</span>
      </div>
      <div className="k-meta">
        <span>To</span>
        <span>
          {to.map((n) => (
            <em key={n}>{n}</em>
          ))}
        </span>
        {subject && (
          <>
            <span>Subject</span>
            <b>{subject}</b>
          </>
        )}
      </div>
      {stage === "attach" || stage === "done" ? null : (
        <div className={cx("k-letter", stage === "edit" && "edit")} data-g={`${id}.body`}>
          {body.map((l, i) => (
            <p key={l}>
              {l}
              {i === body.length - 2 && added && (
                <mark data-g={`${id}.new`} className="k-new">
                  {" "}
                  {added}
                </mark>
              )}
              {i === body.length - 2 && (busy || stage === "edit") && <span className="k-caret" />}
            </p>
          ))}
          <span data-g={`${id}.edit`} className="k-anchor" />
        </div>
      )}
      {stage === "attach" && <div className="k-note strong">Sent. Now attach:</div>}
      {file && stage !== "done" && (
        <div className="k-attach" data-g={`${id}.file`}>
          <FileSpreadsheet size={13} />
          <b>{file}</b>
          <span className="k-gap" />
          <Btn id={`${id}.open`}>Open</Btn>
          {!compact && <Btn id={`${id}.folder`}>Show in folder</Btn>}
        </div>
      )}
      {file && stage === "review" && !compact && <div className="k-note">Attach these yourself after it is sent.</div>}
      {stage === "done" ? (
        <div className="k-said">
          <Check size={12} strokeWidth={2.75} /> Done.
        </div>
      ) : stage === "attach" ? (
        <div className="k-row">
          <Btn id={`${id}.done`} primary>
            Done
          </Btn>
        </div>
      ) : (
        <div className="k-row">
          <Btn id={`${id}.send`} primary>
            Send it
          </Btn>
          {stage === "edit" ? (
            <Btn ghost>Cancel</Btn>
          ) : (
            <>
              <Btn>I'll send it myself</Btn>
              <Btn id={`${id}.editb`}>Edit</Btn>
              <Btn id={`${id}.change`}>Ask for a change</Btn>
              {!compact && <Btn ghost>Don't send</Btn>}
            </>
          )}
        </div>
      )}
    </div>
  );
}

/** The Needs you list, sliding in from the right. */
export function Drawer({ children, start = 0, width = 390 }: { children: ReactNode; start?: number; width?: number }) {
  const n = useValue("bell", start);
  const p = useShown("drawer");
  return (
    <div className="k-drawer-wrap" style={{ visibility: p === 0 ? "hidden" : undefined }}>
      <div className="k-veil" style={{ opacity: p }} />
      <In id="drawer" as="side" className="k-drawer" style={{ width }}>
        <div className="k-drawer-head">
          <b>Needs you</b>
          <span className="k-faint">{n || ""}</span>
          <span className="k-gap" />
          <X size={13} />
        </div>
        <div className="k-drawer-list">
          {children}
          {n === 0 && <div className="k-drawer-empty">Nothing needs you.</div>}
        </div>
      </In>
    </div>
  );
}

// ---------- paper ----------

/** A written page: in the file panel, or lying on the stage. */
export function Page({ title, sub, children, className }: { title: string; sub?: string; children: ReactNode; className?: string }) {
  return (
    <div className={cx("k-page", className)}>
      <h4>{title}</h4>
      {sub && <div className="k-page-sub">{sub}</div>}
      {children}
    </div>
  );
}

/** The file panel beside the chat. */
export function FilePanel({ id = "panel", name, children, width = 330 }: { id?: string; name: string; children: ReactNode; width?: number }) {
  const p = useShown(id);
  const [Icon] = fileOf(name);
  return (
    <div className="k-panel" style={{ width: width * p, visibility: p === 0 ? "hidden" : undefined }}>
      <div className="k-panel-in" data-g={id} style={{ width }}>
        <div className="k-panel-head">
          <Icon size={12} />
          <b>{name}</b>
          <span className="k-gap" />
          <X size={12} />
        </div>
        <div className="k-panel-body">{children}</div>
      </div>
    </div>
  );
}

/** Grey lines for words that do not matter. */
export const Bars = ({ of }: { of: number[] }) => (
  <span className="k-bars">
    {of.map((w, i) => (
      <i key={i} style={{ width: `${w}%` }} />
    ))}
  </span>
);

// ---------- threads ----------

type P = [number, number];
/** A line from one place to another, drawn as show(id) runs; flow(id) sends a dot along it, flow("<id>.back") sends one home. */
export function Thread({ id, a, b }: { id: string; a: P; b: P }) {
  const p = useShown(id);
  const there = useFlow(id);
  const home = useFlow(`${id}.back`);
  const mid = (a[0] + b[0]) / 2;
  const c1: P = [mid, a[1]];
  const c2: P = [mid, b[1]];
  const at = (q: number): P => {
    const r = 1 - q;
    const f = (i: 0 | 1) => r ** 3 * a[i] + 3 * r * r * q * c1[i] + 3 * r * q * q * c2[i] + q ** 3 * b[i];
    return [f(0), f(1)];
  };
  const dot = there !== null ? at(there) : home !== null ? at(1 - home) : null;
  return (
    <g data-g={id}>
      <path d={`M${a} C${c1} ${c2} ${b}`} pathLength={1} strokeDasharray="1 1" strokeDashoffset={1 - p} opacity={p > 0 ? 1 : 0} />
      {dot && <circle className={home !== null ? "back" : ""} cx={dot[0]} cy={dot[1]} r={5} />}
      <g data-g={`${id}.back`} />
    </g>
  );
}
export const Threads = ({ children }: { children: ReactNode }) => (
  <svg className="k-threads" width="960" height="540" viewBox="0 0 960 540">
    {children}
  </svg>
);

// ---------- cards and rows that wait for a yes ----------

/** The small card at the bottom right: a schedule or a message watch that was offered. "<id>.add" is its Add button. */
export function Offer({ id, kind, title, children, note }: { id: string; kind: string; title: string; children: ReactNode; note: string }) {
  return (
    <In id={id} as="pop" className="k-toast">
      <div className="k-label" style={{ margin: "0 0 3px" }}>
        {kind}
      </div>
      <b>{title}</b>
      <div className="k-text">{children}</div>
      <div className="k-note">{note}</div>
      <div className="k-row">
        <Btn id={`${id}.add`} primary>
          Add
        </Btn>
        <Btn>No</Btn>
      </div>
    </In>
  );
}

/** A schedule or a message watch in its list. */
export function Row({ id, title, when, icon, off }: { id?: string; title: string; when: string[]; icon?: ReactNode; off?: boolean }) {
  return (
    <div className="k-li" data-g={id}>
      {icon}
      <span style={{ flex: 1 }}>
        <b>{title}</b>
        <span className="k-when">
          {when.map((w) => (
            <span key={w}>{w}</span>
          ))}
        </span>
      </span>
      <span className={cx("k-switch", !off && "on")} />
    </div>
  );
}

/** A day on a tear-off calendar. */
export function Leaf({ id, x, y, day, date, children, tilt = 0 }: { id: string; x: number; y: number; day: string; date: string | number; children?: ReactNode; tilt?: number }) {
  return (
    <In id={id} as="fall" className="k-leaf" style={{ left: x, top: y, rotate: `${tilt}deg` }}>
      <span>{day}</span>
      <b>{date}</b>
      {children}
    </In>
  );
}
