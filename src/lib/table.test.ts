import { describe, expect, it } from "vitest";
import { detectDelimiter, parseDelimited, parseTable, TABLE_ROWS } from "./table";

describe("parseDelimited", () => {
  it("splits simple rows", () => {
    expect(parseDelimited("id,name\n1,Sam\n2,Alex Morgan\n").rows).toEqual([
      ["id", "name"],
      ["1", "Sam"],
      ["2", "Alex Morgan"],
    ]);
  });

  it("reads quoted fields with commas, quotes and new lines", () => {
    const text = 'id,note\n1,"Atlas, phase 2"\n2,"He said ""go"""\n3,"two\nlines"\n';
    expect(parseDelimited(text).rows).toEqual([
      ["id", "note"],
      ["1", "Atlas, phase 2"],
      ["2", 'He said "go"'],
      ["3", "two\nlines"],
    ]);
  });

  it("handles Windows line ends, a missing last new line and a leading byte-order mark", () => {
    expect(parseDelimited("﻿a,b\r\n1,2").rows).toEqual([
      ["a", "b"],
      ["1", "2"],
    ]);
  });

  it("keeps empty fields and skips blank lines", () => {
    expect(parseDelimited("a,,c\n\n,,\n").rows).toEqual([
      ["a", "", "c"],
      ["", "", ""],
    ]);
  });

  it("reads tab-separated text", () => {
    expect(parseDelimited("a\tb\n1\t2", "\t").rows).toEqual([
      ["a", "b"],
      ["1", "2"],
    ]);
  });

  it("stops at the limit and says there were more", () => {
    const r = parseDelimited("a\n1\n2\n3\n4\n", ",", 3);
    expect(r.rows).toHaveLength(3);
    expect(r.more).toBe(true);
    expect(parseDelimited("a\n1\n", ",", 3).more).toBe(false);
  });
});

describe("detectDelimiter", () => {
  it("picks tab, semicolon or comma from the first line", () => {
    expect(detectDelimiter("a\tb\tc\n1,2,3")).toBe("\t");
    expect(detectDelimiter("a;b;c\n1;2;3")).toBe(";");
    expect(detectDelimiter("a,b,c")).toBe(",");
    expect(detectDelimiter("single")).toBe(",");
  });
});

describe("parseTable", () => {
  it("uses the first row as the header", () => {
    const t = parseTable("id,name\n1,Sam\n2,Jordan\n");
    expect(t.head).toEqual(["id", "name"]);
    expect(t.rows).toEqual([
      ["1", "Sam"],
      ["2", "Jordan"],
    ]);
    expect(t.more).toBe(false);
    expect(t.columns).toBe(2);
  });

  it("shows the first 500 rows and says when there are more", () => {
    const lines = ["n"];
    for (let i = 0; i < 700; i++) lines.push(String(i));
    const t = parseTable(lines.join("\n"));
    expect(t.rows).toHaveLength(TABLE_ROWS);
    expect(t.more).toBe(true);
    const exact = parseTable(lines.slice(0, TABLE_ROWS + 1).join("\n"));
    expect(exact.rows).toHaveLength(TABLE_ROWS);
    expect(exact.more).toBe(false);
  });

  it("takes a .tsv name as tab separated even with commas in the cells", () => {
    expect(parseTable("a,1\tb\n2,3\t4", "data.tsv").head).toEqual(["a,1", "b"]);
  });

  it("copes with empty text and ragged rows", () => {
    expect(parseTable("")).toEqual({ head: [], rows: [], more: false, columns: 0 });
    expect(parseTable("a,b\n1,2,3\n").columns).toBe(3);
  });
});
