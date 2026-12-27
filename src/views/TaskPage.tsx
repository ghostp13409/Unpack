import { Archive, ArchiveRestore, ArrowUp, Check, ChevronLeft, ChevronRight, CirclePause, CirclePlay, MessageCircleQuestion, Pause, Play, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AccountMenu } from "../components/AccountMenu";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { DraftCard } from "../components/DraftCard";
import { FileChip } from "../components/FileChip";
import { GuideCard } from "../components/GuideCard";
import { PathText } from "../components/PathText";
import { QuestionCard } from "../components/QuestionCard";
import { ResultCard } from "../components/ResultCard";
import { StuckCard } from "../components/StuckCard";
import { useAutoGrow } from "../hooks/useAutoGrow";
import * as api from "../lib/api";
import { askAboutText, canStart, taskState, whenShort } from "../lib/record";
import type { RecordEntry, SessionInfo, TaskPage as Page } from "../lib/types";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { useStore, type View } from "../store/useStore";

const BACK_LABEL: Partial<Record<View, string>> = { home: "Home", desks: "Front desks", search: "Search", achievements: "Achievements", focus: "Focus", tasks: "Tasks", activity: "Activity", settings: "Settings", space: "Space", overview: "All work" };
const KIND_LABEL: Record<string, string> = { ask: "Ask", decision: "Decision", finding: "Finding", progress: "Progress", checkpoint: "Checkpoint", question: "Question", answer: "Answer", result: "Result", guide: "Steps", draft: "Draft" };

function duration(from: string, to: string): string {
  const min = Math.max(1, Math.round((Date.parse(to) - Date.parse(from)) / 60_000));
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60);
  return min % 60 ? `${h} h ${min % 60} min` : `${h} h`;
}

