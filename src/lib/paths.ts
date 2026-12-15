/** Absolute file and folder paths in text, so they can be shown as clickable chips. */

const NOT_PATH = `\\s"'<>|*?\`\\]\\[`;
// Top folders a one-part Unix path may have ("/tmp", "/home"); any other one-part word with a slash is just a word.
const UNIX_ROOTS = "tmp|home|usr|etc|var|opt|mnt|srv|root|Users|Volumes|Applications|Library";
const PATH_RE = new RegExp(
  [
    // C:\a\b and C:/a/b
    `(?<![\\w/\\\\:])[A-Za-z]:[\\\\/][^${NOT_PATH}]*`,
    // \\host\share\a
    `(?<![\\w\\\\/])\\\\\\\\[\\w.$-]+\\\\[^${NOT_PATH}]+`,
    // //host/share/a (two or more parts, after a space or a bracket)
    `(?<=^|[\\s(])//[\\w.$-]+/[\\w.$-][^${NOT_PATH}]*`,
    // ~/a/b
    `(?<=^|[\\s(])~/[\\w.-][^${NOT_PATH}]*`,
    // /a/b and /tmp
    `(?<=^|[\\s(])/(?:[\\w.-]+/)+[\\w.-]*`,
    `(?<=^|[\\s(])/(?:${UNIX_ROOTS})(?![\\w/.-])`,
  ].join("|"),
  "g",
);
const TRAILING = /[.,;:!?)}'"]+$/;

export interface FoundPath {
  path: string;
  start: number;
  end: number;
}

export function findPaths(text: string): FoundPath[] {
  const out: FoundPath[] = [];
  for (const m of text.matchAll(PATH_RE)) {
    const path = m[0].replace(TRAILING, "");
    if (path.length < 4) continue;
    out.push({ path, start: m.index, end: m.index + path.length });
  }
  return out;
}

export function splitPaths(text: string): (string | { path: string })[] {
  const out: (string | { path: string })[] = [];
  let at = 0;
  for (const p of findPaths(text)) {
    if (p.start > at) out.push(text.slice(at, p.start));
    out.push({ path: p.path });
    at = p.end;
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

export function isAbsPath(s: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(s) || /^\/[^/]/.test(s) || /^~\//.test(s) || /^\\\\[^\\/]+\\/.test(s) || /^\/\/[^/]+\/[^/]/.test(s);
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** The folder a file sits in, with its own separator style. */
export function dirName(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : path;
}

export interface Crumb {
  name: string;
  path: string;
}

/**
 * The folders on the way to a path, outermost first, each with the path that opens it:
 * `C:/projects/atlas` gives `C:`, `projects`, `atlas`. Works for drive, network share, `/unix` and `~/` paths.
 */
export function breadcrumbs(path: string): Crumb[] {
  const sep = path.includes("\\") && !path.includes("/") ? "\\" : "/";
  const clean = path.replace(/[\\/]+$/, "");
  const out: Crumb[] = [];
  let rest = clean;
  let at = "";
  const drive = /^[A-Za-z]:/.exec(clean);
  const share = /^(?:\\\\|\/\/)[^\\/]+[\\/][^\\/]+/.exec(clean);
  if (share) {
    at = share[0];
    out.push({ name: at, path: at });
    rest = clean.slice(at.length);
  } else if (drive) {
    at = drive[0];
    out.push({ name: at, path: `${at}${sep}` });
    rest = clean.slice(at.length);
  } else if (clean.startsWith("~")) {
    at = "~";
    out.push({ name: "~", path: "~" });
    rest = clean.slice(1);
  } else if (clean.startsWith("/") || clean.startsWith("\\")) {
    out.push({ name: sep, path: sep });
  }
  for (const part of rest.split(/[\\/]/).filter(Boolean)) {
    at = at === "" ? `${sep}${part}` : `${at}${sep}${part}`;
    out.push({ name: part, path: at });
  }
  return out;
}
