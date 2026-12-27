import { AlertCircle, ArrowRight, Bell, ChevronRight, Clock, FileText, Loader2, MessageSquareReply, Plus, RefreshCw, Search, ShieldQuestion, Terminal, Wrench } from "lucide-react";
import { memo, useEffect, useState } from "react";
import * as api from "../../lib/api";
import type { ChatItem, TaskAction, ToolResult } from "../../lib/chat/model";
import { canAlwaysAllow, isShell, permissionDetail, toolSummary } from "../../lib/chat/model";
import { sameItem } from "../../lib/chat/paging";
import { CHECK_FOR_UPDATES, taskState, whenShort } from "../../lib/record";
import type { DraftInfo, GuideStep, Home, HomeTask, PermissionDecision, UpdateBody } from "../../lib/types";
import { useDesks } from "../../store/useDesks";
import { useRecord } from "../../store/useRecord";
import { Button } from "../Button";
import { DraftCard } from "../DraftCard";
import { FileChip } from "../FileChip";
import { GuideCard } from "../GuideCard";
import { Markdown } from "../Markdown";
import { PathText } from "../PathText";
import { QuestionCard } from "../QuestionCard";
import { ResultCard } from "../ResultCard";

/** One thing in a front desk conversation. `live` is true while the desk is answering. */
export const ChatItemView = memo(ItemView, (a, b) => sameItem(a.item, b.item, a.live, b.live));

function ItemView({ item, live }: { item: ChatItem; live: boolean }) {
  switch (item.kind) {
    case "user":
      return (
        <div className={`msg-me ${item.scheduled ? "scheduled" : ""}`} title={whenShort(item.at)}>
          {item.scheduled && (
            <span className="msg-sched">
              {item.listener ? <Bell size={11} /> : <Clock size={11} />} {item.listener ? "Message watch" : "Scheduled"}: {item.scheduled}
            </span>
          )}
          {item.text.trim() === CHECK_FOR_UPDATES ? (
            <span className="msg-check">
              <RefreshCw size={13} /> Check for updates
            </span>
          ) : (
            <PathText text={item.text} />
          )}
        </div>
      );
    case "text":
      return (
        <div className={`msg-it ${item.streaming ? "streaming" : ""}`}>
          <Markdown text={item.text} />
        </div>
      );
    case "tool":
      return item.task ? <TaskCard action={item.task} result={item.result} live={live} /> : <ToolLine item={item} live={live} />;
    case "update":
      return <UpdateCard update={item.update} at={item.at} />;
    case "permission":
      return <PermissionCard id={item.id} tool={item.tool} input={item.input} decision={item.decision} />;
    case "error":
      return (
        <div className="msg-error" role="alert">
          <AlertCircle size={14} />
          <span>{item.text}</span>
        </div>
      );
  }
}

function toolIcon(name: string) {
  if (isShell(name)) return Terminal;
  if (name === "Read" || name === "Write" || name === "Edit") return FileText;
  if (name === "Grep" || name === "Glob" || name === "WebSearch") return Search;
  return Wrench;
}

function ToolLine({ item, live }: { item: Extract<ChatItem, { kind: "tool" }>; live: boolean }) {
  const [open, setOpen] = useState(false);
  const Icon = toolIcon(item.name);
  const path = typeof item.input.file_path === "string" ? item.input.file_path : null;
  const command = isShell(item.name) && typeof item.input.command === "string" ? item.input.command : null;
  const waiting = item.result === null && live;
  const full = useFullResult(item.result, open);

  return (
    <div className={`tool ${open ? "open" : ""} ${item.result?.is_error ? "failed" : ""}`}>
      <div className="tool-line">
        <button className="tool-toggle" onClick={() => setOpen((v) => !v)} aria-expanded={open}>
          <ChevronRight size={13} className="chev" />
          <Icon size={13} />
          <span className="tool-sum">{path ? item.name : toolSummary(item.name, item.input)}</span>
          {waiting && <Loader2 size={12} className="spin" />}
          {item.result?.is_error && <span className="tool-bad">failed</span>}
        </button>
        {path && <FileChip path={path} />}
      </div>
      {open && (
        <div className="tool-more">
          <div className="tool-k">{command ? "Command" : "Input"}</div>
          <pre>{command ?? JSON.stringify(item.input, null, 2)}</pre>
          <div className="tool-k">Result</div>
          {item.result ? (
            <pre className={item.result.is_error ? "bad" : ""}>
              <PathText text={full.text ?? (item.result.text || "(nothing)")} />
              {full.text === null && item.result.seq !== undefined && <span className="muted">{full.failed ? "\n(The rest could not be read.)" : "\n…"}</span>}
            </pre>
          ) : (
            <div className="muted small">{live ? "Waiting…" : "No result."}</div>
          )}
        </div>
      )}
    </div>
  );
}

