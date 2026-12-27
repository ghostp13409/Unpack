export type Status = "todo" | "in_progress" | "done" | "dropped";
export type Priority = "urgent" | "high" | "medium" | "low";
export type CaptureStatus = "proposed" | "applied" | "discarded" | "failed";
export type InputKind = "paste" | "file";
export type ChangeKind = "create" | "update" | "complete" | "add_note";

export interface Task {
  id: string;
  title: string;
  description: string;
  status: Status;
  priority: Priority;
  category: string | null;
  due_date: string | null;
  parent_id: string | null;
  pinned: boolean;
  snoozed_until: string | null;
  created_at: string;
  updated_at: string;
  completed_at: string | null;
}

export interface NewTask {
  title: string;
  description?: string;
  priority?: Priority;
  category?: string | null;
  due_date?: string | null;
  parent_id?: string | null;
}

/** Omit a field to leave it alone; set a nullable field to null to clear it. */
export interface TaskPatch {
  title?: string;
  description?: string;
  status?: Status;
  priority?: Priority;
  category?: string | null;
  due_date?: string | null;
  parent_id?: string | null;
  pinned?: boolean;
  snoozed_until?: string | null;
}

export interface Note {
  id: string;
  task_id: string;
  body: string;
  source_capture_id: string | null;
  created_at: string;
}

export interface Ranked {
  task_id: string;
  score: number;
  reasons: string[];
}

export type ResolvedOp =
  | { type: "create"; temp_id: string | null; new: Required<NewTask>; parent_temp: string | null }
  | { type: "update"; task_id: string; patch: TaskPatch }
  | { type: "complete"; task_id: string }
  | { type: "add_note"; task_id: string; body: string };

export interface ProposedOp {
  index: number;
  op: ResolvedOp;
  reason: string;
  evidence: string | null;
}

export interface Proposal {
  summary: string;
  ops: ProposedOp[];
  warnings: string[];
}

export interface Capture {
  id: string;
  created_at: string;
  summary: string | null;
  model: string;
  input_tokens: number;
  output_tokens: number;
  status: CaptureStatus;
  proposal: Proposal | null;
}

export interface CaptureInput {
  id: string;
  capture_id: string;
  kind: InputKind;
  filename: string | null;
  extracted_text: string;
  char_count: number;
}

export interface Change {
  id: string;
  capture_id: string;
  task_id: string | null;
  kind: ChangeKind;
  before: Record<string, unknown>;
  after: Record<string, unknown>;
  reason: string;
  evidence: string | null;
  applied: boolean;
  undone: boolean;
  created_at: string;
}

export interface CaptureSummary {
  capture: Capture;
  inputs: CaptureInput[];
  changes: Change[];
}

export interface SourceRef {
  capture_id: string;
  captured_at: string;
  filenames: string[];
  kind: ChangeKind;
  reason: string;
  evidence: string | null;
  undone: boolean;
}

export interface TaskDetail {
  task: Task;
  notes: Note[];
  children: Task[];
  sources: SourceRef[];
}

export type ProviderName = "claude_code" | "api_key";

export interface Settings {
  model: string;
  effort: string;
  user_name: string;
  manager_name: string;
  theme: "system" | "light" | "dark" | string;
  /** "" until the first readiness probe decides. */
  provider: ProviderName | "" | string;
  claude_code_path: string;
  /** Play a chime when a task is completed. */
  sounds: boolean;
  /** Show confetti and balloons when a task is completed. */
  animations: boolean;
}

/** Last readiness result of the selected provider. */
export interface ProviderStatus {
  provider: ProviderName | string;
  ready: boolean;
  detail: string;
  account: string;
  checked_at: string;
}

export interface SettingsView {
  settings: Settings;
  has_key: boolean;
  key_hint: string | null;
  data_dir: string;
  provider_status: ProviderStatus;
}

