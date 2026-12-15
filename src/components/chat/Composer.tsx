import { ArrowUp, Paperclip, RefreshCw, Square } from "lucide-react";
import { useEffect, useRef } from "react";
import { useAttach } from "../../hooks/useAttach";
import { useAutoGrow } from "../../hooks/useAutoGrow";
import { withAttachments } from "../../lib/attach";
import { useDesks } from "../../store/useDesks";
import { AttachChips } from "../AttachChips";

/** The type box under a conversation. Enter sends; Shift+Enter makes a new line. */
export function Composer({ deskId, working }: { deskId: string; working: boolean }) {
  const text = useDesks((s) => s.drafts[deskId] ?? "");
  const setDraft = useDesks((s) => s.setDraft);
  const send = useDesks((s) => s.send);
  const stop = useDesks((s) => s.stop);
  const checkForUpdates = useDesks((s) => s.checkForUpdates);
  const ref = useRef<HTMLTextAreaElement>(null);
  const attach = useAttach(true);
  useAutoGrow(ref, text);
  const body = withAttachments(text, attach.files);

  // Opening a front desk puts the cursor in its type box, after any text already there.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [deskId]);

  const submit = async () => {
    if (!body || working) return;
    const ok = await send(body);
    if (ok) attach.clear();
    ref.current?.focus();
  };

  return (
    <div className={`composer ${attach.isOver ? "over" : ""}`} onClick={(e) => e.target === e.currentTarget && ref.current?.focus()}>
      <AttachChips files={attach.files} onRemove={attach.remove} />
      <textarea
        ref={ref}
        rows={1}
        value={text}
        placeholder="Ask anything, or paste a message"
        aria-label="Message"
        onChange={(e) => setDraft(deskId, e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void submit();
          }
        }}
      />
      <div className="composer-bar">
        <button className="btn btn-ghost btn-sm" onClick={() => void checkForUpdates()} disabled={working} title="Ask this front desk to look for anything new">
          <RefreshCw size={13} /> Check for updates
        </button>
        <button className="btn btn-ghost btn-sm" onClick={() => void attach.pick()} title="Attach a file">
          <Paperclip size={13} /> Attach
        </button>
        <span className="composer-hint">Shift+Enter for a new line</span>
        {working && (
          <button className="btn btn-sm stop-btn" onClick={() => void stop()} title="Stop the answer">
            <Square size={11} fill="currentColor" /> Stop
          </button>
        )}
        <button className="send-btn" onClick={() => void submit()} disabled={!body || working} aria-label="Send" title="Send (Enter)">
          <ArrowUp size={16} strokeWidth={2.25} />
        </button>
      </div>
    </div>
  );
}