/** The whole of a shortened result, asked for when the line is opened. */
function useFullResult(result: ToolResult | null, open: boolean): { text: string | null; failed: boolean } {
  const seq = result?.seq;
  const [got, setGot] = useState<{ seq: number; text: string | null } | null>(null);
  useEffect(() => {
    if (!open || seq === undefined || got?.seq === seq) return;
    let live = true;
    api
      .deskEventFull(seq)
      .then((e) => live && setGot({ seq, text: e.kind === "tool_result" ? e.body.text : null }))
      .catch(() => live && setGot({ seq, text: null }));
    return () => {
      live = false;
    };
  }, [open, seq, got]);
  const mine = got && got.seq === seq ? got : null;
  return { text: mine?.text ?? null, failed: mine !== null && mine.text === null };
}

function findTask(home: Home | null, ref: string | null): HomeTask | null {
  if (!ref) return null;
  for (const s of home?.spaces ?? []) for (const t of s.tasks) if (t.id === ref || t.slug === ref) return t;
  return null;
}

function TaskCard({ action, result, live }: { action: TaskAction; result: { text: string; is_error: boolean } | null; live: boolean }) {
  const home = useRecord((s) => s.home);
  const openTask = useRecord((s) => s.openTask);
  const task = action.verb === "answer" ? null : findTask(home, action.ref);
  const ref = task?.id ?? (action.verb === "answer" ? null : action.ref);
  const Icon = action.verb === "new" ? Plus : action.verb === "tell" ? ArrowRight : MessageSquareReply;
  const name = task?.title ?? action.title ?? action.ref ?? "a task";
  const head = action.verb === "new" ? `New task: ${name}` : action.verb === "tell" ? `Passed to ${name}` : "Answered a question";
  const sub = action.verb === "new" ? action.space : action.text;
  const state = task ? taskState(task) : null;

  return (
    <button className={`taskcard ${result?.is_error ? "failed" : ""}`} onClick={() => ref && openTask(ref)} disabled={!ref} title={ref ? "Open task page" : undefined}>
      <span className="taskcard-icon">
        <Icon size={14} />
      </span>
      <span className="taskcard-text">
        <span className="taskcard-head">{head}</span>
        {sub && <span className="taskcard-sub">{sub}</span>}
        {result?.is_error && <span className="taskcard-sub bad">{result.text}</span>}
      </span>
      {!result && live && <Loader2 size={14} className="spin faint" />}
      {state && !result?.is_error && <span className={`state-chip ${state.tone}`}>{state.label}</span>}
    </button>
  );
}

