import { X } from "lucide-react";
import { useEffect } from "react";
import { needsYouCount, olderThanAWeek, whenShort } from "../lib/record";
import { deskWords, suggestionText } from "../lib/schedules";
import { suggestionLine } from "../lib/suggest";
import type { NeedsYou, Schedule, Suggestion } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useSchedules } from "../store/useSchedules";
import { Button } from "./Button";
import { GuideCard } from "./GuideCard";
import { PathText } from "./PathText";
import { QuestionCard } from "./QuestionCard";
import { StuckCard } from "./StuckCard";

const KIND_LABEL: Record<NeedsYou["kind"], string> = { question: "Question", result: "Result", guide: "Steps for you", session: "Stuck" };

function Head({ item }: { item: NeedsYou }) {
  const openTask = useRecord((s) => s.openTask);
  const dismiss = useRecord((s) => s.dismiss);
  return (
    <div className="ny-head">
      <span className={`state-dot ${item.kind === "result" ? "run" : "you"}`} aria-hidden="true" />
      <button className="link-btn" onClick={() => openTask(item.task_id)}>
        {item.title}
      </button>
      <span className="faint xs">
        {item.space} · {KIND_LABEL[item.kind]} · {whenShort(item.created_at)}
      </span>
      <span className="grow" />
      <button className="icon-btn ny-dismiss" aria-label="Dismiss" title="Dismiss" onClick={() => void dismiss([item.entry_id])}>
        <X size={13} />
      </button>
    </div>
  );
}

function Item({ item }: { item: NeedsYou }) {
  const openTask = useRecord((s) => s.openTask);
  const answer = useRecord((s) => s.answer);
  const seen = useRecord((s) => s.seen);
  return (
    <div className="ny-card">
      <Head item={item} />
      {item.kind === "question" && (
        <QuestionCard
          question={item.body}
          context={item.context}
          options={item.options}
          recommend={item.recommend}
          onAnswer={async (text) => {
            await answer(item.entry_id, text);
          }}
        />
      )}
      {item.kind === "result" && (
        <>
          <div className="ny-body">
            <PathText text={item.body} />
          </div>
          <div className="ny-buttons">
            <Button size="sm" onClick={() => openTask(item.task_id)}>
              Open
            </Button>
            <Button size="sm" variant="primary" onClick={() => void seen(item.entry_id)}>
              Got it
            </Button>
          </div>
        </>
      )}
      {item.kind === "guide" && <GuideCard entryId={item.entry_id} title={item.body} steps={item.steps} />}
      {item.kind === "session" && (
        <>
          <div className="ny-body">{item.body}</div>
          <StuckCard taskId={item.task_id} />
        </>
      )}
    </div>
  );
}

function SuggestionItem({ item }: { item: Suggestion }) {
  const decide = useRecord((s) => s.decideSuggestion);
  return (
    <div className="ny-card">
      <div className="ny-head">
        <span className="state-dot idle" aria-hidden="true" />
        <span className="ny-title">Looks like a task: {item.title}</span>
      </div>
      <div className="ny-body ny-oneline">{suggestionLine(item)}</div>
      <div className="ny-buttons">
        <Button size="sm" variant="primary" onClick={() => void decide(item.id, true)}>
          Add task
        </Button>
        <Button size="sm" onClick={() => void decide(item.id, false)}>
          Not mine
        </Button>
      </div>
    </div>
  );
}

function ScheduleItem({ item }: { item: Schedule }) {
  const decide = useSchedules((s) => s.decide);
  return (
    <div className="ny-card">
      <div className="ny-head">
        <span className="state-dot idle" aria-hidden="true" />
        <span className="ny-title">{suggestionText(item)}</span>
      </div>
      <div className="ny-body ny-oneline">{[deskWords(item), item.prompt].filter(Boolean).join(" · ")}</div>
      <div className="ny-buttons">
        <Button size="sm" variant="primary" onClick={() => void decide(item.id, true)}>
          Add
        </Button>
        <Button size="sm" onClick={() => void decide(item.id, false)}>
          No
        </Button>
      </div>
    </div>
  );
}

/** Everything that waits for the owner, in a panel on the right. Esc or a click outside closes it. */
export function NeedsYouDrawer() {
  const open = useRecord((s) => s.drawerOpen);
  const setDrawer = useRecord((s) => s.setDrawer);
  const home = useRecord((s) => s.home);
  const dismiss = useRecord((s) => s.dismiss);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setDrawer(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, setDrawer]);

  if (!open) return null;
  const items = home?.needs_you ?? [];
  const suggestions = home?.suggestions ?? [];
  const schedules = home?.schedule_suggestions ?? [];
  const count = needsYouCount(home);
  const stale = olderThanAWeek(items);

  return (
    <div className="drawer-scrim" onMouseDown={(e) => e.target === e.currentTarget && setDrawer(false)}>
      <aside className="drawer" role="dialog" aria-label="Needs you">
        <header className="drawer-head">
          <h2>Needs you</h2>
          <span className="faint xs">{count === 0 ? "" : count}</span>
          <span className="grow" />
          {stale.length > 0 && (
            <button className="link-btn xs" onClick={() => void dismiss(stale)} title="Takes the cards older than a week off this list">
              Clear older than a week
            </button>
          )}
          <button className="icon-btn" aria-label="Close" title="Close (Esc)" onClick={() => setDrawer(false)} autoFocus>
            <X size={16} />
          </button>
        </header>
        <div className="drawer-body">
          {count === 0 && <div className="drawer-empty">Nothing needs you.</div>}
          {items.map((n) => (
            <Item key={n.entry_id} item={n} />
          ))}
          {suggestions.map((s) => (
            <SuggestionItem key={s.id} item={s} />
          ))}
          {schedules.map((s) => (
            <ScheduleItem key={s.id} item={s} />
          ))}
        </div>
      </aside>
    </div>
  );
}
