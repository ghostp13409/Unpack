/**
 * Browser stand-in for the record and front desk commands (step 2). Used only
 * outside Tauri, through mockApi. All names are made up.
 */
import { CHECK_FOR_UPDATES } from "./record";
import type {
  Desk,
  DeskPage,
  DraftAction,
  DraftInfo,
  Explanation,
  DeskBlock,
  DeskEvent,
  DeskTask,
  Achievement,
  Goal,
  Home,
  HomeTask,
  Schedule,
  Life,
  Listener as Watcher,
  NeedsYou,
  OverviewTask,
  PermissionDecision,
  RecordEntry,
  RecordFile,
  SessionAction,
  SessionInfo,
  SessionReply,
  Suggestion,
  Task,
  TaskPage,
  UpdateBody,
  Watch,
  WorkState,
} from "./types";

type Listener = (payload: unknown) => void;
const listeners: Record<string, Set<Listener>> = { "desk-event": new Set(), "record-changed": new Set() };
export const mockEmitter = {
  on(event: "desk-event" | "record-changed", cb: Listener) {
    listeners[event].add(cb);
    return () => void listeners[event].delete(cb);
  },
  emit(event: "desk-event" | "record-changed", payload: unknown) {
    for (const cb of listeners[event]) cb(payload);
  },
};

const now = () => new Date().toISOString();
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
let n = 0;
const nid = (p: string) => `${p}-${++n}`;

// ---------- the record ----------

interface Rec {
  task: Task;
  slug: string;
  space: string;
  work_state: WorkState;
  stands: string | null;
  next_step: string | null;
  session: HomeTask["session"];
  entries: RecordEntry[];
  files: RecordFile[];
  watches: Watch[];
  sessions: SessionInfo[];
  on_hold: boolean;
  archived: boolean;
  /** A session is wanted and has not started. */
  starting?: boolean;
  start_error?: string | null;
}

const SPACES = ["Platform", "Observability", "Pricing", "Cloud", "Admin"];

function entry(kind: string, body: string, min: number, over: Partial<RecordEntry> = {}): RecordEntry {
  return { id: nid("e"), kind, body, why: null, replaces: null, replaced_body: null, source: null, answer_to: null, answered: false, from_session: true, options: [], context: null, recommend: null, steps: [], created_at: ago(min), ...over };
}
function file(path: string, title: string, summary: string, min: number, exists = true): RecordFile {
  return { id: nid("f"), path, title, summary, created_at: ago(min), exists };
}

