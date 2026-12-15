import { ChevronRight, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { EmptyState } from "../components/EmptyState";
import { groupTodos, OTHER_TODOS, type TodoRow } from "../lib/record";
import type { Task } from "../lib/types";
import { isOpen } from "../store/derived";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";

/** The steps of a task, and their steps. */
function Steps({ parentId, all, depth }: { parentId: string; all: Task[]; depth: number }) {
  const toggleDone = useStore((s) => s.toggleDone);
  const selectTask = useStore((s) => s.selectTask);
  const kids = all.filter((t) => t.parent_id === parentId && t.status !== "dropped");
  if (kids.length === 0) return depth === 0 ? <div className="todo-none">No steps yet.</div> : null;
  return (
    <>
      {kids.map((k) => (
        <div key={k.id}>
          <div className={`todo-step ${k.status === "done" ? "done" : ""}`} data-task-id={k.id} style={{ paddingLeft: 12 + depth * 20 }}>
            <Checkbox checked={k.status === "done"} onChange={(o) => toggleDone(k.id, o)} />
            <button className="todo-step-title" onClick={() => selectTask(k.id)}>
              {k.title}
            </button>
          </div>
          <Steps parentId={k.id} all={all} depth={depth + 1} />
        </div>
      ))}
    </>
  );
}

function Row({ row, all, record }: { row: TodoRow; all: Task[]; record: boolean }) {
  const [open, setOpen] = useState(false);
  const toggleDone = useStore((s) => s.toggleDone);
  const selectTask = useStore((s) => s.selectTask);
  const openTask = useRecord((s) => s.openTask);
  const { task } = row;
  const done = task.status === "done";
  return (
    <div className={`todo ${done ? "done" : ""}`} data-task-id={task.id}>
      <div className="todo-row">
        <Checkbox checked={done} onChange={(o) => toggleDone(task.id, o)} />
        <button className="todo-main" onClick={() => setOpen((v) => !v)} aria-expanded={open}>
          <ChevronRight size={13} className={`chev ${open ? "open" : ""}`} />
          <span className="todo-title">{task.title}</span>
          <span className={`state-chip ${row.chip.tone}`}>{row.chip.label}</span>
          {row.total > 0 && (
            <span className="todo-steps">
              {row.done} of {row.total}
            </span>
          )}
        </button>
      </div>
      {open && (
        <div className="todo-open">
          <Steps parentId={task.id} all={all} depth={0} />
          <div className="todo-buttons">
            {record && (
              <Button size="sm" onClick={() => openTask(task.id)}>
                Open task page
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => selectTask(task.id)}>
              Details
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

function Group({ label, rows, all, initiallyOpen }: { label: string; rows: TodoRow[]; all: Task[]; initiallyOpen: boolean }) {
  // Until the owner opens or closes it, a group follows what is going on inside it.
  const [chosen, setChosen] = useState<boolean | null>(null);
  const open = chosen ?? initiallyOpen;
  const record = label !== OTHER_TODOS;
  return (
    <section className="todo-group">
      <button className="todo-group-head" onClick={() => setChosen(!open)} aria-expanded={open}>
        <ChevronRight size={14} className={`chev ${open ? "open" : ""}`} />
        <span className="todo-group-name">{label}</span>
        <span className="count">{rows.length}</span>
      </button>
      {open && rows.map((r) => <Row key={r.task.id} row={r} all={all} record={record} />)}
    </section>
  );
}

export function TasksView() {
  const tasks = useStore((s) => s.tasks);
  const loaded = useStore((s) => s.loaded);
  const query = useStore((s) => s.query);
  const setQuery = useStore((s) => s.setQuery);
  const showDone = useStore((s) => s.showDone);
  const lingering = useStore((s) => s.lingering);
  const setShowDone = useStore((s) => s.setShowDone);
  const spaces = useRecord((s) => s.home?.spaces);
  const overview = useRecord((s) => s.overview);
  const loadOverview = useRecord((s) => s.loadOverview);

  useEffect(() => {
    void loadOverview();
  }, [loadOverview]);

  const groups = useMemo(
    () => groupTodos(tasks, spaces ?? [], overview, { showDone, query, keep: lingering }),
    [tasks, spaces, overview, showDone, query, lingering],
  );

  const openCount = tasks.filter((t) => isOpen(t) && t.parent_id === null).length;

  return (
    <div className="page">
      <div className="page-inner">
        <header className="page-header">
          <div>
            <h1>Tasks</h1>
            <div className="page-sub">{openCount === 1 ? "1 open task" : `${openCount} open tasks`}</div>
          </div>
          <div className="search">
            <Search size={14} />
            <input id="task-search" className="input" placeholder="Search" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
          <label className="toggle">
            <input type="checkbox" checked={showDone} onChange={(e) => setShowDone(e.target.checked)} /> Show done
          </label>
        </header>

        {loaded && groups.length === 0 ? (
          <EmptyState message={query ? "No tasks match that search." : "Nothing here yet. Capture something."} />
        ) : (
          groups.map((g) => <Group key={g.key} label={g.label} rows={g.rows} all={tasks} initiallyOpen={g.open} />)
        )}
      </div>
    </div>
  );
}