function StoryLine({ e }: { e: RecordEntry }) {
  const [open, setOpen] = useState(false);
  const src = e.source;
  const details: [string, ReactNode][] = [];
  if (e.why) details.push(["Why", <PathText text={e.why} />]);
  if (e.replaced_body) details.push(["Before", e.replaced_body]);
  const via = src?.kind ? src.kind[0].toUpperCase() + src.kind.slice(1).replace(/_/g, " ") : null;
  if (src?.sender || via) details.push(["Who asked", [src?.sender, via, src?.received_at ? whenShort(src.received_at) : null].filter(Boolean).join(" · ")]);
  if (src?.body) details.push(["Original", <blockquote className="story-quote">{src.body}</blockquote>]);
  if (src?.file_path) details.push(["File", <FileChip path={src.file_path} />]);
  if (e.draft) details.push(["To", [...e.draft.to, e.draft.where].filter(Boolean).join(" · ")]);
  if (e.kind === "question") {
    if (e.context) details.push(["Context", <PathText text={e.context} />]);
    if (e.recommend) details.push(["Suggested", e.recommend]);
    details.push(["Answered", e.answered ? "Yes" : "Not yet"]);
  }
  details.push(["From", e.from_session ? "The session" : "You or a front desk"]);

  // Steps for the owner are a checklist in the story, not a line that opens.
  if (e.kind === "guide" && e.steps.length > 0) {
    return (
      <div className="story-line k-guide">
        <div className="story-row static">
          <span className="story-kind">Steps</span>
          <span className="story-when">{whenShort(e.created_at)}</span>
        </div>
        <GuideCard entryId={e.id} title={e.body} steps={e.steps} />
      </div>
    );
  }

  return (
    <div className={`story-line k-${e.kind} ${open ? "open" : ""}`} onClick={() => setOpen((v) => !v)}>
      <button
        className="story-row"
        onClick={(ev) => {
          ev.stopPropagation();
          setOpen((v) => !v);
        }}
        aria-expanded={open}
      >
        <span className="story-kind">{KIND_LABEL[e.kind] ?? e.kind}</span>
        <span className="story-when">{whenShort(e.created_at)}</span>
        <ChevronRight size={12} className="chev" />
      </button>
      <div className="story-body">{open && e.report ? <ResultCard body={e.body} report={e.report} /> : <PathText text={e.body} />}</div>
      {open && (
        <div className="story-more" onClick={(ev) => ev.stopPropagation()}>
          {details.map(([k, v]) => (
            <div className="kv" key={k}>
              <span className="kv-k">{k}</span>
              <span className="kv-v">{v}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function SessionRow({ s, taskId }: { s: SessionInfo; taskId: string }) {
  const session = useRecord((x) => x.session);
  const [busy, setBusy] = useState(false);
  const text = s.live
    ? `Working now · started ${whenShort(s.started_at)}`
    : `Earlier · ${whenShort(s.started_at)}${s.ended_at ? `, ${duration(s.started_at, s.ended_at)}` : ""}${s.end_reason ? ` · ${s.end_reason}` : ""}`;
  return (
    <div className="list-row">
      <span className={`state-dot ${s.live ? "run" : "park"}`} aria-hidden="true" />
      <span className="grow">{text}</span>
      {s.account && <span className="chip">Account {s.account}</span>}
      {!s.live && s.can_resume && (
        <Button
          size="sm"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            await session(taskId, "resume", s.id);
            setBusy(false);
          }}
        >
          <RotateCcw size={12} /> Open conversation
        </Button>
      )}
    </div>
  );
}

function Body({ page, detailed }: { page: Page; detailed: boolean }) {
  const answer = useRecord((s) => s.answer);
  const loadPage = useRecord((s) => s.loadPage);
  const toggleDone = useStore((s) => s.toggleDone);
  const { task } = page;
  const watches = page.watches.filter((w) => w.state === "open");
  const stepsDone = page.subtasks.filter((t) => t.status === "done").length;
  // The newest result with its parts; a plain old one is already in "What was done".
  const result = page.entries.filter((e) => e.kind === "result").pop();
  const report = result?.report ? result : null;

  return (
    <>
      <div className="two-boxes">
        <div className="box">
          <div className="box-k">Where it stands</div>
          <div className="box-v">{page.stands ? <PathText text={page.stands} /> : <span className="faint">Nothing written yet.</span>}</div>
        </div>
        <div className="box">
          <div className="box-k">Next</div>
          <div className="box-v">{page.next_step ? <PathText text={page.next_step} /> : <span className="faint">Nothing written yet.</span>}</div>
        </div>
      </div>

      {report && (
        <section className="tp-section tight">
          <div className="home-label">Result</div>
          <div className="box">
            <ResultCard body={report.body} report={report.report} />
          </div>
        </section>
      )}

      {!detailed && !report && page.summary.length > 0 && (
        <section className="tp-section tight">
          <div className="home-label">What was done</div>
          <ul className="tp-done">
            {page.summary.map((line, i) => (
              <li key={i}>
                <PathText text={line} />
              </li>
            ))}
          </ul>
        </section>
      )}

      {page.draft?.draft && (
        <div className="box question">
          <div className="box-k">Message for you to approve</div>
          <DraftCard key={page.draft.id} entryId={page.draft.id} draft={page.draft.draft} body={page.draft.body} />
        </div>
      )}

      {page.question && (
        <div className="box question">
          <div className="box-k">Question for you</div>
          <QuestionCard
            entryId={page.question.id}
            question={page.question.body}
            context={page.question.context}
            options={page.question.options}
            recommend={page.question.recommend}
            onAnswer={async (text) => {
              const ok = await answer(page.question!.id, text);
              if (!ok) throw new Error("not sent");
            }}
          />
          {detailed && page.question.why && <div className="box-why">{page.question.why}</div>}
        </div>
      )}

      <section className="tp-section">
        <div className="home-label">Results</div>
        {page.files.length === 0 ? (
          <div className="home-note">No results yet.</div>
        ) : (
          <div className="filecards">
            {page.files.map((f) => (
              <FileChip key={f.id} path={f.path} summary={f.summary} missing={!f.exists} />
            ))}
          </div>
        )}
      </section>

      {detailed && (
        <>
          {page.subtasks.length > 0 && (
            <section className="tp-section">
              <div className="home-label">
                Steps <span className="home-label-n">· {stepsDone} of {page.subtasks.length}</span>
              </div>
              <div className="card">
                {page.subtasks.map((t) => (
                  <div key={t.id} className={`list-row step ${t.status === "done" ? "done" : ""}`}>
                    <Checkbox
                      checked={t.status === "done"}
                      onChange={async (o) => {
                        await toggleDone(t.id, o);
                        await loadPage();
                      }}
                    />
                    <span className="grow">{t.title}</span>
                  </div>
                ))}
              </div>
            </section>
          )}

          {watches.length > 0 && (
            <section className="tp-section">
              <div className="home-label">Waiting on</div>
              <div className="card">
                {watches.map((w) => (
                  <div key={w.id} className="list-row">
                    <span className="state-dot idle" aria-hidden="true" />
                    <span className="grow">{w.what}</span>
                    <span className="faint xs">
                      since {whenShort(w.since)}
                      {w.last_checked ? ` · checked ${whenShort(w.last_checked)}` : ""}
                    </span>
                  </div>
                ))}
              </div>
            </section>
          )}

          {page.entries.length > 0 && (
            <section className="tp-section">
              <div className="home-label">
                Story <span className="home-label-n">· click a line for more</span>
              </div>
              <div className="story">
                {page.entries.map((e) => (
                  <StoryLine key={e.id} e={e} />
                ))}
              </div>
            </section>
          )}

          {page.sessions.length > 0 && (
            <section className="tp-section">
              <div className="home-label">Sessions</div>
              <div className="card">
                {page.sessions.map((s) => (
                  <SessionRow key={s.id} s={s} taskId={task.id} />
                ))}
              </div>
            </section>
          )}
        </>
      )}
      {!detailed && task.description && <p className="tp-desc">{task.description}</p>}
    </>
  );
}

/** "Message this task": the owner's words go straight to the task. Enter sends; Shift+Enter makes a new line. */
function TellBox({ taskId }: { taskId: string }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [line, setLine] = useState<string | null>(null);
  const ref = useRef<HTMLTextAreaElement>(null);
  useAutoGrow(ref, text, 160);
  useEffect(() => {
    setText("");
    setLine(null);
  }, [taskId]);

  const send = async () => {
    const body = text.trim();
    if (!body || busy) return;
    setBusy(true);
    setLine(null);
    try {
      const did = await api.recordTell(taskId, body);
      setText("");
      setLine(tellLine(did));
      useRecord.getState().refresh();
    } catch (e) {
      useStore.getState().setError(api.errorMessage(e));
    } finally {
      setBusy(false);
      ref.current?.focus();
    }
  };

  return (
    <div className="tell">
      {line && <div className="tell-line">{line}</div>}
      <div className="tell-box answerbox">
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={busy}
          placeholder="Message this task"
          aria-label="Message this task"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <button className="send-btn" onClick={() => void send()} disabled={!text.trim() || busy} aria-label="Send" title="Send (Enter)">
          <ArrowUp size={15} strokeWidth={2.25} />
        </button>
      </div>
    </div>
  );
}

/** What `record_tell` answers ("nudged", "opened", ...) in plain words. */
function tellLine(did: string): string {
  const d = did.trim().toLowerCase();
  if (d === "nudged") return "Sent. The session was told.";
  if (d === "opened") return "Sent. A session was opened for it.";
  if (d === "queued") return "Sent. It will read it when it is free.";
  return did.trim() ? `Sent. ${did.trim()}` : "Sent.";
}

/** The login of the task's open session, as a menu. Choosing one moves the idle session; the line says what happened. */
function TaskAccount({ taskId, current }: { taskId: string; current: string }) {
  const [line, setLine] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setLine(null), [taskId]);
  return (
    <>
      <AccountMenu
        current={current}
        disabled={busy}
        label="Login for this task's session"
        onPick={async (account) => {
          setBusy(true);
          setLine("Switching…");
          try {
            setLine(await api.taskSwitchAccount(taskId, account));
            useRecord.getState().refresh();
          } catch (e) {
            setLine(null);
            useStore.getState().setError(api.errorMessage(e));
          } finally {
            setBusy(false);
          }
        }}
      />
      {line && (
        <span className="acct-line" role="status">
          {line}
        </span>
      )}
    </>
  );
}

export function TaskPage() {
  const page = useRecord((s) => s.page);
  const back = useRecord((s) => s.back);
  const closeTask = useRecord((s) => s.closeTask);
  const detailed = useRecord((s) => s.detailed);
  const session = useRecord((s) => s.session);
  const prepare = useDesks((s) => s.prepare);
  const notice = useRecord((s) => s.notice);
  const [busy, setBusy] = useState(false);
  const [confirmDone, setConfirmDone] = useState(false);
  const liveSession = page?.sessions.find((s) => s.live);
  const live = !!liveSession;
  const taskId = page?.task.id;
  useEffect(() => setConfirmDone(false), [taskId]);

  const act = (action: "open" | "park" | "done") => async () => {
    if (!page) return;
    setBusy(true);
    setConfirmDone(false);
    await session(page.task.id, action);
    setBusy(false);
  };
  // Done acts at once; with a live session it asks first, in place.
  const done = act("done");

  // Hold and Archive change the task, then the page is read again.
  const flip = (kind: "hold" | "archive") => async () => {
    if (!page) return;
    setBusy(true);
    try {
      if (kind === "hold") await api.recordHold(page.task.id, !page.on_hold);
      else await api.recordArchive(page.task.id, !page.archived);
      useRecord.getState().refresh();
    } catch (e) {
      useStore.getState().setError(api.errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const waitingDraft = page?.draft?.draft ? 1 : 0;
  const state = page ? taskState({ status: page.task.status, work_state: page.work_state, open_questions: (page.question ? 1 : 0) + waitingDraft, starting: page.starting && !live }) : null;
  const startable = !!page && !live && canStart({ status: page.task.status, work_state: page.work_state, starting: page.starting, start_error: page.start_error });
  const starting = !!page && page.starting && !live && !page.start_error;
  const lastUpdate = page ? [page.task.updated_at, ...page.entries.map((e) => e.created_at)].sort().pop()! : "";

  return (
    <div className="page stable">
      <div className="page-inner">
        <button className="back-link" onClick={closeTask}>
          <ChevronLeft size={14} /> {back === "space" && page?.space ? page.space : (BACK_LABEL[back] ?? "Back")}
        </button>
        {!page ? (
          <div className="home-note">Loading…</div>
        ) : (
          <>
            <header className="tp-head">
              <div className="grow">
                <h1>{page.task.title}</h1>
                <div className="tp-sub">
                  {state && <span className={`state-chip ${state.tone}`}>{state.label}</span>}
                  {page.on_hold && <span className="state-chip park">On hold</span>}
                  {page.archived && <span className="state-chip done">Archived</span>}
                  {page.space && <span>{page.space}</span>}
                  {liveSession && <TaskAccount taskId={page.task.id} current={liveSession.account} />}
                  <span className="faint">Updated {whenShort(lastUpdate)}</span>
                </div>
              </div>
              <div className="tp-actions">
                <Button size="sm" onClick={() => void prepare(askAboutText(page.task.title, page.slug))} title="Open a front desk with a message about this task, ready for you to finish">
                  <MessageCircleQuestion size={13} /> Ask about this
                </Button>
                {startable ? (
                  <Button size="sm" variant="primary" onClick={act("open")} disabled={busy}>
                    <Play size={13} /> Start
                  </Button>
                ) : (
                  <Button size="sm" onClick={act("open")} disabled={busy || starting}>
                    <Play size={13} /> {starting ? "Starting" : "Open session"}
                  </Button>
                )}
                <Button size="sm" onClick={act("park")} disabled={busy || page.work_state === "parked"}>
                  <Pause size={13} /> Park
                </Button>
                <Button size="sm" onClick={flip("hold")} disabled={busy} title={page.on_hold ? "Let it run again" : "Keep it quiet: nothing is started for it"}>
                  {page.on_hold ? <CirclePlay size={13} /> : <CirclePause size={13} />} {page.on_hold ? "Take off hold" : "Hold"}
                </Button>
                {confirmDone && live ? (
                  <span className="tp-confirm" role="group" aria-label="Finish this task">
                    <span>Close its session and finish?</span>
                    <Button size="sm" variant="primary" onClick={done} disabled={busy}>
                      Finish
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setConfirmDone(false)} disabled={busy}>
                      Cancel
                    </Button>
                  </span>
                ) : (
                  <Button size="sm" onClick={live ? () => setConfirmDone(true) : done} disabled={busy || page.task.status === "done"}>
                    <Check size={13} /> Done
                  </Button>
                )}
                <Button size="sm" onClick={flip("archive")} disabled={busy} title={page.archived ? "Show it in the lists again" : "Hide it from the lists"}>
                  {page.archived ? <ArchiveRestore size={13} /> : <Archive size={13} />} {page.archived ? "Bring back" : "Archive"}
                </Button>
              </div>
            </header>
            {notice && <div className="tp-notice">{notice}</div>}
            {!live && page.start_error && (
              <div className="start-error" role="alert">
                Could not start: {page.start_error}
              </div>
            )}
            {page.blocked && <StuckCard taskId={page.task.id} />}
            <Body page={page} detailed={detailed} />
            <div className="tell-dock">
              <TellBox taskId={page.task.id} />
            </div>
          </>
        )}
      </div>
    </div>
  );
}
