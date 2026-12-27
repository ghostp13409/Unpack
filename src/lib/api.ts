import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import type {
  Achievement,
  AchievementInput,
  AchievementsPage,
  Capture,
  CaptureSummary,
  Change,
  Desk,
  DeskEvent,
  DeskPage,
  DraftAction,
  Explanation,
  FileView,
  GoalState,
  Home,
  ImportCandidate,
  ImportDone,
  ImportItem,
  ImportName,
  Listener,
  ListenerDraft,
  NewTask,
  Note,
  OpenIn,
  OverviewTask,
  Profile,
  SessionReply,
  ProviderStatus,
  Schedule,
  ScheduleDraft,
  Ranked,
  Settings,
  SettingsView,
  PermissionDecision,
  SearchHit,
  SessionAction,
  Task,
  TaskDetail,
  TaskPage,
  TaskPatch,
  TerminalCheck,
  UndoOutcome,
} from "./types";

/** True inside the Tauri shell; false in a plain browser (dev preview only). */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type MockModule = typeof import("./mockApi");
let mockPromise: Promise<MockModule["mockApi"]> | null = null;
function mock() {
  mockPromise ??= import("./mockApi").then((m) => m.mockApi);
  return mockPromise;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return tauriInvoke<T>(cmd, args);
  const m = await mock();
  const fn = MOCK_MAP[cmd];
  if (!fn) throw `No mock for ${cmd}`;
  return fn(m, args ?? {}) as Promise<T>;
}

