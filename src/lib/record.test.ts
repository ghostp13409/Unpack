import { describe, expect, it } from "vitest";
import type { HomeSpace, HomeTask, OverviewTask, Task } from "./types";
import {
  allWorkLine,
  askAboutText,
  CHECK_FOR_UPDATES,
  cleanOptions,
  filterOverview,
  groupTodos,
  homeSpaces,
  homeTasks,
  lastCheckedLabel,
  lifeChip,
  needsYouCount,
  needsYouLine,
  olderThanAWeek,
  OTHER_TODOS,
  overviewCounts,
  plainLine,
  runningTitles,
  sessionLabel,
  canStart,
  spaceCountLine,
  spaceSections,
  spaceTone,
  stepsOf,
  taskState,
  tellNotice,
  whenShort,
  whenTiny,
} from "./record";

const now = new Date("2026-12-10T15:00:00");
function task(over: Partial<HomeTask>): HomeTask {
  return {
    id: "t",
    slug: "t",
    title: "T",
    status: "in_progress",
    work_state: "running",
    stands: null,
    next_step: null,
    updated_at: "2026-12-10T12:00:00Z",
    session: null,
    waiting_on: [],
    open_questions: 0,
    life: "active",
    on_hold: false,
    blocked: false,
    last_result: null,
    steps_done: 0,
    steps_total: 0,
    starting: false,
    start_error: null,
    ...over,
  };
}

describe("taskState", () => {
  it("puts a question for the owner first", () => {
    expect(taskState(task({ work_state: "running", open_questions: 1 }))).toEqual({ label: "Needs you", tone: "you" });
    expect(taskState(task({ work_state: "needs_you" }))).toEqual({ label: "Needs you", tone: "you" });
  });

  it("names running, parked, done and not started", () => {
    expect(taskState(task({ work_state: "running" })).label).toBe("Running");
    expect(taskState(task({ work_state: "parked" })).label).toBe("Parked");
    expect(taskState(task({ status: "done", work_state: "parked" })).label).toBe("Done");
    expect(taskState(task({ status: "todo", work_state: "none" })).label).toBe("Not started");
    expect(taskState(task({ status: "in_progress", work_state: "none" })).label).toBe("No session");
  });
});

describe("taskState, new lives", () => {
  it("shows a stuck session as needing the owner", () => {
    expect(taskState(task({ work_state: "running", blocked: true }))).toEqual({ label: "Needs you", tone: "you" });
  });
  it("shows a held task as on hold, but a question still comes first", () => {
    expect(taskState(task({ work_state: "parked", on_hold: true, life: "on_hold" })).label).toBe("On hold");
    expect(taskState(task({ on_hold: true, life: "on_hold", open_questions: 1 })).label).toBe("Needs you");
  });
  it("names a task nobody touched for a week in plain words", () => {
    expect(taskState(task({ work_state: "none", life: "abandoned" })).label).toBe("Not touched for a week");
  });
});

describe("homeTasks", () => {
  const open = task({ id: "open" });
  const parked = task({ id: "parked", work_state: "parked" });
  const doneRecent = task({ id: "done-recent", status: "done", updated_at: "2026-12-06T10:00:00Z" });
  const doneOld = task({ id: "done-old", status: "done", updated_at: "2026-11-20T10:00:00Z" });
  const dropped = task({ id: "dropped", status: "dropped" });
  const all = [open, parked, doneRecent, doneOld, dropped];

  it("Simple shows open tasks only", () => {
    expect(homeTasks(all, false, now).map((t) => t.id)).toEqual(["open"]);
  });

  it("Detailed adds parked tasks and tasks done in the last 7 days", () => {
    expect(homeTasks(all, true, now).map((t) => t.id)).toEqual(["open", "parked", "done-recent"]);
  });

  it("keeps a parked task with a question for the owner in Simple", () => {
    const asks = task({ id: "asks", work_state: "parked", open_questions: 1 });
    expect(homeTasks([asks], false, now).map((t) => t.id)).toEqual(["asks"]);
  });
});

