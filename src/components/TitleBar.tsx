import { Bell, Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { inTauri } from "../lib/api";
import { isMac } from "../lib/platform";
import { needsYouCount } from "../lib/record";
import { useRecord } from "../store/useRecord";
import { StatsChip } from "./StatsChip";

async function win() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

/** The bell: how many things wait for the owner; opens the drawer. Flashes the taskbar when the count rises behind another window. */
function NeedsYouButton() {
  const count = useRecord((s) => (s.home ? needsYouCount(s.home) : null));
  const open = useRecord((s) => s.drawerOpen);
  const setDrawer = useRecord((s) => s.setDrawer);
  const last = useRef<number | null>(null);

  useEffect(() => {
    if (count === null) return;
    const before = last.current;
    last.current = count;
    if (before === null || count <= before || !inTauri || document.hasFocus()) return;
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow, UserAttentionType }) => getCurrentWindow().requestUserAttention(UserAttentionType.Informational))
      .catch(() => undefined);
  }, [count]);

  const n = count ?? 0;
  return (
    <button
      className={`tb-needs ${open ? "active" : ""} ${n > 0 ? "has" : ""}`}
      onClick={() => setDrawer(!open)}
      aria-expanded={open}
      aria-label={n > 0 ? `Needs you, ${n}` : "Needs you"}
      title="Needs you"
    >
      <Bell size={14} />
      <span>Needs you</span>
      {n > 0 && <span className="tb-needs-n">{n}</span>}
    </button>
  );
}

/** The app's own window chrome: brand on the left, a drag region, and window controls. */
/** Simple | Detailed: how much Home and the task page show. */
function DetailSwitch() {
  const detailed = useRecord((s) => s.detailed);
  const setDetailed = useRecord((s) => s.setDetailed);
  return (
    <div className="segmented tb-detail" role="group" aria-label="How much to show">
      <button className={!detailed ? "active" : ""} aria-pressed={!detailed} onClick={() => setDetailed(false)}>
        Simple
      </button>
      <button className={detailed ? "active" : ""} aria-pressed={detailed} onClick={() => setDetailed(true)}>
        Detailed
      </button>
    </div>
  );
}

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  // On a Mac the system draws the window buttons on the left; full screen hides them.
  const [fullscreen, setFullscreen] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
    let unlisten: (() => void) | undefined;
    void win().then(async (w) => {
      const read = async () => {
        if (isMac) setFullscreen(await w.isFullscreen());
        else setMaximized(await w.isMaximized());
      };
      await read();
      unlisten = await w.onResized(read);
    });
    return () => unlisten?.();
  }, []);

  const act = (fn: (w: Awaited<ReturnType<typeof win>>) => Promise<void>) => () => {
    if (!inTauri) return;
    void win().then(fn);
  };

  return (
    <header className={`titlebar ${isMac && !fullscreen ? "mac" : ""}`} data-tauri-drag-region>
      <span className="tb-brand" data-tauri-drag-region>
        <img src="/icon-32.png" alt="" width={16} height={16} draggable={false} />
        Unpack
      </span>
      <span className="tb-spacer" data-tauri-drag-region />
      <NeedsYouButton />
      <DetailSwitch />
      <StatsChip />
      {!isMac && (
        <div className="tb-controls">
          <button className="tb-btn" onClick={act((w) => w.minimize())} aria-label="Minimize" title="Minimize">
            <Minus size={14} />
          </button>
          <button className="tb-btn" onClick={act((w) => w.toggleMaximize())} aria-label={maximized ? "Restore" : "Maximize"} title={maximized ? "Restore" : "Maximize"}>
            {maximized ? <Copy size={12} /> : <Square size={12} />}
          </button>
          <button className="tb-btn tb-close" onClick={act((w) => w.close())} aria-label="Close" title="Close">
            <X size={15} />
          </button>
        </div>
      )}
    </header>
  );
}
