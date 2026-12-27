import { ArrowDown, Bell, ChevronRight, Clock, History, MessagesSquare, MoreHorizontal, Pencil, Plus, SquareTerminal, X } from "lucide-react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import * as api from "../lib/api";
import { AccountMenu } from "../components/AccountMenu";
import { Button } from "../components/Button";
import { ChatItemView } from "../components/chat/ChatItemView";
import { Composer } from "../components/chat/Composer";
import { ScheduleSwitch } from "../components/ScheduleSwitch";
import { makeFolder } from "../lib/chat/model";
import { groupRuns, runIsOpen, toggleRun, TRIM_AT, type RunBlock } from "../lib/chat/paging";
import { groupDesks, latestDesk } from "../lib/desks";
import { hasLoginChoice, loginOptions } from "../lib/profile";
import { plainLine, whenTiny } from "../lib/record";
import { forDesk } from "../lib/schedules";
import type { Desk, DeskState, DeskTask } from "../lib/types";
import { useDesks } from "../store/useDesks";
import { useProfile } from "../store/useProfile";
import { useRecord } from "../store/useRecord";
import { useSchedules } from "../store/useSchedules";

const STATE_LABEL: Record<DeskState, string> = { idle: "Idle", working: "Working", needs_you: "Needs you", stopped: "Stopped" };
const STATE_TONE: Record<DeskState, string> = { idle: "idle", working: "run", needs_you: "you", stopped: "park" };

export function DeskDot({ state }: { state: DeskState }) {
  return <span className={`state-dot ${STATE_TONE[state]}`} aria-hidden="true" />;
}
export const deskStateLabel = (s: DeskState) => STATE_LABEL[s];

