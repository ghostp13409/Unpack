/** How wide the file panel is: dragged by its left edge, remembered between runs. */

export const PANEL_KEY = "unpack.filePanelWidth";
export const PANEL_MIN = 320;
/** The most the panel may take of the window. */
export const PANEL_MAX_SHARE = 0.75;

/** Keeps a width between 320 px and 75% of the window (the minimum wins in a very small window). */
export function clampPanelWidth(width: number, windowWidth: number): number {
  const max = Math.max(PANEL_MIN, Math.floor(windowWidth * PANEL_MAX_SHARE));
  return Math.round(Math.min(max, Math.max(PANEL_MIN, width)));
}

/** The remembered width, or null when none was saved (or it is not a number). */
export function readPanelWidth(storage: Pick<Storage, "getItem"> | null = safeStorage()): number | null {
  try {
    const raw = storage?.getItem(PANEL_KEY);
    const n = raw ? Number(raw) : NaN;
    return Number.isFinite(n) && n > 0 ? n : null;
  } catch {
    return null;
  }
}

export function savePanelWidth(width: number, storage: Pick<Storage, "setItem"> | null = safeStorage()): void {
  try {
    storage?.setItem(PANEL_KEY, String(Math.round(width)));
  } catch {
    /* private mode: keep it for this run only */
  }
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}
