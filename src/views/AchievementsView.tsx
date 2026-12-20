import { Check, Copy, Plus, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { AchievementSheet, newInput } from "../components/AchievementSheet";
import { Button } from "../components/Button";
import { dayMonth } from "../lib/dates";
import { dateRange, groupByMonth, inputFrom, metricChip, reviewText } from "../lib/achievements";
import { LOOK_FOR_ACHIEVEMENTS } from "../lib/record";
import type { Achievement, AchievementInput, Goal } from "../lib/types";
import { useAchievements } from "../store/useAchievements";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { AchievementDetail } from "./AchievementDetail";

/** The tasks of a big piece of work, each one opens its page. */
function GoalTasks({ goal }: { goal: Goal }) {
  const openTask = useRecord((s) => s.openTask);
  if (goal.tasks.length === 0) return null;
  return (
    <span className="ach-goal-tasks">
      {goal.tasks.map((t) => (
        <button key={t.slug} className="ach-link" onClick={() => openTask(t.slug)} title="Open the task">
          {t.title}
        </button>
      ))}
    </span>
  );
}

function SuggestedGoal({ goal }: { goal: Goal }) {
  const decide = useAchievements((s) => s.decideGoal);
  return (
    <div className="ach">
      <div className="ach-title">{goal.title}</div>
      {goal.aim && <p>{goal.aim}</p>}
      <div className="ach-foot">
        <span className="ach-where">Started {dayMonth(goal.started_on)}</span>
        <GoalTasks goal={goal} />
        <span className="grow" />
        <Button size="sm" variant="primary" onClick={() => void decide(goal.id, true)}>
          Keep
        </Button>
        <Button size="sm" onClick={() => void decide(goal.id, false)}>
          Drop
        </Button>
      </div>
    </div>
  );
}

function ActiveGoal({ goal, onFinished }: { goal: Goal; onFinished: () => void }) {
  const setState = useAchievements((s) => s.setGoalState);
  const n = goal.tasks.length;
  return (
    <div className="ach">
      <div className="ach-title">{goal.title}</div>
      {goal.aim && <p>{goal.aim}</p>}
      <div className="ach-foot">
        <span className="ach-where">
          Started {dayMonth(goal.started_on)} · {n === 1 ? "1 task" : `${n} tasks`}
        </span>
        <GoalTasks goal={goal} />
        <span className="grow" />
        <Button
          size="sm"
          onClick={() => {
            void setState(goal.id, "done");
            onFinished();
          }}
          title="Marks this piece of work as finished. A draft achievement comes at the next look."
        >
          Finished
        </Button>
      </div>
    </div>
  );
}

function Chips({ a }: { a: Achievement }) {
  if (a.metrics.length === 0) return null;
  return (
    <span className="ach-chips">
      {a.metrics.slice(0, 3).map((m, i) => (
        <span key={i} className="chip ach-chip" title={m.label}>
          {metricChip(m)}
        </span>
      ))}
    </span>
  );
}

function ToReview({ a, onEdit }: { a: Achievement; onEdit: () => void }) {
  const decide = useAchievements((s) => s.decide);
  return (
    <div className="ach">
      <div className="ach-title">{a.title}</div>
      {a.summary && <p className="ach-clip">{a.summary}</p>}
      <div className="ach-foot">
        <span className="ach-where">{[dateRange(a), a.goal_title].filter(Boolean).join(" · ")}</span>
        <Chips a={a} />
        <span className="grow" />
        <Button size="sm" variant="primary" onClick={() => void decide(a.id, true)}>
          Keep
        </Button>
        <Button size="sm" onClick={onEdit}>
          Edit
        </Button>
        <Button size="sm" onClick={() => void decide(a.id, false)}>
          Drop
        </Button>
      </div>
    </div>
  );
}

/** A kept achievement as a card. Click it for the detail. */
function Card({ a, onOpen }: { a: Achievement; onOpen: () => void }) {
  return (
    <button className="ach ach-card" onClick={onOpen}>
      <span className="ach-title">{a.title}</span>
      <span className="ach-where">{[dateRange(a), a.goal_title].filter(Boolean).join(" · ")}</span>
      {a.summary && <span className="ach-clip">{a.summary}</span>}
      <Chips a={a} />
    </button>
  );
}

export function AchievementsView() {
  const items = useAchievements((s) => s.items);
  const goals = useAchievements((s) => s.goals);
  const loaded = useAchievements((s) => s.loaded);
  const load = useAchievements((s) => s.load);
  const save = useAchievements((s) => s.save);
  const sendToLatest = useDesks((s) => s.sendToLatest);
  const [openId, setOpenId] = useState<string | null>(null);
  const [editing, setEditing] = useState<{ input: AchievementInput; goalTitle: string | null } | null>(null);
  const [copied, setCopied] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    void load();
  }, [load]);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1800);
    return () => clearTimeout(t);
  }, [copied]);

  const suggestedGoals = useMemo(() => goals.filter((g) => g.state === "suggested"), [goals]);
  const activeGoals = useMemo(() => goals.filter((g) => g.state === "active"), [goals]);
  const toReview = useMemo(() => items.filter((a) => a.status === "suggested").sort((a, b) => b.happened_on.localeCompare(a.happened_on)), [items]);
  const groups = useMemo(() => groupByMonth(items.filter((a) => a.status === "kept")), [items]);
  const keptCount = groups.reduce((n, g) => n + g.items.length, 0);
  const open = openId ? (items.find((a) => a.id === openId && a.status === "kept") ?? null) : null;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(reviewText(items));
      setCopied(true);
    } catch {
      /* the clipboard is not available; nothing to copy to */
    }
  };

  const sheet = editing && (
    <AchievementSheet
      key={editing.input.id ?? "new"}
      initial={editing.input}
      goals={goals}
      goalTitle={editing.goalTitle}
      submitLabel={editing.input.id ? "Save" : "Add"}
      onSave={save}
      onClose={() => setEditing(null)}
    />
  );
  const edit = (a: Achievement) => setEditing({ input: inputFrom(a), goalTitle: a.goal_title });

  if (open) {
    return (
      <>
        <AchievementDetail a={open} onBack={() => setOpenId(null)} onEdit={() => edit(open)} />
        {sheet}
      </>
    );
  }

  return (
    <div className="page stable">
      <div className="page-inner">
        <header className="page-header">
          <div className="grow">
            <h1>Achievements</h1>
            <div className="page-sub">Results you can show in a review.</div>
          </div>
          <div className="ach-buttons">
            <Button onClick={() => void copy()} disabled={keptCount === 0} title="Copies the kept achievements as plain text, by month">
              {copied ? <Check size={14} /> : <Copy size={14} />} {copied ? "Copied" : "Copy all for a review"}
            </Button>
            <Button onClick={() => setEditing({ input: newInput(), goalTitle: null })}>
              <Plus size={14} /> Add
            </Button>
            <Button onClick={() => void sendToLatest(LOOK_FOR_ACHIEVEMENTS)} title="Ask a front desk to look through your finished work for more">
              <Search size={14} /> Look for more
            </Button>
          </div>
        </header>

        {notice && (
          <div className="tp-notice" role="status">
            {notice}
          </div>
        )}

        {suggestedGoals.length > 0 && (
          <section className="home-section ach-section">
            <div className="home-label">
              New big piece of work? <span className="home-label-n">· keep it to follow it, drop it if it is not one</span>
            </div>
            <div className="card">
              {suggestedGoals.map((g) => (
                <SuggestedGoal key={g.id} goal={g} />
              ))}
            </div>
          </section>
        )}

        {activeGoals.length > 0 && (
          <section className="home-section ach-section">
            <div className="home-label">In progress</div>
            <div className="card">
              {activeGoals.map((g) => (
                <ActiveGoal key={g.id} goal={g} onFinished={() => setNotice(`"${g.title}" is marked finished. A draft achievement comes the next time Look for more runs.`)} />
              ))}
            </div>
          </section>
        )}

        {toReview.length > 0 && (
          <section className="home-section ach-section">
            <div className="home-label">
              To review <span className="home-label-n">· waiting for your yes</span>
            </div>
            <div className="card">
              {toReview.map((a) => (
                <ToReview key={a.id} a={a} onEdit={() => edit(a)} />
              ))}
            </div>
          </section>
        )}

        {keptCount > 0 && (
          <section className="home-section ach-section">
            <div className="home-label">Achievements</div>
            {groups.map((g) => (
              <div key={g.key} className="ach-month">
                <div className="ach-month-label">{g.label}</div>
                <div className="card">
                  {g.items.map((a) => (
                    <Card key={a.id} a={a} onOpen={() => setOpenId(a.id)} />
                  ))}
                </div>
              </div>
            ))}
          </section>
        )}

        {loaded && keptCount === 0 && toReview.length === 0 && suggestedGoals.length === 0 && activeGoals.length === 0 && (
          <div className="ach-empty">
            <p>Nothing here yet.</p>
            <p>An achievement is a result you can show in a review. When a front desk sees a big piece of work start, it asks you here. When the work is finished, press “Look for more” and it writes the achievement for your yes.</p>
          </div>
        )}
      </div>
      {sheet}
    </div>
  );
}
