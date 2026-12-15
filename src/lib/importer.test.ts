import { describe, expect, it } from "vitest";
import { allTerminals, buildItems, doneLine, mergeTidy, needsTidy, stillThere, toggle, toNameRequest } from "./importer";
import type { ImportCandidate } from "./types";

const c = (terminal: string, space: string, tab: string, status: ImportCandidate["status"] = "idle"): ImportCandidate => ({
  terminal,
  herdr_space: space,
  herdr_space_id: `id-${space}`,
  tab,
  folder: `C:/projects/${space.toLowerCase()}`,
  status,
  conversation: null,
});
const list = [c("t1", "Atlas", "loader", "working"), c("t2", "Atlas", "runbook"), c("t3", "scratch", "tmp-1")];

describe("ticks", () => {
  it("starts with everything ticked and toggles one", () => {
    expect(allTerminals(list)).toEqual(["t1", "t2", "t3"]);
    expect(toggle(["t1", "t2"], "t2")).toEqual(["t1"]);
    expect(toggle(["t1"], "t3")).toEqual(["t1", "t3"]);
  });
  it("drops ticks for sessions that are gone", () => {
    expect(stillThere(["t1", "t9"], list)).toEqual(["t1"]);
  });
});

describe("names", () => {
  it("keeps Herdr's names", () => {
    expect(buildItems(list, ["t2", "t3"], "keep", {})).toEqual([
      { terminal: "t2", space: "Atlas", title: "runbook" },
      { terminal: "t3", space: "scratch", title: "tmp-1" },
    ]);
  });
  it("asks the model about the ticked ones only", () => {
    expect(toNameRequest(list, ["t3"])).toEqual([{ terminal: "t3", space: "scratch", title: "tmp-1" }]);
  });
  it("uses the tidy names, falling back to Herdr's when one is empty or missing", () => {
    const tidy = mergeTidy(list, [
      { terminal: "t1", space: "Atlas", title: "Fix the Atlas loader" },
      { terminal: "t2", space: " ", title: "" },
      { terminal: "gone", space: "X", title: "Y" },
    ]);
    expect(Object.keys(tidy)).toEqual(["t1", "t2"]);
    expect(buildItems(list, ["t1", "t2", "t3"], "tidy", tidy)).toEqual([
      { terminal: "t1", space: "Atlas", title: "Fix the Atlas loader" },
      { terminal: "t2", space: "Atlas", title: "runbook" },
      { terminal: "t3", space: "scratch", title: "tmp-1" },
    ]);
    expect(needsTidy(list, ["t1", "t3"], tidy)).toBe(true);
    expect(needsTidy(list, ["t1", "t2"], tidy)).toBe(false);
  });
  it("keeps what the owner typed over a new tidy answer for other rows", () => {
    const first = mergeTidy(list, [{ terminal: "t1", space: "Atlas", title: "A" }]);
    const second = mergeTidy(list, [{ terminal: "t3", space: "Beacon", title: "B" }], first);
    expect(second.t1.title).toBe("A");
    expect(second.t3.space).toBe("Beacon");
  });
});

describe("doneLine", () => {
  it("says how many came in", () => {
    expect(doneLine({ added: 6, left_working: [] })).toBe("Brought in 6.");
  });
  it("names the tabs left open", () => {
    expect(doneLine({ added: 6, left_working: ["loader", "alerts"] })).toBe(
      "Brought in 6. 2 are still working and were left open: loader, alerts",
    );
    expect(doneLine({ added: 1, left_working: ["loader"] })).toBe("Brought in 1. 1 is still working and was left open: loader");
  });
});
