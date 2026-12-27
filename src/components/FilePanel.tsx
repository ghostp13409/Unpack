import { AppWindow, Check, Code, Copy, CornerLeftUp, ExternalLink, FolderOpen, Loader2, SquareTerminal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import * as api from "../lib/api";
import { languageOf } from "../lib/highlight";
import { openFileFor } from "../lib/openFile";
import { baseName, breadcrumbs, dirName } from "../lib/paths";
import { clampPanelWidth, readPanelWidth, savePanelWidth } from "../lib/panelWidth";
import { whenShort } from "../lib/record";
import { parseTable, TABLE_ROWS } from "../lib/table";
import type { FileView, FolderEntry, OpenIn } from "../lib/types";
import { fileManager, showInFolder } from "../lib/platform";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import { Button } from "./Button";
import { CodeBlock } from "./CodeBlock";
import { iconFor } from "./fileIcon";
import { Markdown } from "./Markdown";

function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** The panel's width: set on the page as `--file-panel`, so the grid in App follows. Dragged by its left edge. */
function usePanelWidth() {
  const dragging = useRef(false);
  const width = useRef<number | null>(readPanelWidth());

  const apply = () => {
    const root = document.documentElement.style;
    if (width.current === null) root.removeProperty("--file-panel");
    else root.setProperty("--file-panel", `${clampPanelWidth(width.current, window.innerWidth)}px`);
  };

  useEffect(() => {
    apply();
    window.addEventListener("resize", apply);
    return () => {
      window.removeEventListener("resize", apply);
      document.documentElement.style.removeProperty("--file-panel");
    };
  }, []);

  return {
    onPointerDown(e: ReactPointerEvent<HTMLDivElement>) {
      if (e.button !== 0) return;
      dragging.current = true;
      e.currentTarget.setPointerCapture(e.pointerId);
      document.body.classList.add("resizing-panel");
      e.preventDefault();
    },
    onPointerMove(e: ReactPointerEvent<HTMLDivElement>) {
      if (!dragging.current) return;
      // The panel sits against the right edge of the window.
      width.current = clampPanelWidth(window.innerWidth - e.clientX, window.innerWidth);
      apply();
    },
    onPointerUp(e: ReactPointerEvent<HTMLDivElement>) {
      if (!dragging.current) return;
      dragging.current = false;
      document.body.classList.remove("resizing-panel");
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      if (width.current !== null) savePanelWidth(width.current);
    },
    onDoubleClick() {
      // Back to the usual width.
      width.current = null;
      try {
        localStorage.removeItem("unpack.filePanelWidth");
      } catch {
        /* nothing saved */
      }
      apply();
    },
  };
}

function Table({ text, name }: { text: string; name: string }) {
  const t = useMemo(() => parseTable(text, name), [text, name]);
  if (t.columns === 0) return <div className="home-note">This file is empty.</div>;
  const cols = Array.from({ length: t.columns }, (_, i) => i);
  return (
    <>
      <div className="fp-table">
        <table>
          <thead>
            <tr>
              {cols.map((c) => (
                <th key={c}>{t.head[c] ?? ""}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {t.rows.map((r, i) => (
              <tr key={i}>
                {cols.map((c) => (
                  <td key={c}>{r[c] ?? ""}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {t.more && <div className="fp-note">Showing the first {TABLE_ROWS} rows only.</div>}
    </>
  );
}

function Folder({ view, onOpen }: { view: FileView; onOpen: (e: FolderEntry) => void }) {
  const crumbs = useMemo(() => breadcrumbs(view.path), [view.path]);
  const trail = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (trail.current) trail.current.scrollLeft = trail.current.scrollWidth;
  }, [view.path]);
  return (
    <>
      <div className="fp-crumbs">
        {view.parent && (
          <button className="icon-btn" onClick={() => void openFileFor(view.parent!, true)} aria-label="Up one folder" title="Up one folder">
            <CornerLeftUp size={14} />
          </button>
        )}
        <div className="fp-trail" ref={trail}>
          {crumbs.map((c, i) => (
            <span key={c.path} className="fp-crumb-wrap">
              {i > 0 && <span className="fp-sep">/</span>}
              {i === crumbs.length - 1 ? (
                <span className="fp-crumb current">{c.name}</span>
              ) : (
                <button className="fp-crumb" onClick={() => void openFileFor(c.path, true)}>
                  {c.name}
                </button>
              )}
            </span>
          ))}
        </div>
      </div>
      {view.entries.length === 0 ? (
        <div className="home-note">This folder is empty.</div>
      ) : (
        <ul className="fp-entries">
          {view.entries.map((e) => {
            const Icon = iconFor(e.path, e.is_dir);
            return (
              <li key={e.path}>
                <button className={`fp-entry ${e.is_dir ? "dir" : ""}`} onClick={() => onOpen(e)} title={e.path}>
                  <Icon size={15} strokeWidth={1.75} />
                  <span className="fp-entry-name">{e.name}</span>
                  <span className="fp-entry-size">{e.is_dir ? "" : size(e.size)}</span>
                  <span className="fp-entry-when">{e.modified ? whenShort(e.modified) : ""}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {view.truncated && <div className="fp-note">Showing the first {view.entries.length} items only.</div>}
    </>
  );
}

/** The right-hand panel that shows one file or folder. It narrows the main area; it never covers it. */
export function FilePanel() {
  const file = useRecord((s) => s.file);
  const close = useRecord((s) => s.closeFile);
  const setError = useStore((s) => s.setError);
  const [source, setSource] = useState(false);
  const [copied, setCopied] = useState(false);
  // The folder a file was opened from inside the panel, so there is a way back to it.
  const [from, setFrom] = useState<{ file: string; folder: string } | null>(null);
  const resize = usePanelWidth();

  useEffect(() => setSource(false), [file?.path]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || useStore.getState().captureOpen) return;
      close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close]);

  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(t);
  }, [copied]);

  if (!file) return null;
  const v = file.view;
  const name = v?.name ?? baseName(file.path);
  const path = v?.path ?? file.path;
  const isFolder = v?.kind === "folder";
  const canToggle = v && (v.kind === "markdown" || v.kind === "html") && v.text !== null;
  const run = (how: OpenIn) => () => api.openIn(path, how).catch((e) => setError(api.errorMessage(e)));
  const openDefault = run("default");
  const shown = v?.kind === "image" ? (v.data_url ?? v.url) : null;
  const back = from && from.file === file.path ? from.folder : null;

  const openEntry = (e: FolderEntry) => {
    if (!e.is_dir) setFrom({ file: e.path, folder: v?.path ?? file.path });
    void openFileFor(e.path, true);
  };

  return (
    <aside className="file-panel" aria-label={isFolder ? "Folder" : "File"}>
      <div className="fp-resize" role="separator" aria-orientation="vertical" aria-label="Drag to change the width" title="Drag to change the width (double-click to reset)" {...resize} />
      <div className="fp-head">
        <div className="fp-title">
          <div className="fp-name" title={path}>
            {name}
          </div>
          <div className="fp-path" title={path}>
            {path}
          </div>
        </div>
        {canToggle && (
          <div className="segmented" role="group" aria-label="Show">
            <button className={!source ? "active" : ""} onClick={() => setSource(false)} aria-pressed={!source}>
              Preview
            </button>
            <button className={source ? "active" : ""} onClick={() => setSource(true)} aria-pressed={source}>
              Source
            </button>
          </div>
        )}
        <button
          className="icon-btn"
          onClick={() => void navigator.clipboard?.writeText(path).then(() => setCopied(true))}
          aria-label="Copy path"
          title={copied ? "Copied" : "Copy path"}
        >
          {copied ? <Check size={15} /> : <Copy size={15} />}
        </button>
        {v && !isFolder && (
          <>
            <button className="icon-btn" onClick={run("editor")} aria-label="Open in editor" title="Open in editor">
              <Code size={15} />
            </button>
            <button className="icon-btn" onClick={run("explorer")} aria-label={showInFolder} title={showInFolder}>
              <FolderOpen size={15} />
            </button>
            <button className="icon-btn" onClick={openDefault} aria-label="Open with the default app" title="Open with the default app">
              <ExternalLink size={15} />
            </button>
          </>
        )}
        {v && isFolder && (
          <>
            <button className="icon-btn" onClick={run("explorer")} aria-label={`Open in ${fileManager}`} title={`Open in ${fileManager}`}>
              <FolderOpen size={15} />
            </button>
            <button className="icon-btn" onClick={run("terminal")} aria-label="Open in terminal" title="Open in terminal">
              <SquareTerminal size={15} />
            </button>
            <button className="icon-btn" onClick={run("herdr")} aria-label="Open in Herdr" title="Open in Herdr">
              <AppWindow size={15} />
            </button>
          </>
        )}
        <button className="icon-btn" onClick={close} aria-label="Close" title="Close (Esc)">
          <X size={16} />
        </button>
      </div>

      <div className={`fp-body ${(v?.kind === "html" && !source) || (v?.kind === "pdf" && v.url) ? "frame" : ""}`}>
        {back && (
          <button className="fp-back" onClick={() => void openFileFor(back, true)}>
            <CornerLeftUp size={13} /> Back to {baseName(back) || back}
          </button>
        )}
        {file.error && <div className="error">{file.error}</div>}
        {!v && !file.error && (
          <div className="notice">
            <Loader2 size={14} className="spin" /> Opening…
          </div>
        )}
        {v?.truncated && !isFolder && <div className="fp-note">Showing the first part only. The file is {size(v.size)}.</div>}
        {v && v.text !== null && v.kind === "markdown" && (source ? <CodeBlock code={v.text} language="markdown" bare /> : <Markdown text={v.text} baseDir={dirName(v.path)} />)}
        {v && v.text !== null && v.kind === "html" &&
          (source ? <CodeBlock code={v.text} language="html" bare /> : <iframe className="fp-frame" sandbox="" srcDoc={v.text} title={v.name} />)}
        {v && v.text !== null && v.kind === "code" && <CodeBlock code={v.text} language={languageOf(v.language) ?? v.language} bare />}
        {v && v.text !== null && v.kind === "text" && <pre className="fp-text">{v.text}</pre>}
        {v && v.text !== null && v.kind === "table" && <Table text={v.text} name={v.name} />}
        {v?.kind === "image" && shown && (
          <div className="fp-image">
            <img src={shown} alt={v.name} />
          </div>
        )}
        {v?.kind === "video" && v.url && (
          <div className="fp-media">
            <video controls preload="metadata" src={v.url} />
          </div>
        )}
        {v?.kind === "audio" && v.url && (
          <div className="fp-media audio">
            <audio controls preload="metadata" src={v.url} />
          </div>
        )}
        {v?.kind === "pdf" && v.url && <iframe className="fp-frame" src={v.url} title={v.name} />}
        {v?.kind === "folder" && <Folder view={v} onOpen={openEntry} />}
        {v && !isFolder && !hasPreview(v, shown) && (
          <div className="empty">
            <p>This file can't be shown here.</p>
            <Button variant="primary" onClick={openDefault}>
              <ExternalLink size={14} /> Open with the default app
            </Button>
          </div>
        )}
      </div>
    </aside>
  );
}

/** True when the panel has something to draw for this file. */
function hasPreview(v: FileView, image: string | null): boolean {
  switch (v.kind) {
    case "image":
      return image !== null;
    case "video":
    case "audio":
    case "pdf":
      return v.url !== null;
    case "folder":
      return true;
    case "other":
      return false;
    default:
      return v.text !== null;
  }
}
