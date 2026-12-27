/** The few places where a Mac and a Windows PC differ in the window. */

const agent = typeof navigator === "undefined" ? "" : `${navigator.platform ?? ""} ${navigator.userAgent ?? ""}`;

export const isMac = /\bMac/.test(agent);

/** The platform's shortcut key is held: Cmd on a Mac, Ctrl elsewhere, and not the other one with it. */
export function modKey(e: { ctrlKey: boolean; metaKey: boolean }, mac = isMac): boolean {
  return mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
}

/** A shortcut as the owner reads it: "Ctrl+K", or "Cmd+K" on a Mac. */
export function keyLabel(key: string, mac = isMac): string {
  return `${mac ? "Cmd" : "Ctrl"}+${key}`;
}

/** What the system's file manager is called. */
export const fileManager = isMac ? "Finder" : "File Explorer";
/** The button that shows a file where it is. */
export const showInFolder = isMac ? "Show in Finder" : "Show in folder";
