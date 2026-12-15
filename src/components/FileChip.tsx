import { openFileFor } from "../lib/openFile";
import { baseName } from "../lib/paths";
import { useRecord } from "../store/useRecord";
import { iconFor } from "./fileIcon";

/**
 * A file path you can click to open in the side panel. Inline in text by default;
 * with a summary it is a small card (a task's Results).
 */
export function FileChip({ path, summary, missing }: { path: string; summary?: string; missing?: boolean }) {
  const open = useRecord((s) => s.file?.path === path);
  const Icon = iconFor(path);
  const name = baseName(path);

  if (summary !== undefined) {
    return (
      <button className={`filecard ${open ? "open" : ""} ${missing ? "missing" : ""}`} title={path} onClick={() => void openFileFor(path)}>
        <span className="filecard-icon">
          <Icon size={15} strokeWidth={1.75} />
        </span>
        <span className="filecard-text">
          <span className="filecard-name">{name}</span>
          <span className="filecard-sum">{missing ? "Not there any more" : summary || path}</span>
        </span>
      </button>
    );
  }
  return (
    <button
      className={`filechip ${open ? "open" : ""}`}
      title={path}
      onClick={(e) => {
        e.stopPropagation();
        void openFileFor(path);
      }}
    >
      <Icon size={12} strokeWidth={2} />
      <span>{name}</span>
    </button>
  );
}
