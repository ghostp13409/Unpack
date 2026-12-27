import { describe, expect, it } from "vitest";
import { keyLabel, modKey } from "./platform";

describe("platform", () => {
  it("takes Cmd on a Mac and Ctrl elsewhere", () => {
    const ctrl = { ctrlKey: true, metaKey: false };
    const cmd = { ctrlKey: false, metaKey: true };
    expect([modKey(ctrl, false), modKey(cmd, false), modKey(ctrl, true), modKey(cmd, true)]).toEqual([true, false, false, true]);
  });

  it("does not take both at once", () => {
    const both = { ctrlKey: true, metaKey: true };
    expect([modKey(both, false), modKey(both, true)]).toEqual([false, false]);
  });

  it("names the key for the owner", () => {
    expect([keyLabel("K", false), keyLabel("K", true)]).toEqual(["Ctrl+K", "Cmd+K"]);
  });
});
