import { describe, expect, it } from "vitest";
import { highlight, languageOf } from "./highlight";

describe("languageOf", () => {
  it("maps fence names and aliases to a loadable language", () => {
    expect(languageOf("ts")).toBe("typescript");
    expect(languageOf("PS1")).toBe("powershell");
    expect(languageOf("html")).toBe("xml");
    expect(languageOf("yaml")).toBe("yaml");
  });

  it("gives null for unknown or missing names", () => {
    expect(languageOf("brainfuck")).toBeNull();
    expect(languageOf(null)).toBeNull();
    expect(languageOf("")).toBeNull();
  });
});

describe("highlight", () => {
  it("escapes the code it marks up", async () => {
    const html = await highlight('const a = "<b>";', "ts");
    expect(html).toContain("&lt;b&gt;");
    expect(html).not.toContain("<b>");
  });

  it("returns null for an unknown language", async () => {
    expect(await highlight("x", "nope")).toBeNull();
  });
});