export type UndoOutcome = { type: "done" } | { type: "needs_confirm"; changed_fields: string[] };

export const PRIORITIES: Priority[] = ["urgent", "high", "medium", "low"];
export const PRIORITY_LABEL: Record<Priority, string> = {
  urgent: "Urgent",
  high: "High",
  medium: "Medium",
  low: "Low",
};
export const STATUS_LABEL: Record<Status, string> = {
  todo: "To do",
  in_progress: "In progress",
  done: "Done",
  dropped: "Dropped",
};

// ---------- the record (step 2: Home, task page, files) ----------

/** "done" is the task's status, not a work state. */
export type WorkState = "none" | "running" | "parked" | "needs_you";
export type SessionState = "working" | "idle" | "blocked" | "starting";

export interface Home {
  needs_you: NeedsYou[];
  spaces: HomeSpace[];
  herdr_up: boolean;
  /** When Check for updates was last sent, by any front desk. */
  last_checked: string | null;
  /** Open "looks like a task" suggestions, oldest first. */
  suggestions: Suggestion[];
  /** Suggested achievements waiting for a yes. */
  achievements_waiting: number;
  /** How many tasks are in each life, archived ones included. */
  counts: Record<Life, number>;
  archived: number;
  /** Schedules a front desk offered that wait for a yes. */
  schedule_suggestions: Schedule[];
  /** Message watches that wait for a yes. */
  listener_suggestions: Listener[];
}

export interface Suggestion {
  id: string;
  space: string;
  title: string;
  body: string;
  /** Who the item came from, when known. */
  sender: string | null;
  /** "chat" | "email" | "transcript" | "typed" | null */
  source_kind: string | null;
  created_at: string;
}

export type Life = "active" | "waiting" | "on_hold" | "done" | "abandoned" | "dropped";

/** One step of a guide: something the owner does by hand. */
export interface GuideStep {
  text: string;
  cmd: string | null;
  link: string | null;
  done: boolean;
}

export type DraftAction = "send" | "self" | "change" | "skip" | "attached";

export interface DraftFile {
  path: string;
  name: string;
  exists: boolean;
}

/** A message a session wrote for the owner to approve before it is sent. The message itself is the entry's body. */
export interface DraftInfo {
  via: string;
  to: string[];
  where: string | null;
  subject: string | null;
  files: DraftFile[];
  files_by: "owner" | "session";
  about: string | null;
  stage: "review" | "attach" | "done";
}

export interface ReportInfo {
  outcome: "done" | "partly" | "blocked" | null;
  did: string[];
  check: string[];
  links: { title: string; url: string }[];
  files: DraftFile[];
}

/** A question (or draft) explained for someone who has forgotten the task. */
export interface Explanation {
  about: string;
  question: string;
  why_now: string;
  options: { name: string; happens: string; good: string; bad: string }[];
  suggestion: string;
  words: { word: string; meaning: string }[];
}

export interface NeedsYou {
  /** "session": the task's session waits in its terminal; entry_id is then "session:<task id>". */
  kind: "question" | "result" | "guide" | "session" | "draft";
  /** Questions: the background needed to answer, and the answer the session would pick. */
  context: string | null;
  recommend: string | null;
  /** Guides; [] otherwise. */
  steps: GuideStep[];
  entry_id: string;
  task_id: string;
  slug: string;
  space: string;
  title: string;
  body: string;
  /** Answer buttons for a question; [] when none. */
  options: string[];
  created_at: string;
  draft?: DraftInfo | null;
  report?: ReportInfo | null;
  /** An explanation is already stored. */
  explained: boolean;
}

export interface HomeSpace {
  id: string;
  name: string;
  tasks: HomeTask[];
}

