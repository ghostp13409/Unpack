import { ExternalLink } from "lucide-react";
import * as api from "../lib/api";
import type { ReportInfo } from "../lib/types";
import { useStore } from "../store/useStore";
import { FileChip } from "./FileChip";
import { PathText } from "./PathText";

const OUTCOME = {
  done: { label: "Done", tone: "done" },
  partly: { label: "Partly done", tone: "partly" },
  blocked: { label: "Blocked", tone: "blocked" },
} as const;

function List({ title, items }: { title: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <div className="result-part">
      <h4>{title}</h4>
      <ul>
        {items.map((t, i) => (
          <li key={i}>
            <PathText text={t} />
          </li>
        ))}
      </ul>
    </div>
  );
}

/** A task's result: the paragraph, then only the parts the session gave. */
export function ResultCard({ body, report }: { body: string; report?: ReportInfo | null }) {
  const outcome = report?.outcome ? OUTCOME[report.outcome] : null;
  const links = report?.links ?? [];
  const files = report?.files ?? [];
  return (
    <div className="result">
      {outcome && <span className={`result-outcome ${outcome.tone}`}>{outcome.label}</span>}
      <div className="result-body">
        <PathText text={body} />
      </div>
      <List title="What was done" items={report?.did ?? []} />
      <List title="For you" items={report?.check ?? []} />
      {(files.length > 0 || links.length > 0) && (
        <div className="result-refs">
          {files.map((f) => (
            <span key={f.path} className={f.exists ? "" : "result-missing"}>
              <FileChip path={f.path} />
              {!f.exists && " not there"}
            </span>
          ))}
          {links.map((l) => (
            <button key={l.url} className="result-link" title={l.url} onClick={() => void api.openUrl(l.url).catch((e) => useStore.getState().setError(api.errorMessage(e)))}>
              <ExternalLink size={12} /> {l.title}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
