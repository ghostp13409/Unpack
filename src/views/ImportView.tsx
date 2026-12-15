import { ArrowLeft, Loader2, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button } from "../components/Button";
import * as api from "../lib/api";
import {
  allTerminals,
  buildItems,
  doneLine,
  keepNames,
  mergeTidy,
  needsTidy,
  statusTone,
  statusWord,
  stillThere,
  toggle,
  toNameRequest,
  type NameMode,
} from "../lib/importer";
import type { ImportCandidate, ImportItem } from "../lib/types";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";

/** Turns Herdr sessions that already run Claude Code into tasks. */
export function ImportView() {
  const setView = useStore((s) => s.setView);
  const [list, setList] = useState<ImportCandidate[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [ticked, setTicked] = useState<string[]>([]);
  const [mode, setMode] = useState<NameMode>("keep");
  const [tidy, setTidy] = useState<Record<string, ImportItem>>({});
  const [tidying, setTidying] = useState(false);
  const [tidyError, setTidyError] = useState<string | null>(null);
  const [closeTabs, setCloseTabs] = useState(false);
  const [working, setWorking] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [importError, setImportError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setList(null);
    setProblem(null);
    try {
      const found = await api.herdrImportList();
      setList(found);
      setTicked((old) => (old.length ? stillThere(old, found) : allTerminals(found)));
    } catch (e) {
      setProblem(api.errorMessage(e));
      setList([]);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const rows = list ?? [];
  const chosen = rows.filter((c) => ticked.includes(c.terminal));

  const runTidy = async () => {
    if (chosen.length === 0) return;
    setTidying(true);
    setTidyError(null);
    try {
      const names = await api.herdrImportNames(toNameRequest(rows, ticked));
      setTidy((old) => mergeTidy(rows, names, old));
    } catch (e) {
      setTidyError(api.errorMessage(e));
      setMode("keep");
    } finally {
      setTidying(false);
    }
  };

  const pickMode = (next: NameMode) => {
    setMode(next);
    if (next === "tidy" && needsTidy(rows, ticked, tidy)) void runTidy();
  };

  const edit = (c: ImportCandidate, patch: Partial<ImportItem>) =>
    setTidy((old) => ({ ...old, [c.terminal]: { ...keepNames(c), ...old[c.terminal], ...patch } }));

  const bringIn = async () => {
    setWorking(true);
    setImportError(null);
    setResult(null);
    try {
      const done = await api.herdrImport(buildItems(rows, ticked, mode, tidy), closeTabs);
      setResult(doneLine(done));
      setTidy({});
      setMode("keep");
      useRecord.getState().refresh();
      await load();
    } catch (e) {
      setImportError(api.errorMessage(e));
    } finally {
      setWorking(false);
    }
  };

  const allOn = rows.length > 0 && ticked.length === rows.length;
  const tidyShown = mode === "tidy" && !tidying;

  return (
    <div className="page">
      <div className="page-inner">
        <button className="back-link" onClick={() => setView("settings")}>
          <ArrowLeft size={14} /> Settings
        </button>
        <header className="page-header">
          <div>
            <h1>Bring in my Herdr sessions</h1>
            <div className="page-sub">Pick the Claude Code sessions you already have in Herdr. Each one becomes a task you can reopen here.</div>
          </div>
          <Button size="sm" onClick={() => void load()} disabled={list === null || working}>
            <RefreshCw size={12} /> Look again
          </Button>
        </header>

        {result && (
          <div className="notice ok-text imp-result" role="status">
            {result}
          </div>
        )}
        {importError && (
          <div className="error" role="alert">
            {importError}
          </div>
        )}

        {list === null ? (
          <div className="notice">
            <Loader2 size={14} className="spin" /> Looking in Herdr…
          </div>
        ) : problem ? (
          <div className="error" role="alert">
            {problem}
          </div>
        ) : rows.length === 0 ? (
          <p className="muted imp-empty">Nothing to bring in. No Herdr terminal runs Claude Code and is free to bring in. Open a session in Herdr, then look again.</p>
        ) : (
          <>
            <div className="imp-names" role="radiogroup" aria-label="Names">
              <label className="radio">
                <input type="radio" name="names" checked={mode === "keep"} onChange={() => pickMode("keep")} /> Keep my names
              </label>
              <label className="radio">
                <input type="radio" name="names" checked={mode === "tidy"} onChange={() => pickMode("tidy")} /> Tidy the names for me
              </label>
              {mode === "tidy" && !tidying && needsTidy(rows, ticked, tidy) && (
                <Button size="sm" onClick={() => void runTidy()}>
                  Tidy again
                </Button>
              )}
            </div>
            {tidying && (
              <div className="notice" role="status">
                <Loader2 size={14} className="spin" /> Thinking about better names…
              </div>
            )}
            {tidyError && (
              <div className="error" role="alert">
                {tidyError}
              </div>
            )}

            <div className={`imp-table ${tidyShown ? "tidy" : ""}`} role="table" aria-label="Herdr sessions">
              <div className="imp-row head" role="row">
                <span role="columnheader">
                  <input
                    type="checkbox"
                    className="check"
                    aria-label="Tick all"
                    checked={allOn}
                    onChange={() => setTicked(allOn ? [] : allTerminals(rows))}
                  />
                </span>
                <span role="columnheader">{tidyShown ? "Space" : "Herdr space"}</span>
                <span role="columnheader">{tidyShown ? "Title" : "Tab"}</span>
                <span role="columnheader">State</span>
              </div>
              {rows.map((c) => {
                const on = ticked.includes(c.terminal);
                const t = tidy[c.terminal];
                return (
                  <div className={`imp-row ${on ? "" : "off"}`} role="row" key={c.terminal}>
                    <span>
                      <input
                        type="checkbox"
                        className="check"
                        aria-label={`Bring in ${c.tab}`}
                        checked={on}
                        onChange={() => setTicked(toggle(ticked, c.terminal))}
                      />
                    </span>
                    {tidyShown && on ? (
                      <>
                        <input
                          className="input input-sm"
                          aria-label={`Space for ${c.tab}`}
                          value={t?.space ?? c.herdr_space}
                          onChange={(e) => edit(c, { space: e.target.value })}
                        />
                        <input
                          className="input input-sm"
                          aria-label={`Title for ${c.tab}`}
                          value={t?.title ?? c.tab}
                          onChange={(e) => edit(c, { title: e.target.value })}
                        />
                      </>
                    ) : (
                      <>
                        <span className="imp-cell" title={c.herdr_space}>
                          {c.herdr_space}
                        </span>
                        <span className="imp-cell" title={c.folder}>
                          {c.tab}
                        </span>
                      </>
                    )}
                    <span className="imp-state">
                      <span className={`state-dot ${statusTone(c.status)}`} aria-hidden="true" /> {statusWord(c.status)}
                    </span>
                  </div>
                );
              })}
            </div>

            <label className="imp-close">
              <input type="checkbox" className="check" checked={closeTabs} onChange={(e) => setCloseTabs(e.target.checked)} />
              <span>Close the old tabs that are idle</span>
            </label>
            {closeTabs && <div className="hint imp-hint">A tab that is still working is left open.</div>}

            <div className="imp-foot">
              <Button variant="primary" onClick={() => void bringIn()} disabled={chosen.length === 0 || working || tidying}>
                {working ? <Loader2 size={13} className="spin" /> : null} {chosen.length === 0 ? "Bring in" : `Bring in ${chosen.length}`}
              </Button>
              <Button variant="ghost" onClick={() => setView("settings")} disabled={working}>
                Done
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
