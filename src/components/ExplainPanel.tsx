import { Loader2 } from "lucide-react";
import { useId, useRef, useState } from "react";
import * as api from "../lib/api";
import type { Explanation } from "../lib/types";

function Part({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="explain-part">
      <h4>{title}</h4>
      {children}
    </div>
  );
}

function Body({ x }: { x: Explanation }) {
  return (
    <>
      <Part title="What this is about">
        <p>{x.about}</p>
      </Part>
      <Part title="The question">
        <p>{x.question}</p>
      </Part>
      <Part title="Why it matters now">
        <p>{x.why_now}</p>
      </Part>
      {x.options.length > 0 && (
        <Part title="The options">
          <ul className="explain-options">
            {x.options.map((o) => (
              <li key={o.name}>
                <b>{o.name}</b>
                <p>{o.happens}</p>
                {o.good && (
                  <p>
                    <span className="explain-good">Good:</span> {o.good}
                  </p>
                )}
                {o.bad && (
                  <p>
                    <span className="explain-bad">Not so good:</span> {o.bad}
                  </p>
                )}
              </li>
            ))}
          </ul>
        </Part>
      )}
      <Part title="What I would do">
        <p>{x.suggestion}</p>
      </Part>
      {x.words.length > 0 && (
        <Part title="Words used">
          <dl className="explain-words">
            {x.words.map((w) => (
              <div key={w.word}>
                <dt>{w.word}</dt>
                <dd>{w.meaning}</dd>
              </div>
            ))}
          </dl>
        </Part>
      )}
    </>
  );
}

/** "Explain this": opens under a question or draft. The answer buttons stay usable while it reads. */
export function ExplainPanel({ entryId }: { entryId: string }) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [got, setGot] = useState<Explanation | null>(null);
  const [error, setError] = useState<string | null>(null);
  const running = useRef(false);
  const id = useId();

  const ask = async (again: boolean) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      setGot(await api.questionExplain(entryId, again));
    } catch (e) {
      setError(api.errorMessage(e));
    } finally {
      running.current = false;
      setBusy(false);
    }
  };

  const toggle = () => {
    setOpen(!open);
    // A stored explanation comes back at once.
    if (!open && !got) void ask(false);
  };

  return (
    <div className="explain">
      <button className="explain-toggle" onClick={toggle} aria-expanded={open} aria-controls={open ? id : undefined}>
        {open ? "Hide explanation" : "Explain this"}
      </button>
      {open && (
        <div className="explain-panel" id={id} role="region" aria-label="Explanation">
          {got && <Body x={got} />}
          {busy && (
            <p className="explain-wait" role="status">
              <Loader2 size={13} className="spin" /> Reading the task…
            </p>
          )}
          {error && (
            <p className="explain-error" role="alert">
              {error}
            </p>
          )}
          {!busy && (got || error) && (
            <button className="explain-toggle" onClick={() => void ask(got !== null)}>
              {got ? "Explain again" : "Try again"}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
