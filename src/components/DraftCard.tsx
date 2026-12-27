import { Check, Copy, FolderOpen, Mail, MessageSquare, Send, Ticket, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { isMac, showInFolder } from "../lib/platform";
import type { DraftAction, DraftFile, DraftInfo } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import { Button } from "./Button";
import { ExplainPanel } from "./ExplainPanel";
import { iconFor } from "./fileIcon";
import { Markdown } from "./Markdown";

const VIA: Record<string, { label: string; icon: LucideIcon }> = {
  teams: { label: "Teams message", icon: MessageSquare },
  email: { label: "Email", icon: Mail },
  c2c: { label: "c2c message", icon: Send },
  jira: { label: "Jira text", icon: Ticket },
};

function viaOf(via: string): { label: string; icon: LucideIcon } {
  return VIA[via.toLowerCase()] ?? { label: `${via.charAt(0).toUpperCase()}${via.slice(1)} message`, icon: Send };
}

function CopyButton({ text, label, showText }: { text: string; label: string; showText?: boolean }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(t);
  }, [copied]);
  const Icon = copied ? Check : Copy;
  return (
    <button
      className={showText ? "btn btn-sm btn-ghost" : "icon-btn"}
      onClick={() => void navigator.clipboard?.writeText(text).then(() => setCopied(true))}
      aria-label={showText ? undefined : label}
      title={label}
    >
      <Icon size={13} />
      {showText && (copied ? "Copied" : label)}
    </button>
  );
}

function FileRow({ file }: { file: DraftFile }) {
  const Icon = iconFor(file.path);
  const open = (how: "default" | "explorer") => void api.openIn(file.path, how).catch((e) => useStore.getState().setError(api.errorMessage(e)));
  return (
    <li className={`draft-file ${file.exists ? "" : "missing"}`}>
      <Icon size={15} strokeWidth={1.75} />
      <span className="draft-file-name" title={file.path}>
        {file.name}
      </span>
      {!file.exists && <span className="draft-missing">Not there</span>}
      <span className="draft-file-actions">
        <Button size="sm" onClick={() => open("default")} disabled={!file.exists} aria-label={`Open ${file.name}`}>
          Open
        </Button>
        <Button size="sm" onClick={() => open("explorer")} disabled={!file.exists} aria-label={`Show ${file.name} in ${isMac ? "Finder" : "folder"}`}>
          <FolderOpen size={12} /> {showInFolder}
        </Button>
        <CopyButton text={file.path} label="Copy path" showText />
      </span>
    </li>
  );
}

function Files({ files }: { files: DraftFile[] }) {
  if (files.length === 0) return null;
  return (
    <ul className="draft-files" aria-label="Files">
      {files.map((f) => (
        <FileRow key={f.path} file={f} />
      ))}
    </ul>
  );
}

export interface DraftCardProps {
  entryId: string;
  draft: DraftInfo;
  /** The message in markdown, exactly as it will be sent. */
  body: string;
  /** It no longer waits for the owner: shown to read, with no buttons. */
  closed?: boolean;
}

