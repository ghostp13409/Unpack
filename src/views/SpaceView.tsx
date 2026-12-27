import { ChevronLeft, ChevronRight } from "lucide-react";
import { useMemo, useState } from "react";
import { StartLine } from "../components/StartLine";
import { canStart, sessionLabel, spaceCountLine, spaceSections, stepsOf, taskState, whenShort } from "../lib/record";
import type { HomeTask } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";

/** One task: title and state, where it stands, a thin steps bar. Detailed adds next step, waiting on, session and last update. */
function TaskCard({ task, detailed }: { task: HomeTask; detailed: boolean }) {
  const openTask = useRecord((s) => s.openTask);
  const herdrUp = useRecord((s) => s.home?.herdr_up ?? true);
  const state = taskState(task);
  const steps = stepsOf(task);
  const meta = detailed
    ? [herdrUp ? sessionLabel(task.session) : null, task.waiting_on.length ? `Waiting on ${task.waiting_on.join(", ")}` : null, `Updated ${whenShort(task.updated_at)}`].filter(Boolean).join(" · ")
    : null;
  const card = (
    <button className={`card task-card ${task.status === "done" ? "done" : ""}`} onClick={() => openTask(task.id)}>
      <span className="task-card-top">
        <span className="task-card-title">{task.title}</span>
        <span className={`state-chip ${state.tone}`}>{state.label}</span>
      </span>
      {task.stands && <span className="task-card-stands">{task.stands}</span>}
      {detailed && task.next_step && <span className="task-card-next">Next: {task.next_step}</span>}
      {steps && (
        <span className="task-card-steps">
          <span className="steps-bar" aria-hidden="true">
            <span className="steps-fill" style={{ width: `${Math.round(steps.share * 100)}%` }} />
          </span>
          <span className="steps-text">{steps.text}</span>
        </span>
      )}
      {meta && <span className="task-card-meta">{meta}</span>}
    </button>
  );
  const startable = canStart(task);
  if (!startable) return card;
  return (
    <div className="task-card-wrap">
      {card}
      <StartLine taskId={task.id} title={task.title} error={task.start_error} />
    </div>
  );
}

/** A closed fold: "Quiet (4)". */
function Fold({ label, tasks, detailed }: { label: string; tasks: HomeTask[]; detailed: boolean }) {
  const [open, setOpen] = useState(false);
  if (tasks.length === 0) return null;
  return (
    <section className="fold">
      <button className="fold-head" onClick={() => setOpen((v) => !v)} aria-expanded={open}>
        <ChevronRight size={14} className={`chev ${open ? "open" : ""}`} />
        {label} ({tasks.length})
      </button>
      {open && (
        <div className="task-cards">
          {tasks.map((t) => (
            <TaskCard key={t.id} task={t} detailed={detailed} />
          ))}
        </div>
      )}
    </section>
  );
}

export function SpaceView() {
  const space = useRecord((s) => s.home?.spaces.find((x) => x.id === s.spaceId) ?? null);
  const loaded = useRecord((s) => s.home !== null);
  const detailed = useRecord((s) => s.detailed);
  const setView = useStore((s) => s.setView);

  const sections = useMemo(() => spaceSections(space?.tasks ?? [], new Date()), [space]);

  return (
    <div className="page stable">
      <div className="page-inner">
        <button className="back-link" onClick={() => setView("home")}>
          <ChevronLeft size={14} /> Home
        </button>
        <header className="page-header">
          <div>
            <h1>{space?.name ?? "Space"}</h1>
            <div className="page-sub">{space ? spaceCountLine(space.tasks) : loaded ? "This space is gone." : "Loading…"}</div>
          </div>
        </header>

        {space && sections.main.length === 0 && <div className="home-note">Nothing open right now.</div>}
        <div className="task-cards">
          {sections.main.map((t) => (
            <TaskCard key={t.id} task={t} detailed={detailed} />
          ))}
        </div>
        <Fold label="Quiet" tasks={sections.quiet} detailed={detailed} />
        <Fold label="Done lately" tasks={sections.doneLately} detailed={detailed} />
      </div>
    </div>
  );
}