/** Builds the record on top of the task list the old mock already has, so ticks and the Tasks view agree. */
export function makeRecord(mk: (title: string, over?: Partial<Task>) => Task, tasks: Task[]) {
  const add = (t: Task) => (tasks.push(t), t);
  const rec = (title: string, space: string, over: Partial<Rec>, task: Partial<Task> = {}): Rec => {
    const t = add(mk(title, { category: space, status: "in_progress", ...task }));
    return { task: t, slug: title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, ""), space, work_state: "none", stands: null, next_step: null, session: null, entries: [], files: [], watches: [], sessions: [], on_hold: false, archived: false, ...over };
  };

  const question = entry("question", "Keep rows with an empty date, or skip them?", 25, {
    why: "Skipping them changes the totals Alex Morgan sees.",
    context: "14 rows have no date. They all come from the 2019 archive. Skipping them changes the totals Alex Morgan sees.",
  });
  const importer = rec("Atlas importer", "Platform", {
    work_state: "needs_you",
    stands: "Reads CSV and JSON. 1,180 rows pass the checks. 14 rows have no date.",
    next_step: "Your answer on the empty dates. Then add the XML reader.",
    session: "idle",
    entries: [
      entry("ask", "Build an importer for the Atlas export files.", 60 * 30, {
        from_session: false,
        source: { id: "s1", kind: "chat", sender: "Alex Morgan", received_at: ago(60 * 30), body: "Can we get the Atlas export into the new database this week? CSV and JSON first.", file_path: null },
      }),
      entry("decision", "Read CSV and JSON first, XML later.", 60 * 26, { why: "Most of the export is CSV. XML is only the old archive.", replaces: "x", replaced_body: "Read all three formats at once.", from_session: false }),
      entry("finding", "14 rows have an empty date. They all come from the 2019 archive.", 60 * 3, { why: "Checked every row with a missing date against its source file." }),
      entry("checkpoint", "Session parked after 4 quiet hours. CSV reader done.", 60 * 20),
      entry("progress", "JSON reader done. 1,180 rows pass the checks.", 40),
      question,
    ],
    files: [
      file("C:/projects/atlas/docs/importer-notes.md", "importer-notes.md", "What each file type needs and the checks so far", 30),
      file("C:/projects/atlas/src/importer.ts", "importer.ts", "The reader for CSV and JSON", 45),
      file("C:/projects/atlas/out/preview.html", "preview.html", "The first 50 rows as a table", 35),
      file("C:/projects/atlas/out/rows-without-date.xlsx", "rows-without-date.xlsx", "The 14 rows with no date", 26),
    ],
    watches: [
      { id: "w1", what: "Jordan's reply about the date format", kind: "chat", ref: null, since: ago(60 * 5), last_checked: ago(20), state: "open" },
      { id: "w2", what: "Review of pull request 42", kind: "pull_request", ref: "42", since: ago(60 * 28), last_checked: ago(20), state: "open" },
    ],
    sessions: [
      { id: "ses-1", account: "one", started_at: ago(70), ended_at: null, end_reason: null, live: true, can_resume: false },
      { id: "ses-0", account: "one", started_at: ago(60 * 26), ended_at: ago(60 * 20), end_reason: "parked", live: false, can_resume: true },
      { id: "ses-00", account: "two", started_at: ago(60 * 52), ended_at: ago(60 * 50), end_reason: "done", live: false, can_resume: false },
    ],
  });
  for (const [title, done] of [["Read CSV files", true], ["Read JSON files", true], ["Decide on rows without a date", false], ["Add the XML reader", false]] as const)
    add(mk(title, { parent_id: importer.task.id, category: "Platform", status: done ? "done" : "todo" }));

  const result = entry("result", "Alert rules are live in staging. Three rules fired once in the test, as expected.", 12);
  const alertsQuestion = entry("question", "Move the alert rules to production now, or wait for the Friday change window?", 6, {
    why: "Production changes on a Friday afternoon are rare here, but the rules only page the on-call person.",
    options: ["Move them now", "Wait for Friday"],
    context: "The rules only page the on-call person. Changes on a Friday afternoon are rare here, and the next window is Friday at 10:00.",
    recommend: "Wait for Friday",
  });
  const alerts = rec("Beacon alerts", "Observability", {
    work_state: "needs_you",
    stands: "Rules are live in staging. Waiting for your yes before production.",
    next_step: "Move the rules to production once you say yes.",
    session: "idle",
    entries: [
      entry("ask", "Set up alert rules for Beacon.", 60 * 50, { from_session: false, source: { id: "s2", kind: "chat", sender: "Jordan", received_at: ago(60 * 50), body: "We need paging rules for Beacon before the next release. Keep them quiet at night.", file_path: null } }),
      entry("decision", "Page only for errors that last more than five minutes.", 60 * 40, { why: "Short spikes cleared themselves in every earlier test.", from_session: false }),
      result,
      alertsQuestion,
    ],
    files: [file("C:/projects/beacon/alerts/rules.yaml", "rules.yaml", "The three alert rules", 12)],
    sessions: [{ id: "ses-2", account: "two", started_at: ago(90), ended_at: null, end_reason: null, live: true, can_resume: false }],
  });
  const guide = entry("guide", "Turn on cloud backups", 15, {
    steps: [
      { text: "Open the backup settings page.", cmd: null, link: "https://example.com/cloud/backups", done: true },
      { text: "Switch on daily backups for the Atlas database.", cmd: null, link: null, done: false },
      { text: "Run the check and look at the first backup.", cmd: "backup-check --all", link: null, done: false },
      { text: "Tell me when the check shows a green tick.", cmd: null, link: null, done: false },
    ],
  });
  const backups = rec("Turn on cloud backups", "Cloud", {
    work_state: "needs_you",
    stands: "The steps are ready for you.",
    next_step: "Do the four steps, then tick them.",
    session: "idle",
    entries: [entry("ask", "Turn on daily backups for the Atlas database.", 60 * 24, { from_session: false }), guide],
    sessions: [{ id: "ses-3", account: "one", started_at: ago(120), ended_at: null, end_reason: null, live: true, can_resume: false }],
  });
  const calculator = rec("Update the pricing calculator", "Pricing", {
    work_state: "running",
    stands: "Waiting for a key press in its terminal.",
    next_step: "Push the new rates once the terminal is answered.",
    session: "blocked",
    entries: [
      entry("ask", "Update the pricing calculator with the new rates.", 60 * 5, { from_session: false }),
      entry("progress", "Rates sheet read. 42 rates changed.", 30),
    ],
    sessions: [{ id: "ses-4", account: "two", started_at: ago(75), ended_at: null, end_reason: null, live: true, can_resume: false }],
  });
  const records: Rec[] = [
    importer,
    backups,
    calculator,
    rec("Beacon dashboard", "Platform", { stands: "Not started.", next_step: "Agree the first three charts with Jordan." }, { status: "todo" }),
    alerts,
    rec("Error tracking rollout", "Observability", {
      work_state: "parked",
      stands: "Staging is done. Production waits on the security review.",
      session: null,
      entries: [
        entry("ask", "Add error tracking to the Go services before the next release.", 60 * 24 * 9, { from_session: false, source: { id: "s3", kind: "email", sender: "Jordan", received_at: ago(60 * 24 * 9), body: "Can we get error tracking into the Go services before the next release? Staging first.", file_path: "C:/projects/observability/mail/jordan-error-tracking.eml" } }),
        entry("decision", "Use one tracking project per service, not one for everything.", 60 * 24 * 8, { why: "Alerts stay readable and each team sees only its own errors.", replaces: "x", replaced_body: "Send every service to a single project.", from_session: false }),
        entry("finding", "Reports from staging reach the on-call channel in under a minute.", 60 * 24 * 6, { why: "Sent ten test errors and timed each one." }),
      ],
      files: [file("C:/projects/observability/docs/rollout-checklist.md", "rollout-checklist.md", "Steps for staging and production", 60 * 24 * 6)],
    }),
    rec("Pricing proposal for Example Org", "Pricing", {
      work_state: "running",
      stands: "Draft is half written. Volumes are still missing.",
      next_step: "Fill in the volumes once Alex Morgan sends them.",
      session: "working",
      entries: [
        entry("ask", "Send the pricing proposal for Example Org by Friday.", 60 * 24 * 3, { from_session: false, source: { id: "s4", kind: "email", sender: "Alex Morgan", received_at: ago(60 * 24 * 3), body: "Please send the pricing proposal for Example Org by Friday. Three tiers is plenty.", file_path: "C:/projects/pricing/mail/alex-pricing-request.eml" } }),
        entry("decision", "Show three tiers, not five.", 60 * 24 * 3 - 30, { why: "Alex Morgan asked for a short proposal.", replaces: "x", replaced_body: "Show five tiers with a table for each.", from_session: false }),
        entry("finding", "Last year's volumes are 12% higher than the draft assumed.", 60 * 20, { why: "Compared the draft with the usage report." }),
      ],
      files: [file("C:/projects/pricing/draft-proposal.md", "draft-proposal.md", "The proposal so far", 60 * 5)],
      watches: [{ id: "w3", what: "Alex Morgan's volume numbers", kind: "email", ref: null, since: ago(60 * 24), last_checked: ago(30), state: "open" }],
    }),
    rec(
      "Rotate the access keys",
      "Cloud",
      {
        stands: "All keys rotated on account two.",
        entries: [
          entry("ask", "Rotate the access keys that are older than 90 days.", 60 * 24 * 5, { from_session: false }),
          entry("result", "All keys rotated on account two. The old ones are switched off.", 60 * 70),
        ],
        files: [file("C:/projects/cloud/key-rotation-log.md", "key-rotation-log.md", "Which keys changed and when", 60 * 70)],
      },
      { status: "done", completed_at: ago(60 * 70), updated_at: ago(60 * 70) },
    ),
    rec("Tidy the shared folder", "Admin", { work_state: "parked", stands: "Half of the old drafts moved to the archive." }),
    rec("Review the vendor list", "Admin", { work_state: "parked", on_hold: true, stands: "Paused until the new budget is known." }),
    rec("Old export script", "Admin", { stands: "Not needed any more." }, { status: "dropped" }),
    rec(
      "Set up the Atlas test data",
      "Platform",
      { stands: "Test data loaded in staging.", entries: [entry("result", "Test data is in staging. 1,200 sample rows.", 60 * 24 * 6)], archived: true },
      { status: "done", completed_at: ago(60 * 24 * 6), updated_at: ago(60 * 24 * 6) },
    ),
  ];

  // Drafts that wait for a yes: a Teams chat with two files the owner attaches, and an email.
  const teamsDraft = entry("draft", "Hi Jordan,\n\nThe Harbor test run finished this morning. **All 214 checks passed.**\n\nTwo things before we switch over:\n- the old address stays up until Friday\n- Priya checks the numbers on Monday\n\nDoes Thursday 10:00 work for you?", 4, {
    draft: {
      via: "teams",
      to: ["Jordan", "Priya"],
      where: "Harbor rollout chat",
      subject: null,
      files: [
        { path: "C:/projects/harbor/out/test-run.xlsx", name: "test-run.xlsx", exists: true },
        { path: "C:/projects/harbor/docs/switch-plan.pdf", name: "switch-plan.pdf", exists: true },
      ],
      files_by: "owner",
      about: "Test results and the date for the switch",
      stage: "review",
    },
  });
  const mailDraft = entry("draft", "Hi Sam,\n\nThe first Harbor report is ready. The short version is on page one.\n\nThank you,\nAlex", 18, {
    draft: { via: "email", to: ["Sam"], where: null, subject: "Harbor report, first version", files: [], files_by: "session", about: "Send the first report", stage: "review" },
  });
  records.push(
    rec("Harbor rollout", "Platform", {
      work_state: "needs_you",
      stands: "Tests passed. The note to Jordan is ready for you.",
      next_step: "Send the note, then agree the date.",
      session: "idle",
      entries: [entry("ask", "Get Harbor ready to switch over and tell Jordan.", 60 * 20, { from_session: false }), teamsDraft],
      sessions: [{ id: "ses-5", account: "one", started_at: ago(50), ended_at: null, end_reason: null, live: true, can_resume: false }],
    }),
    rec("Harbor first report", "Platform", {
      work_state: "needs_you",
      stands: "The report is written.",
      session: "idle",
      entries: [entry("ask", "Write the first Harbor report and send it to Sam.", 60 * 8, { from_session: false }), mailDraft],
    }),
    rec("Harbor onboarding guide", "Admin", { stands: null }, { status: "todo" }),
    rec("Harbor access list", "Admin", { starting: true }, { status: "todo" }),
    rec("Harbor cost summary", "Admin", { start_error: "Claude was not found. Set its path in Settings." }, { status: "todo" }),
  );

  // A result with every part.
  result.report = {
    outcome: "partly",
    did: ["Wrote the three alert rules", "Ran a test in staging"],
    check: ["Look at how often the disk rule fired", "Say when production may change"],
    links: [{ title: "Test run", url: "https://example.com/beacon/test-run" }],
    files: [
      { path: "C:/projects/beacon/alerts/rules.yaml", name: "rules.yaml", exists: true },
      { path: "C:/projects/beacon/alerts/old-rules.yaml", name: "old-rules.yaml", exists: false },
    ],
  };
  // One question that was already explained.
  question.explain = {
    about: "You asked for a program that moves the Atlas export files into the new database. Most rows are in.",
    question: "14 old rows have no date. Should they go in anyway, or be left out?",
    why_now: "The totals Alex Morgan sees today change with the answer.",
    options: [
      { name: "Keep them", happens: "All rows go in, with the date left empty.", good: "Totals match the old system.", bad: "Reports by month will not show them." },
      { name: "Skip them", happens: "The 14 rows stay out and are listed in a file.", good: "Every row has a date.", bad: "Totals will be a little lower." },
    ],
    suggestion: "Keep them. It is easier to hide rows later than to find them again.",
    words: [{ word: "Export", meaning: "A file of data saved out of the old system." }],
  };
  const DAY = 60 * 24;
  for (const r of records) r.task.updated_at = r.task.status === "done" ? r.task.updated_at : ago(Math.floor(Math.random() * 200) + 5);
  const byTitle = (t: string) => records.find((r) => r.task.title === t)!;
  byTitle("Tidy the shared folder").task.updated_at = ago(12 * DAY);
  byTitle("Review the vendor list").task.updated_at = ago(3 * DAY);
  byTitle("Old export script").task.updated_at = ago(2 * DAY);
  byTitle("Error tracking rollout").task.updated_at = ago(6 * DAY);

  const waiting = (kind: NeedsYou["kind"], r: Rec, e: RecordEntry | null, over: Partial<NeedsYou> = {}): NeedsYou => ({
    kind,
    entry_id: e?.id ?? `session:${r.task.id}`,
    task_id: r.task.id,
    slug: r.slug,
    space: r.space,
    title: r.task.title,
    body: e?.body ?? "",
    options: e?.options ?? [],
    context: e?.context ?? null,
    recommend: e?.recommend ?? null,
    steps: e?.steps ?? [],
    created_at: e?.created_at ?? ago(8),
    draft: e?.draft ?? null,
    report: e?.report ?? null,
    explained: !!e?.explain,
    ...over,
  });
  const needsYou: NeedsYou[] = [
    waiting("question", importer, question),
    waiting("question", alerts, alertsQuestion),
    waiting("result", alerts, result),
    waiting("guide", backups, guide),
    waiting("session", calculator, null, { body: "The session is waiting for you in its terminal.", created_at: ago(9) }),
    waiting("draft", records.find((r) => r.task.title === "Harbor rollout")!, teamsDraft),
    waiting("draft", records.find((r) => r.task.title === "Harbor first report")!, mailDraft),
  ];

  const find = (ref: string) => records.find((r) => r.task.id === ref || r.slug === ref);

  // Things the front desks hand over: a suggested task, achievements, and when Check for updates last ran.
  const day = (back: number) => new Date(Date.now() - back * 86_400_000).toISOString().slice(0, 10);
  const achievement = (over: Partial<Achievement>): Achievement => ({
    id: nid("ach"),
    goal_id: null,
    goal_title: null,
    title: "",
    summary: "",
    background: "",
    did: "",
    value: "",
    helped: "",
    metrics: [],
    links: [],
    started_on: null,
    happened_on: day(1),
    status: "kept",
    tasks: [],
    ...over,
  });
  const taskRef = (r: Rec) => ({ slug: r.slug, title: r.task.title });
  const pricing = records.find((r) => r.slug.startsWith("pricing"))!;
  const keys = records.find((r) => r.slug.startsWith("rotate"))!;
  const tracking = records.find((r) => r.slug.startsWith("error-tracking"))!;
  const goalTask = (r: Rec) => ({ slug: r.slug, title: r.task.title, status: r.task.status });
  const goals: Goal[] = [
    { id: nid("goal"), title: "Atlas data move", aim: "Get the Atlas export into the new database, with checks the team trusts.", state: "active", started_on: day(12), finished_on: null, tasks: [goalTask(importer)], wins: 2 },
    { id: nid("goal"), title: "Beacon status dashboard", aim: "One page the on-call person can read in ten seconds.", state: "suggested", started_on: day(1), finished_on: null, tasks: [goalTask(alerts)], wins: 0 },
  ];
  const extra = {
    lastChecked: ago(95) as string | null,
    /** Filled by mockSchedules. */
    schedules: [] as Schedule[],
    /** Filled by mockListeners. */
    listeners: [] as Watcher[],
    suggestions: [
      {
        id: nid("sug"),
        space: "Pricing",
        title: "Send Alex Morgan the volume numbers",
        body: "Alex Morgan asks for last year's volumes so the proposal can be finished.\nHe needs them before Friday.",
        sender: "Alex Morgan",
        source_kind: "email",
        created_at: ago(40),
      },
    ] as Suggestion[],
    goals,
    achievements: [
      achievement({
        title: "Rotated every old access key in one day",
        summary: "Some access keys were more than 90 days old and nobody owned the job. All of them were replaced in one day, and the log shows who changed what.",
        background: "Some keys were more than 90 days old and nobody owned the job.",
        did: "Listed every key and its age\nReplaced the old ones, one service at a time\nSwitched the old keys off and wrote the log",
        value: "No key is older than 90 days now, and the log shows who changed what.",
        helped: "The cloud team and the security reviewers",
        metrics: [
          { label: "Keys replaced", value: 38, unit: "keys", before: null, note: "All of them in one day" },
          { label: "Oldest key", value: 12, unit: "days old", before: 212, note: "" },
        ],
        links: [{ title: "Rotation log", url: "https://example.com/cloud/key-rotation-log" }],
        started_on: day(5),
        happened_on: day(2),
        tasks: [taskRef(keys)],
      }),
      achievement({
        title: "Error tracking live in staging",
        summary: "Errors in the Go services were found only when a customer called. Every error now reaches the on-call channel within a minute.",
        background: "Errors in the Go services were found only when a customer called.",
        did: "Added error tracking to each Go service\nTagged every release so an error points to its build\nSent ten test errors and timed each one",
        value: "Every error now reaches the on-call channel in under a minute.",
        helped: "The on-call team",
        metrics: [{ label: "Time to see an error", value: 1, unit: "minutes", before: 240, note: "Before: when a customer called" }],
        started_on: day(14),
        happened_on: day(9),
        tasks: [taskRef(tracking)],
      }),
      achievement({
        title: "Pricing proposal cut from five tiers to three",
        summary: "The first draft was long and hard to compare. The short version can be read in one sitting.",
        background: "The first draft was long and hard to compare.",
        did: "Merged the two middle tiers\nWrote one table instead of five",
        value: "Alex Morgan can read it in one sitting and decide.",
        helped: "Alex Morgan",
        started_on: day(24),
        happened_on: day(21),
        tasks: [taskRef(pricing)],
      }),
      achievement({
        title: "Atlas importer reads CSV and JSON",
        summary: "The Atlas export had no way into the new database. The importer now reads the two main formats and lists the rows it could not use.",
        background: "The Atlas export had no way into the new database.",
        did: "Built readers for CSV and JSON\nListed the 14 rows with no date for a decision",
        value: "1,180 rows pass the checks and the 14 odd ones are listed.",
        helped: "The data team",
        metrics: [{ label: "Rows passing the checks", value: 1180, unit: "rows", before: null, note: "" }],
        started_on: day(3),
        happened_on: day(0),
        status: "suggested",
        tasks: [taskRef(importer)],
      }),
    ] as Achievement[],
  };
  const changed = () => mockEmitter.emit("record-changed", null);

  const lastWorked = (r: Rec): string => [r.task.updated_at, ...r.entries.map((e) => e.created_at)].reduce((x, y) => (Date.parse(y) > Date.parse(x) ? y : x));
  const lifeOf = (r: Rec): Life => {
    if (r.task.status === "done") return "done";
    if (r.task.status === "dropped") return "dropped";
    if (r.on_hold) return "on_hold";
    if (r.entries.some((e) => e.kind === "question" && !e.answered) || r.session === "blocked" || r.watches.some((w) => w.state === "open")) return "waiting";
    if (r.session !== null || Date.now() - Date.parse(lastWorked(r)) <= 7 * 86_400_000) return "active";
    return "abandoned";
  };
  const stepsOf = (r: Rec) => {
    const kids = tasks.filter((t) => t.parent_id === r.task.id && t.status !== "dropped");
    return { steps_done: kids.filter((k) => k.status === "done").length, steps_total: kids.length };
  };
  const homeTask = (r: Rec): HomeTask => ({
    id: r.task.id,
    slug: r.slug,
    title: r.task.title,
    status: r.task.status,
    work_state: r.work_state,
    stands: r.stands,
    next_step: r.next_step,
    updated_at: r.task.updated_at,
    session: r.session,
    waiting_on: r.watches.filter((w) => w.state === "open").map((w) => w.what),
    open_questions: r.entries.filter((e) => e.kind === "question" && !e.answered).length,
    life: lifeOf(r),
    on_hold: r.on_hold,
    blocked: r.session === "blocked",
    last_result: r.entries.filter((e) => e.kind === "result").pop()?.body.slice(0, 120) ?? null,
    ...stepsOf(r),
    starting: r.starting ?? false,
    start_error: r.start_error ?? null,
  });
  /** The latest result, else the latest progress lines, newest first (at most three). */
  const summaryOf = (r: Rec): string[] => {
    const newestFirst = (kinds: string[]) => r.entries.filter((e) => kinds.includes(e.kind)).sort((a, b) => b.created_at.localeCompare(a.created_at));
    const results = newestFirst(["result"]);
    if (results.length) return [results[0].body];
    return newestFirst(["progress", "finding"]).slice(0, 3).map((e) => e.body);
  };
  const drop = (entryId: string) => {
    const i = needsYou.findIndex((x) => x.entry_id === entryId);
    if (i >= 0) needsYou.splice(i, 1);
  };

  /** The tasks a front desk handed off that are worth a look now; an idle task with nothing new is left out. */
  const deskTasks = (slugs: string[]): DeskTask[] => {
    const out: DeskTask[] = [];
    for (const slug of slugs) {
      const r = find(slug);
      if (!r || r.archived || r.task.status === "done" || r.task.status === "dropped") continue;
      const base = { task_id: r.task.id, slug: r.slug, title: r.task.title, space: r.space };
      const question = r.entries.find((e) => e.kind === "question" && !e.answered);
      const unseen = needsYou.find((x) => x.task_id === r.task.id && (x.kind === "result" || x.kind === "guide"));
      if (question) out.push({ ...base, state: "needs_you", entry_id: question.id });
      else if (r.session === "blocked") out.push({ ...base, state: "needs_you", entry_id: null });
      else if (unseen) out.push({ ...base, state: "result", entry_id: unseen.entry_id });
      else if (r.session === "working" || r.session === "starting") out.push({ ...base, state: "running", entry_id: null });
    }
    return out;
  };

  const switchOne = (r: Rec, live: SessionInfo, account: string): string => {
    if (live.account === account) return `Already on ${account || "standard"}.`;
    if (r.session === "working" || r.session === "starting") throw "It is working; switch when it is idle.";
    live.account = account;
    changed();
    return `Moved ${r.task.title} to ${account || "standard"}.`;
  };

  return {
    records,
    find,
    deskTasks,
    extra,
    notifyChanged: changed,
    /** Adds the suggested task (returns its slug) or dismisses it (returns null). */
    async suggestionDecide(sid: string, add: boolean): Promise<string | null> {
      await wait();
      const i = extra.suggestions.findIndex((x) => x.id === sid);
      if (i < 0) throw "That suggestion is gone.";
      const [sug] = extra.suggestions.splice(i, 1);
      let slug: string | null = null;
      if (add) {
        const r = rec(sug.title, SPACES.includes(sug.space) ? sug.space : "Admin", { stands: "Not started.", entries: [entry("ask", sug.body, 0, { from_session: false })] }, { status: "todo" });
        records.push(r);
        slug = r.slug;
      }
      changed();
      return slug;
    },
    /** Adds a report from a task, as a session would. */
    report(ref: string, body: string): RecordEntry | null {
      const r = find(ref);
      if (!r) return null;
      const e = entry("result", body, 0);
      r.entries.push(e);
      r.task.updated_at = now();
      changed();
      return e;
    },
    async recordHome(): Promise<Home> {
      await wait();
      return {
        needs_you: needsYou.slice(),
        spaces: SPACES.map((name) => ({ id: `space-${name.toLowerCase()}`, name, tasks: records.filter((r) => r.space === name && !r.archived).map(homeTask) })),
        herdr_up: true,
        last_checked: extra.lastChecked,
        suggestions: extra.suggestions.slice(),
        achievements_waiting: extra.achievements.filter((a) => a.status === "suggested").length + extra.goals.filter((g) => g.state === "suggested").length,
        counts: records.reduce<Record<Life, number>>((c, r) => ((c[lifeOf(r)] += 1), c), { active: 0, waiting: 0, on_hold: 0, done: 0, abandoned: 0, dropped: 0 }),
        archived: records.filter((r) => r.archived).length,
        schedule_suggestions: extra.schedules.filter((s) => s.state === "suggested"),
        listener_suggestions: extra.listeners.filter((l) => l.state === "suggested"),
      };
    },
    async recordTask(ref: string): Promise<TaskPage> {
      await wait();
      const r = find(ref);
      if (!r) throw "No task matches that.";
      return {
        task: { ...r.task },
        slug: r.slug,
        space: r.space,
        work_state: r.work_state,
        stands: r.stands,
        next_step: r.next_step,
        question: r.entries.find((e) => e.kind === "question" && !e.answered) ?? null,
        entries: r.entries.slice().sort((a, b) => a.created_at.localeCompare(b.created_at)),
        files: r.files.slice(),
        watches: r.watches.slice(),
        sessions: r.sessions.slice(),
        subtasks: tasks.filter((t) => t.parent_id === r.task.id && t.status !== "dropped").map((t) => ({ ...t })),
        life: lifeOf(r),
        on_hold: r.on_hold,
        archived: r.archived,
        blocked: r.session === "blocked",
        summary: summaryOf(r),
        draft: r.entries.find((e) => e.kind === "draft" && e.draft?.stage !== "done") ?? null,
        starting: r.starting ?? false,
        start_error: r.start_error ?? null,
      };
    },
    async recordAnswer(questionId: string, text: string) {
      await wait();
      if (!text.trim()) throw "Type an answer first.";
      const r = records.find((x) => x.entries.some((e) => e.id === questionId));
      const q = r?.entries.find((e) => e.id === questionId);
      if (!r || !q) throw "That question is no longer open.";
      q.answered = true;
      r.entries.push(entry("answer", text.trim(), 0, { answer_to: q.id, from_session: false }));
      if (r.work_state === "needs_you") r.work_state = "running";
      r.session = "working";
      drop(questionId);
      changed();
    },
    async draftDecide(entryId: string, action: DraftAction, text?: string) {
      await wait();
      const r = records.find((x) => x.entries.some((e) => e.id === entryId));
      const e = r?.entries.find((x) => x.id === entryId);
      if (!r || !e?.draft || e.draft.stage === "done") throw "That draft is no longer open.";
      const info: DraftInfo = e.draft;
      const attachNext = action === "send" && info.files_by === "owner" && info.files.length > 0;
      if (action === "send" && text) e.body = text;
      e.draft = { ...info, stage: attachNext ? "attach" : "done" };
      const item = needsYou.find((x) => x.entry_id === entryId);
      if (item) Object.assign(item, { draft: e.draft, body: e.body });
      if (!attachNext) {
        e.answered = true;
        r.work_state = "running";
        r.session = "working";
        drop(entryId);
      }
      changed();
    },
    async questionExplain(entryId: string, again: boolean): Promise<Explanation> {
      const e = records.flatMap((x) => x.entries).find((x) => x.id === entryId);
      if (!e) throw "That question is no longer there.";
      if (e.explain && !again) return e.explain;
      await wait(1200);
      e.explain = {
        about: `This task is about: ${e.body.split("\n")[0]}`,
        question: "Is it fine to go on as written?",
        why_now: "The work waits until you answer.",
        options: (e.options.length ? e.options : ["Yes", "No"]).map((name) => ({ name, happens: "The task goes on from there.", good: "", bad: "" })),
        suggestion: e.recommend ?? "The material does not tell.",
        words: [],
      };
      return e.explain;
    },
    async recordSeen(entryId: string) {
      drop(entryId);
      changed();
    },
    /** Takes Needs you cards off the list; the session keeps working, and a dismissed question is not asked again. */
    async needsDismiss(entryIds: string[]) {
      for (const id of entryIds) drop(id);
      changed();
    },
    /** Moves a task's idle session to another login. Returns one plain line. */
    async taskSwitchAccount(taskId: string, account: string): Promise<string> {
      await wait(900);
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      const live = r.sessions.find((s) => s.live);
      if (!live) throw "This task has no open session to move.";
      return switchOne(r, live, account);
    },
    /** Moves every idle session that is on another login. One line each. */
    async sessionsSwitchAll(account: string): Promise<string[]> {
      await wait(1200);
      const out: string[] = [];
      for (const r of records) {
        const live = r.sessions.find((s) => s.live);
        if (!live || live.account === account) continue;
        try {
          out.push(switchOne(r, live, account));
        } catch (e) {
          out.push(`${r.task.title}: ${String(e)}`);
        }
      }
      if (out.length === 0) out.push("No idle session is on another login.");
      return out;
    },
    async recordOverview(): Promise<OverviewTask[]> {
      await wait();
      return records.map((r) => ({
        id: r.task.id,
        slug: r.slug,
        title: r.task.title,
        space: r.space,
        life: lifeOf(r),
        archived: r.archived,
        stands: r.stands,
        last_worked_at: lastWorked(r),
        created_at: r.task.created_at,
        starting: r.starting ?? false,
        start_error: r.start_error ?? null,
      }));
    },
    async recordArchive(taskId: string, archived: boolean) {
      await wait();
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      r.archived = archived;
      changed();
    },
    async recordHold(taskId: string, on: boolean) {
      await wait();
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      r.on_hold = on;
      // Holding parks a session that is only waiting.
      if (on && r.session === "idle" && !r.entries.some((e) => e.kind === "question" && !e.answered)) {
        r.session = null;
        r.work_state = "parked";
      }
      changed();
    },
    /** The owner's message straight to a task. */
    async recordTell(taskId: string, text: string): Promise<string> {
      await wait();
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      if (!text.trim()) throw "Type a message first.";
      r.entries.push(entry("ask", text.trim(), 0, { from_session: false }));
      r.task.updated_at = now();
      const live = r.session === "working" || r.session === "idle" || r.session === "starting";
      if (!live && r.session !== "blocked") {
        r.session = "starting";
        r.work_state = "running";
      }
      changed();
      return live ? "nudged" : "opened";
    },
    async guideTick(entryId: string, index: number, done: boolean) {
      await wait(30);
      const r = records.find((x) => x.entries.some((e) => e.id === entryId));
      const g = r?.entries.find((e) => e.id === entryId);
      const step = g?.steps[index];
      if (!r || !g || !step) throw "That step is gone.";
      step.done = done;
      if (g.steps.every((st) => st.done)) {
        r.entries.push(entry("ask", `The owner finished the steps in "${g.body}".`, 0, { from_session: false }));
        r.work_state = "running";
        r.session = "working";
        // Let the last tick show before the card leaves the list.
        setTimeout(() => (drop(entryId), changed()), 900);
      }
      changed();
    },
    async sessionScreen(taskId: string): Promise<string> {
      await wait(80);
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      return [
        "  Read(C:/projects/pricing/rates.xlsx)",
        "  Edit(C:/projects/pricing/calculator.ts)",
        "  Updated 42 rates",
        "",
        "  Bash(git push origin pricing-rates)",
        "",
        "  Do you want to run this command?",
        "  > 1. Yes",
        "    2. No",
      ].join("\n");
    },
    async sessionReply(taskId: string, how: SessionReply, text?: string) {
      await wait(80);
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      if (how === "type" && !text?.trim()) throw "Type a reply first.";
      if (how === "focus") return;
      r.session = "working";
      r.work_state = "running";
      drop(`session:${r.task.id}`);
      changed();
    },
    async recordSession(taskId: string, action: SessionAction, sessionId?: string): Promise<string> {
      await wait(200);
      const r = find(taskId);
      if (!r) throw "No task matches that.";
      if (action === "resume") {
        const earlier = r.sessions.find((s) => s.id === sessionId);
        if (!earlier?.can_resume) throw "That conversation can not be reopened.";
        r.work_state = "running";
        r.session = "starting";
        r.task.updated_at = now();
        changed();
        return `Reopened the earlier conversation for ${r.slug}.`;
      }
      r.starting = false;
      r.start_error = null;
      if (action === "open") {
        if (r.task.status === "todo") r.task.status = "in_progress";
        r.work_state = "running";
        r.session = "starting";
      } else if (action === "park") {
        r.work_state = "parked";
        r.session = null;
      } else {
        r.task.status = action === "done" ? "done" : "dropped";
        r.task.completed_at = action === "done" ? now() : null;
        r.session = null;
      }
      r.task.updated_at = now();
      changed();
      return { open: `Session opened for ${r.slug}.`, park: `Parked ${r.slug}.`, done: `Closed ${r.slug} as done.`, drop: `Dropped ${r.slug}.` }[action];
    },
  };
}

