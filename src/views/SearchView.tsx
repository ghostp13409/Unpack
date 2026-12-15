import { Search as SearchIcon } from "lucide-react";
import { useEffect, useRef, type ReactNode } from "react";
import { FileChip } from "../components/FileChip";
import { PathText } from "../components/PathText";
import { countLabel, emptyLabel, FILTERS, hitMeta, hitTarget, markParts } from "../lib/search";
import type { SearchHit } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useSearch } from "../store/useSearch";

/** Text with the words of the search marked. */
function Marked({ text, query }: { text: string; query: string }): ReactNode {
  return markParts(text, query).map((p, i) => (p.mark ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>));
}

function Hit({ hit, query }: { hit: SearchHit; query: string }) {
  const openTask = useRecord((s) => s.openTask);
  const openFile = useRecord((s) => s.openFile);
  const target = hitTarget(hit);
  const taskRef = hit.task_id ?? hit.slug;
  const go = () => {
    if (!target) return;
    if (target.type === "file") void openFile(target.path);
    else openTask(target.ref);
  };

  return (
    <div
      className={`hit ${target ? "clickable" : ""}`}
      role={target ? "button" : undefined}
      tabIndex={target ? 0 : undefined}
      onClick={go}
      onKeyDown={(e) => {
        if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          go();
        }
      }}
    >
      <div className="hit-meta">{hitMeta(hit)}</div>
      {hit.kind === "file" && hit.path ? (
        <div className="hit-file">
          <FileChip path={hit.path} />
          {hit.text && <span className="hit-text"><Marked text={hit.text} query={query} /></span>}
        </div>
      ) : hit.kind === "source" ? (
        <>
          <div className="hit-quote">
            <Marked text={hit.text} query={query} />
          </div>
          {hit.sender && <div className="hit-sub">From {hit.sender}</div>}
          {hit.path && (
            <div className="hit-sub">
              <FileChip path={hit.path} />
            </div>
          )}
        </>
      ) : (
        <div className="hit-text">
          <Marked text={hit.text} query={query} />
        </div>
      )}
      {hit.kind === "decision" && hit.why && <div className="hit-sub">Why: <PathText text={hit.why} /></div>}
      {hit.kind === "decision" && hit.replaced && <div className="hit-sub">Replaces: {hit.replaced}</div>}
      {taskRef && hit.task_title && hit.kind !== "task" && (
        <div className="hit-sub">
          <button
            className="hit-task"
            onClick={(e) => {
              e.stopPropagation();
              openTask(taskRef);
            }}
          >
            {hit.task_title}
          </button>
        </div>
      )}
    </div>
  );
}

export function SearchView() {
  const query = useSearch((s) => s.query);
  const filter = useSearch((s) => s.filter);
  const hits = useSearch((s) => s.hits);
  const ready = useSearch((s) => s.ready);
  const shownQuery = useSearch((s) => s.shownQuery);
  const setQuery = useSearch((s) => s.setQuery);
  const setFilter = useSearch((s) => s.setFilter);
  const run = useSearch((s) => s.run);
  const input = useRef<HTMLInputElement>(null);
  const first = useRef(true);

  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);

  // Ask the back end about 200 ms after the last key (at once when the screen opens).
  useEffect(() => {
    const t = setTimeout(() => void run(), first.current ? 0 : 200);
    first.current = false;
    return () => clearTimeout(t);
  }, [query, filter, run]);

  const asked = shownQuery !== "";
  const label = asked ? countLabel(hits.length) : emptyLabel(filter);

  return (
    <div className="page stable">
      <div className="page-inner">
        <header className="page-header">
          <div>
            <h1>Search</h1>
            <div className="page-sub">Everything in the record: asks, decisions, findings, files, messages.</div>
          </div>
        </header>

        <div className="search-box">
          <SearchIcon size={17} strokeWidth={1.75} />
          <input
            id="record-search"
            ref={input}
            value={query}
            placeholder="Search the record"
            aria-label="Search the record"
            onChange={(e) => setQuery(e.target.value)}
            spellCheck={false}
            autoComplete="off"
          />
        </div>
        <div className="filter-chips" role="group" aria-label="Show">
          {FILTERS.map((f) => (
            <button key={f.id} className={`filter-chip ${filter === f.id ? "active" : ""}`} aria-pressed={filter === f.id} onClick={() => setFilter(f.id)}>
              {f.label}
            </button>
          ))}
        </div>

        {ready && (
          <>
            <div className="home-label search-count">
              {label}
              {!asked && hits.length > 0 && <span className="home-label-n"> · {countLabel(hits.length)}</span>}
            </div>
            {hits.length === 0 ? (
              <div className="search-empty">{asked ? <>Nothing found for “{shownQuery}”.</> : "Nothing in the record yet."}</div>
            ) : (
              <div className="card">
                {hits.map((h) => (
                  <Hit key={`${h.kind}-${h.ref_id}`} hit={h} query={shownQuery} />
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
