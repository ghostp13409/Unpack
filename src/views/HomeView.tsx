import { Plus } from "lucide-react";
import { useMemo } from "react";
import { Button } from "../components/Button";
import { TypeBox } from "../components/TypeBox";
import { allWorkLine, homeSpaces, isRunning, lastUpdate, needsYouCount, needsYouLine, plainLine, runningTitles, spaceCountLine, spaceTone, whenShort } from "../lib/record";
import type { HomeSpace } from "../lib/types";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import { DeskDot, deskStateLabel } from "./DesksView";

function greeting(name: string) {
  const h = new Date().getHours();
  const hello = h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
  return name ? `${hello}, ${name}` : hello;
}

function count(n: number, one: string, many: string) {
  return n === 1 ? `1 ${one}` : `${n} ${many}`;
}

function DeskRow() {
  const desks = useDesks((s) => s.desks);
  const open = useDesks((s) => s.open);
  const create = useDesks((s) => s.create);
  return (
    <section className="home-section home-desks">
      <div className="home-label-row">
        <div className="home-label">Front desks</div>
        <Button size="sm" variant="ghost" onClick={() => void create()}>
          <Plus size={13} /> New front desk
        </Button>
      </div>
      <div className="desk-chips">
        {desks.length === 0 && <span className="home-note">No front desk open yet.</span>}
        {desks.map((d) => (
          <button key={d.id} className={`desk-chip ${d.state}`} onClick={() => open(d.id)} title={plainLine(d.preview) || d.name}>
            <DeskDot state={d.state} />
            <span className="desk-chip-name">{d.name}</span>
            <span className="desk-chip-state">{deskStateLabel(d.state)}</span>
          </button>
        ))}
      </div>
    </section>
  );
}

/** One space: its name, a state dot and one count line. Detailed adds what is running and the last update. Opens the space page. */
function SpaceCard({ space, detailed }: { space: HomeSpace; detailed: boolean }) {
  const openSpace = useRecord((s) => s.openSpace);
  const running = detailed ? runningTitles(space.tasks) : [];
  const last = detailed ? lastUpdate(space.tasks) : null;
  return (
    <button className="card space-card" onClick={() => openSpace(space.id)}>
      <span className="space-card-head">
        <span className={`state-dot ${spaceTone(space.tasks)}`} aria-hidden="true" />
        <span className="space-name">{space.name}</span>
      </span>
      <span className="space-card-line">{spaceCountLine(space.tasks)}</span>
      {running.length > 0 && (
        <span className="space-card-running">
          {running.slice(0, 3).map((t) => (
            <span key={t}>{t}</span>
          ))}
          {running.length > 3 && <span className="faint">+{running.length - 3} more</span>}
        </span>
      )}
      {last && <span className="space-card-last">Last update {whenShort(last)}</span>}
    </button>
  );
}

export function HomeView() {
  const home = useRecord((s) => s.home);
  const detailed = useRecord((s) => s.detailed);
  const setDrawer = useRecord((s) => s.setDrawer);
  const openOverview = useRecord((s) => s.openOverview);
  const userName = useStore((s) => s.settings?.settings.user_name ?? "");

  const spaces = useMemo(() => homeSpaces(home?.spaces ?? [], detailed), [home, detailed]);

  const waiting = needsYouCount(home);
  const running = (home?.spaces ?? []).flatMap((s) => s.tasks).filter(isRunning).length;
  const allWork = allWorkLine(home?.counts);

  return (
    <div className="page stable">
      <div className="page-inner home">
        <header className="page-header">
          <div>
            <h1>{greeting(userName)}</h1>
            <div className="page-sub">
              {!home ? (
                "Loading…"
              ) : (
                <>
                  {waiting > 0 ? (
                    <button className="link-inline" onClick={() => setDrawer(true)}>
                      {needsYouLine(waiting)}
                    </button>
                  ) : (
                    "Nothing needs you"
                  )}
                  .{running > 0 ? ` ${count(running, "task is", "tasks are")} running.` : ""}
                </>
              )}
            </div>
          </div>
        </header>

        <TypeBox />

        <DeskRow />

        <section className="home-section">
          <div className="home-label">Spaces</div>
          {home && detailed && !home.herdr_up && <div className="home-note">Herdr is not running, so session states are not shown.</div>}
          {home && spaces.length === 0 && <div className="home-note">No open tasks yet. Ask a front desk to start one.</div>}
          <div className="space-cards">
            {spaces.map((space) => (
              <SpaceCard key={space.id} space={space} detailed={detailed} />
            ))}
          </div>
          {allWork && (
            <button className="allwork-line" onClick={openOverview}>
              <span className="allwork-k">All work:</span> {allWork}
            </button>
          )}
        </section>
      </div>
    </div>
  );
}
