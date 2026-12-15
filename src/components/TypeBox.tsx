import { ArrowUp, Paperclip, RefreshCw } from "lucide-react";
import { useRef, useState } from "react";
import { useAttach } from "../hooks/useAttach";
import { useAutoGrow } from "../hooks/useAutoGrow";
import { withAttachments } from "../lib/attach";
import { CHECK_FOR_UPDATES, lastCheckedLabel } from "../lib/record";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { AttachChips } from "./AttachChips";

/** Home's type box: tell Unpack anything. It goes to the most recently used front desk. */
export function TypeBox() {
  const lastChecked = useRecord((s) => s.home?.last_checked ?? null);
  const sendToLatest = useDesks((s) => s.sendToLatest);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const attach = useAttach(true);
  const ref = useRef<HTMLTextAreaElement>(null);
  useAutoGrow(ref, text);
  const checked = lastCheckedLabel(lastChecked);
  const body = withAttachments(text, attach.files);

  const go = async (message: string): Promise<boolean> => {
    if (!message || busy) return false;
    setBusy(true);
    const ok = await sendToLatest(message);
    setBusy(false);
    return ok;
  };
  const submit = async () => {
    if (await go(body)) {
      setText("");
      attach.clear();
    }
  };

  return (
    <div className={`composer typebox ${attach.isOver ? "over" : ""}`} onClick={(e) => e.target === e.currentTarget && ref.current?.focus()}>
      <AttachChips files={attach.files} onRemove={attach.remove} />
      <textarea
        ref={ref}
        rows={1}
        value={text}
        placeholder="Tell Unpack anything, or drop a message, email or transcript…"
        aria-label="Tell Unpack anything"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void submit();
          }
        }}
      />
      <div className="composer-bar">
        <button className="btn btn-ghost btn-sm" onClick={() => void go(CHECK_FOR_UPDATES)} disabled={busy} title="Ask a front desk to look for anything new">
          <RefreshCw size={13} /> Check for updates
        </button>
        <button className="btn btn-ghost btn-sm" onClick={() => void attach.pick()} title="Attach a file">
          <Paperclip size={13} /> Attach
        </button>
        <span className="composer-hint">{checked ? `last checked ${checked}` : ""}</span>
        <button className="send-btn" onClick={() => void submit()} disabled={!body || busy} aria-label="Send" title="Send (Enter)">
          <ArrowUp size={16} strokeWidth={2.25} />
        </button>
      </div>
    </div>
  );
}
