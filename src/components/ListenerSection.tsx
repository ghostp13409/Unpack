import { Bell, Eye, Loader2, Mail, MessageSquare, Pencil, Plug, Plus, SquareTerminal, Trash2, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { costLine, limitWords, listenerDetail, lookedWords, SOURCE_LABEL } from "../lib/listeners";
import type { Listener, ListenerSource } from "../lib/types";
import { useListeners } from "../store/useListeners";
import { Button } from "./Button";
import { ListenerSheet } from "./ListenerSheet";
import { ScheduleSwitch } from "./ScheduleSwitch";

const ICON: Record<ListenerSource, LucideIcon> = { teams: MessageSquare, email: Mail, connector: Plug, command: SquareTerminal };

function Row({ l, now }: { l: Listener; now: number }) {
  const setOn = useListeners((s) => s.setOn);
  const remove = useListeners((s) => s.remove);
  const check = useListeners((s) => s.check);
  const openSheet = useListeners((s) => s.openSheet);
  const looking = useListeners((s) => s.looking[l.id] ?? false);
  const said = useListeners((s) => s.looked[l.id]);
  const [confirm, setConfirm] = useState(false);
  const Icon = ICON[l.source];
  const on = l.state === "on";

  return (
    <div className={`sch-row ${on ? "" : "off"}`}>
      <span className="lis-icon" role="img" aria-label={SOURCE_LABEL[l.source]} title={SOURCE_LABEL[l.source]}>
        <Icon size={15} />
      </span>
      <div className="sch-main">
        <div className="sch-title">{l.title}</div>
        <div className="sch-sub">
          <span>{limitWords(l)}</span>
          <span>{l.wakes === 1 ? "Woke a front desk once" : `Woke a front desk ${l.wakes} times`}</span>
          {l.waiting > 0 && <span>{l.waiting} waiting for the front desk</span>}
        </div>
        <div className={`sch-sub ${l.last_status ? "lis-bad" : ""}`} aria-live="polite">
          <span>{looking ? "Looking now…" : lookedWords(l, now)}</span>
          {!looking && said && <span className="lis-said">{said}</span>}
        </div>
      </div>
      {confirm ? (
        <span className="ach-confirm" role="group" aria-label={`Remove ${l.title}`}>
          <span>Remove it?</span>
          <Button size="sm" variant="primary" danger onClick={() => void remove(l.id)}>
            Remove
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
            Keep it
          </Button>
        </span>
      ) : (
        <span className="sch-actions">
          <button className="icon-btn" aria-label={`Look now: ${l.title}`} title="Look now" disabled={looking} onClick={() => void check(l.id)}>
            {looking ? <Loader2 size={13} className="spin" /> : <Eye size={13} />}
          </button>
          <button className="icon-btn" aria-label={`Edit ${l.title}`} title="Edit" onClick={() => openSheet(l)}>
            <Pencil size={13} />
          </button>
          <button className="icon-btn" aria-label={`Remove ${l.title}`} title="Remove" onClick={() => setConfirm(true)}>
            <Trash2 size={13} />
          </button>
        </span>
      )}
      <ScheduleSwitch on={on} label={`${l.title} on or off`} onChange={(v) => void setOn(l, v)} />
    </div>
  );
}

function Suggested({ l }: { l: Listener }) {
  const decide = useListeners((s) => s.decide);
  return (
    <div className="sch-row">
      <div className="sch-main">
        <div className="sch-title">{l.title}</div>
        <div className="sch-prompt">{listenerDetail(l)}</div>
        <div className="sch-sub">
          <span>Suggested. {costLine(l.free)}</span>
        </div>
      </div>
      <Button size="sm" variant="primary" onClick={() => void decide(l.id, true)}>
        Add
      </Button>
      <Button size="sm" onClick={() => void decide(l.id, false)}>
        No
      </Button>
    </div>
  );
}

/** "Message watch" on the Schedules screen: a front desk wakes only when something new arrives. */
export function ListenerSection() {
  const items = useListeners((s) => s.items);
  const loaded = useListeners((s) => s.loaded);
  const load = useListeners((s) => s.load);
  const openSheet = useListeners((s) => s.openSheet);
  const closeSheet = useListeners((s) => s.closeSheet);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    void load();
    const off = api.onRecordChanged(() => void load());
    // The "2 min ago" words move on, and checks run in the background.
    const timer = setInterval(() => {
      setNow(Date.now());
      void load();
    }, 30_000);
    return () => {
      off();
      clearInterval(timer);
      closeSheet();
    };
  }, [load, closeSheet]);
  useEffect(() => setNow(Date.now()), [items]);

  const suggested = items.filter((l) => l.state === "suggested");
  const list = items.filter((l) => l.state !== "suggested");

  return (
    <section className="lis-section" aria-label="Message watch">
      <header className="lis-head">
        <div className="grow">
          <h2>
            <Bell size={15} /> Message watch
          </h2>
          <div className="page-sub">A front desk wakes only when something new arrives.</div>
        </div>
        <Button onClick={() => openSheet(null)}>
          <Plus size={14} /> Add
        </Button>
      </header>
      {suggested.length + list.length > 0 && (
        <div className="card">
          {suggested.map((l) => (
            <Suggested key={l.id} l={l} />
          ))}
          {list.map((l) => (
            <Row key={l.id} l={l} now={now} />
          ))}
        </div>
      )}
      {loaded && suggested.length + list.length === 0 && <div className="home-note">Nothing is watched yet.</div>}
      <ListenerSheet />
    </section>
  );
}
