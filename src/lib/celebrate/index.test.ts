import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./fx", () => ({ burst: vi.fn(), bigCelebrate: vi.fn() }));
vi.mock("./sound", () => ({ playChime: vi.fn(), playBig: vi.fn() }));

import { bigCelebrate, burst } from "./fx";
import { celebrate } from "./index";
import { playBig, playChime } from "./sound";

const at = { x: 10, y: 20 };

beforeEach(() => vi.clearAllMocks());

describe("celebrate", () => {
  it("a subtask gets confetti and the chime", () => {
    celebrate({ tier: "subtask", combo: 0, origin: at, sound: true, motion: true });
    expect(burst).toHaveBeenCalledWith(at, 45, 0.85);
    expect(playChime).toHaveBeenCalledWith(0);
  });

  it("a task gets the full burst; a big task gets balloons and the chord", () => {
    celebrate({ tier: "task", combo: 0, origin: at, sound: true, motion: true });
    expect(burst).toHaveBeenCalledWith(at, 70, 1);
    celebrate({ tier: "big", combo: 0, origin: at, sound: true, motion: true });
    expect(bigCelebrate).toHaveBeenCalledTimes(1);
    expect(playBig).toHaveBeenCalledTimes(1);
  });

  it("respects the sound and motion switches", () => {
    celebrate({ tier: "subtask", combo: 0, origin: at, sound: false, motion: false });
    expect(burst).not.toHaveBeenCalled();
    expect(playChime).not.toHaveBeenCalled();
  });
});
