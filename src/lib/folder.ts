import { open } from "@tauri-apps/plugin-dialog";

/** Opens the system folder picker. Returns null when cancelled, and in a plain browser (preview only), where a text box is used instead. */
export async function pickFolder(inTauri: boolean, title?: string): Promise<string | null> {
  if (!inTauri) return null;
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}
