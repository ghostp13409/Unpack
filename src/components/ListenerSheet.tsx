import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { costLine, defaultTitle, draftFromListener, emptyListenerFields, fieldsFromListener, MAX_EVERY, MIN_EVERY, SOURCE_LABEL, validateListener, type ListenerFields } from "../lib/listeners";
import { LAST_USED } from "../lib/schedules";
import type { Listener, ListenerSource } from "../lib/types";
import { useDesks } from "../store/useDesks";
import { useListeners } from "../store/useListeners";
import { Button } from "./Button";
import { Sheet } from "./Sheet";

function Form({ listener, onClose }: { listener: Listener | null; onClose: () => void }) {
  const desks = useDesks((s) => s.desks);
  const items = useListeners((s) => s.items);
  const save = useListeners((s) => s.save);
  const [f, setF] = useState<ListenerFields>(() => (listener ? fieldsFromListener(listener) : emptyListenerFields()));
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [shown, setShown] = useState(false);
  const problem = validateListener(f);
  const set = <K extends keyof ListenerFields>(k: K, v: ListenerFields[K]) => setF((x) => ({ ...x, [k]: v }));
  const gone = f.deskId !== LAST_USED && !desks.some((d) => d.id === f.deskId);
  // Whether looking is free depends on this computer, which only a saved watch of the same kind knows.
  const free = f.source === "command" || (listener?.source === f.source ? listener.free : items.some((l) => l.source === f.source && l.free));

  const submit = async () => {
    if (busy) return;
    if (problem) {
      setShown(true);
      setMore(true);
      return;
    }
    setBusy(true);
    const saved = await save(draftFromListener(f, listener?.id ?? null));
    setBusy(false);
    if (saved) onClose();
  };

  return (
    <Sheet
      open
      title={listener ? "Edit message watch" : "New message watch"}
      onClose={onClose}
      className="sheet-narrow"
      footer={
        <>
          <span className="hint" role={shown && problem ? "alert" : undefined}>
            {shown && problem ? problem : costLine(free)}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void submit()}>
            {listener ? "Save" : "Add"}
          </Button>
        </>
      }
    >
      <form
        className="sch-form"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label>
          <span className="ach-k">Where to look</span>
          <select className="select" value={f.source} autoFocus onChange={(e) => set("source", e.target.value as ListenerSource)}>
            {(Object.keys(SOURCE_LABEL) as ListenerSource[]).map((s) => (
              <option key={s} value={s}>
                {SOURCE_LABEL[s]}
              </option>
            ))}
          </select>
        </label>
        <label>
          <span className="ach-k">Only from these people</span>
          <input className="input" value={f.people} onChange={(e) => set("people", e.target.value)} placeholder="Everyone. Or names, separated by commas" />
        </label>
        <label>
          <span className="ach-k">Front desk</span>
          <select className="select" value={f.deskId} onChange={(e) => set("deskId", e.target.value)}>
            <option value={LAST_USED}>Whichever I used last</option>
            {desks.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
            {gone && <option value={f.deskId}>{listener?.desk_name ?? "A closed front desk"}</option>}
          </select>
        </label>

        <button type="button" className="lis-more" onClick={() => setMore((v) => !v)} aria-expanded={more}>
          <ChevronRight size={13} className={`chev ${more ? "open" : ""}`} /> More
        </button>
        {more && (
          <>
            {f.source === "connector" && (
              <>
                <label>
                  <span className="ach-k">Connector name</span>
                  <input className="input" value={f.name} onChange={(e) => set("name", e.target.value)} placeholder="Team relay" />
                </label>
                <label>
                  <span className="ach-k">Tool names it may use</span>
                  <input className="input" value={f.tools} onChange={(e) => set("tools", e.target.value)} placeholder="mcp__relay__check_inbox" />
                </label>
              </>
            )}
            {f.source === "command" && (
              <label>
                <span className="ach-k">Command line</span>
                <input className="input" value={f.command} onChange={(e) => set("command", e.target.value)} placeholder="git -C C:/projects/atlas log -1 origin/main" />
              </label>
            )}
            <label>
              <span className="ach-k">Name</span>
              <input className="input" value={f.title} onChange={(e) => set("title", e.target.value)} placeholder={defaultTitle(f)} />
            </label>
            <label>
              <span className="ach-k">Only with these words</span>
              <input className="input" value={f.words} onChange={(e) => set("words", e.target.value)} placeholder="Any. Or words, separated by commas" />
            </label>
            <label>
              <span className="ach-k">Look about every (minutes)</span>
              <input className="input" type="number" min={MIN_EVERY} max={MAX_EVERY} value={f.every} onChange={(e) => set("every", e.target.value)} />
            </label>
            <div className="sch-when" role="group" aria-label="Active hours">
              <span className="ach-k">Active hours (empty means all day)</span>
              <input className="input sch-time" type="time" aria-label="From" value={f.from} onChange={(e) => set("from", e.target.value)} />
              <span>to</span>
              <input className="input sch-time" type="time" aria-label="To" value={f.to} onChange={(e) => set("to", e.target.value)} />
            </div>
            <label>
              <span className="ach-k">What to do with it</span>
              <textarea className="input" rows={2} value={f.note} onChange={(e) => set("note", e.target.value)} placeholder="Pass it to the right task" />
            </label>
          </>
        )}
      </form>
    </Sheet>
  );
}

/** The sheet for a new or edited message watch. Open when the store says so. */
export function ListenerSheet() {
  const sheet = useListeners((s) => s.sheet);
  const close = useListeners((s) => s.closeSheet);
  if (!sheet) return null;
  return <Form key={sheet.listener?.id ?? "new"} listener={sheet.listener} onClose={close} />;
}