// ---------- front desks ----------

const desks: Desk[] = [];
const events = new Map<string, DeskEvent[]>();
let seq = 100;
const timers = new Map<string, ReturnType<typeof setTimeout>[]>();

type Body<K extends DeskEvent["kind"]> = Extract<DeskEvent, { kind: K }>["body"];
function push<K extends DeskEvent["kind"]>(deskId: string, kind: K, body: Body<K>, opts: { emit?: boolean; at?: string } = {}) {
  const stored = kind !== "delta" && kind !== "status";
  const e = { desk_id: deskId, seq: stored ? ++seq : 0, kind, body, created_at: opts.at ?? now() } as DeskEvent;
  if (stored) events.get(deskId)?.push(e);
  if (opts.emit !== false) mockEmitter.emit("desk-event", e);
  const d = desks.find((x) => x.id === deskId);
  if (d) {
    if (kind === "user") d.preview = (body as Body<"user">).text;
    if (kind === "assistant") {
      const t = (body as Body<"assistant">).content.find((b) => b.type === "text");
      if (t?.type === "text") d.preview = t.text.split("\n")[0];
    }
    if (kind === "status") {
      const s = (body as Body<"status">).state;
      d.state = s === "working" || s === "starting" ? "working" : s === "stopped" ? "stopped" : events.get(deskId)?.some(isPending) ? "needs_you" : "idle";
    }
    if (kind === "permission") d.state = "needs_you";
    // An update the owner has not seen yet; deskSeen clears it.
    if (kind === "update" && d.state !== "working") d.state = "needs_you";
  }
  return e;
}
function isPending(e: DeskEvent, _i?: number, all?: DeskEvent[]): boolean {
  if (e.kind !== "permission") return false;
  const list = all ?? events.get(e.desk_id) ?? [];
  return !list.some((x) => x.kind === "permission_done" && x.body.id === e.body.id);
}