describe("sessionLabel", () => {
  it("says what the session is doing", () => {
    expect(sessionLabel("working")).toBe("Session working");
    expect(sessionLabel("blocked")).toBe("Session blocked");
    expect(sessionLabel(null)).toBe("No session");
  });
});

describe("whenShort", () => {
  it("shows the time today, Yesterday, then the date", () => {
    expect(whenShort("2026-12-10T09:05:00", now)).toBe("9:05 AM");
    expect(whenShort("2026-12-09T16:30:00", now)).toBe("Yesterday 4:30 PM");
    expect(whenShort("2026-12-01T16:30:00", now)).toBe("Dec 1");
  });
});

describe("whenTiny", () => {
  it("shows the time today, then Yesterday, then the date", () => {
    expect(whenTiny("2026-12-10T09:05:00", now)).toBe("9:05 AM");
    expect(whenTiny("2026-12-09T16:30:00", now)).toBe("Yesterday");
    expect(whenTiny("2026-11-30T16:30:00", now)).toBe("Nov 30");
  });
});

describe("plainLine", () => {
  it("takes the first line without markdown marks", () => {
    expect(plainLine("**Passed on**\n- one")).toBe("Passed on");
    expect(plainLine("\n## It is in `Pricing` and [the doc](https://example.com)")).toBe("It is in Pricing and the doc");
    expect(plainLine("- a list item")).toBe("a list item");
  });

  it("names the fixed Check for updates text", () => {
    expect(plainLine(CHECK_FOR_UPDATES)).toBe("Check for updates");
  });

  it("sends exactly the short text, with no product names", () => {
    expect(CHECK_FOR_UPDATES).toBe("Check for updates");
  });
});

describe("lastCheckedLabel", () => {
  it("shows a lower-case clock time today", () => {
    expect(lastCheckedLabel("2026-12-10T13:10:00", now)).toBe("1:10 pm");
    expect(lastCheckedLabel("2026-12-10T00:05:00", now)).toBe("12:05 am");
  });
  it("adds the day when it was not today", () => {
    expect(lastCheckedLabel("2026-12-09T09:30:00", now)).toBe("yesterday 9:30 am");
    expect(lastCheckedLabel("2026-12-01T09:30:00", now)).toBe("1 Dec, 9:30 am");
  });
  it("is empty for nothing or nonsense", () => {
    expect(lastCheckedLabel(null, now)).toBe("");
    expect(lastCheckedLabel("not a date", now)).toBe("");
  });
});

describe("askAboutText", () => {
  it("starts a message about a task", () => {
    expect(askAboutText("Atlas importer", "atlas-importer")).toBe('About "Atlas importer" (atlas-importer): ');
  });
});

describe("cleanOptions", () => {
  it("trims, drops empty and repeated answers", () => {
    expect(cleanOptions([" Fix it now ", "", "Log it", "Log it"])).toEqual(["Fix it now", "Log it"]);
    expect(cleanOptions(undefined)).toEqual([]);
  });
});

const day = 86_400_000;
const ago = (ms: number) => new Date(now.getTime() - ms).toISOString();

describe("spaceCountLine", () => {
  it("counts running, needs you and open, and leaves out zeros", () => {
    const tasks = [
      task({ id: "a", work_state: "running" }),
      task({ id: "b", work_state: "running" }),
      task({ id: "c", work_state: "needs_you" }),
      task({ id: "d", work_state: "parked" }),
      task({ id: "e", work_state: "none" }),
      task({ id: "f", status: "done" }),
    ];
    expect(spaceCountLine(tasks)).toBe("2 running \u00b7 1 needs you \u00b7 5 open");
    expect(spaceCountLine([task({ work_state: "parked" })])).toBe("1 open");
  });
  it("counts a stuck session as needing the owner, not as running", () => {
    expect(spaceCountLine([task({ work_state: "running", blocked: true })])).toBe("1 needs you \u00b7 1 open");
  });
  it("does not count a held task as running", () => {
    expect(spaceCountLine([task({ work_state: "running", on_hold: true, life: "on_hold" })])).toBe("1 open");
  });
  it("says Nothing open when all is done", () => {
    expect(spaceCountLine([task({ status: "done" }), task({ status: "dropped" })])).toBe("Nothing open");
    expect(spaceCountLine([])).toBe("Nothing open");
  });
});

