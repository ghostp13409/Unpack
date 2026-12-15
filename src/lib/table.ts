/** Reads a comma- or tab-separated text into rows for the file panel's table. Pure; no React. */

export const TABLE_ROWS = 500;

export interface ParsedTable {
  /** The first row, shown as the column names. */
  head: string[];
  /** The next rows, at most `TABLE_ROWS`. */
  rows: string[][];
  /** True when there were more rows than are shown. */
  more: boolean;
  /** The widest row, so short rows can be padded. */
  columns: number;
}

/** Tab when the first line has tabs and no commas; else comma, else semicolon when it is clearly the separator. */
export function detectDelimiter(text: string): string {
  const first = text.slice(0, text.search(/\r?\n/) < 0 ? text.length : text.search(/\r?\n/));
  const count = (ch: string) => first.split(ch).length - 1;
  const tabs = count("\t");
  const commas = count(",");
  const semis = count(";");
  if (tabs > 0 && tabs >= commas) return "\t";
  if (semis > commas) return ";";
  return ",";
}

/**
 * Splits text into rows of fields. A field in double quotes may hold the separator, new lines and "" for a quote.
 * Stops after `limit` rows (and tells you there were more).
 */
export function parseDelimited(text: string, delimiter = ",", limit = Infinity): { rows: string[][]; more: boolean } {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  let started = false; // anything seen on this row
  let more = false;
  const src = text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;

  const endRow = (): boolean => {
    row.push(field);
    field = "";
    const blank = row.length === 1 && row[0] === "" && !started;
    const keep = !blank;
    const full = rows.length >= limit;
    if (keep && full) {
      more = true;
      return false;
    }
    if (keep) rows.push(row);
    row = [];
    started = false;
    return true;
  };

  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (quoted) {
      if (c === '"') {
        if (src[i + 1] === '"') {
          field += '"';
          i++;
        } else quoted = false;
      } else field += c;
      continue;
    }
    if (c === '"' && field === "") {
      quoted = true;
      started = true;
    } else if (c === delimiter) {
      row.push(field);
      field = "";
      started = true;
    } else if (c === "\n" || c === "\r") {
      if (c === "\r" && src[i + 1] === "\n") i++;
      if (!endRow()) return { rows, more };
    } else {
      field += c;
      started = true;
    }
  }
  if (started || field !== "" || row.length > 0) endRow();
  return { rows, more };
}

/** The table the panel draws: the first row is the header, then at most 500 rows. */
export function parseTable(text: string, name = ""): ParsedTable {
  const delimiter = /\.tsv$/i.test(name) ? "\t" : detectDelimiter(text);
  const { rows, more } = parseDelimited(text, delimiter, TABLE_ROWS + 1);
  const head = rows[0] ?? [];
  const body = rows.slice(1);
  const columns = Math.max(head.length, ...body.map((r) => r.length), 0);
  return { head, rows: body, more, columns };
}