function makeDesk(id: string, name: string, account: string, minAgo: number): Desk {
  const d: Desk = { id, name, account, state: "idle", created_at: ago(minAgo + 30), last_used_at: ago(minAgo), preview: "", tasks: [], in_terminal: false };
  desks.push(d);
  events.set(id, []);
  return d;
}

const tool = (id: string, command: string): DeskBlock => ({ type: "tool_use", id, name: "Bash", input: { command, description: "Pass it on" } });

type MockRecord = ReturnType<typeof makeRecord>;

/** Which tasks each made-up front desk handed off. */
const DESK_TASKS: Record<string, string[]> = {
  "desk-1": ["atlas-importer", "beacon-alerts", "pricing-proposal-for-example-org"],
  "desk-3": ["update-the-pricing-calculator", "turn-on-cloud-backups"],
};

function seedDesks(record: MockRecord) {
  const importer = record.find("atlas-importer")!;
  const question = importer.entries.find((e) => e.kind === "question")!;
  const a = makeDesk("desk-1", "Alex's importer ask", "one", 8);
  const h = (min: number) => ({ emit: false, at: ago(min) });
  push(a.id, "user", { text: "Alex Morgan asks: can we have the importer numbers by 4 today?" }, h(14));
  push(a.id, "assistant", { content: [{ type: "text", text: "Let me find the task." }, { type: "tool_use", id: "tu-1", name: "Bash", input: { command: "unpack find importer" } }] }, h(14));
  push(a.id, "tool_result", { tool_use_id: "tu-1", text: "atlas-importer  Platform › Atlas importer  running", is_error: false }, h(14));
  push(a.id, "assistant", { content: [tool("tu-2", 'unpack tell atlas-importer "Alex Morgan wants the importer numbers by 4 today."')] }, h(14));
  push(a.id, "tool_result", { tool_use_id: "tu-2", text: "Recorded for Platform › Atlas importer. Handed over to the running session.", is_error: false }, h(14));
  push(a.id, "assistant", { content: [{ type: "text", text: "Passed on to **Atlas importer**. The session is working on it and I'll show you the numbers when they come back." }] }, h(13));
  push(a.id, "result", { is_error: false, duration_ms: 8200 }, h(13));
  push(a.id, "update", { task_id: importer.task.id, slug: importer.slug, space: "Platform", title: importer.task.title, entry_id: question.id, entry_kind: "question", body: question.body }, h(10));
  push(a.id, "user", { text: "Check the format guide on the web first." }, h(9));
  const alerts = record.find("beacon-alerts")!;
  const aq = alerts.entries.find((e) => e.kind === "question")!;
  push(a.id, "update", { task_id: alerts.task.id, slug: alerts.slug, space: "Observability", title: alerts.task.title, entry_id: aq.id, entry_kind: "question", body: aq.body, options: aq.options }, h(8.5));
  push(a.id, "permission", { id: "perm-1", tool: "WebFetch", input: { url: "https://example.com/atlas-format", prompt: "What does the guide say about empty dates?" } }, h(8));
  a.state = "needs_you";
  a.preview = "Wants to use WebFetch";

  const b = makeDesk("desk-2", "Morning updates", "one", 180);
  push(b.id, "user", { text: CHECK_FOR_UPDATES }, h(185));
  push(b.id, "assistant", { content: [{ type: "tool_use", id: "tu-3", name: "Bash", input: { command: "unpack watch list" } }] }, h(185));
  push(b.id, "tool_result", { tool_use_id: "tu-3", text: "w1  Jordan's reply about the date format  person_reply  open\nw2  Review of pull request 42  pull_request  open", is_error: false }, h(185));
  push(b.id, "assistant", {
    content: [{ type: "text", text: "**Passed on**\n- Jordan's note on the alert names, to Beacon alerts.\n\n**Needs your yes**\n- Alex Morgan asks for a pricing call on Friday.\n\n**Looks like a new task**\n- \"Send Jordan the dashboard sketch\" (email). Say yes and I'll add it to Platform.\n\n**Still quiet**\n- Review of pull request 42\n- Jordan's reply about the date format" }],
  }, h(184));
  push(b.id, "result", { is_error: false, duration_ms: 41_000 }, h(184));
  push(b.id, "user", { text: "New on Teams:\n- Jordan, Harbor rollout chat, 10:12: Can we move the switch to Friday?", scheduled: "Teams from Jordan and Priya", listener: true }, h(182));
  push(b.id, "assistant", { content: [{ type: "text", text: "Passed to **Harbor rollout**." }] }, h(182));
  push(b.id, "result", { is_error: false, duration_ms: 6000 }, h(182));

  const c = makeDesk("desk-3", "Pricing questions", "two", 60 * 26);
  push(c.id, "user", { text: "Where is the pricing proposal?" }, h(60 * 26));
  push(c.id, "assistant", { content: [{ type: "text", text: "It is in **Pricing › Pricing proposal for Example Org**. The draft is half written; it waits on Alex Morgan's volume numbers." }] }, h(60 * 26));
  push(c.id, "result", { is_error: false, duration_ms: 5200 }, h(60 * 26));

  seedLongDesk();

  // The Harbor draft, in the newest desk's chat.
  const harbor = record.find("harbor-rollout")!;
  const d = harbor.entries.find((e) => e.kind === "draft")!;
  push(a.id, "update", { task_id: harbor.task.id, slug: harbor.slug, space: "Platform", title: harbor.task.title, entry_id: d.id, entry_kind: "draft", body: d.body, draft: d.draft }, h(8.2));
  a.state = "needs_you";
  a.preview = "Wants to use WebFetch";
}