export interface HomeTask {
  id: string;
  slug: string;
  title: string;
  status: Status;
  work_state: WorkState;
  stands: string | null;
  next_step: string | null;
  updated_at: string;
  session: SessionState | null;
  waiting_on: string[];
  open_questions: number;
  life: Life;
  on_hold: boolean;
  /** Its session waits for a key press in its terminal. */
  blocked: boolean;
  /** The latest result, cut short; null when there is none. */
  last_result: string | null;
  steps_done: number;
  steps_total: number;
  /** A session is wanted and none is live yet. */
  starting: boolean;
  /** Why the last try to start one failed. */
  start_error: string | null;
}

export interface RecordSource {
  id: string;
  kind: string;
  sender: string | null;
  received_at: string | null;
  body: string;
  file_path: string | null;
}

export interface RecordEntry {
  id: string;
  kind: string;
  body: string;
  why: string | null;
  replaces: string | null;
  replaced_body: string | null;
  source: RecordSource | null;
  answer_to: string | null;
  answered: boolean;
  from_session: boolean;
  /** Answer buttons for a question; [] when none. */
  options: string[];
  context: string | null;
  recommend: string | null;
  /** Guides; [] otherwise. */
  steps: GuideStep[];
  created_at: string;
  draft?: DraftInfo | null;
  report?: ReportInfo | null;
  explain?: Explanation | null;
}

export interface RecordFile {
  id: string;
  path: string;
  title: string;
  summary: string;
  created_at: string;
  exists: boolean;
}

export interface Watch {
  id: string;
  what: string;
  kind: string;
  ref: string | null;
  since: string;
  last_checked: string | null;
  state: string;
}

export interface SessionInfo {
  id: string;
  account: string;
  started_at: string;
  ended_at: string | null;
  end_reason: string | null;
  live: boolean;
  /** An ended conversation that can be reopened. */
  can_resume: boolean;
}

export interface TaskPage {
  task: Task;
  slug: string;
  space: string | null;
  work_state: WorkState;
  stands: string | null;
  next_step: string | null;
  question: RecordEntry | null;
  entries: RecordEntry[];
  files: RecordFile[];
  watches: Watch[];
  sessions: SessionInfo[];
  subtasks: Task[];
  life: Life;
  on_hold: boolean;
  archived: boolean;
  blocked: boolean;
  /** 1-3 short lines for Simple: the latest result, else the latest progress, newest first. */
  summary: string[];
  /** The draft that waits for the owner (to review, or to attach its files). */
  draft: RecordEntry | null;
  starting: boolean;
  start_error: string | null;
}

export interface OverviewTask {
  id: string;
  slug: string;
  title: string;
  space: string;
  life: Life;
  archived: boolean;
  stands: string | null;
  last_worked_at: string;
  created_at: string;
  starting: boolean;
  start_error: string | null;
}

export type SessionReply = "yes" | "no" | "type" | "focus";

export type SessionAction = "open" | "park" | "done" | "drop" | "resume";

export interface FolderEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  modified: string | null;
}

export type OpenIn = "default" | "editor" | "explorer" | "terminal" | "herdr";

export interface FileView {
  path: string;
  name: string;
  kind: "markdown" | "code" | "html" | "image" | "text" | "table" | "video" | "audio" | "pdf" | "folder" | "other";
  /** A link the window can load: video, audio, pdf and large images. */
  url: string | null;
  /** Folders: what is inside (folders first). [] otherwise. */
  entries: FolderEntry[];
  /** The folder above, or null at the top. */
  parent: string | null;
  language: string | null;
  text: string | null;
  data_url: string | null;
  size: number;
  truncated: boolean;
}

// ---------- front desks ----------

export type DeskState = "idle" | "working" | "needs_you" | "stopped";

/** A task a front desk handed off that is worth a look right now. */
export interface DeskTask {
  task_id: string;
  slug: string;
  title: string;
  space: string;
  state: "running" | "needs_you" | "result";
  /** The unseen result or guide, or the open question. */
  entry_id: string | null;
}