type MockFn = (m: MockModule["mockApi"], a: Record<string, unknown>) => Promise<unknown>;
const MOCK_MAP: Record<string, MockFn> = {
  list_tasks: (m, a) => m.listTasks(a.includeDone as boolean),
  get_task_detail: (m, a) => m.getTaskDetail(a.id as string),
  create_task: (m, a) => m.createTask(a.new as NewTask, a.start as boolean | undefined),
  update_task: (m, a) => m.updateTask(a.id as string, a.patch as TaskPatch),
  add_note: (m, a) => m.addNote(a.taskId as string, a.body as string),
  delete_note: (m, a) => m.deleteNote(a.id as string),
  list_categories: (m) => m.listCategories(),
  up_next: (m, a) => m.upNext(a.limit as number),
  start_capture: (m, a) => m.startCapture(a.text as string | null, a.paths as string[]),
  apply_capture: (m, a) => m.applyCapture(a.captureId as string, a.selected as number[]),
  discard_capture: (m, a) => m.discardCapture(a.captureId as string),
  list_captures: (m, a) => m.listCaptures(a.limit as number),
  undo_change: (m, a) => m.undoChange(a.changeId as string, a.force as boolean),
  get_settings: (m) => m.getSettings(),
  save_settings: (m, a) => m.saveSettings(a.settings as Settings),
  set_api_key: (m, a) => m.setApiKey(a.key as string),
  clear_api_key: (m) => m.clearApiKey(),
  test_connection: (m) => m.testConnection(),
  probe_provider: (m) => m.probeProvider(),
  open_data_folder: (m) => m.openDataFolder(),
  record_home: (m) => m.recordHome(),
  record_task: (m, a) => m.recordTask(a.id as string),
  record_answer: (m, a) => m.recordAnswer(a.questionId as string, a.text as string),
  record_seen: (m, a) => m.recordSeen(a.entryId as string),
  record_session: (m, a) => m.recordSession(a.taskId as string, a.action as SessionAction, a.sessionId as string | undefined),
  suggestion_decide: (m, a) => m.suggestionDecide(a.id as string, a.add as boolean),
  record_search: (m, a) => m.recordSearch(a.query as string, a.kinds as string[], a.limit as number),
  achievements_list: (m) => m.achievementsList(),
  achievement_save: (m, a) => m.achievementSave(a.input as AchievementInput),
  achievement_decide: (m, a) => m.achievementDecide(a.id as string, a.keep as boolean),
  goal_decide: (m, a) => m.goalDecide(a.id as string, a.keep as boolean),
  goal_set_state: (m, a) => m.goalSetState(a.id as string, a.state as GoalState),
  needs_dismiss: (m, a) => m.needsDismiss(a.entryIds as string[]),
  task_switch_account: (m, a) => m.taskSwitchAccount(a.taskId as string, a.account as string),
  sessions_switch_all: (m, a) => m.sessionsSwitchAll(a.account as string),
  desk_set_account: (m, a) => m.deskSetAccount(a.deskId as string, a.account as string),
  read_file: (m, a) => m.readFile(a.path as string, a.taskId as string | undefined),
  open_in: (m, a) => m.openIn(a.path as string, a.how as OpenIn),
  record_tell: (m, a) => m.recordTell(a.taskId as string, a.text as string),
  record_overview: (m) => m.recordOverview(),
  record_archive: (m, a) => m.recordArchive(a.taskId as string, a.archived as boolean),
  record_hold: (m, a) => m.recordHold(a.taskId as string, a.on as boolean),
  guide_tick: (m, a) => m.guideTick(a.entryId as string, a.index as number, a.done as boolean),
  session_screen: (m, a) => m.sessionScreen(a.taskId as string),
  session_reply: (m, a) => m.sessionReply(a.taskId as string, a.how as SessionReply, a.text as string | undefined),
  desk_terminal: (m, a) => m.deskTerminal(a.id as string, a.open as boolean),
  herdr_import_list: (m) => m.herdrImportList(),
  herdr_import_names: (m, a) => m.herdrImportNames(a.items as ImportItem[]),
  herdr_import: (m, a) => m.herdrImport(a.items as ImportItem[], a.closeTabs as boolean),
  profile_get: (m) => m.profileGet(),
  profile_save: (m, a) => m.profileSave(a.profile as Profile),
  terminal_check: (m) => m.terminalCheck(),
  listener_list: (m) => m.listenerList(),
  listener_save: (m, a) => m.listenerSave(a.draft as ListenerDraft),
  listener_delete: (m, a) => m.listenerDelete(a.id as string),
  listener_decide: (m, a) => m.listenerDecide(a.id as string, a.add as boolean),
  listener_check: (m, a) => m.listenerCheck(a.id as string),
  schedule_list: (m) => m.scheduleList(),
  schedule_save: (m, a) => m.scheduleSave(a.draft as ScheduleDraft),
  schedule_delete: (m, a) => m.scheduleDelete(a.id as string),
  schedule_decide: (m, a) => m.scheduleDecide(a.id as string, a.add as boolean),
  schedule_run: (m, a) => m.scheduleRun(a.id as string),
  desk_list: (m) => m.deskList(),
  desk_create: (m, a) => m.deskCreate(a.name as string | undefined, a.account as string | undefined),
  desk_rename: (m, a) => m.deskRename(a.id as string, a.name as string),
  desk_close: (m, a) => m.deskClose(a.id as string),
  desk_history: (m, a) => m.deskHistory(a.id as string, a.before as number | undefined, a.limit as number | undefined),
  desk_event_full: (m, a) => m.deskEventFull(a.seq as number),
  draft_decide: (m, a) => m.draftDecide(a.entryId as string, a.action as DraftAction, a.text as string | undefined),
  question_explain: (m, a) => m.questionExplain(a.entryId as string, a.again as boolean),
  desk_send: (m, a) => m.deskSend(a.id as string, a.text as string),
  desk_stop: (m, a) => m.deskStop(a.id as string),
  desk_permission: (m, a) => m.deskPermission(a.id as string, a.decision as PermissionDecision),
  desk_seen: (m, a) => m.deskSeen(a.id as string),
};

export const listTasks = (includeDone: boolean) => invoke<Task[]>("list_tasks", { includeDone });
export const getTaskDetail = (id: string) => invoke<TaskDetail>("get_task_detail", { id });
/** A new top-level task gets a session at once unless `start` is false. */
export const createTask = (task: NewTask, start?: boolean) => invoke<Task>("create_task", { new: task, start });
export const updateTask = (id: string, patch: TaskPatch) => invoke<Task>("update_task", { id, patch });
export const addNote = (taskId: string, body: string) => invoke<Note>("add_note", { taskId, body });
export const deleteNote = (id: string) => invoke<void>("delete_note", { id });
export const listCategories = () => invoke<string[]>("list_categories");
export const upNext = (limit: number) => invoke<Ranked[]>("up_next", { limit });

export const startCapture = (text: string | null, paths: string[]) =>
  invoke<Capture>("start_capture", { text, paths });
export const applyCapture = (captureId: string, selected: number[]) =>
  invoke<Change[]>("apply_capture", { captureId, selected });