/** About 3,000 events: a schedule that ran all week, with the owner's own turns in between. */
function seedLongDesk() {
  const desk = makeDesk("desk-4", "Watching Harbor", "one", 45);
  const total = 750;
  for (let i = 0; i < total; i++) {
    const at = { emit: false, at: ago(45 + (total - i) * 5) };
    const own = i % 60 === 30;
    const use = `long-${i}`;
    push(desk.id, "user", own ? { text: `What changed for Harbor since run ${i}?` } : { text: "Look for anything new about Harbor.", scheduled: "5 minute check" }, at);
    push(desk.id, "assistant", { content: [{ type: "tool_use", id: use, name: "Bash", input: { command: "unpack watch list" } }] }, at);
    push(desk.id, "tool_result", { tool_use_id: use, text: i === total - 2 ? "Harbor log line: all checks passed.\n".repeat(120) : "Nothing new.", is_error: false }, at);
    push(desk.id, "assistant", { content: [{ type: "text", text: own ? "Only the test run: **214 checks passed**." : `Run ${i + 1}: nothing new.` }] }, at);
  }
  desk.state = "idle";
}

const FINAL = `Done. Here is where it stands:

| File type | Rows | Checks |
|---|---:|---|
| CSV | 940 | Pass |
| JSON | 240 | Pass |

The session will reply with the totals. The rows without a date are skipped by this line:

\`\`\`ts
if (!row.date) skipped.push(row.id);
\`\`\`

The notes are in C:/projects/atlas/docs/importer-notes.md.`;

