/** A small on/off switch. */
export function ScheduleSwitch({ on, label, onChange }: { on: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      title={on ? "On. Click to turn off." : "Off. Click to turn on."}
      className={`sw ${on ? "on" : ""}`}
      onClick={() => onChange(!on)}
    >
      <span className="sw-knob" />
    </button>
  );
}
