import { useEffect } from "react";
import { GuideHome } from "../guide/GuideHome";
import { JOURNEYS } from "../guide/journeys";
import { Player } from "../guide/Player";
import { useGuide } from "../guide/useGuide";
import { APP_VERSION, WHATS_NEW } from "../lib/whatsNew";

const TABS = [
  { id: "guide", label: "Guide" },
  { id: "new", label: "What's new" },
] as const;

/** Two tabs: the guide, which shows what the app can do, and what changed in each version. */
export function WhatsNewView() {
  const tab = useGuide((s) => s.tab);
  const setTab = useGuide((s) => s.setTab);
  const open = useGuide((s) => s.open);
  const play = useGuide((s) => s.play);
  const journey = JOURNEYS.find((j) => j.id === open);
  // Leaving the screen closes the player.
  useEffect(() => () => play(null), [play]);

  return (
    <>
      <div className="page stable g-pagewrap" inert={!!journey}>
        <div className="g-tabs" role="tablist" aria-label="Guide and what's new">
          {TABS.map((t) => (
            <button
              key={t.id}
              id={`g-tab-${t.id}`}
              role="tab"
              aria-selected={tab === t.id}
              aria-controls="g-tabpanel"
              tabIndex={tab === t.id ? 0 : -1}
              onClick={() => setTab(t.id)}
              onKeyDown={(e) => {
                if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
                const other = t.id === "guide" ? "new" : "guide";
                setTab(other);
                document.getElementById(`g-tab-${other}`)?.focus();
              }}
            >
              {t.label}
            </button>
          ))}
        </div>
        <div id="g-tabpanel" role="tabpanel" aria-labelledby={`g-tab-${tab}`}>
          {tab === "guide" ? <GuideHome /> : <Versions />}
        </div>
      </div>
      {journey && <Player key={journey.id} journey={journey} />}
    </>
  );
}

function Versions() {
  return (
    <div className="page-inner g-versions">
      <div className="page-sub">You have version {APP_VERSION}.</div>
      {WHATS_NEW.map((entry) => (
        <section className="wn-version" key={entry.version}>
          <div className="home-label">Version {entry.version}</div>
          <div className="card">
            {entry.items.map((item) => (
              <div className="wn-item" key={item.title}>
                <h3>{item.title}</h3>
                <p>{item.text}</p>
              </div>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
