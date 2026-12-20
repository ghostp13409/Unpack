import { Check, ChevronLeft, Copy, ExternalLink, Pencil, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { achievementText, barWidths, dateRange, didLines, isWebLink, valueUnit } from "../lib/achievements";
import { openUrl } from "../lib/api";
import type { Achievement, Metric } from "../lib/types";
import { useAchievements } from "../store/useAchievements";
import { useRecord } from "../store/useRecord";

/** One number: the value big, its unit and label under it. With a "before" two plain bars show the change. */
function Tile({ m }: { m: Metric }) {
  const bars = barWidths(m);
  return (
    <div className="ach-tile">
      <div className="ach-tile-value">{valueUnit(m.value, m.unit)}</div>
      <div className="ach-tile-label">{m.label}</div>
      {bars && m.before !== null && (
        <div className="ach-bars" role="img" aria-label={`Before ${valueUnit(m.before, m.unit)}, now ${valueUnit(m.value, m.unit)}`}>
          <div className="ach-bar-row">
            <span className="ach-bar-k">Before</span>
            <span className="ach-bar-track">
              <span className="ach-bar before" style={{ width: `${bars.before}%` }} />
            </span>
            <span className="ach-bar-n">{valueUnit(m.before, m.unit)}</span>
          </div>
          <div className="ach-bar-row">
            <span className="ach-bar-k">Now</span>
            <span className="ach-bar-track">
              <span className="ach-bar after" style={{ width: `${bars.after}%` }} />
            </span>
            <span className="ach-bar-n">{valueUnit(m.value, m.unit)}</span>
          </div>
        </div>
      )}
      {m.note && <div className="ach-tile-note">{m.note}</div>}
    </div>
  );
}

export function AchievementDetail({ a, onBack, onEdit }: { a: Achievement; onBack: () => void; onEdit: () => void }) {
  const decide = useAchievements((s) => s.decide);
  const openTask = useRecord((s) => s.openTask);
  const [copied, setCopied] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const did = didLines(a.did);

  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1800);
    return () => clearTimeout(t);
  }, [copied]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(achievementText(a));
      setCopied(true);
    } catch {
      /* the clipboard is not available; nothing to copy to */
    }
  };

  return (
    <div className="page stable">
      <div className="page-inner ach-detail">
        <button className="back-link" onClick={onBack}>
          <ChevronLeft size={14} /> Achievements
        </button>
        <header className="tp-head">
          <div className="grow">
            <h1>{a.title}</h1>
            <div className="tp-sub">
              <span>{dateRange(a)}</span>
              {a.goal_title && <span className="chip" title="The big piece of work it belongs to">{a.goal_title}</span>}
            </div>
          </div>
          <div className="tp-actions">
            <Button size="sm" onClick={onEdit}>
              <Pencil size={13} /> Edit
            </Button>
            <Button size="sm" onClick={() => void copy()} title="Copies this achievement as plain text for a review">
              {copied ? <Check size={13} /> : <Copy size={13} />} {copied ? "Copied" : "Copy for a review"}
            </Button>
            {confirm ? (
              <span className="tp-confirm" role="group" aria-label="Remove this achievement">
                <span>Remove it?</span>
                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => {
                    void decide(a.id, false);
                    onBack();
                  }}
                >
                  Remove
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
                  Keep it
                </Button>
              </span>
            ) : (
              <Button size="sm" onClick={() => setConfirm(true)}>
                <Trash2 size={13} /> Remove
              </Button>
            )}
          </div>
        </header>

        {a.summary && <p className="ach-summary">{a.summary}</p>}

        {a.metrics.length > 0 && (
          <section className="tp-section">
            <div className="home-label">Numbers</div>
            <div className="ach-tiles">
              {a.metrics.map((m, i) => (
                <Tile key={i} m={m} />
              ))}
            </div>
          </section>
        )}

        <div className="ach-story">
          {a.background && (
            <section>
              <div className="ach-k">The problem</div>
              <p>{a.background}</p>
            </section>
          )}
          {did.length > 0 && (
            <section>
              <div className="ach-k">What I did</div>
              <ul>
                {did.map((l, i) => (
                  <li key={i}>{l}</li>
                ))}
              </ul>
            </section>
          )}
          {a.value && (
            <section>
              <div className="ach-k">The result</div>
              <p>{a.value}</p>
            </section>
          )}
          {a.helped && (
            <section>
              <div className="ach-k">Who it helped</div>
              <p>{a.helped}</p>
            </section>
          )}
        </div>

        {a.links.length > 0 && (
          <section className="tp-section">
            <div className="home-label">Evidence</div>
            <div className="ach-links">
              {a.links.map((l, i) =>
                isWebLink(l.url) ? (
                  <button key={i} className="ach-ev" onClick={() => void openUrl(l.url)} title={l.url}>
                    <ExternalLink size={12} /> {l.title || l.url}
                  </button>
                ) : (
                  <span key={i} className="ach-ev plain" title={l.url}>
                    {l.title || l.url}
                  </span>
                ),
              )}
            </div>
          </section>
        )}

        {a.tasks.length > 0 && (
          <section className="tp-section">
            <div className="home-label">Tasks behind it</div>
            <div className="ach-links">
              {a.tasks.map((t) => (
                <button key={t.slug} className="ach-ev" onClick={() => openTask(t.slug)} title="Open the task">
                  {t.title}
                </button>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
