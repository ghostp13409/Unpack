import { describe, expect, it } from "vitest";
import { groupDesks, latestDesk } from "./desks";
import type { Desk } from "./types";

const now = new Date("2026-12-11T15:00:00");
function desk(id: string, last: string, over: Partial<Desk> = {}): Desk {
  return { id, name: id, account: "one", state: "idle", created_at: last, last_used_at: last, preview: "", tasks: [], in_terminal: false, ...over };
}

describe("groupDesks", () => {
  it("splits into Today, Yesterday and Earlier, newest first, skipping empty groups", () => {
    const groups = groupDesks(
      [desk("old", "2026-12-01T10:00:00"), desk("y", "2026-12-10T23:30:00"), desk("t1", "2026-12-11T08:00:00"), desk("t2", "2026-12-11T12:00:00")],
      now,
    );
    expect(groups.map((g) => g.label)).toEqual(["Today", "Yesterday", "Earlier"]);
    expect(groups[0].desks.map((d) => d.id)).toEqual(["t2", "t1"]);
    expect(groups[1].desks.map((d) => d.id)).toEqual(["y"]);
    expect(groups[2].desks.map((d) => d.id)).toEqual(["old"]);
  });
  it("leaves out groups with nobody in them", () => {
    expect(groupDesks([desk("a", "2026-12-11T01:00:00")], now).map((g) => g.label)).toEqual(["Today"]);
    expect(groupDesks([], now)).toEqual([]);
  });
});

describe("latestDesk", () => {
  it("picks the most recently used desk", () => {
    expect(latestDesk([desk("a", "2026-12-01T00:00:00Z"), desk("b", "2026-12-09T00:00:00Z"), desk("c", "2026-12-05T00:00:00Z")])?.id).toBe("b");
  });
  it("is null with no desks", () => {
    expect(latestDesk([])).toBeNull();
  });
});
