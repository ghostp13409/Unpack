import { FileText } from "lucide-react";
import { baseName } from "../lib/paths";
import { Chip } from "./Chip";

/** The files chosen for a message, each removable, shown above the text. */
export function AttachChips({ files, onRemove }: { files: string[]; onRemove: (path: string) => void }) {
  if (files.length === 0) return null;
  return (
    <div className="attach-chips" aria-label="Attached files">
      {files.map((f) => (
        <Chip key={f} title={f} onRemove={() => onRemove(f)}>
          <FileText size={11} style={{ marginRight: 4, flex: "none" }} />
          <span className="attach-name">{baseName(f)}</span>
        </Chip>
      ))}
    </div>
  );
}
