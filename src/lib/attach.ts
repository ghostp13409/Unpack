import { open } from "@tauri-apps/plugin-dialog";

/** Files attached to a message: kept by path, and written into the message as lines a front desk can read. */

export function mergePaths(have: string[], add: string[]): string[] {
  const out = have.slice();
  for (const p of add) if (!out.includes(p)) out.push(p);
  return out;
}

export function withAttachments(text: string, paths: string[]): string {
  const lines = paths.map((p) => `Attached file: ${p}`);
  const body = text.trim();
  return [body, ...lines].filter(Boolean).join("\n");
}

/** Opens the system file picker. In a plain browser (preview only) it returns a made-up path. */
export async function pickFiles(inTauri: boolean): Promise<string[]> {
  if (!inTauri) return ["C:/Example/meeting-notes.txt"];
  const picked = await open({ multiple: true, directory: false });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}
