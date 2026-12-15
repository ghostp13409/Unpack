import { Check, Copy, Plus, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { FileChip } from "../components/FileChip";
import { dayMonth, todayISO } from "../lib/dates";
import { groupByMonth, proofLine, reviewText } from "../lib/achievements";
import { LOOK_FOR_ACHIEVEMENTS } from "../lib/record";
import type { Achievement } from "../lib/types";
import { useAchievements } from "../store/useAchievements";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";

interface Draft {
  title: string;
  background: string;
  value: string;
  date: string;
}

function Form({ initial, submitLabel, onSave, onCancel }: { initial: Draft; submitLabel: string; onSave: (d: Draft) => Promise<boolean>; onCancel: () => void }) {
  const [d, setD] = useState(initial);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof Draft) => (e: { target: { value: string } }) => setD({ ...d, [k]: e.target.value });
  const ok = d.title.trim() !== "" && d.date !== "";
  const save = async () => {
    if (!ok || busy) return;
    setBusy(true);
    const saved = await onSave(d);
    setBusy(false);
    if (saved) onCancel();
  };
  return (
    <form
      className="ach-form"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <label>
        <span className="ach-k">Title</span>
        <input className="input" value={d.title} onChange={set("title")} autoFocus placeholder="What was achieved" />
      </label>
      <label>
        <span className="ach-k">Background</span>
        <textarea className="input" rows={2} value={d.background} onChange={set("background")} placeholder="What was the situation?" />
      </label>
      <label>
        <span className="ach-k">Value</span>
        <textarea className="input" rows={2} value={d.value} onChange={set("value")} placeholder="What did it change?" />
      </label>
      <label className="ach-date">
        <span className="ach-k">Date</span>
        <input className="input" type="date" value={d.date} onChange={set("date")} />
      </label>
      <div className="ach-form-actions">
        <Button type="submit" variant="primary" size="sm" disabled={!ok || busy}>
          {submitLabel}
        </Button>
        <Button type="button" variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

function Rows({ a }: { a: Achievement }) {
  return (
    <>
      <div className="ach-title">{a.title}</div>
      {a.background && (
        <p>
          <span className="ach-k">Background</span>
          {a.background}
        </p>
      )}
      {a.value && (
        <p>
          <span className="ach-k">Value</span>
          {a.value}
        </p>
      )}
    </>
  );
}

function Suggested({ a }: { a: Achievement }) {
  const decide = useAchievements((s) => s.decide);
  return (
    <div className="ach">
      <Rows a={a} />
      <div className="ach-foot">
        <span className="ach-where">{[a.space, dayMonth(a.happened_on)].filter(Boolean).join(" · ")}</span>
        <span className="grow" />
        <Button size="sm" variant="primary" onClick={() => void decide(a.id, true)}>
          Keep
        </Button>
        <Button size="sm" onClick={() => void decide(a.id, false)}>
          Not an achievement
        </Button>
      </div>
    </div>
  );
}

function Kept({ a }: { a: Achievement }) {
  const save = useAchievements((s) => s.save);
  const decide = useAchievements((s) => s.decide);
  const openTask = useRecord((s) => s.openTask);
  const [editing, setEditing] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const proof = proofLine(a);
  const taskRef = a.task_id ?? a.slug;

  if (editing) {
    return (
      <div className="ach">
        <Form
          initial={{ title: a.title, background: a.background, value: a.value, date: a.happened_on }}
          submitLabel="Save"
          onSave={(d) => save(a.id, d.title, d.background, d.value, d.date)}
          onCancel={() => setEditing(false)}
        />
      </div>
    );
  }
  return (
    <div className="ach">
      <Rows a={a} />
      {a.files.length > 0 && (
        <div className="ach-files">
          {a.files.map((f) => (
            <FileChip key={f.id} path={f.path} />
          ))}
        </div>
      )}
      <div className="ach-foot">
        <span className="ach-where">{[a.space, dayMonth(a.happened_on)].filter(Boolean).join(" · ")}</span>
        {taskRef && a.task_title && (
          <button className="ach-link" onClick={() => openTask(taskRef)} title="Open the task">
            {a.task_title}
          </button>
        )}
        {proof && <span>{proof}</span>}
        <span className="grow" />
        {confirm ? (
          <span className="ach-confirm" role="group" aria-label="Remove this achievement">
            <span>Remove it?</span>
            <Button size="sm" variant="primary" onClick={() => void decide(a.id, false)}>
              Remove
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
              Keep it
            </Button>
          </span>
        ) : (
          <>
            <button className="ach-link" onClick={() => setEditing(true)}>
              Edit
            </button>
            <button className="ach-link" onClick={() => setConfirm(true)}>
              Remove
            </button>
          </>
        )}
      </div>
    </div>
  );
}

export function AchievementsView() {
  const items = useAchievements((s) => s.items);
  const loaded = useAchievements((s) => s.loaded);
  const load = useAchievements((s) => s.load);
  const save = useAchievements((s) => s.save);
  const sendToLatest = useDesks((s) => s.sendToLatest);
  const [adding, setAdding] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    void load();
  }, [load]);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1800);
    return () => clearTimeout(t);
  }, [copied]);

  const suggested = useMemo(() => items.filter((a) => a.status === "suggested").sort((a, b) => b.happened_on.localeCompare(a.happened_on)), [items]);
  const groups = useMemo(() => groupByMonth(items.filter((a) => a.status === "kept")), [items]);
  const keptCount = groups.reduce((n, g) => n + g.items.length, 0);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(reviewText(items));
      setCopied(true);
    } catch {
      /* the clipboard is not available; nothing to copy to */
    }
  };

  return (
    <div className="page stable">
      <div className="page-inner">
        <header className="page-header">
          <div className="grow">
            <h1>Achievements</h1>
            <div className="page-sub">Things worth remembering, with the proof. Yours to edit.</div>
          </div>
          <div className="ach-buttons">
            <Button onClick={() => void copy()} disabled={keptCount === 0} title="Copies the kept achievements as plain text, by month">
              {copied ? <Check size={14} /> : <Copy size={14} />} {copied ? "Copied" : "Copy for a review"}
            </Button>
            <Button onClick={() => setAdding((v) => !v)} aria-expanded={adding}>
              <Plus size={14} /> Add
            </Button>
            <Button onClick={() => void sendToLatest(LOOK_FOR_ACHIEVEMENTS)} title="Ask a front desk to look through your tasks for more">
              <Search size={14} /> Look for more
            </Button>
          </div>
        </header>

        {adding && (
          <div className="card ach-add">
            <div className="ach">
              <Form
                initial={{ title: "", background: "", value: "", date: todayISO() }}
                submitLabel="Add"
                onSave={(d) => save(null, d.title, d.background, d.value, d.date)}
                onCancel={() => setAdding(false)}
              />
            </div>
          </div>
        )}

        {suggested.length > 0 && (
          <section className="home-section ach-section">
            <div className="home-label">
              Suggested <span className="home-label-n">· waiting for your yes</span>
            </div>
            <div className="card">
              {suggested.map((a) => (
                <Suggested key={a.id} a={a} />
              ))}
            </div>
          </section>
        )}

        {groups.map((g) => (
          <section key={g.key} className="home-section ach-section">
            <div className="home-label">{g.label}</div>
            <div className="card">
              {g.items.map((a) => (
                <Kept key={a.id} a={a} />
              ))}
            </div>
          </section>
        ))}

        {loaded && keptCount === 0 && suggested.length === 0 && !adding && (
          <div className="ach-empty">
            <p>Nothing here yet.</p>
            <p>When a session finishes something worth remembering, it suggests an achievement and it shows up here for your yes. You can also add one yourself, or press “Look for more” and a front desk will go through your tasks.</p>
          </div>
        )}
      </div>
    </div>
  );
}