describe("spaceTone and homeSpaces", () => {
  it("lights the dot for the most important thing", () => {
    expect(spaceTone([task({ work_state: "running" }), task({ work_state: "needs_you" })])).toBe("you");
    expect(spaceTone([task({ work_state: "running" })])).toBe("run");
    expect(spaceTone([task({ work_state: "parked" })])).toBe("idle");
  });
  it("leaves out a space with nothing open in Simple", () => {
    const spaces: HomeSpace[] = [
      { id: "1", name: "Platform", tasks: [task({})] },
      { id: "2", name: "Admin", tasks: [task({ status: "done" })] },
      { id: "3", name: "Cloud", tasks: [] },
    ];
    expect(homeSpaces(spaces, false).map((s) => s.name)).toEqual(["Platform"]);
    expect(homeSpaces(spaces, true).map((s) => s.name)).toEqual(["Platform", "Admin", "Cloud"]);
  });
  it("lists the titles of what runs", () => {
    expect(runningTitles([task({ title: "Atlas importer" }), task({ title: "Parked", work_state: "parked" })])).toEqual(["Atlas importer"]);
  });
});

describe("needs you and the all work line", () => {
  it("counts items and suggestions", () => {
    expect(needsYouCount(null)).toBe(0);
    expect(needsYouCount({ needs_you: [{}, {}] as never, suggestions: [{}] as never, schedule_suggestions: [], listener_suggestions: [] })).toBe(3);
    expect(needsYouCount({ needs_you: [{}] as never, suggestions: [{}] as never, schedule_suggestions: [{}, {}] as never, listener_suggestions: [] })).toBe(4);
    expect(needsYouLine(1)).toBe("1 thing needs you");
    expect(needsYouLine(3)).toBe("3 things need you");
  });
  it("picks the cards older than a week", () => {
    const now = Date.parse("2026-12-20T12:00:00Z");
    const card = (entry_id: string, created_at: string) => ({ entry_id, created_at });
    expect(olderThanAWeek([card("a", "2026-12-10T12:00:00Z"), card("b", "2026-12-14T11:00:00Z"), card("c", "2026-12-19T12:00:00Z")], now)).toEqual(["a"]);
    expect(olderThanAWeek([], now)).toEqual([]);
  });
  it("lists the counts that are not zero", () => {
    expect(allWorkLine({ active: 12, waiting: 3, on_hold: 0, done: 40, abandoned: 6, dropped: 2 })).toBe(
      "12 active \u00b7 3 waiting \u00b7 40 done \u00b7 6 not touched for a week",
    );
    expect(allWorkLine(undefined)).toBe("");
  });
  it("shows steps as 3 of 5", () => {
    expect(stepsOf({ steps_done: 3, steps_total: 5 })).toEqual({ text: "3 of 5", share: 0.6 });
    expect(stepsOf({ steps_done: 0, steps_total: 0 })).toBeNull();
  });
});