export const discardCapture = (captureId: string) => invoke<void>("discard_capture", { captureId });
export const listCaptures = (limit: number) => invoke<CaptureSummary[]>("list_captures", { limit });
export const undoChange = (changeId: string, force: boolean) =>
  invoke<UndoOutcome>("undo_change", { changeId, force });

export const getSettings = () => invoke<SettingsView>("get_settings");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const setApiKey = (key: string) => invoke<void>("set_api_key", { key });
export const clearApiKey = () => invoke<void>("clear_api_key");
export const testConnection = () => invoke<string>("test_connection");
export const probeProvider = () => invoke<ProviderStatus>("probe_provider");
export const openDataFolder = () => invoke<void>("open_data_folder");

// ---- the record (Home, task page, files) ----
export const recordHome = () => invoke<Home>("record_home");
export const recordTask = (id: string) => invoke<TaskPage>("record_task", { id });
export const recordAnswer = (questionId: string, text: string) => invoke<void>("record_answer", { questionId, text });
export const recordSeen = (entryId: string) => invoke<void>("record_seen", { entryId });
export const recordSession = (taskId: string, action: SessionAction, sessionId?: string) =>
  invoke<string>("record_session", { taskId, action, sessionId });
/** Adds the suggested task (returns its slug) or dismisses it (returns null). */
export const suggestionDecide = (id: string, add: boolean) => invoke<string | null>("suggestion_decide", { id, add });
export const recordSearch = (query: string, kinds: string[], limit: number) => invoke<SearchHit[]>("record_search", { query, kinds, limit });
export const achievementsList = () => invoke<AchievementsPage>("achievements_list");
/** input.id null adds a new achievement (kept at once); otherwise it updates that one. */
export const achievementSave = (input: AchievementInput) => invoke<Achievement>("achievement_save", { input });
export const achievementDecide = (id: string, keep: boolean) => invoke<void>("achievement_decide", { id, keep });
/** A suggested goal becomes active (keep) or dropped. */
export const goalDecide = (id: string, keep: boolean) => invoke<void>("goal_decide", { id, keep });
export const goalSetState = (id: string, state: GoalState) => invoke<void>("goal_set_state", { id, state });
/** Takes these Needs you cards off the list (a question, result, guide or stuck card). */
export const needsDismiss = (entryIds: string[]) => invoke<void>("needs_dismiss", { entryIds });
/** Moves a task's idle session to another login; returns one plain line about what happened. */
export const taskSwitchAccount = (taskId: string, account: string) => invoke<string>("task_switch_account", { taskId, account });
/** Moves every idle session to another login; one line each. */
export const sessionsSwitchAll = (account: string) => invoke<string[]>("sessions_switch_all", { account });
/** `taskId` lets a path that is not full be looked for in that task's folders. */
export const readFile = (path: string, taskId?: string) => invoke<FileView>("read_file", { path, taskId });
export const openIn = (path: string, how: OpenIn) => invoke<void>("open_in", { path, how });
/** The owner's message straight to a task; returns what was done ("nudged", "opened", ...). */
export const recordTell = (taskId: string, text: string) => invoke<string>("record_tell", { taskId, text });
export const recordOverview = () => invoke<OverviewTask[]>("record_overview");
export const recordArchive = (taskId: string, archived: boolean) => invoke<void>("record_archive", { taskId, archived });
export const recordHold = (taskId: string, on: boolean) => invoke<void>("record_hold", { taskId, on });
export const guideTick = (entryId: string, index: number, done: boolean) => invoke<void>("guide_tick", { entryId, index, done });
/** The last lines on the screen of the task's session. */
export const sessionScreen = (taskId: string) => invoke<string>("session_screen", { taskId });
export const sessionReply = (taskId: string, how: SessionReply, text?: string) => invoke<void>("session_reply", { taskId, how, text });

// ---- the owner's profile, where sessions run, bringing in Herdr sessions ----
export const herdrImportList = () => invoke<ImportCandidate[]>("herdr_import_list");
/** A tidy space and title for each session (asks the model). */
export const herdrImportNames = (items: ImportItem[]) => invoke<ImportName[]>("herdr_import_names", { items });
export const herdrImport = (items: ImportItem[], closeTabs: boolean) => invoke<ImportDone>("herdr_import", { items, closeTabs });
export const profileGet = () => invoke<Profile>("profile_get");
export const profileSave = (profile: Profile) => invoke<void>("profile_save", { profile });
export const terminalCheck = () => invoke<TerminalCheck>("terminal_check");

