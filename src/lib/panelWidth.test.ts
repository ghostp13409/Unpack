import { describe, expect, it } from "vitest";
import { clampPanelWidth, PANEL_KEY, readPanelWidth, savePanelWidth } from "./panelWidth";

describe("clampPanelWidth", () => {
  it("keeps the width between 320 px and 75% of the window", () => {
    expect(clampPanelWidth(100, 1600)).toBe(320);
    expect(clampPanelWidth(600, 1600)).toBe(600);
    expect(clampPanelWidth(1500, 1600)).toBe(1200);
    expect(clampPanelWidth(1500, 1000)).toBe(750);
  });

  it("never goes under the minimum, even in a tiny window", () => {
    expect(clampPanelWidth(500, 300)).toBe(320);
  });
});

describe("remembered width", () => {
  const store = () => {
    const data = new Map<string, string>();
    return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
  };

  it("saves and reads the width under unpack.filePanelWidth", () => {
    const s = store();
    expect(PANEL_KEY).toBe("unpack.filePanelWidth");
    expect(readPanelWidth(s)).toBeNull();
    savePanelWidth(540.4, s);
    expect(s.getItem(PANEL_KEY)).toBe("540");
    expect(readPanelWidth(s)).toBe(540);
  });

  it("ignores a value that is not a number", () => {
    const s = store();
    s.setItem(PANEL_KEY, "wide");
    expect(readPanelWidth(s)).toBeNull();
  });
});