describe("spaceSections", () => {
  it("puts needs you first, then running, then the rest by last update", () => {
    const tasks = [
      task({ id: "old", work_state: "parked", updated_at: ago(3 * day) }),
      task({ id: "run", work_state: "running", updated_at: ago(2 * day) }),
      task({ id: "recent", work_state: "none", updated_at: ago(60_000) }),
      task({ id: "ask", work_state: "needs_you", updated_at: ago(5 * day) }),
      task({ id: "stuck", work_state: "running", blocked: true, updated_at: ago(6 * day) }),
    ];
    expect(spaceSections(tasks, now).main.map((t) => t.id)).toEqual(["ask", "stuck", "run", "recent", "old"]);
  });
  it("folds quiet tasks and tasks done in the last day", () => {
    const tasks = [
      task({ id: "hold", life: "on_hold", on_hold: true, work_state: "parked", updated_at: ago(2 * day) }),
      task({ id: "week", life: "abandoned", work_state: "none", updated_at: ago(12 * day) }),
      task({ id: "fresh", status: "done", life: "done", updated_at: ago(2 * 3_600_000) }),
      task({ id: "older", status: "done", life: "done", updated_at: ago(3 * day) }),
      task({ id: "dropped", status: "dropped", life: "dropped" }),
      task({ id: "live" }),
    ];
    const s = spaceSections(tasks, now);
    expect(s.main.map((t) => t.id)).toEqual(["live"]);
    expect(s.quiet.map((t) => t.id)).toEqual(["hold", "week"]);
    expect(s.doneLately.map((t) => t.id)).toEqual(["fresh"]);
  });
  it("keeps a held task that has a question in the main list", () => {
    const s = spaceSections([task({ id: "q", life: "on_hold", on_hold: true, open_questions: 1 })], now);
    expect(s.main.map((t) => t.id)).toEqual(["q"]);
    expect(s.quiet).toEqual([]);
  });
});

function row(over: Partial<OverviewTask>): OverviewTask {
  return { id: "o", slug: "o", title: "Atlas importer", space: "Platform", life: "active", archived: false, stands: null, last_worked_at: ago(day), created_at: ago(30 * day), starting: false, start_error: null, ...over };
}

describe("filterOverview and overviewCounts", () => {
  const rows = [
    row({ id: "1", title: "Atlas importer", last_worked_at: ago(3 * day) }),
    row({ id: "2", title: "Beacon alerts", space: "Observability", life: "waiting", last_worked_at: ago(1 * day) }),
    row({ id: "3", title: "Rotate keys", space: "Cloud", life: "done", archived: true, last_worked_at: ago(9 * day) }),
    row({ id: "4", title: "Old export", space: "Admin", life: "dropped", last_worked_at: ago(20 * day) }),
  ];
  it("hides archived tasks unless asked and puts the newest work first", () => {
    expect(filterOverview(rows, { life: null, archived: false, query: "" }).map((r) => r.id)).toEqual(["2", "1", "4"]);
    expect(filterOverview(rows, { life: null, archived: true, query: "" }).map((r) => r.id)).toEqual(["2", "1", "3", "4"]);
  });
  it("filters by life and searches title, space and where it stands", () => {
    expect(filterOverview(rows, { life: "waiting", archived: false, query: "" }).map((r) => r.id)).toEqual(["2"]);
    expect(filterOverview(rows, { life: "done", archived: false, query: "" })).toEqual([]);
    expect(filterOverview(rows, { life: null, archived: true, query: " cloud " }).map((r) => r.id)).toEqual(["3"]);
    expect(filterOverview([row({ stands: "Waiting on Jordan" })], { life: null, archived: false, query: "jordan" })).toHaveLength(1);
  });
  it("counts the lives the archived switch lets in", () => {
    expect(overviewCounts(rows, false)).toEqual({ active: 1, waiting: 1, on_hold: 0, done: 0, abandoned: 0, dropped: 1 });
    expect(overviewCounts(rows, true).done).toBe(1);
  });
  it("has a chip for every life", () => {
    expect(lifeChip("abandoned").label).toBe("Not touched for a week");
    expect(lifeChip("waiting").tone).toBe("you");
  });
});

function todo(id: string, title: string, over: Partial<Task> = {}): Task {
  return { id, title, description: "", status: "todo", priority: "medium", category: null, due_date: null, parent_id: null, pinned: false, snoozed_until: null, created_at: "2026-12-01T00:00:00Z", updated_at: "2026-12-01T00:00:00Z", completed_at: null, ...over };
}