// ---- schedules ----
export const scheduleList = () => invoke<Schedule[]>("schedule_list");
export const scheduleSave = (draft: ScheduleDraft) => invoke<Schedule>("schedule_save", { draft });
export const scheduleDelete = (id: string) => invoke<void>("schedule_delete", { id });
/** A suggested schedule becomes `on` (add) or is removed. */
export const scheduleDecide = (id: string, add: boolean) => invoke<void>("schedule_decide", { id, add });
/** Runs it now. */
export const scheduleRun = (id: string) => invoke<void>("schedule_run", { id });

// ---- message watch ----
export const listenerList = () => invoke<Listener[]>("listener_list");
export const listenerSave = (draft: ListenerDraft) => invoke<Listener>("listener_save", { draft });
export const listenerDelete = (id: string) => invoke<void>("listener_delete", { id });
/** A suggested watch becomes `on` (add) or is removed. */
export const listenerDecide = (id: string, add: boolean) => invoke<void>("listener_decide", { id, add });
/** Looks now; says what came of it. */
export const listenerCheck = (id: string) => invoke<string>("listener_check", { id });

// ---- front desks ----
export const deskList = () => invoke<Desk[]>("desk_list");
export const deskCreate = (name?: string, account?: string) => invoke<Desk>("desk_create", { name, account });
export const deskRename = (id: string, name: string) => invoke<void>("desk_rename", { id, name });
export const deskClose = (id: string) => invoke<void>("desk_close", { id });
/** The newest page of events, or the page before `before` (a seq). */
export const deskHistory = (id: string, before?: number, limit?: number) => invoke<DeskPage>("desk_history", { id, before, limit });
export const deskEventFull = (seq: number) => invoke<DeskEvent>("desk_event_full", { seq });
/** `text` is the edited message (send) or what to change (change). */
export const draftDecide = (entryId: string, action: DraftAction, text?: string) => invoke<void>("draft_decide", { entryId, action, text });
export const questionExplain = (entryId: string, again: boolean) => invoke<Explanation>("question_explain", { entryId, again });
export const deskSend = (id: string, text: string) => invoke<void>("desk_send", { id, text });
export const deskStop = (id: string) => invoke<void>("desk_stop", { id });
export const deskPermission = (id: string, decision: PermissionDecision) => invoke<void>("desk_permission", { id, decision });
export const deskSeen = (id: string) => invoke<void>("desk_seen", { id });
/** Opens the front desk in a Herdr tab (`open`), or brings it back to the chat here. */
export const deskTerminal = (id: string, open: boolean) => invoke<void>("desk_terminal", { id, open });
/** Moves a front desk to another login ("" = the standard one). Refused while it works or is open in Herdr. */
export const deskSetAccount = (deskId: string, account: string) => invoke<Desk>("desk_set_account", { deskId, account });

/** Subscribes to a Tauri event inside the app, or to the mock's emitter in a browser. Returns an unsubscribe function. */
function subscribe<T>(event: "desk-event" | "record-changed", cb: (payload: T) => void): () => void {
  let stop: (() => void) | null = null;
  let cancelled = false;
  const ready: Promise<() => void> = inTauri
    ? import("@tauri-apps/api/event").then(({ listen }) => listen<T>(event, (e) => cb(e.payload)))
    : import("./mockApi").then((m) => m.mockEmitter.on(event, cb as (p: unknown) => void));
  void ready.then((u) => (cancelled ? u() : (stop = u)));
  return () => {
    cancelled = true;
    stop?.();
  };
}
export const onDeskEvent = (cb: (e: DeskEvent) => void) => subscribe<DeskEvent>("desk-event", cb);
export const onRecordChanged = (cb: () => void) => subscribe<null>("record-changed", () => cb());

/** Opens a web link in the system browser; never navigates the app window. */
export async function openUrl(url: string): Promise<void> {
  if (!inTauri) {
    window.open(url, "_blank", "noopener");
    return;
  }
  await tauriInvoke<void>("open_external", { target: url });
}

/** Opens a file with its default app. */
export async function openPath(path: string): Promise<void> {
  if (!inTauri) return;
  await tauriInvoke<void>("open_external", { target: path });
}

/** Tauri rejects commands with a plain string; normalize anything else. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}
