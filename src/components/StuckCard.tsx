import { ExternalLink, Loader2, RefreshCw } from "lucide-react";
import { useState } from "react";
import * as api from "../lib/api";
import type { SessionReply } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { Button } from "./Button";

export interface StuckCardProps {
  taskId: string;
}

/** A session waiting in its terminal: loads its screen text on demand and replies with `sessionReply` itself. */
export function StuckCard({ taskId }: StuckCardProps) {
  const [screen, setScreen] = useState<string | null>(null);
  const [showing, setShowing] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [typing, setTyping] = useState("");
  const [sent, setSent] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      setScreen(await api.sessionScreen(taskId));
      setError(null);
    } catch (e) {
      setError(api.errorMessage(e));
    } finally {
      setLoading(false);
    }
  };

  const toggle = () => {
    const next = !showing;
    setShowing(next);
    if (next && screen === null) void load();
  };

  const reply = async (how: SessionReply, text?: string) => {
    setBusy(true);
    setSent(null);
    try {
      await api.sessionReply(taskId, how, text);
      setError(null);
      setSent(how === "yes" ? "Sent: yes, go ahead." : how === "no" ? "Sent: no." : how === "type" ? "Sent your reply." : "Shown in Herdr.");
      if (how === "type") setTyping("");
      if (showing && how !== "focus") void load();
      useRecord.getState().refresh();
    } catch (e) {
      setError(api.errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const seen = showing && screen !== null;

  return (
    <div className="stuck">
      <div className="stuck-head">The session is waiting for you in its terminal.</div>
      <div className="stuck-show">
        <button className="stuck-toggle" onClick={toggle} aria-expanded={showing}>
          {showing ? "Hide what it says" : "Show what it says"}
        </button>
        {showing && (
          <button className="icon-btn" onClick={() => void load()} disabled={loading} aria-label="Refresh" title="Refresh">
            {loading ? <Loader2 size={14} className="spin" /> : <RefreshCw size={14} />}
          </button>
        )}
      </div>
      {showing && screen !== null && <pre className="stuck-screen">{screen.trim() ? screen : "(the screen is empty)"}</pre>}
      <div className="stuck-actions">
        {/* Yes and No press a key in the terminal, so the owner reads what it asks first. */}
        <Button size="sm" variant="primary" disabled={busy || !seen} title={seen ? undefined : "Look at what it says first"} onClick={() => void reply("yes")}>
          Yes, go ahead
        </Button>
        <Button size="sm" disabled={busy || !seen} title={seen ? undefined : "Look at what it says first"} onClick={() => void reply("no")}>
          No
        </Button>
        <Button size="sm" variant="ghost" disabled={busy} onClick={() => void reply("focus")}>
          <ExternalLink size={12} /> Open in Herdr
        </Button>
      </div>
      <form
        className="stuck-type"
        onSubmit={(e) => {
          e.preventDefault();
          if (typing.trim()) void reply("type", typing.trim());
        }}
      >
        <input className="input input-sm" value={typing} disabled={busy} placeholder="Type a reply" aria-label="Type a reply" onChange={(e) => setTyping(e.target.value)} />
        <Button size="sm" type="submit" disabled={busy || !typing.trim()}>
          Send
        </Button>
      </form>
      {sent && !error && <div className="stuck-note">{sent}</div>}
      {error && (
        <div className="error stuck-error" role="alert">
          {error}
        </div>
      )}
    </div>
  );
}
