import { Check, X } from "lucide-react";
import { useEffect, useMemo } from "react";
import { costLine, listenerDetail, listenerPopup, listenerSuggestionText } from "../lib/listeners";
import type { Listener, Schedule } from "../lib/types";
import { useListeners } from "../store/useListeners";
import { schedulePopup, suggestionText } from "../lib/schedules";
import { popupState, suggestionFrom } from "../lib/suggest";
import { useRecord } from "../store/useRecord";
import { useSchedules } from "../store/useSchedules";
import { useStore } from "../store/useStore";
import { Button } from "./Button";

/** The same card for a schedule a front desk offered. Nothing runs unless the owner says Add. */
function SchedulePopup({ current: s, index, total }: { current: Schedule; index: number; total: number }) {
  const decide = useSchedules((x) => x.decide);
  const close = useSchedules((x) => x.closePopup);
  return (
    <div className="toast" role="dialog" aria-label="New schedule" key={s.id}>
      <div className="toast-head">
        <span className="toast-k">Schedule</span>
        {total > 1 && (
          <span className="toast-n">
            {index} of {total}
          </span>
        )}
        <button className="icon-btn toast-x" onClick={() => close(s.id)} aria-label="Hide for now" title="Hide for now. It stays in Needs you.">
          <X size={14} />
        </button>
      </div>
      <div className="toast-t">{suggestionText(s)}</div>
      {s.prompt.trim() && <div className="toast-body">{s.prompt}</div>}
      <div className="toast-note">Nothing runs unless you say so.</div>
      <div className="toast-actions">
        <Button size="sm" variant="primary" onClick={() => void decide(s.id, true)}>
          Add
        </Button>
        <Button size="sm" onClick={() => void decide(s.id, false)}>
          No
        </Button>
      </div>
    </div>
  );
}

/** And for a message watch a front desk offered. */
function ListenerPopup({ current: l, index, total }: { current: Listener; index: number; total: number }) {
  const decide = useListeners((x) => x.decide);
  const close = useListeners((x) => x.closePopup);
  return (
    <div className="toast" role="dialog" aria-label="New message watch" key={l.id}>
      <div className="toast-head">
        <span className="toast-k">Message watch</span>
        {total > 1 && (
          <span className="toast-n">
            {index} of {total}
          </span>
        )}
        <button className="icon-btn toast-x" onClick={() => close(l.id)} aria-label="Hide for now" title="Hide for now. It stays in Needs you.">
          <X size={14} />
        </button>
      </div>
      <div className="toast-t">{listenerSuggestionText(l)}</div>
      <div className="toast-body">{listenerDetail(l)}</div>
      <div className="toast-note">Nothing is watched unless you say so. {costLine(l.free)}</div>
      <div className="toast-actions">
        <Button size="sm" variant="primary" onClick={() => void decide(l.id, true)}>
          Add
        </Button>
        <Button size="sm" onClick={() => void decide(l.id, false)}>
          No
        </Button>
      </div>
    </div>
  );
}

/** The small "Looks like a task" card at the bottom right, on any screen. One at a time. Nothing is added unless the owner says so. */
export function SuggestionPopup() {
  const suggestions = useRecord((s) => s.home?.suggestions);
  const closed = useRecord((s) => s.closedSuggestions);
  const added = useRecord((s) => s.added);
  const decide = useRecord((s) => s.decideSuggestion);
  const close = useRecord((s) => s.closeSuggestionPopup);
  const clearAdded = useRecord((s) => s.clearAdded);
  const openTask = useRecord((s) => s.openTask);
  // Home already lists every suggestion under "Needs you".
  const onHome = useStore((s) => s.view === "home");
  const state = useMemo(() => popupState(suggestions ?? [], new Set(closed)), [suggestions, closed]);
  // A suggested schedule waits until no task suggestion is showing; one card at a time.
  const scheduleSuggestions = useRecord((s) => s.home?.schedule_suggestions);
  const closedSchedules = useSchedules((s) => s.closedPopups);
  const scheduleState = useMemo(() => schedulePopup(scheduleSuggestions ?? [], new Set(closedSchedules)), [scheduleSuggestions, closedSchedules]);

  const watchSuggestions = useRecord((s) => s.home?.listener_suggestions);
  const closedWatches = useListeners((s) => s.closedPopups);
  const watchState = useMemo(() => listenerPopup(watchSuggestions ?? [], new Set(closedWatches)), [watchSuggestions, closedWatches]);

  // The "Added" card goes away by itself.
  useEffect(() => {
    if (!added) return;
    const t = setTimeout(clearAdded, 9000);
    return () => clearTimeout(t);
  }, [added, clearAdded]);

  if (added) {
    return (
      <div className="toast" role="status">
        <div className="toast-head">
          <span className="toast-k ok">
            <Check size={12} strokeWidth={2.5} /> Task added
          </span>
          <button className="icon-btn toast-x" onClick={clearAdded} aria-label="Close" title="Close">
            <X size={14} />
          </button>
        </div>
        <div className="toast-t">{added.title}</div>
        <div className="toast-actions">
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              openTask(added.slug);
              clearAdded();
            }}
          >
            Open task
          </Button>
        </div>
      </div>
    );
  }
  if (onHome) return null;
  if (!state) return scheduleState ? <SchedulePopup {...scheduleState} /> : watchState ? <ListenerPopup {...watchState} /> : null;
  const { current: s } = state;

  return (
    <div className="toast" role="dialog" aria-label="Looks like a task" key={s.id}>
      <div className="toast-head">
        <span className="toast-k">Looks like a task</span>
        {state.total > 1 && (
          <span className="toast-n">
            {state.index} of {state.total}
          </span>
        )}
        <button className="icon-btn toast-x" onClick={() => close(s.id)} aria-label="Hide for now" title="Hide for now. It stays in Needs you on Home.">
          <X size={14} />
        </button>
      </div>
      <div className="toast-t">{s.title}</div>
      {suggestionFrom(s) && <div className="toast-from">{suggestionFrom(s)}</div>}
      {s.body.trim() && <div className="toast-body">{s.body}</div>}
      <div className="toast-note">Nothing is added unless you say so.</div>
      <div className="toast-actions">
        <Button size="sm" variant="primary" onClick={() => void decide(s.id, true)}>
          Add task
        </Button>
        <Button size="sm" onClick={() => void decide(s.id, false)}>
          Not mine
        </Button>
      </div>
    </div>
  );
}