export interface Desk {
  id: string;
  name: string;
  account: string;
  state: DeskState;
  created_at: string;
  last_used_at: string;
  preview: string;
  tasks: DeskTask[];
  /** The desk is open in a Herdr tab; the chat here is paused. */
  in_terminal: boolean;
}

export type DeskBlock =
  | { type: "text"; text: string }
  | { type: "tool_use"; id: string; name: string; input: Record<string, unknown> };

export type DeskStatus = "starting" | "working" | "idle" | "stopped" | "error";
export type PermissionDecision = "allow" | "always" | "deny";

export type EntryKindUi = "question" | "report" | "guide" | "draft";

export interface UpdateBody {
  task_id: string;
  slug: string;
  space: string;
  title: string;
  entry_id: string;
  entry_kind: EntryKindUi;
  body: string;
  /** Answer buttons; missing on older events. */
  options?: string[];
  context?: string | null;
  recommend?: string | null;
  steps?: GuideStep[];
  draft?: DraftInfo | null;
  report?: ReportInfo | null;
}

/** One page of a front desk's stored events, oldest first. */
export interface DeskPage {
  events: DeskEvent[];
  /** There are older ones. */
  more: boolean;
}

/** One event from a front desk. `seq` is the stored row id, or 0 for `delta` and `status`. */
export type DeskEvent = { desk_id: string; seq: number; created_at: string } & (
  | { kind: "user"; body: { text: string; /** The title of the schedule that sent it. */ scheduled?: string; /** A message watch sent it; `scheduled` is its title. */ listener?: boolean } }
  | { kind: "delta"; body: { text: string } }
  | { kind: "assistant"; body: { content: DeskBlock[] } }
  | { kind: "tool_result"; body: { tool_use_id: string; text: string; is_error: boolean; /** The text was shortened; `deskEventFull` has it all. */ cut?: boolean } }
  | { kind: "result"; body: { is_error: boolean; text?: string; duration_ms: number } }
  | { kind: "status"; body: { state: DeskStatus; message?: string } }
  | { kind: "update"; body: UpdateBody }
  | { kind: "permission"; body: { id: string; tool: string; input: unknown } }
  | { kind: "permission_done"; body: { id: string; decision: PermissionDecision } }
);
export type DeskEventKind = DeskEvent["kind"];

// ---------- search and achievements ----------

export type SearchKind = "task" | "ask" | "decision" | "finding" | "progress" | "result" | "question" | "answer" | "checkpoint" | "file" | "source" | "draft";

export interface SearchHit {
  kind: SearchKind;
  ref_id: string;
  task_id: string | null;
  slug: string | null;
  /** "" when it belongs to no task. */
  task_title: string;
  space: string;
  /** The matching part, or the whole line when short. */
  text: string;
  /** Decisions. */
  why: string | null;
  /** The decision this one replaced. */
  replaced: string | null;
  /** Files, and messages kept as a file. */
  path: string | null;
  /** Messages. */
  sender: string | null;
  /** ISO time. */
  when: string;
}

/** One number behind an achievement. `before` is the figure it started from, when there is one. */
export interface Metric {
  label: string;
  value: number;
  unit: string;
  before: number | null;
  note: string;
}

export interface EvidenceLink {
  title: string;
  url: string;
}

/** The review-ready story of a big piece of work. */
export interface Achievement {
  id: string;
  goal_id: string | null;
  goal_title: string | null;
  /** One line. */
  title: string;
  /** Two or three sentences a manager reads first. */
  summary: string;
  /** "The problem". */
  background: string;
  /** "What I did": short lines, one per line. */
  did: string;
  /** "The result". */
  value: string;
  /** Who it helped. */
  helped: string;
  metrics: Metric[];
  links: EvidenceLink[];
  /** YYYY-MM-DD, or null when not known. */
  started_on: string | null;
  /** YYYY-MM-DD */
  happened_on: string;
  status: "suggested" | "kept";
  tasks: { slug: string; title: string }[];
}

