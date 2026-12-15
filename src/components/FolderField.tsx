import { FolderOpen } from "lucide-react";
import * as api from "../lib/api";
import { pickFolder } from "../lib/folder";
import { Button } from "./Button";
import { CommitText } from "./CommitText";

interface Props {
  value: string;
  onCommit: (path: string) => void;
  placeholder?: string;
  label: string;
}

/** A folder path: a text box, plus a Browse button inside the app. In the browser preview it is only the text box. */
export function FolderField({ value, onCommit, placeholder, label }: Props) {
  return (
    <div className="inline">
      <CommitText value={value} onCommit={onCommit} placeholder={placeholder} label={label} />
      {api.inTauri && (
        <Button
          size="sm"
          onClick={async () => {
            const picked = await pickFolder(true, label);
            if (picked) onCommit(picked);
          }}
        >
          <FolderOpen size={13} /> Browse
        </Button>
      )}
    </div>
  );
}