describe("groupTodos", () => {
  const spaces: HomeSpace[] = [
    { id: "s1", name: "Platform", tasks: [task({ id: "a", work_state: "running" }), task({ id: "b", work_state: "parked" })] },
    { id: "s2", name: "Pricing", tasks: [task({ id: "c", work_state: "parked" })] },
    { id: "s3", name: "Cloud", tasks: [] },
  ];
  const tasks = [
    todo("a", "Atlas importer", { status: "in_progress" }),
    todo("a1", "Read CSV", { parent_id: "a", status: "done" }),
    todo("a2", "Read JSON", { parent_id: "a" }),
    todo("b", "Beacon dashboard"),
    todo("c", "Pricing proposal"),
    todo("x", "Book a dentist"),
    todo("d", "Finished thing", { status: "done" }),
  ];

  it("groups by space, then Other to-dos, and hides steps and done tasks", () => {
    const g = groupTodos(tasks, spaces, null, { showDone: false, query: "" });
    expect(g.map((x) => x.label)).toEqual(["Platform", "Pricing", OTHER_TODOS]);
    expect(g[0].rows.map((r) => r.task.id)).toEqual(["a", "b"]);
    expect(g[2].rows.map((r) => r.task.id)).toEqual(["x"]);
  });
  it("opens a group only when something in it runs or needs the owner", () => {
    const g = groupTodos(tasks, spaces, null, { showDone: false, query: "" });
    expect(g.map((x) => x.open)).toEqual([true, false, false]);
  });
  it("counts steps and shows a state chip on each row", () => {
    const g = groupTodos(tasks, spaces, null, { showDone: false, query: "" });
    expect(g[0].rows[0]).toMatchObject({ done: 1, total: 2, chip: { label: "Running" } });
    expect(g[2].rows[0].chip.label).toBe("To do");
  });
  it("shows done tasks only on request, or while a just ticked one lingers", () => {
    expect(groupTodos(tasks, spaces, null, { showDone: true, query: "" }).flatMap((x) => x.rows.map((r) => r.task.id))).toContain("d");
    expect(groupTodos(tasks, spaces, null, { showDone: false, query: "", keep: ["d"] }).flatMap((x) => x.rows.map((r) => r.task.id))).toContain("d");
  });
  it("finds the space of an archived task through the overview", () => {
    const over = [row({ id: "d", title: "Finished thing", space: "Cloud", life: "done", archived: true })];
    const g = groupTodos(tasks, spaces, over, { showDone: true, query: "" });
    expect(g.find((x) => x.label === "Cloud")?.rows.map((r) => r.task.id)).toEqual(["d"]);
  });
  it("searches titles", () => {
    const g = groupTodos(tasks, spaces, null, { showDone: false, query: "dentist" });
    expect(g.map((x) => x.label)).toEqual([OTHER_TODOS]);
  });
});

describe("tellNotice", () => {
  it("says what happened in plain words", () => {
    expect(tellNotice("nudged")).toBe("Sent. The session has been told.");
    expect(tellNotice("opened")).toBe("Sent. A session is opening for it.");
    expect(tellNotice("")).toBe("Sent.");
  });
});

describe("canStart", () => {
  const t = { status: "todo" as const, work_state: "none" as const, starting: false, start_error: null };
  it("offers Start for a task that was never started", () => expect(canStart(t)).toBe(true));
  it("offers nothing while it starts", () => expect(canStart({ ...t, starting: true })).toBe(false));
  it("offers Start again after a failed try", () => expect(canStart({ ...t, starting: true, start_error: "Claude was not found." })).toBe(true));
  it("offers nothing for a parked or finished task", () => {
    expect(canStart({ ...t, work_state: "parked" })).toBe(false);
    expect(canStart({ ...t, status: "done" })).toBe(false);
  });
  it("shows Starting", () => expect(taskState({ ...t, starting: true }).label).toBe("Starting"));
});