/** `id` null makes a new one. (Omit "id" too, or the intersection would keep it a plain string.) */
export type AchievementInput = Omit<Achievement, "id" | "goal_title" | "status" | "tasks"> & { id: string | null };

export type GoalState = "suggested" | "active" | "done" | "dropped";

/** A big piece of work: bigger than one task. */
export interface Goal {
  id: string;
  title: string;
  aim: string;
  state: GoalState;
  started_on: string;
  finished_on: string | null;
  tasks: { slug: string; title: string; status: string }[];
  /** Small notes from task sessions; evidence for drafting the achievement. */
  wins: number;
}

export interface AchievementsPage {
  goals: Goal[];
  achievements: Achievement[];
}

// ---------- profile, where sessions run, bringing in Herdr sessions (v0.8.0) ----------

/** A Herdr terminal that runs Claude Code and is not yet a task's session. */
export interface ImportCandidate {
  terminal: string;
  herdr_space: string;
  herdr_space_id: string;
  tab: string;
  folder: string;
  status: "working" | "idle" | "blocked";
  /** The Claude session id when it could be found. */
  conversation: string | null;
}
export interface ImportName {
  terminal: string;
  space: string;
  title: string;
}
export interface ImportItem {
  terminal: string;
  space: string;
  title: string;
}
export interface ImportDone {
  added: number;
  /** Tab names left open. */
  left_working: string[];
}

export interface Account {
  name: string;
  command: string;
  config_dir: string;
}
export interface Profile {
  owner_notes: string;
  update_sources: string;
  default_folder: string;
  home: string;
  editor_cmd: string;
  terminal: "" | "herdr-app" | "herdr";
  subagent_model: string;
  onboarded: boolean;
  accounts: Account[];
  account_default: string;
}
export interface ToolState {
  found: boolean;
  running: boolean;
  /** The version, or what is wrong, in plain words. */
  detail: string;
}
export interface TerminalCheck {
  herdr_app: ToolState;
  herdr: ToolState;
  claude: ToolState;
  picked: "herdr-app" | "herdr" | null;
}

// ---------- schedules ----------

export type ListenerSource = "teams" | "email" | "connector" | "command";

/** A message watch: a front desk is woken only when something new arrives. */
export interface Listener {
  id: string;
  title: string;
  source: ListenerSource;
  state: "on" | "off" | "suggested";
  desk_id: string | null;
  desk_name: string | null;
  people: string[];
  words: string[];
  note: string;
  /** 5 by default, 2 to 240. */
  base_minutes: number;
  config: { tools?: string[]; name?: string; command?: string; /** "08:00-18:00" */ hours?: string };
  last_check_at: string | null;
  last_news_at: string | null;
  next_check_at: string | null;
  /** Plain words; null = fine. */
  last_status: string | null;
  wakes: number;
  model_checks: number;
  /** A free signal works for it on this computer right now. */
  free: boolean;
  /** Items kept because the desk is busy. */
  waiting: number;
}

export interface ListenerDraft {
  id: string | null;
  title: string;
  source: ListenerSource;
  desk_id: string | null;
  people: string[];
  words: string[];
  note: string;
  base_minutes: number;
  config: Listener["config"];
  on: boolean;
}

export interface Schedule {
  id: string;
  desk_id: string | null;
  desk_name: string | null;
  title: string;
  prompt: string;
  kind: "every" | "daily";
  every_minutes: number | null;
  at: string | null;
  days: number[];
  state: "on" | "off" | "suggested";
  last_run_at: string | null;
  last_status: string | null;
  next_run_at: string | null;
  /** In words: "Every hour", "Weekdays at 8:30". */
  when: string;
}

export interface ScheduleDraft {
  id: string | null;
  desk_id: string | null;
  title: string;
  prompt: string;
  kind: "every" | "daily";
  every_minutes: number | null;
  at: string | null;
  days: number[];
  on: boolean;
}
