import { describe, expect, it } from "vitest";
import { APP_VERSION, hasUnseen, WHATS_NEW } from "./whatsNew";

describe("whatsNew", () => {
  it("shows the dot until this version was opened", () => {
    expect(hasUnseen(null, "0.7.0")).toBe(true);
    expect(hasUnseen("0.6.0", "0.7.0")).toBe(true);
    expect(hasUnseen("0.7.0", "0.7.0")).toBe(false);
  });
  it("has plain titles and text for 0.7.0", () => {
    const entry = WHATS_NEW.find((e) => e.version === "0.7.0");
    expect(entry?.items.length).toBeGreaterThan(5);
    for (const item of entry!.items) {
      expect(item.title.trim()).not.toBe("");
      expect(item.text.trim()).not.toBe("");
    }
  });
  it("lists this version first, in plain words", () => {
    expect(WHATS_NEW[0].version).toBe(APP_VERSION);
    expect(WHATS_NEW[0].items.length).toBeGreaterThanOrEqual(5);
    for (const item of WHATS_NEW[0].items) {
      expect(item.title.trim()).not.toBe("");
      expect(item.text.trim()).not.toBe("");
    }
  });
  it("keeps 0.9.0 in plain words", () => {
    const entry = WHATS_NEW.find((e) => e.version === "0.9.0")!;
    expect(entry.items.length).toBeGreaterThanOrEqual(3);
    for (const item of entry.items) {
      expect(item.title.trim()).not.toBe("");
      expect(item.text.trim()).not.toBe("");
    }
  });
  it("keeps 0.8.0 in plain words", () => {
    const entry = WHATS_NEW.find((e) => e.version === "0.8.0")!;
    expect(entry.items.length).toBeGreaterThanOrEqual(7);
    for (const item of entry.items) {
      expect(item.title.trim()).not.toBe("");
      expect(item.text.trim()).not.toBe("");
    }
  });
});
