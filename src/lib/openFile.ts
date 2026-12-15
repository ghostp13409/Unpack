/**
 * Opens a file or folder in the side panel, passing the open task's id to `read_file` so a path that is not
 * full can be looked for in that task's folders. It writes the same `file` state `useRecord.openFile` does.
 */
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import * as api from "./api";

/** The task the panel was opened from (kept while the owner browses folders in the panel). */
let panelTask: string | undefined;

/** The task page that is on screen, or undefined. */
function taskOnScreen(): string | undefined {
  if (useStore.getState().view !== "task") return undefined;
  const r = useRecord.getState();
  return r.page?.task.id ?? r.pageRef ?? undefined;
}

/**
 * `inPanel`: a click inside the panel (a folder entry, a crumb): keeps the task the panel was opened from.
 * Anything else (a chip, a link) takes the task on screen.
 */
export async function openFileFor(path: string, inPanel = false): Promise<void> {
  if (!inPanel) panelTask = taskOnScreen();
  const taskId = panelTask;
  const cur = useRecord.getState().file;
  useRecord.setState({ file: { path, view: cur?.path === path ? cur.view : null, error: null } });
  try {
    const view = await api.readFile(path, taskId);
    if (useRecord.getState().file?.path === path) useRecord.setState({ file: { path, view, error: null } });
  } catch (e) {
    if (useRecord.getState().file?.path === path) useRecord.setState({ file: { path, view: null, error: api.errorMessage(e) } });
  }
}
