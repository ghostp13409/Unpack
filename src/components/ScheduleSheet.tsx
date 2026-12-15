import { useState } from "react";
import { draftFromFields, emptyFields, fieldsFromSchedule, LAST_USED, validateFields, type ScheduleFields, type WhenMode } from "../lib/schedules";
import { useDesks } from "../store/useDesks";
import { useSchedules } from "../store/useSchedules";
import { Button } from "./Button";
import { Sheet } from "./Sheet";

const PLACEHOLDER = "Check my chat and email for anything new and pass it to the right task";

function Form({ start, onClose }: { start: NonNullable<ReturnType<typeof useSchedules.getState>["sheet"]>; onClose: () => void }) {
  const desks = useDesks((s) => s.desks);
  const save = useSchedules((s) => s.save);
  const [f, setF] = useState<ScheduleFields>(() => (start.schedule ? fieldsFromSchedule(start.schedule) : emptyFields(start.deskId ?? LAST_USED)));
  const [busy, setBusy] = useState(false);
  const [shown, setShown] = useState(false);
  const problem = validateFields(f);
  const set = <K extends keyof ScheduleFields>(k: K, v: ScheduleFields[K]) => setF({ ...f, [k]: v });
  // A desk that was closed is still named so the choice is not lost.
  const gone = f.deskId !== LAST_USED && !desks.some((d) => d.id === f.deskId);

  const submit = async () => {
    if (busy) return;
    if (problem) {
      setShown(true);
      return;
    }
    setBusy(true);
    const saved = await save(draftFromFields(f, start.schedule?.id ?? null));
    setBusy(false);
    if (saved) onClose();
  };

  return (
    <Sheet
      open
      title={start.schedule ? "Edit schedule" : "New schedule"}
      onClose={onClose}
      className="sheet-narrow"
      footer={
        <>
          <span className="hint">{shown && problem ? problem : "Runs while Unpack is open."}</span>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy || (shown && !!problem)} onClick={() => void submit()}>
            {start.schedule ? "Save" : "Add"}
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
          <span className="ach-k">Name</span>
          <input className="input" value={f.title} autoFocus onChange={(e) => set("title", e.target.value)} placeholder="Morning check" />
        </label>
        <label>
          <span className="ach-k">What to do each time</span>
          <textarea className="input" rows={3} value={f.prompt} onChange={(e) => set("prompt", e.target.value)} placeholder={PLACEHOLDER} />
        </label>
        <div className="sch-when">
          <span className="ach-k">When</span>
          <select className="select" aria-label="When" value={f.mode} onChange={(e) => set("mode", e.target.value as WhenMode)}>
            <option value="every">Every</option>
            <option value="daily">Every day at</option>
            <option value="weekdays">Weekdays at</option>
          </select>
          {f.mode === "every" ? (
            <span className="sch-every">
              <input className="input" type="number" min={1} step={1} aria-label="How many" value={f.n} onChange={(e) => set("n", e.target.value)} />
              <select className="select" aria-label="Minutes or hours" value={f.unit} onChange={(e) => set("unit", e.target.value as ScheduleFields["unit"])}>
                <option value="minutes">minutes</option>
                <option value="hours">hours</option>
              </select>
            </span>
          ) : (
            <input className="input sch-time" type="time" aria-label="Time" value={f.at} onChange={(e) => set("at", e.target.value)} />
          )}
        </div>
        <label>
          <span className="ach-k">Front desk</span>
          <select className="select" value={f.deskId} onChange={(e) => set("deskId", e.target.value)}>
            <option value={LAST_USED}>Whichever I used last</option>
            {desks.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
            {gone && <option value={f.deskId}>{start.schedule?.desk_name ?? "A closed front desk"}</option>}
          </select>
        </label>
      </form>
    </Sheet>
  );
}

/** The sheet for a new or edited schedule. Open when the store says so; one copy, in App. */
export function ScheduleSheet() {
  const sheet = useSchedules((s) => s.sheet);
  const close = useSchedules((s) => s.closeSheet);
  if (!sheet) return null;
  // A new key each time it opens, so the fields start from what was asked for.
  return <Form key={sheet.schedule?.id ?? `new-${sheet.deskId ?? ""}`} start={sheet} onClose={close} />;
}