/** New front desk. With more than one login set up it asks which login the desk uses. */
function NewDeskButton() {
  const create = useDesks((s) => s.create);
  const profile = useProfile((s) => s.profile);
  const [menu, setMenu] = useState(false);
  const choose = !!profile && hasLoginChoice(profile);
  return (
    <div className="desk-new-wrap">
      <Button className="desk-new" onClick={() => (choose ? setMenu((v) => !v) : void create())} aria-haspopup={choose || undefined} aria-expanded={choose ? menu : undefined}>
        <Plus size={14} /> New front desk
      </Button>
      {choose && menu && (
        <div className="menu desk-new-menu" role="menu" aria-label="Login for the new front desk" onMouseLeave={() => setMenu(false)}>
          <div className="menu-title">Which login?</div>
          {loginOptions(profile).map((o) => (
            <button
              key={o.value || "standard"}
              role="menuitem"
              onClick={() => {
                setMenu(false);
                void create(o.value);
              }}
            >
              {o.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function DeskItem({ desk, current }: { desk: Desk; current: boolean }) {
  const open = useDesks((s) => s.open);
  const rename = useDesks((s) => s.rename);
  const close = useDesks((s) => s.close);
  const terminal = useDesks((s) => s.terminal);
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(desk.name);
  const [tasksOpen, setTasksOpen] = useState(false);
  const [menu, setMenu] = useState(false);
  const hasTasks = desk.tasks.length > 0;

  if (editing) {
    const done = (save: boolean) => {
      setEditing(false);
      if (save && name.trim() && name.trim() !== desk.name) void rename(desk.id, name);
      else setName(desk.name);
    };
    return (
      <div className="desk-item editing">
        <input
          className="input input-sm"
          value={name}
          autoFocus
          aria-label="Front desk name"
          onChange={(e) => setName(e.target.value)}
          onBlur={() => done(true)}
          onKeyDown={(e) => {
            if (e.key === "Enter") done(true);
            if (e.key === "Escape") {
              e.stopPropagation();
              done(false);
            }
          }}
        />
      </div>
    );
  }

  return (
    <div className={`desk-item ${current ? "active" : ""} ${hasTasks ? "has-tasks" : ""}`}>
      {hasTasks && (
        <button
          className={`desk-chev ${tasksOpen ? "open" : ""}`}
          onClick={() => setTasksOpen((v) => !v)}
          aria-expanded={tasksOpen}
          aria-label={tasksOpen ? "Hide its tasks" : `Show its tasks (${desk.tasks.length})`}
          title={tasksOpen ? "Hide its tasks" : `Show its tasks (${desk.tasks.length})`}
        >
          <ChevronRight size={13} />
        </button>
      )}
      <button className="desk-open" onClick={() => open(desk.id)} onDoubleClick={() => setEditing(true)} aria-current={current}>
        <span className="desk-line">
          <DeskDot state={desk.state} />
          <span className="desk-name">{desk.name}</span>
          {desk.in_terminal && <SquareTerminal size={12} className="desk-in-term" aria-label="Open in Herdr" />}
          <span className="desk-when">{whenTiny(desk.last_used_at)}</span>
        </span>
        <span className="desk-preview">{desk.state === "working" ? "Working…" : plainLine(desk.preview) || "Nothing yet"}</span>
      </button>
      <span className={`desk-actions ${menu ? "menu-open" : ""}`}>
        <button className="icon-btn" onClick={() => setEditing(true)} aria-label="Rename" title="Rename">
          <Pencil size={12} />
        </button>
        <button className="icon-btn" onClick={() => setMenu((v) => !v)} aria-label="More" title="More" aria-expanded={menu}>
          <MoreHorizontal size={14} />
        </button>
        <button className="icon-btn" onClick={() => void close(desk.id)} aria-label="Close front desk" title="Close front desk">
          <X size={13} />
        </button>
      </span>
      {menu && (
        <div className="menu desk-menu" role="menu" onMouseLeave={() => setMenu(false)}>
          <button
            role="menuitem"
            onClick={() => {
              setMenu(false);
              void terminal(desk.id, !desk.in_terminal);
            }}
          >
            {desk.in_terminal ? "Bring back here" : "Open in Herdr"}
          </button>
        </div>
      )}
      {hasTasks && tasksOpen && (
        <ul className="desk-tasks" aria-label={`Tasks from ${desk.name}`}>
          {desk.tasks.map((t) => (
            <li key={t.task_id}>
              <DeskTaskRow task={t} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

const TASK_TONE: Record<DeskTask["state"], string> = { running: "run", needs_you: "you", result: "result" };
const TASK_HINT: Record<DeskTask["state"], string> = { running: "Working", needs_you: "Needs you", result: "New result" };

function DeskTaskRow({ task }: { task: DeskTask }) {
  const openDeskTask = useDesks((s) => s.openDeskTask);
  return (
    <button className={`desk-task ${task.state}`} onClick={() => openDeskTask(task)} title={`${task.space} › ${task.title} · ${TASK_HINT[task.state]}`}>
      <span className={`state-dot ${TASK_TONE[task.state]}`} aria-hidden="true" />
      <span className="desk-task-title">{task.title}</span>
    </button>
  );
}

function InTerminalNotice({ deskId }: { deskId: string }) {
  const terminal = useDesks((s) => s.terminal);
  const [busy, setBusy] = useState(false);
  return (
    <div className="desk-terminal-note" role="status">
      <SquareTerminal size={16} />
      <span className="grow">This front desk is open in Herdr. Bring it back to chat here.</span>
      <Button
        size="sm"
        variant="primary"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          await terminal(deskId, false);
          setBusy(false);
        }}
      >
        Bring back here
      </Button>
    </div>
  );
}

/** The account chip in a desk's header. With more than one login it is a menu; a refusal shows next to it. */
function DeskAccount({ desk }: { desk: Desk }) {
  const setAccount = useDesks((s) => s.setAccount);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => setProblem(null), [desk.id]);
  return (
    <>
      <AccountMenu
        current={desk.account}
        disabled={busy}
        label="Login for this front desk"
        onPick={async (account) => {
          setBusy(true);
          setProblem(null);
          setProblem(await setAccount(desk.id, account));
          setBusy(false);
        }}
      />
      {problem && (
        <span className="acct-problem" role="alert">
          {problem}
        </span>
      )}
    </>
  );
}

/** The small clock in a desk's header: how many schedules send to it, and a closed fold that lists them. */
function DeskSchedules({ desk }: { desk: Desk }) {
  const all = useSchedules((s) => s.items);
  const setOn = useSchedules((s) => s.setOn);
  const openSheet = useSchedules((s) => s.openSheet);
  const [open, setOpen] = useState(false);
  const mine = useMemo(() => forDesk(all, desk.id), [all, desk.id]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <span className="desk-sch">
      <button
        className={`icon-btn desk-sch-btn ${open ? "active" : ""}`}
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        aria-label={mine.length ? `Schedules (${mine.length})` : "Schedules"}
        title="Schedules for this front desk"
      >
        <Clock size={15} />
        {mine.length > 0 && <span className="desk-sch-n">{mine.length}</span>}
      </button>
      {open && (
        <div className="desk-sch-fold" role="region" aria-label={`Schedules for ${desk.name}`}>
          {mine.length === 0 && <div className="desk-sch-none">No schedules for this front desk.</div>}
          {mine.map((s) => (
            <div key={s.id} className={`desk-sch-row ${s.state === "on" ? "" : "off"}`}>
              <span className="desk-sch-text">
                <span className="desk-sch-title">{s.title}</span>
                <span className="desk-sch-when">{s.when}</span>
              </span>
              <ScheduleSwitch on={s.state === "on"} label={`${s.title} on or off`} onChange={(v) => void setOn(s, v)} />
            </div>
          ))}
          <Button
            size="sm"
            onClick={() => {
              setOpen(false);
              openSheet({ schedule: null, deskId: desk.id });
            }}
          >
            <Plus size={13} /> Add
          </Button>
        </div>
      )}
    </span>
  );
}

/** Earlier turns of one schedule or message watch, as one line that opens. The turns follow it, not inside it. */
function RunLine({ run, open, onToggle }: { run: RunBlock; open: boolean; onToggle: (run: RunBlock) => void }) {
  return (
    <button className="run-line" onClick={() => onToggle(run)} aria-expanded={open}>
      <ChevronRight size={13} className={`chev ${open ? "open" : ""}`} />
      {run.listener ? <Bell size={12} /> : <Clock size={12} />}
      {run.title} · {run.count} earlier {run.count === 1 ? "run" : "runs"}
    </button>
  );
}

function Conversation({ desk }: { desk: Desk }) {
  const events = useDesks((s) => s.events[desk.id]);
  const more = useDesks((s) => s.more[desk.id] ?? false);
  const loadingEarlier = useDesks((s) => s.loadingEarlier[desk.id] ?? false);
  const loadEarlier = useDesks((s) => s.loadEarlier);
  const trim = useDesks((s) => s.trim);
  const leave = useDesks((s) => s.leave);
  const folder = useMemo(makeFolder, [desk.id]);
  const conv = useMemo(() => folder(events ?? []), [folder, events]);
  const blocks = useMemo(() => groupRuns(conv.items), [conv]);
  const [openTurns, setOpenTurns] = useState<Set<string>>(() => new Set());
  const onToggleRun = useCallback((run: RunBlock) => setOpenTurns((o) => toggleRun(run, o)), []);
  const newest = events?.[events.length - 1];
  /** While an earlier page goes in: how far the view was from the end. */
  const fromEnd = useRef<number | null>(null);
  const working = conv.status ? conv.status === "working" || conv.status === "starting" : desk.state === "working";
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const [atBottom, setAtBottom] = useState(true);
  const last = conv.items[conv.items.length - 1];
  const thinking = working && !(last?.kind === "text" && last.streaming);

  // Opening a desk starts at the newest message.
  useLayoutEffect(() => {
    stick.current = true;
    setAtBottom(true);
  }, [desk.id]);

  // Follow the answer while it is written, unless the owner scrolled up to read.
  // After an earlier page, stay on the lines that were being read.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    if (fromEnd.current !== null) {
      el.scrollTop = el.scrollHeight - fromEnd.current;
      fromEnd.current = null;
      // A short chat may still be at its end: then keep following it.
      stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
      setAtBottom(stick.current);
    } else if (stick.current) el.scrollTop = el.scrollHeight;
  }, [conv, thinking, desk.id]);

  // A very long chat is cut from the top while the owner is at its end. Only a new newest event or a scroll
  // to the end does this, never an earlier page going in.
  useEffect(() => {
    if (stick.current && (useDesks.getState().events[desk.id]?.length ?? 0) > TRIM_AT) trim(desk.id);
  }, [newest, atBottom, desk.id, trim]);

  useEffect(() => () => leave(desk.id), [desk.id, leave]);

  const showEarlier = () =>
    void loadEarlier(desk.id, () => {
      const el = scroller.current;
      if (!el) return;
      stick.current = false;
      fromEnd.current = el.scrollHeight - el.scrollTop;
    });

  const onScroll = () => {
    const el = scroller.current;
    if (!el) return;
    const bottom = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
    stick.current = bottom;
    if (bottom !== atBottom) setAtBottom(bottom);
  };

  const toBottom = () => {
    const el = scroller.current;
    if (!el) return;
    stick.current = true;
    setAtBottom(true);
    el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
  };

  return (
    <section className="conv" aria-label={desk.name}>
      <header className="conv-head">
        <DeskDot state={working ? "working" : desk.state} />
        <span className="conv-name">{desk.name}</span>
        <span className="conv-state">{STATE_LABEL[working ? "working" : desk.state]}</span>
        <DeskAccount desk={desk} />
        <DeskSchedules desk={desk} />
      </header>
      <div className="conv-scroll" ref={scroller} onScroll={onScroll}>
        <div className="conv-col">
          {more && events !== undefined && (
            <button className="conv-earlier" onClick={showEarlier} disabled={loadingEarlier}>
              <History size={13} /> {loadingEarlier ? "Loading…" : "Show earlier messages"}
            </button>
          )}
          {events === undefined ? null : conv.items.length === 0 ? (
            <div className="conv-empty">
              <MessagesSquare size={22} strokeWidth={1.5} />
              <p>Ask anything, or paste a message, email or transcript.</p>
            </div>
          ) : (
            // One flat list, so a message is never drawn anew when it moves into a fold.
            blocks.flatMap((b) => {
              if (b.type === "item") return [<ChatItemView key={b.key} item={b.item} live={working} />];
              const open = runIsOpen(b, openTurns);
              const line = <RunLine key={b.key} run={b} open={open} onToggle={onToggleRun} />;
              return open ? [line, ...b.items.map((item) => <ChatItemView key={item.key} item={item} live={working} />)] : [line];
            })
          )}
          {thinking && (
            <div className="msg-working" aria-live="polite">
              <span className="dots">
                <i />
                <i />
                <i />
              </span>
              Working
            </div>
          )}
        </div>
      </div>
      <div className="conv-foot">
        {!atBottom && (
          <button className="to-bottom" onClick={toBottom} aria-label="Go to the newest message">
            <ArrowDown size={14} /> Newest
          </button>
        )}
        <div className="conv-col">
          {desk.in_terminal ? <InTerminalNotice deskId={desk.id} /> : <Composer deskId={desk.id} working={working} />}
        </div>
      </div>
    </section>
  );
}

export function DesksView() {
  const desks = useDesks((s) => s.desks);
  const loaded = useDesks((s) => s.loaded);
  const currentId = useDesks((s) => s.currentId);
  const open = useDesks((s) => s.open);
  const create = useDesks((s) => s.create);
  const seen = useDesks((s) => s.seen);
  const loadHome = useRecord((s) => s.loadHome);
  const current = desks.find((d) => d.id === currentId) ?? null;
  const currentState = current?.state;

  // Question cards read Home to know if a question is still open.
  useEffect(() => {
    void loadHome();
  }, [loadHome]);

  // Each desk's list of tasks follows the record.
  const loadDesks = useDesks((s) => s.load);
  useEffect(() => {
    void loadDesks();
    return api.onRecordChanged(() => void loadDesks());
  }, [loadDesks]);

  // Looking at a desk that has something new marks it as seen.
  useEffect(() => {
    if (currentId && currentState === "needs_you") void seen(currentId);
  }, [currentId, currentState, seen]);

  // Land on the most recently used desk when none is chosen yet.
  useLayoutEffect(() => {
    if (!current && desks.length > 0) open((latestDesk(desks) ?? desks[0]).id);
  }, [current, desks, open]);

  const groups = useMemo(() => groupDesks(desks), [desks]);

  return (
    <div className="desks">
      <nav className="desk-list" aria-label="Front desks">
        <NewDeskButton />
        {groups.map((g) => (
          <Fragment key={g.label}>
            <div className="desk-group">{g.label}</div>
            {g.desks.map((d) => (
              <DeskItem key={d.id} desk={d} current={d.id === currentId} />
            ))}
          </Fragment>
        ))}
      </nav>
      {current ? (
        <Conversation key={current.id} desk={current} />
      ) : (
        loaded && (
          <div className="conv-none">
            <p>No front desk open yet.</p>
            <Button variant="primary" onClick={() => void create()}>
              <Plus size={14} /> New front desk
            </Button>
          </div>
        )
      )}
    </div>
  );
}
