/**
 * Browser stand-in for the file panel's commands. Used only outside Tauri, through mockApi.
 * All names are made up.
 */
import type { FileView, FolderEntry, OpenIn } from "./types";

const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));

const SAMPLE_MD = `# Importer notes

Where the Atlas importer stands, for Sam and Alex Morgan.

## So far

| File type | Rows | Checks |
|---|---:|---|
| CSV | 940 | Pass |
| JSON | 240 | Pass |
| XML | – | Not started |

## The one that matters

Fourteen rows have **no date**. They all come from the 2019 archive. The reader skips them today:

\`\`\`ts
if (!row.date) {
  skipped.push(row.id);
  continue;
}
\`\`\`

## Left to do

- Decide on rows without a date
- Add the XML reader
- Run the full test set

See the rows in C:/projects/atlas/out/rows-without-date.xlsx and the code in \`C:/projects/atlas/src/importer.ts\`.
The format guide is at [example.com](https://example.com/atlas-format).
`;

const SAMPLE_TS = `import { readFile } from "node:fs/promises";

export interface Row {
  id: string;
  date: string | null;
  amount: number;
}

/** Reads one export file; skips rows without a date. */
export async function importFile(path: string): Promise<{ rows: Row[]; skipped: string[] }> {
  const text = await readFile(path, "utf8");
  const rows: Row[] = [];
  const skipped: string[] = [];
  for (const row of parse(text)) {
    if (!row.date) {
      skipped.push(row.id);
      continue;
    }
    rows.push(row);
  }
  return { rows, skipped };
}

function parse(text: string): Row[] {
  return JSON.parse(text) as Row[];
}
`;

const SAMPLE_YAML = `rules:
  - name: high-error-rate
    when: errors_per_minute > 20
    for: 5m
    notify: on-call
  - name: slow-pages
    when: p95_ms > 1200
    for: 10m
    notify: beacon-team
`;

const SAMPLE_HTML = `<!doctype html><html><head><style>
body{font-family:system-ui,sans-serif;margin:16px;color:#1c1c1a}
table{border-collapse:collapse;width:100%;font-size:13px}td,th{border:1px solid #ddd;padding:4px 8px;text-align:left}th{background:#f1f0ec}
</style></head><body><h2>First rows</h2><table><tr><th>Id</th><th>Date</th><th>Amount</th></tr>
<tr><td>A-001</td><td>2026-11-02</td><td>120.00</td></tr><tr><td>A-002</td><td>2026-11-02</td><td>75.50</td></tr>
<tr><td>A-003</td><td></td><td>12.00</td></tr></table><script>document.body.append("scripts must not run")</script></body></html>`;

const SAMPLE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" rx="12" fill="#4f6bed"/><text x="24" y="100" font-family="sans-serif" font-size="28" fill="#fff">Beacon chart</text></svg>`;

const CODE_LANG: Record<string, string> = { ts: "typescript", tsx: "typescript", js: "javascript", py: "python", rs: "rust", cs: "csharp", json: "json", yaml: "yaml", yml: "yaml", sql: "sql", sh: "bash", ps1: "powershell" };

const SAMPLE_CSV = `id,date,amount,note
A-001,2026-11-02,120.00,First import
A-002,2026-11-02,75.50,"Atlas, phase 2"
A-003,,12.00,No date
A-004,2026-11-03,310.25,"Checked by ""Sam"""
A-005,2026-11-03,8.10,
`;

const SAMPLE_TSV = "id\towner\tstatus\nB-01\tAlex Morgan\tOpen\nB-02\tJordan\tDone\nB-03\tSam\tOpen\n";

/** A long table, to see the 500-row note. */
const LONG_CSV = (() => {
  const rows = ["id,value"];
  for (let i = 1; i <= 620; i++) rows.push(`R-${String(i).padStart(3, "0")},${(i * 7.5).toFixed(2)}`);
  return rows.join("\n");
})();


// ---------- folders ----------

const iso = (daysAgo: number) => new Date(Date.now() - daysAgo * 86_400_000).toISOString();

interface Node {
  size?: number;
  modified: string;
  /** Folders only. */
  children?: string[];
}

