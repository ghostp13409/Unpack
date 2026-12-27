import { ArrowUp } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { useAutoGrow } from "../hooks/useAutoGrow";
import { cleanOptions } from "../lib/record";
import { ExplainPanel } from "./ExplainPanel";
import { PathText } from "./PathText";

export interface QuestionCardProps {
  question: string;
  context: string | null;
  options: string[];
  recommend: string | null;
  onAnswer: (text: string) => Promise<void> | void;
  /** The question's entry, so it can be explained. */
  entryId?: string;
}

/** The context under the question: muted, cut to three lines, "more" opens the rest. */
function Context({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const [cut, setCut] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && !open) setCut(el.scrollHeight > el.clientHeight + 1);
  }, [text, open]);
  return (
    <div className="qcard-context">
      <div ref={ref} className={`qcard-context-text ${open ? "" : "clamp"}`}>
        <PathText text={text} />
      </div>
      {(cut || open) && (
        <button className="qcard-more" onClick={() => setOpen((v) => !v)} aria-expanded={open}>
          {open ? "Less" : "more"}
        </button>
      )}
    </div>
  );
}

/**
 * A question for the owner: the question in bold, the background in muted text, the answer buttons
 * (the one the session would pick is marked "Suggested"), and always a "Something else" box.
 * A thrown error from `onAnswer` keeps what was typed.
 */
export function QuestionCard({ question, context, options, recommend, onAnswer, entryId }: QuestionCardProps) {
  const buttons = cleanOptions(options);
  const suggested = recommend && buttons.includes(recommend.trim()) ? recommend.trim() : null;
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  useAutoGrow(ref, text, 140);

  const send = async (value: string, clear: boolean) => {
    const body = value.trim();
    if (!body || busy) return;
    setBusy(true);
    try {
      await onAnswer(body);
      if (clear) setText("");
    } catch {
      /* the caller shows the error; what was typed stays */
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="qcard">
      <div className="qcard-q">
        <PathText text={question} />
      </div>
      {context && context.trim() && <Context text={context} />}
      {entryId && <ExplainPanel key={entryId} entryId={entryId} />}
      {buttons.length > 0 && (
        <div className="answer-options" role="group" aria-label="Answers">
          {buttons.map((o) => (
            <button key={o} className={`btn ${o === suggested ? "btn-primary" : ""}`} disabled={busy} onClick={() => void send(o, false)}>
              {o}
              {o === suggested && <span className="qcard-suggested">Suggested</span>}
            </button>
          ))}
        </div>
      )}
      <div className="answerbox">
        <textarea
          ref={ref}
          rows={1}
          value={text}
          disabled={busy}
          placeholder="Something else"
          aria-label="Something else"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send(text, true);
            }
          }}
        />
        <button className="send-btn" onClick={() => void send(text, true)} disabled={!text.trim() || busy} aria-label="Send" title="Send (Enter)">
          <ArrowUp size={15} strokeWidth={2.25} />
        </button>
      </div>
    </div>
  );
}