/** A guide in the chat shows its steps as they stand now: the event only has them as they were when it was written. */
function GuideUpdate({ update }: { update: UpdateBody }) {
  const [steps, setSteps] = useState<GuideStep[]>(update.steps ?? []);
  useEffect(() => {
    let live = true;
    api
      .recordTask(update.task_id || update.slug)
      .then((page) => {
        const now = page.entries.find((e) => e.id === update.entry_id);
        if (live && now && now.steps.length > 0) setSteps(now.steps);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [update.task_id, update.slug, update.entry_id]);
  if (steps.length === 0) return <Markdown text={update.body} />;
  return <GuideCard entryId={update.entry_id} title={update.body} steps={steps} />;
}

/**
 * A draft in the chat shows as it stands now: the card with its buttons while it waits (Home knows),
 * else the message as it was last stored.
 */
function DraftUpdate({ update }: { update: UpdateBody }) {
  const item = useRecord((s) => s.home?.needs_you.find((x) => x.kind === "draft" && x.entry_id === update.entry_id));
  const loaded = useRecord((s) => s.home !== null);
  const closed = loaded && !item;
  const [last, setLast] = useState<{ draft: DraftInfo; body: string } | null>(null);
  useEffect(() => {
    if (!closed) return;
    let live = true;
    api
      .recordTask(update.task_id || update.slug)
      .then((page) => {
        const now = page.entries.find((e) => e.id === update.entry_id);
        if (live && now?.draft) setLast({ draft: now.draft, body: now.body });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [closed, update.task_id, update.slug, update.entry_id]);
  const draft = item?.draft ?? last?.draft ?? update.draft;
  if (!draft) return <Markdown text={update.body} />;
  return <DraftCard entryId={update.entry_id} draft={draft} body={item?.body ?? last?.body ?? update.body} closed={closed} />;
}

function UpdateCard({ update, at }: { update: UpdateBody; at: string }) {
  const openTask = useRecord((s) => s.openTask);
  const answer = useRecord((s) => s.answer);
  const home = useRecord((s) => s.home);
  const [sent, setSent] = useState<string | null>(null);
  const kind = update.entry_kind;
  const question = kind === "question";
  const guide = kind === "guide";
  const draft = kind === "draft";
  // The answer box shows only while the question is still open on Home.
  const stillOpen = home?.needs_you.some((x) => x.kind === "question" && x.entry_id === update.entry_id) ?? false;

  return (
    <div className={`card update ${question ? "question" : ""}`}>
      <div className="update-head">
        <span className="update-kind">{question ? "Question" : guide ? "Steps for you" : draft ? "Draft to send" : "Report"}</span>
        <button className="update-task" onClick={() => openTask(update.task_id || update.slug)}>
          {update.space} › {update.title}
        </button>
        <span className="faint xs">{whenShort(at)}</span>
      </div>
      {guide ? (
        <GuideUpdate update={update} />
      ) : draft ? (
        <DraftUpdate update={update} />
      ) : question && !sent && stillOpen ? (
        <QuestionCard
          entryId={update.entry_id}
          question={update.body}
          context={update.context ?? null}
          options={update.options ?? []}
          recommend={update.recommend ?? null}
          onAnswer={async (text) => {
            const ok = await answer(update.entry_id, text);
            if (!ok) throw new Error("not sent");
            setSent(text.trim());
          }}
        />
      ) : kind === "report" ? (
        <ResultCard body={update.body} report={update.report} />
      ) : (
        <div className="update-body">
          <Markdown text={update.body} />
        </div>
      )}
      {question && sent && (
        <div className="update-sent">
          Answered: <span>{sent}</span>
        </div>
      )}
      {question && !sent && !stillOpen && home && <div className="update-sent">Answered</div>}
      {!question && !guide && !draft && (
        <div className="update-actions">
          <Button size="sm" onClick={() => openTask(update.task_id || update.slug)}>
            Open task
          </Button>
        </div>
      )}
    </div>
  );
}

const DECIDED: Record<PermissionDecision, string> = { allow: "Allowed once", always: "Always allowed", deny: "You said no" };

function PermissionCard({ id, tool, input, decision }: { id: string; tool: string; input: unknown; decision: PermissionDecision | null }) {
  const permission = useDesks((s) => s.permission);
  const [busy, setBusy] = useState<PermissionDecision | null>(null);
  const obj = input && typeof input === "object" ? (input as Record<string, unknown>) : {};
  const name = tool.startsWith("mcp__") ? toolSummary(tool, obj) : tool;
  const decide = async (d: PermissionDecision) => {
    setBusy(d);
    await permission(id, d);
    setBusy(null);
  };

  return (
    <div className={`card perm ${decision ? "done" : ""}`}>
      <div className="perm-head">
        <ShieldQuestion size={15} />
        <span>
          The front desk wants to use <b>{name}</b>
        </span>
      </div>
      <pre className="perm-what">{permissionDetail(tool, obj)}</pre>
      {decision ? (
        <div className="perm-done">{DECIDED[decision]}</div>
      ) : (
        <div className="perm-actions">
          <Button size="sm" variant="primary" onClick={() => decide("allow")} disabled={busy !== null}>
            Allow once
          </Button>
          {canAlwaysAllow(tool) && (
            <Button size="sm" onClick={() => decide("always")} disabled={busy !== null}>
              Always allow
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => decide("deny")} disabled={busy !== null}>
            No
          </Button>
        </div>
      )}
    </div>
  );
}
