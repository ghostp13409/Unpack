import { Clock, History, House, ListTodo, MessagesSquare, Plus, Search, Settings, Sparkles, Star, Target } from "lucide-react";
import { APP_VERSION, hasUnseen } from "../lib/whatsNew";
import { providerReady } from "../store/provider";
import { anyDeskNeedsYou, useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { useStore, type View } from "../store/useStore";

const ITEMS: { view: View; label: string; Icon: typeof Target }[] = [
  { view: "home", label: "Home", Icon: House },
  { view: "desks", label: "Front desks", Icon: MessagesSquare },
  { view: "focus", label: "Focus", Icon: Target },
  { view: "tasks", label: "Tasks", Icon: ListTodo },
  { view: "schedules", label: "Schedules", Icon: Clock },
  { view: "activity", label: "Activity", Icon: History },
  { view: "achievements", label: "Achievements", Icon: Star },
  { view: "search", label: "Search (Ctrl+K)", Icon: Search },
];

export function Rail() {
  const view = useStore((s) => s.view);
  const setView = useStore((s) => s.setView);
  const openCapture = useStore((s) => s.openCapture);
  const ready = useStore((s) => providerReady(s.settings));
  const deskNeedsYou = useDesks(anyDeskNeedsYou);
  const achievementsWaiting = useRecord((s) => s.home?.achievements_waiting ?? 0);
  const back = useRecord((s) => s.back);
  const seenVersion = useRecord((s) => s.seenVersion);
  const openWhatsNew = useRecord((s) => s.openWhatsNew);
  // The task page belongs to wherever it was opened from; a space and All work belong to Home.
  const where = view === "task" ? back : view;
  const lit = where === "space" || where === "overview" ? "home" : where === "import" ? "settings" : where;

  return (
    <nav className="rail" aria-label="Main">
      {ITEMS.map(({ view: v, label, Icon }) => (
        <button
          key={v}
          className={`rail-btn ${lit === v ? "active" : ""}`}
          title={label}
          aria-label={label.replace(" (Ctrl+K)", "")}
          onClick={() => setView(v)}
        >
          <Icon size={19} strokeWidth={1.75} />
          {v === "desks" && deskNeedsYou && <span className="rail-badge warn" title="A front desk needs you" />}
          {v === "achievements" && achievementsWaiting > 0 && (
            <span className="rail-badge warn" title={`${achievementsWaiting} waiting for your yes`} />
          )}
        </button>
      ))}
      <div className="rail-spacer" />
      <button
        className={`rail-btn ${view === "whatsnew" ? "active" : ""}`}
        title="What's new"
        aria-label="What's new"
        onClick={openWhatsNew}
      >
        <Sparkles size={19} strokeWidth={1.75} />
        {hasUnseen(seenVersion, APP_VERSION) && <span className="rail-badge warn" title={`New in ${APP_VERSION}`} />}
      </button>
      <button
        className={`rail-btn ${view === "settings" || view === "import" ? "active" : ""}`}
        title="Settings (Ctrl+,)"
        aria-label="Settings"
        onClick={() => setView("settings")}
      >
        <Settings size={19} strokeWidth={1.75} />
        {!ready && <span className="rail-badge" title="The selected provider is not ready" />}
      </button>
      <button className="rail-capture" title="Capture (Ctrl+N)" aria-label="Capture" onClick={openCapture}>
        <Plus size={20} strokeWidth={2} />
      </button>
    </nav>
  );
}