/** A message a session wrote for the owner: who gets it, where, the exact words and the files. */
export function DraftCard({ entryId, draft, body, closed }: DraftCardProps) {
  const [mode, setMode] = useState<"view" | "edit" | "change">("view");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<string | null>(null);
  const attach = draft.stage === "attach" && !closed;
  const over = closed || draft.stage === "done" || done !== null;
  const via = viaOf(draft.via);
  const Icon = via.icon;

  // A new stage or a new message from the back end starts the card over.
  useEffect(() => {
    setMode("view");
    setText("");
    setDone(null);
  }, [entryId, draft.stage, body]);

  const decide = async (action: DraftAction, value: string | undefined, line: string | null) => {
    if (busy) return;
    setBusy(true);
    try {
      await api.draftDecide(entryId, action, value);
      setMode("view");
      setDone(line);
      useRecord.getState().refresh();
    } catch (e) {
      useStore.getState().setError(api.errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const send = () => {
    const edited = mode === "edit" && text.trim() !== body.trim() ? text.trim() : undefined;
    // With files to attach by hand the card stays, in its next stage.
    void decide("send", edited, draft.files_by === "owner" && draft.files.length > 0 ? null : "The session will send it.");
  };
  const askChange = () => {
    if (text.trim()) void decide("change", text.trim(), "Asked for a change.");
  };

  return (
    <section className="draft" aria-label={`${via.label} to ${draft.to.join(", ")}`}>
      <div className="draft-head">
        <Icon size={15} />
        <span className="draft-via">{via.label}</span>
        {draft.about && <span className="draft-about">{draft.about}</span>}
      </div>
      <dl className="draft-meta">
        <dt>To</dt>
        <dd>
          {draft.to.map((name) => (
            <span className="draft-to" key={name}>
              {name}
            </span>
          ))}
        </dd>
        {draft.where && (
          <>
            <dt>In</dt>
            <dd>{draft.where}</dd>
          </>
        )}
        {draft.subject && (
          <>
            <dt>Subject</dt>
            <dd className="draft-subject">{draft.subject}</dd>
          </>
        )}
      </dl>

      {attach ? (
        <p className="draft-note strong">Sent. Now attach:</p>
      ) : mode === "edit" ? (
        <textarea className="textarea draft-edit" value={text} autoFocus aria-label="Message to send" disabled={busy} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), setMode("view"))} />
      ) : (
        <div className="draft-msg">
          <span className="draft-copy">
            <CopyButton text={body} label="Copy message" />
          </span>
          <Markdown text={body} plainPaths />
        </div>
      )}

      <Files files={draft.files} />
      {!attach && !over && draft.files.length > 0 && <p className="draft-note">{draft.files_by === "owner" ? "Attach these yourself after it is sent." : "The session attaches these."}</p>}

      {!over && !attach && <ExplainPanel key={entryId} entryId={entryId} />}

      {done !== null ? (
        <p className="draft-note" role="status">
          {done}
        </p>
      ) : closed || draft.stage === "done" ? (
        <p className="draft-note">No longer waiting for you.</p>
      ) : attach ? (
        <div className="draft-actions">
          <Button size="sm" variant="primary" disabled={busy} onClick={() => void decide("attached", undefined, "Done.")}>
            Done
          </Button>
        </div>
      ) : mode === "edit" ? (
        <div className="draft-actions">
          <Button size="sm" variant="primary" disabled={busy || !text.trim()} onClick={send}>
            Send it
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => setMode("view")}>
            Cancel
          </Button>
        </div>
      ) : mode === "change" ? (
        <div className="draft-actions">
          <input
            className="input input-sm draft-change"
            value={text}
            autoFocus
            disabled={busy}
            placeholder="What should change?"
            aria-label="What should change?"
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.nativeEvent.isComposing) askChange();
              if (e.key === "Escape") {
                e.stopPropagation();
                setMode("view");
              }
            }}
          />
          <Button size="sm" variant="primary" disabled={busy || !text.trim()} onClick={askChange}>
            Ask
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => setMode("view")}>
            Cancel
          </Button>
        </div>
      ) : (
        <div className="draft-actions">
          <Button size="sm" variant="primary" disabled={busy} onClick={send}>
            Send it
          </Button>
          <Button size="sm" disabled={busy} onClick={() => void decide("self", undefined, "You sent it yourself.")}>
            I'll send it myself
          </Button>
          <Button
            size="sm"
            disabled={busy}
            onClick={() => {
              setText(body);
              setMode("edit");
            }}
          >
            Edit
          </Button>
          <Button
            size="sm"
            disabled={busy}
            onClick={() => {
              setText("");
              setMode("change");
            }}
          >
            Ask for a change
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => void decide("skip", undefined, "It will not be sent.")}>
            Don't send
          </Button>
        </div>
      )}
    </section>
  );
}