/** A small made-up disk. Anything under C:/projects/atlas that is not listed here still opens as a file. */
const TREE: Record<string, Node> = {
  "C:/projects": { modified: iso(1), children: ["atlas", "beacon", "notes.md"] },
  "C:/projects/atlas": { modified: iso(0), children: ["src", "out", "docs", "README.md", "rows.csv", "importer.ts"] },
  "C:/projects/atlas/src": { modified: iso(0), children: ["importer.ts", "reader.ts", "parse"] },
  "C:/projects/atlas/src/parse": { modified: iso(2), children: ["csv.ts", "json.ts"] },
  "C:/projects/atlas/out": { modified: iso(0), children: ["rows-without-date.csv", "report.pdf", "demo.mp4", "standup.mp3", "chart.png"] },
  "C:/projects/atlas/docs": { modified: iso(3), children: [] },
  "C:/projects/beacon": { modified: iso(4), children: ["alerts.yaml", "owners.tsv"] },
};
const SIZES: Record<string, number> = { "README.md": 1_240, "rows.csv": 4_180, "importer.ts": 2_050, "reader.ts": 1_310, "csv.ts": 640, "json.ts": 580, "rows-without-date.csv": 920, "report.pdf": 184_320, "demo.mp4": 5_242_880, "standup.mp3": 1_835_008, "chart.png": 21_400, "alerts.yaml": 380, "owners.tsv": 96, "notes.md": 2_300 };

function joinMock(dir: string, name: string): string {
  return `${dir.replace(/[\\/]+$/, "")}/${name}`;
}

function norm(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "");
}

function parentOf(path: string): string | null {
  const p = norm(path);
  const i = p.lastIndexOf("/");
  return i > 2 ? p.slice(0, i) : null;
}

function folderEntries(path: string): FolderEntry[] {
  const node = TREE[path];
  const out: FolderEntry[] = (node?.children ?? []).map((name) => {
    const full = joinMock(path, name);
    const child = TREE[full];
    return { name, path: full, is_dir: child !== undefined, size: child ? 0 : (SIZES[name] ?? 1_000), modified: child?.modified ?? iso(2) };
  });
  // Folders first, then files, by name.
  return out.sort((a, b) => Number(b.is_dir) - Number(a.is_dir) || a.name.localeCompare(b.name));
}

// ---------- the commands ----------

export async function readFile(path: string, taskId?: string): Promise<FileView> {
  await wait(120);
  void taskId;
  const clean = norm(path);
  const name = clean.split("/").filter(Boolean).pop() ?? path;
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  const base = { path: clean, name, language: null, text: null, data_url: null, url: null, entries: [], parent: parentOf(clean), truncated: false };
  if (clean.includes("missing")) throw `Could not find "${path}". Sessions should write full paths.`;
  if (TREE[clean]) {
    const entries = folderEntries(clean);
    return { ...base, kind: "folder", entries, size: 0 };
  }
  if (!ext && /^[A-Za-z]:\/[^/]+(\/[^/]+)*$/.test(clean)) {
    // A folder the mock does not know: show it as an empty one, so a folder chip always opens.
    return { ...base, kind: "folder", entries: [], size: 0 };
  }
  if (ext === "md") return { ...base, kind: "markdown", text: SAMPLE_MD, size: SAMPLE_MD.length };
  if (ext === "html" || ext === "htm") return { ...base, kind: "html", text: SAMPLE_HTML, size: SAMPLE_HTML.length };
  if (ext === "svg" || ext === "png") return { ...base, kind: "image", data_url: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(SAMPLE_SVG)}`, size: SAMPLE_SVG.length };
  if (ext === "csv") {
    const text = name.includes("long") ? LONG_CSV : SAMPLE_CSV;
    return { ...base, kind: "table", text, size: text.length };
  }
  if (ext === "tsv") return { ...base, kind: "table", text: SAMPLE_TSV, size: SAMPLE_TSV.length };
  // These point at nothing: the controls and frames can be seen, not played.
  if (ext === "mp4" || ext === "webm" || ext === "mov") return { ...base, kind: "video", url: `http://unpackfile.localhost/sample-${name}`, size: 5_242_880 };
  if (ext === "mp3" || ext === "wav" || ext === "m4a") return { ...base, kind: "audio", url: `http://unpackfile.localhost/sample-${name}`, size: 1_835_008 };
  if (ext === "pdf") return { ...base, kind: "pdf", url: `http://unpackfile.localhost/sample-${name}`, size: 184_320 };
  if (ext === "txt" || ext === "log") return { ...base, kind: "text", text: "12:01 import started\n12:02 940 CSV rows read\n12:03 240 JSON rows read\n12:03 14 rows skipped: no date\n", size: 96 };
  if (CODE_LANG[ext]) {
    const text = ext === "yaml" || ext === "yml" ? SAMPLE_YAML : SAMPLE_TS;
    return { ...base, kind: "code", language: CODE_LANG[ext], text, size: text.length };
  }
  return { ...base, kind: "other", size: 48_213 };
}

export function makeFiles() {
  return {
    readFile,
    /** Pretends to open the path; nothing happens in the browser. */
    async openIn(_path: string, _how: OpenIn): Promise<void> {
      await wait(40);
    },
  };
}
