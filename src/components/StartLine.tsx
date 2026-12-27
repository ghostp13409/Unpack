import { Play } from "lucide-react";
import { useState } from "react";
import { useRecord } from "../store/useRecord";
import { Button } from "./Button";

/** Under a task's row: Start, and why the last try failed. */
export function StartLine({ taskId, title, error }: { taskId: string; title: string; error: string | null }) {
  const session = useRecord((s) => s.session);
  const [busy, setBusy] = useState(false);
  return (
    <div className="start-line">
      <Button
        size="sm"
        variant="primary"
        disabled={busy}
        aria-label={`Start ${title}`}
        onClick={async () => {
          setBusy(true);
          await session(taskId, "open");
          setBusy(false);
        }}
      >
        <Play size={12} /> {busy ? "Starting" : "Start"}
      </Button>
      {error && (
        <span className="start-error" role="alert">
          Could not start: {error}
        </span>
      )}
    </div>
  );
}
