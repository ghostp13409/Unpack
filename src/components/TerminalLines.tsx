import { Check, ExternalLink, Loader2, Minus, RefreshCw, X } from "lucide-react";
import { useEffect } from "react";
import * as api from "../lib/api";
import { HERDR_URL, needsHerdr, pickedLine, terminalLines, type Mark } from "../lib/profile";
import { useProfile } from "../store/useProfile";
import { Button } from "./Button";

/** The tick, dash or cross in front of a tool line. */
export function MarkIcon({ mark }: { mark: Mark }) {
  if (mark === "ok") return <Check size={14} className="mark-ok" aria-label="Found" />;
  if (mark === "warn") return <Minus size={14} className="mark-warn" aria-label="Not running" />;
  return <X size={14} className="mark-no" aria-label="Not found" />;
}

/** What `terminal_check` found, in plain words, with Re-check and (when no Herdr is there) where to get it. */
export function TerminalLines({ showClaude }: { showClaude: boolean }) {
  const check = useProfile((s) => s.check);
  const checking = useProfile((s) => s.checking);
  const chosen = useProfile((s) => s.profile?.terminal ?? "");
  const recheck = useProfile((s) => s.recheck);
  useEffect(() => {
    if (!useProfile.getState().check) void useProfile.getState().recheck();
  }, []);
  if (!check) {
    return (
      <div className="notice">
        <Loader2 size={14} className="spin" /> Looking for Herdr…
      </div>
    );
  }
  const lines = terminalLines(check).filter((l) => showClaude || l.key !== "claude");
  return (
    <div className="tool-lines">
      <ul>
        {lines.map((l) => (
          <li key={l.key}>
            <MarkIcon mark={l.mark} />
            <span>
              {l.label}: {l.text}
            </span>
          </li>
        ))}
      </ul>
      <p className="small muted">{pickedLine(check, chosen)}</p>
      <div className="inline wrap">
        <Button size="sm" onClick={() => void recheck()} disabled={checking}>
          {checking ? <Loader2 size={12} className="spin" /> : <RefreshCw size={12} />} Re-check
        </Button>
        {needsHerdr(check) && (
          <button className="get-link" onClick={() => void api.openUrl(HERDR_URL)}>
            Get Herdr at herdr.dev <ExternalLink size={12} />
          </button>
        )}
      </div>
    </div>
  );
}
