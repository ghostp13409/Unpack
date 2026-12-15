import { useCallback, useState } from "react";
import { inTauri } from "../lib/api";
import { mergePaths, pickFiles } from "../lib/attach";
import { useStore } from "../store/useStore";
import { useDragDrop } from "./useDragDrop";

/** Files attached to a message: add by picker or by dropping on the window, remove one by one. */
export function useAttach(dropEnabled: boolean) {
  const [files, setFiles] = useState<string[]>([]);
  const add = useCallback((paths: string[]) => setFiles((f) => mergePaths(f, paths)), []);
  const remove = useCallback((path: string) => setFiles((f) => f.filter((x) => x !== path)), []);
  const clear = useCallback(() => setFiles([]), []);
  // Capture has its own drop handling; leave it alone while it is open.
  const captureOpen = useStore((s) => s.captureOpen);
  const isOver = useDragDrop(add, dropEnabled && !captureOpen);
  const pick = useCallback(async () => {
    try {
      add(await pickFiles(inTauri));
    } catch (e) {
      useStore.getState().setError(typeof e === "string" ? e : "Could not open the file picker.");
    }
  }, [add]);
  return { files, add, remove, clear, pick, isOver };
}
