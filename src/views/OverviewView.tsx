import { ChevronLeft, Pause, Play, Search, ArchiveRestore, Archive } from "lucide-react";
import { useEffect, useMemo } from "react";
import { Button } from "../components/Button";
import { StartLine } from "../components/StartLine";
import { canStart, filterOverview, LIFE_LABEL, lifeChip, overviewCounts, whenTiny } from "../lib/record";
import type { HomeTask, Life, OverviewTask } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";

const CHIPS: Life[] = ["active", "waiting", "on_hold", "done", "abandoned", "dropped"];

function Row({ row, task }: { row: OverviewTask; task: HomeTask | undefined }) {
  const openTask = useRecord((s) => s.openTask);
  const archive = useRecord((s) => s.archive);
  const hold = useRecord((s) => s.hold);
  const chip = row.starting && !row.start_error && row.life !== "waiting" ? { label: "Starting", tone: "run" } : lifeChip(row.life);
  const ended = row.life === "done" || row.life === "dropped";
  // This list knows only a task's life; Home knows whether it was ever started.
  const startable = !ended && (row.start_error !== null || (task !== undefined && canStart(task)));
  const line = (
    <div className={`ov-row ${row.archived ? "archived" : ""}`}>
      <button className="ov-main" onClick={() => openTask(row.id)}>
        <span className="ov-title">{row.title}</span>
        <span className="ov-space">{row.space}</span>
        <span className={`state-chip ${chip.tone}`}>{chip.label}</span>
        {row.archived && <span className="state-chip">Archived</span>}
        <span className="ov-when">{whenTiny(row.last_worked_at)}</span>
      </button>
      <span className="ov-actions">
        <Button size="sm" onClick={() => openTask(row.id)}>
          Open
        </Button>
        <Button size="sm" onClick={() => void archive(row.id, !row.archived)}>
          {row.archived ? <ArchiveRestore size={12} /> : <Archive size={12} />}
          {row.archived ? "Bring back" : "Archive"}
        </Button>
        {!ended && (
          <Button size="sm" onClick={() => void hold(row.id, row.life !== "on_hold")}>
            {row.life === "on_hold" ? <Play size={12} /> : <Pause size={12} />}
            {row.life === "on_hold" ? "Take off hold" : "Hold"}
          </Button>
        )}
      </span>
    </div>
  );
  if (!startable) return line;
  return (
    <div className="ov-startable">
      {line}
      <StartLine taskId={row.id} title={row.title} error={row.start_error} />
    </div>
  );
}

/** Every task, with filters: the page behind the "All work" line on Home. */
export function OverviewView() {
  const overview = useRecord((s) => s.overview);
  const life = useRecord((s) => s.overviewLife);
  const archived = useRecord((s) => s.overviewArchived);
  const query = useRecord((s) => s.overviewQuery);
  const setLife = useRecord((s) => s.setOverviewLife);
  const setArchived = useRecord((s) => s.setOverviewArchived);
  const setQuery = useRecord((s) => s.setOverviewQuery);
  const loadOverview = useRecord((s) => s.loadOverview);
  const archivedCount = useRecord((s) => s.home?.archived ?? 0);
  const setView = useStore((s) => s.setView);
  const spaces = useRecord((s) => s.home?.spaces);
  const tasks = useMemo(() => new Map((spaces ?? []).flatMap((s) => s.tasks).map((t) => [t.id, t])), [spaces]);

  useEffect(() => {
    void loadOverview();
  }, [loadOverview]);

  const counts = useMemo(() => overviewCounts(overview ?? [], archived), [overview, archived]);
  const rows = useMemo(() => filterOverview(overview ?? [], { life, archived, query }), [overview, life, archived, query]);

  return (
    <div className="page stable">
      <div className="page-inner">
        <button className="back-link" onClick={() => setView("home")}>
          <ChevronLeft size={14} /> Home
        </button>
        <header className="page-header">
          <div>
            <h1>All work</h1>
            <div className="page-sub">{overview ? `${rows.length} ${rows.length === 1 ? "task" : "tasks"}` : "Loading…"}</div>
          </div>
          <div className="search">
            <Search size={14} />
            <input className="input" placeholder="Search" aria-label="Search all work" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        </header>

        <div className="ov-filters">
          <div className="ov-chips" role="group" aria-label="Show">
            {CHIPS.filter((l) => counts[l] > 0 || l === life).map((l) => (
              <button key={l} className={`ov-chip ${life === l ? "active" : ""}`} aria-pressed={life === l} onClick={() => setLife(life === l ? null : l)}>
                {LIFE_LABEL[l]} <span className="ov-chip-n">{counts[l]}</span>
              </button>
            ))}
          </div>
          <label className="toggle">
            <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> Archived{archivedCount > 0 ? ` (${archivedCount})` : ""}
          </label>
        </div>

        {overview && rows.length === 0 && <div className="home-note">{query || life ? "No tasks match." : "No tasks yet."}</div>}
        <div className="ov-list">
          {rows.map((r) => (
            <Row key={r.id} row={r} task={tasks.get(r.id)} />
          ))}
        </div>
      </div>
    </div>
  );
}