/** The first line, at most 40 characters; "Check for updates" gives "Updates, 11 Dec". */
export function deskNameFrom(text: string, at: Date = new Date()): string {
  if (text.trim() === CHECK_FOR_UPDATES) return `Updates, ${at.getDate()} ${at.toLocaleString("en-GB", { month: "short" })}`;
  const line = text.split("\n").find((l) => l.trim())?.trim() ?? "";
  return line.length > 40 ? line.slice(0, 40).trimEnd() : line;
}

function chunks(text: string, size: number): string[] {
  const out: string[] = [];
  for (let i = 0; i < text.length; i += size) out.push(text.slice(i, i + size));
  return out;
}

export function makeDeskApi(record: MockRecord) {
  seedDesks(record);
  const later = (deskId: string, ms: number, fn: () => void) => {
    const t = setTimeout(fn, ms);
    timers.set(deskId, [...(timers.get(deskId) ?? []), t]);
  };
  return {
    async deskList(): Promise<Desk[]> {
      await wait();
      return desks
        .slice()
        .sort((a, b) => b.last_used_at.localeCompare(a.last_used_at))
        .map((d) => ({ ...d, tasks: record.deskTasks(DESK_TASKS[d.id] ?? []) }));
    },
    /** Names and order of the open desks, newest first, for the schedule mock. */
    desksNow(): { id: string; name: string; last_used_at: string }[] {
      return desks.slice().sort((a, b) => b.last_used_at.localeCompare(a.last_used_at)).map((d) => ({ id: d.id, name: d.name, last_used_at: d.last_used_at }));
    },
    async deskCreate(name?: string, account?: string): Promise<Desk> {
      await wait();
      let i = desks.length + 1;
      while (desks.some((d) => d.name === `Front desk ${i}`)) i++;
      return { ...makeDesk(nid("desk"), name?.trim() || `Front desk ${i}`, account ?? "one", 0) };
    },
    async deskRename(id: string, name: string) {
      const d = desks.find((x) => x.id === id);
      if (!d) throw "That front desk is closed.";
      if (!name.trim()) throw "Give it a name.";
      d.name = name.trim();
    },
    async deskClose(id: string) {
      for (const t of timers.get(id) ?? []) clearTimeout(t);
      const i = desks.findIndex((x) => x.id === id);
      if (i >= 0) desks.splice(i, 1);
    },
    async deskHistory(id: string, before?: number, limit = 150): Promise<DeskPage> {
      await wait(150);
      const all = (events.get(id) ?? []).filter((e) => before === undefined || e.seq < before);
      let from = Math.max(0, all.length - limit);
      // Never start in the middle of an answer.
      while (from > 0 && all.length - from < 400 && all[from].kind !== "user" && all[from].kind !== "update") from--;
      const page = all.slice(from).map((e): DeskEvent => (e.kind === "tool_result" && e.body.text.length > 2000 ? { ...e, body: { ...e.body, text: e.body.text.slice(0, 2000), cut: true } } : e));
      return { events: page, more: from > 0 };
    },
    async deskEventFull(at: number): Promise<DeskEvent> {
      await wait(80);
      const e = [...events.values()].flat().find((x) => x.seq === at);
      if (!e) throw "That event is gone.";
      return e;
    },
    /** `scheduled` is the title of the schedule that sends it; the turn is then marked in the chat. */
    async deskSend(id: string, text: string, scheduled?: string) {
      const d = desks.find((x) => x.id === id);
      if (!d) throw "That front desk is closed.";
      if (!text.trim()) return;
      if (d.in_terminal) throw "This front desk is open in Herdr. Bring it back to chat here.";
      if (d.state === "working") throw "The front desk is still answering. Stop it or wait.";
      d.last_used_at = now();
      // As the back end does: a desk still called "Front desk N" is named from its first message.
      if (/^Front desk \d+$/.test(d.name) && !events.get(id)?.some((e) => e.kind === "user")) d.name = deskNameFrom(text);
      if (text.trim() === CHECK_FOR_UPDATES) record.extra.lastChecked = now();
      push(id, "user", scheduled ? { text, scheduled } : { text });
      push(id, "status", { state: "working" });
      const first = "Let me pass that on to the Atlas importer task.";
      const short = text.length > 60 ? `${text.slice(0, 57)}...` : text;
      let t = 250;
      for (const c of chunks(first, 6)) later(id, (t += 45), () => push(id, "delta", { text: c }));
      later(id, (t += 120), () => push(id, "assistant", { content: [{ type: "text", text: first }, tool("tu-" + seq, `unpack tell atlas-importer "${short.replace(/"/g, "'")}"`)] }));
      later(id, (t += 350), () => {
        const last = events.get(id)!.filter((e) => e.kind === "assistant").pop()!;
        const use = last.kind === "assistant" ? last.body.content.find((b) => b.type === "tool_use") : undefined;
        push(id, "tool_result", { tool_use_id: use?.type === "tool_use" ? use.id : "", text: "Recorded for Platform › Atlas importer. Handed over to the running session.", is_error: false });
      });
      for (const c of chunks(FINAL, 14)) later(id, (t += 25), () => push(id, "delta", { text: c }));
      later(id, (t += 120), () => push(id, "assistant", { content: [{ type: "text", text: FINAL }] }));
      later(id, (t += 40), () => push(id, "result", { is_error: false, duration_ms: t }));
      later(id, (t += 10), () => push(id, "status", { state: "idle" }));
      later(id, t + 3000, () => {
        const body = "Totals for Alex Morgan: 1,180 rows read, 14 skipped for a missing date. The numbers are in C:/projects/atlas/docs/importer-notes.md.";
        const e = record.report("atlas-importer", body);
        const u: UpdateBody = { task_id: record.find("atlas-importer")?.task.id ?? "", slug: "atlas-importer", space: "Platform", title: "Atlas importer", entry_id: e?.id ?? nid("e"), entry_kind: "report", body };
        push(id, "update", u);
      });
    },
    async deskSetAccount(id: string, account: string): Promise<Desk> {
      await wait(200);
      const d = desks.find((x) => x.id === id);
      if (!d) throw "That front desk is closed.";
      if (d.state === "working") throw "Wait until the front desk finishes, then switch.";
      if (d.in_terminal) throw "Close it in Herdr first.";
      d.account = account;
      return { ...d, tasks: record.deskTasks(DESK_TASKS[d.id] ?? []) };
    },
    async deskTerminal(id: string, open: boolean) {
      await wait(120);
      const d = desks.find((x) => x.id === id);
      if (!d) throw "That front desk is closed.";
      d.in_terminal = open;
    },
    async deskStop(id: string) {
      for (const t of timers.get(id) ?? []) clearTimeout(t);
      timers.delete(id);
      push(id, "result", { is_error: true, text: "Stopped.", duration_ms: 0 });
      push(id, "status", { state: "idle" });
    },
    async deskSeen(id: string) {
      const d = desks.find((x) => x.id === id);
      if (d && d.state === "needs_you" && !events.get(id)?.some(isPending)) d.state = "idle";
    },
    async deskPermission(permId: string, decision: PermissionDecision) {
      await wait();
      const deskId = [...events.entries()].find(([, list]) => list.some((e) => e.kind === "permission" && e.body.id === permId))?.[0];
      if (!deskId) throw "That request is gone.";
      push(deskId, "permission_done", { id: permId, decision });
      push(deskId, "status", { state: "idle" });
    },
  };
}
