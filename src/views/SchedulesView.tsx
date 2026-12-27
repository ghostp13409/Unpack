import { Pencil, Play, Plus, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { ListenerSection } from "../components/ListenerSection";
import { ScheduleSwitch } from "../components/ScheduleSwitch";
import { activeSchedules, deskWords, lastRunWords, suggestedSchedules } from "../lib/schedules";
import type { Schedule } from "../lib/types";
import { useDesks } from "../store/useDesks";
import { useSchedules } from "../store/useSchedules";

function Row({ s }: { s: Schedule }) {
  const setOn = useSchedules((x) => x.setOn);
  const run = useSchedules((x) => x.run);
  const remove = useSchedules((x) => x.remove);
  const openSheet = useSchedules((x) => x.openSheet);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const on = s.state === "on";

  return (
    <div className={`sch-row ${on ? "" : "off"}`}>
      <div className="sch-main">
        <div className="sch-title">{s.title}</div>
        <div className="sch-sub">
          <span>{s.when}</span>
          <span>{deskWords(s)}</span>
          <span>{lastRunWords(s)}</span>
        </div>
      </div>
      {confirm ? (
        <span className="ach-confirm" role="group" aria-label={`Delete ${s.title}`}>
          <span>Delete it?</span>
          <Button size="sm" variant="primary" danger onClick={() => void remove(s.id)}>
            Delete
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
            Keep it
          </Button>
        </span>
      ) : (
        <span className="sch-actions">
          <button
            className="icon-btn"
            aria-label="Run now"
            title="Run now"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await run(s.id);
              setBusy(false);
            }}
          >
            <Play size={13} />
          </button>
          <button className="icon-btn" aria-label="Edit" title="Edit" onClick={() => openSheet({ schedule: s, deskId: s.desk_id })}>
            <Pencil size={13} />
          </button>
          <button className="icon-btn" aria-label="Delete" title="Delete" onClick={() => setConfirm(true)}>
            <Trash2 size={13} />
          </button>
        </span>
      )}
      <ScheduleSwitch on={on} label={`${s.title} on or off`} onChange={(v) => void setOn(s, v)} />
    </div>
  );
}

function Suggested({ s }: { s: Schedule }) {
  const decide = useSchedules((x) => x.decide);
  return (
    <div className="sch-row">
      <div className="sch-main">
        <div className="sch-title">{s.title}</div>
        <div className="sch-sub">
          <span>{s.when}</span>
          <span>{deskWords(s)}</span>
        </div>
        <div className="sch-prompt">{s.prompt}</div>
      </div>
      <Button size="sm" variant="primary" onClick={() => void decide(s.id, true)}>
        Add
      </Button>
      <Button size="sm" onClick={() => void decide(s.id, false)}>
        No
      </Button>
    </div>
  );
}

export function SchedulesView() {
  const items = useSchedules((s) => s.items);
  const loaded = useSchedules((s) => s.loaded);
  const load = useSchedules((s) => s.load);
  const openSheet = useSchedules((s) => s.openSheet);
  const loadDesks = useDesks((s) => s.load);
  const list = useMemo(() => activeSchedules(items), [items]);
  const suggested = useMemo(() => suggestedSchedules(items), [items]);

  useEffect(() => {
    void load();
    void loadDesks();
  }, [load, loadDesks]);

  return (
    <div className="page stable">
      <div className="page-inner">
        <header className="page-header">
          <div className="grow">
            <h1>Schedules</h1>
            <div className="page-sub">Schedules run while Unpack is open.</div>
          </div>
          <Button onClick={() => openSheet({ schedule: null, deskId: null })}>
            <Plus size={14} /> New schedule
          </Button>
        </header>

        {suggested.length > 0 && (
          <section className="home-section">
            <div className="home-label">
              Suggested <span className="home-label-n">· {suggested.length === 1 ? "waiting for your yes" : `${suggested.length} waiting for your yes`}</span>
            </div>
            <div className="card">
              {suggested.map((s) => (
                <Suggested key={s.id} s={s} />
              ))}
            </div>
          </section>
        )}

        {list.length > 0 && (
          <div className="card sch-list">
            {list.map((s) => (
              <Row key={s.id} s={s} />
            ))}
          </div>
        )}

        {loaded && list.length === 0 && suggested.length === 0 && (
          <div className="ach-empty">
            <p>No schedules yet.</p>
            <p>A schedule sends a message to a front desk at set times. Add one here, or ask a front desk for something regular and it will offer one.</p>
          </div>
        )}
        <ListenerSection />
      </div>
    </div>
  );
}
