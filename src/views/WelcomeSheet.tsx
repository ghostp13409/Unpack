import { Loader2, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { FolderField } from "../components/FolderField";
import { Sheet } from "../components/Sheet";
import { MarkIcon, TerminalLines } from "../components/TerminalLines";
import * as api from "../lib/api";
import { composeNotes } from "../lib/profile";
import { useProfile } from "../store/useProfile";
import { useStore } from "../store/useStore";

const STEPS = 4;

export function WelcomeSheet() {
  const profile = useProfile((s) => s.profile);
  const save = useProfile((s) => s.save);
  const settings = useStore((s) => s.settings);
  const probeProvider = useStore((s) => s.probeProvider);
  const loadSettings = useStore((s) => s.loadSettings);
  const setView = useStore((s) => s.setView);
  const setError = useStore((s) => s.setError);

  const [step, setStep] = useState(0);
  const [typedName, setName] = useState<string | null>(null);
  const [sources, setSources] = useState("");
  const [runWith, setRunWith] = useState("");
  const [rules, setRules] = useState("");
  const [folder, setFolder] = useState("");
  const [busy, setBusy] = useState(false);
  const [probing, setProbing] = useState(false);
  const [seeded, setSeeded] = useState(false);

  const open = !!profile && !profile.onboarded;

  // Start from what is already known each time the welcome opens.
  useEffect(() => {
    if (!open) {
      setSeeded(false);
      return;
    }
    if (seeded) return;
    setSeeded(true);
    setStep(0);
    setName(null);
    setSources("");
    setRunWith("");
    setRules("");
    setFolder("");
  }, [open, seeded]);

  if (!open || !profile) return null;
  const name = typedName ?? settings?.settings.user_name ?? "";
  const status = settings?.provider_status;

  const finish = async (answers: boolean, openImport: boolean) => {
    setBusy(true);
    try {
      let next = { ...profile, onboarded: true };
      if (answers) {
        if (name.trim() && settings && name.trim() !== settings.settings.user_name) {
          await api.saveSettings({ ...settings.settings, user_name: name.trim() });
          await loadSettings();
        }
        next = {
          ...next,
          update_sources: sources.trim() || profile.update_sources,
          owner_notes: composeNotes(profile.owner_notes, runWith, rules),
          default_folder: folder.trim() || profile.default_folder,
        };
      }
      if (await save(next)) {
        if (openImport) setView("import");
      }
    } catch (e) {
      setError(api.errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const skipAll = () => void finish(false, false);

  const clearStep = (s: number) => {
    if (s === 0) setName(null);
    if (s === 2) {
      setSources("");
      setRunWith("");
      setRules("");
      setFolder("");
    }
  };
  const skip = () => {
    clearStep(step);
    setStep(step + 1);
  };
  const next = () => setStep(step + 1);

  const recheckClaude = async () => {
    setProbing(true);
    await probeProvider();
    setProbing(false);
  };

  const last = step === STEPS - 1;
  const footer = (
    <>
      {step === 0 ? (
        <Button variant="ghost" onClick={skipAll} disabled={busy}>
          Skip all
        </Button>
      ) : null}
      <span className="hint wl-dots" aria-label={`Step ${step + 1} of ${STEPS}`}>
        {Array.from({ length: STEPS }, (_, i) => (
          <i key={i} className={i === step ? "on" : ""} />
        ))}
      </span>
      {last ? (
        <Button variant="ghost" onClick={() => void finish(true, false)} disabled={busy}>
          Not now
        </Button>
      ) : (
        <>
          <Button variant="ghost" onClick={skip} disabled={busy}>
            Skip
          </Button>
          <Button variant="primary" onClick={next} disabled={busy}>
            Next
          </Button>
        </>
      )}
      {last && (
        <Button variant="primary" onClick={() => void finish(true, true)} disabled={busy}>
          Bring in my Herdr sessions
        </Button>
      )}
    </>
  );

  return (
    <Sheet open title="Welcome to Unpack" onClose={skipAll} footer={footer} className="sheet-narrow">
      <div className="wl-step" key={step}>
        {step === 0 && (
          <>
            <h3>What should I call you?</h3>
            <input
              className="input"
              value={name}
              placeholder="Your name"
              aria-label="Your name"
              autoFocus
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && next()}
            />
            <div className="wl-state">
              {status ? (
                <>
                  <MarkIcon mark={status.ready ? "ok" : "no"} />
                  <span>{status.ready ? status.account || "Claude is ready." : status.detail || "Claude is not ready yet."}</span>
                  {!status.ready && (
                    <Button size="sm" onClick={() => void recheckClaude()} disabled={probing}>
                      {probing ? <Loader2 size={12} className="spin" /> : <RefreshCw size={12} />} Re-check
                    </Button>
                  )}
                </>
              ) : (
                <span className="muted">Checking Claude…</span>
              )}
            </div>
            {status && !status.ready && <p className="small muted">You can sort this out later in Settings.</p>}
          </>
        )}
        {step === 1 && (
          <>
            <h3>Where do your sessions run?</h3>
            <p className="small muted">Unpack opens each task's session in Herdr.</p>
            <TerminalLines showClaude={false} />
          </>
        )}
        {step === 2 && (
          <>
            <h3>How do you work?</h3>
            <p className="small muted">A line or two is plenty. Front desks and sessions read this.</p>
            <label className="wl-q">
              <span>Where do asks reach you?</span>
              <textarea className="textarea" rows={2} value={sources} placeholder="Email, Teams, a ticket board…" onChange={(e) => setSources(e.target.value)} />
            </label>
            <label className="wl-q">
              <span>What do you run your work with, and where is it?</span>
              <textarea
                className="textarea"
                rows={2}
                value={runWith}
                placeholder="VS Code, projects in C:/projects"
                onChange={(e) => setRunWith(e.target.value)}
              />
            </label>
            <label className="wl-q">
              <span>Anything a front desk should always or never do?</span>
              <textarea
                className="textarea"
                rows={2}
                value={rules}
                placeholder="Never push without asking"
                onChange={(e) => setRules(e.target.value)}
              />
            </label>
            <div className="wl-q">
              <span>Where are your projects? (optional)</span>
              <FolderField value={folder} onCommit={setFolder} placeholder="C:/projects" label="Where are your projects?" />
            </div>
          </>
        )}
        {step === 3 && (
          <>
            <h3>Bring in your Herdr sessions?</h3>
            <p className="small muted">
              If you already have Claude Code sessions open in Herdr, Unpack can turn them into tasks. You choose which ones, and nothing is closed unless you say so.
            </p>
          </>
        )}
      </div>
    </Sheet>
  );
}
