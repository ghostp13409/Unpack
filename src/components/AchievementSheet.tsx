import { Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { cleanLinks, emptyMetricRow, metricRows, metricsFromRows, type MetricRow } from "../lib/achievements";
import { todayISO } from "../lib/dates";
import type { AchievementInput, EvidenceLink, Goal } from "../lib/types";
import { Button } from "./Button";
import { Sheet } from "./Sheet";

export const newInput = (): AchievementInput => ({
  id: null,
  goal_id: null,
  title: "",
  summary: "",
  background: "",
  did: "",
  value: "",
  helped: "",
  metrics: [],
  links: [],
  started_on: null,
  happened_on: todayISO(),
});

interface Props {
  initial: AchievementInput;
  goals: Goal[];
  /** The goal's title when it is not among `goals` any more. */
  goalTitle?: string | null;
  submitLabel: string;
  onSave: (input: AchievementInput) => Promise<boolean>;
  onClose: () => void;
}

/** Every field of an achievement. Numbers and links are rows that can be added and removed. */
export function AchievementSheet({ initial, goals, goalTitle, submitLabel, onSave, onClose }: Props) {
  const [f, setF] = useState(initial);
  const [rows, setRows] = useState<MetricRow[]>(() => metricRows(initial.metrics));
  const [links, setLinks] = useState<EvidenceLink[]>(initial.links);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const set = <K extends keyof AchievementInput>(k: K, v: AchievementInput[K]) => setF({ ...f, [k]: v });
  const text = (k: "title" | "summary" | "background" | "did" | "value" | "helped") => (e: { target: { value: string } }) => set(k, e.target.value);
  const editRow = (i: number, patch: Partial<MetricRow>) => setRows(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  const editLink = (i: number, patch: Partial<EvidenceLink>) => setLinks(links.map((l, j) => (j === i ? { ...l, ...patch } : l)));
  const goalGone = f.goal_id !== null && !goals.some((g) => g.id === f.goal_id);

  const submit = async () => {
    if (busy) return;
    if (!f.title.trim()) return setProblem("Give it a title.");
    if (!f.happened_on) return setProblem("Say when it finished.");
    if (f.started_on && f.started_on > f.happened_on) return setProblem("It cannot start after it finished.");
    const m = metricsFromRows(rows);
    if (m.error) return setProblem(m.error);
    setProblem(null);
    setBusy(true);
    const saved = await onSave({ ...f, metrics: m.metrics, links: cleanLinks(links), started_on: f.started_on || null });
    setBusy(false);
    if (saved) onClose();
  };

  return (
    <Sheet
      open
      title={initial.id ? "Edit achievement" : "New achievement"}
      onClose={onClose}
      footer={
        <>
          <span className="hint" role={problem ? "alert" : undefined}>
            {problem ?? "Write it for someone who was not there."}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void submit()}>
            {submitLabel}
          </Button>
        </>
      }
    >
      <form
        className="ach-form"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label>
          <span className="ach-k">Title</span>
          <input className="input" value={f.title} onChange={text("title")} autoFocus placeholder="One line: what was achieved" />
        </label>
        <label>
          <span className="ach-k">Summary</span>
          <textarea className="input" rows={3} value={f.summary} onChange={text("summary")} placeholder="Two or three sentences a manager reads first" />
        </label>
        <label>
          <span className="ach-k">The problem</span>
          <textarea className="input" rows={2} value={f.background} onChange={text("background")} placeholder="What was the situation?" />
        </label>
        <label>
          <span className="ach-k">What I did</span>
          <textarea className="input" rows={4} value={f.did} onChange={text("did")} placeholder="One short line for each thing" />
        </label>
        <label>
          <span className="ach-k">The result</span>
          <textarea className="input" rows={2} value={f.value} onChange={text("value")} placeholder="What did it change in the real world?" />
        </label>
        <label>
          <span className="ach-k">Who it helped</span>
          <input className="input" value={f.helped} onChange={text("helped")} placeholder="A team, a customer, a person" />
        </label>
        <div className="ach-dates">
          <label className="ach-date">
            <span className="ach-k">From</span>
            <input className="input" type="date" value={f.started_on ?? ""} onChange={(e) => set("started_on", e.target.value || null)} />
          </label>
          <label className="ach-date">
            <span className="ach-k">To</span>
            <input className="input" type="date" value={f.happened_on} onChange={(e) => set("happened_on", e.target.value)} />
          </label>
        </div>
        {(goals.length > 0 || goalGone) && (
          <label>
            <span className="ach-k">Big piece of work</span>
            <select className="select" value={f.goal_id ?? ""} onChange={(e) => set("goal_id", e.target.value || null)}>
              <option value="">None</option>
              {goals.map((g) => (
                <option key={g.id} value={g.id}>
                  {g.title}
                </option>
              ))}
              {goalGone && <option value={f.goal_id ?? ""}>{goalTitle ?? "An earlier piece of work"}</option>}
            </select>
          </label>
        )}

        <div className="ach-rows">
          <span className="ach-k">Numbers</span>
          {rows.length > 0 && (
            <div className="ach-metric-row head" aria-hidden="true">
              <span>What it measures</span>
              <span>Value</span>
              <span>Unit</span>
              <span>Before</span>
              <span>Note</span>
              <span />
            </div>
          )}
          {rows.map((r, i) => (
            <div className="ach-metric-row" key={i}>
              <input className="input input-sm" aria-label="What it measures" placeholder="Time saved" value={r.label} onChange={(e) => editRow(i, { label: e.target.value })} />
              <input className="input input-sm" aria-label="Value" inputMode="decimal" placeholder="120" value={r.value} onChange={(e) => editRow(i, { value: e.target.value })} />
              <input className="input input-sm" aria-label="Unit" placeholder="hours" value={r.unit} onChange={(e) => editRow(i, { unit: e.target.value })} />
              <input className="input input-sm" aria-label="Before" inputMode="decimal" placeholder="optional" value={r.before} onChange={(e) => editRow(i, { before: e.target.value })} />
              <input className="input input-sm" aria-label="Note" placeholder="optional" value={r.note} onChange={(e) => editRow(i, { note: e.target.value })} />
              <button type="button" className="icon-btn" aria-label="Remove this number" title="Remove this number" onClick={() => setRows(rows.filter((_, j) => j !== i))}>
                <Trash2 size={14} />
              </button>
            </div>
          ))}
          <div>
            <Button type="button" size="sm" onClick={() => setRows([...rows, emptyMetricRow()])}>
              <Plus size={13} /> Add a number
            </Button>
          </div>
        </div>

        <div className="ach-rows">
          <span className="ach-k">Evidence links</span>
          {links.map((l, i) => (
            <div className="ach-link-row" key={i}>
              <input className="input input-sm" aria-label="Link title" placeholder="Title" value={l.title} onChange={(e) => editLink(i, { title: e.target.value })} />
              <input className="input input-sm" aria-label="Link address" placeholder="https://" value={l.url} onChange={(e) => editLink(i, { url: e.target.value })} />
              <button type="button" className="icon-btn" aria-label="Remove this link" title="Remove this link" onClick={() => setLinks(links.filter((_, j) => j !== i))}>
                <Trash2 size={14} />
              </button>
            </div>
          ))}
          <div>
            <Button type="button" size="sm" onClick={() => setLinks([...links, { title: "", url: "" }])}>
              <Plus size={13} /> Add a link
            </Button>
          </div>
        </div>
      </form>
    </Sheet>
  );
}
