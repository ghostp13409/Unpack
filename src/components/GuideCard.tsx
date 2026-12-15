import { Check, ChevronRight, Copy, ExternalLink } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../lib/api";
import type { GuideStep } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import { Checkbox } from "./Checkbox";

export interface GuideCardProps {
  entryId: string;
  title: string;
  steps: GuideStep[];
}

function CommandBox({ cmd }: { cmd: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(t);
  }, [copied]);
  return (
    <div className="guide-cmd">
      <pre>{cmd}</pre>
      <button className="guide-copy" onClick={() => void navigator.clipboard?.writeText(cmd).then(() => setCopied(true))} aria-label="Copy command">
        {copied ? <Check size={13} /> : <Copy size={13} />}
        {copied ? "Copied" : "Copy"}
      </button>
    </div>
  );
}

function shortLink(url: string): string {
  return url.replace(/^https?:\/\//i, "").replace(/\/$/, "");
}

/**
 * Steps for the owner to do by hand: a numbered checklist. A tick calls `guideTick` (shown at once, taken back when it fails).
 * With every step ticked it folds to one line, "Done: <title>", which opens again.
 */
export function GuideCard({ entryId, title, steps: given }: GuideCardProps) {
  const [steps, setSteps] = useState(given);
  const [expanded, setExpanded] = useState(false);
  const key = JSON.stringify(given);
  // New steps from the back end replace what is shown.
  useEffect(() => setSteps(given), [key]);

  const allDone = steps.length > 0 && steps.every((s) => s.done);
  useEffect(() => {
    if (!allDone) setExpanded(false);
  }, [allDone]);

  const tick = async (index: number, done: boolean) => {
    setSteps((cur) => cur.map((s, i) => (i === index ? { ...s, done } : s)));
    try {
      await api.guideTick(entryId, index, done);
      useRecord.getState().refresh();
    } catch (e) {
      setSteps((cur) => cur.map((s, i) => (i === index ? { ...s, done: !done } : s)));
      useStore.getState().setError(api.errorMessage(e));
    }
  };

  if (allDone && !expanded) {
    return (
      <button className="guide-folded" onClick={() => setExpanded(true)} aria-expanded={false} title="Show the steps again">
        <Check size={14} />
        <span className="guide-folded-text">Done: {title}</span>
        <ChevronRight size={13} className="chev" />
      </button>
    );
  }

  return (
    <div className="guide">
      <div className="guide-head">
        <span className="guide-kind">Steps for you</span>
        <span className="guide-title">{title}</span>
        {allDone && (
          <button className="guide-fold" onClick={() => setExpanded(false)}>
            Fold
          </button>
        )}
      </div>
      <ol className="guide-steps">
        {steps.map((s, i) => (
          <li key={i} className={`guide-step ${s.done ? "done" : ""}`}>
            <Checkbox checked={s.done} onChange={() => void tick(i, !s.done)} label={s.done ? `Step ${i + 1} not done` : `Step ${i + 1} done`} />
            <div className="guide-step-body">
              <div className="guide-step-text">
                <span className="guide-n">{i + 1}.</span> {s.text}
              </div>
              {s.cmd && <CommandBox cmd={s.cmd} />}
              {s.link && (
                <button className="guide-link" onClick={() => void api.openUrl(s.link!).catch((e) => useStore.getState().setError(api.errorMessage(e)))} title={s.link}>
                  <ExternalLink size={12} /> {shortLink(s.link)}
                </button>
              )}
            </div>
          </li>
        ))}
      </ol>
    </div>
  );
}
