import { create } from "zustand";
import * as api from "../lib/api";
import { tellNotice } from "../lib/record";
import type { FileView, Home, Life, OverviewTask, SessionAction, TaskPage } from "../lib/types";
import { APP_VERSION, readSeenVersion, writeSeenVersion } from "../lib/whatsNew";
import { useStore, type View } from "./useStore";

const DETAIL_KEY = "unpack.detail";

function readDetail(): boolean {
  try {
    return localStorage.getItem(DETAIL_KEY) === "detailed";
  } catch {
    return false;
  }
}

interface RecordState {
  home: Home | null;
  /** The open task page: what was asked for (id or slug), and what came back. */
  pageRef: string | null;
  page: TaskPage | null;
  /** Where Back on the task page returns to. */
  back: View;
  detailed: boolean;
  /** The file in the side panel, or null when it is closed. */
  file: { path: string; view: FileView | null; error: string | null } | null;
  /** A short line after Open session / Park / Done. */
  notice: string | null;
  /** Suggestion pop-ups closed with the x in this run of the app; they stay in Needs you on Home. */
  closedSuggestions: string[];
  /** The task just added from a suggestion, for the short "Added" card. */
  added: { slug: string; title: string } | null;
  /** The Needs you drawer. */
  drawerOpen: boolean;
  /** The space page that is open (a HomeSpace id). */
  spaceId: string | null;
  /** Every task that has a space, archived ones too; null until first loaded. */
  overview: OverviewTask[] | null;
  /** The All work page: one life or all, archived tasks in or out, the search text. */
  overviewLife: Life | null;
  overviewArchived: boolean;
  overviewQuery: string;
  /** The version whose What's new the owner last opened. */
  seenVersion: string | null;

  loadHome: () => Promise<void>;
  setDrawer: (open: boolean) => void;
  /** Opens a space page; Back on it returns to Home. */
  openSpace: (id: string) => void;
  /** Opens the All work page. */
  openOverview: () => void;
  loadOverview: () => Promise<void>;
  setOverviewLife: (life: Life | null) => void;
  setOverviewArchived: (on: boolean) => void;
  setOverviewQuery: (q: string) => void;
  archive: (taskId: string, archived: boolean) => Promise<void>;
  hold: (taskId: string, on: boolean) => Promise<void>;
  /** The owner's message straight to a task. True when it was sent. */
  tell: (taskId: string, text: string) => Promise<boolean>;
  openWhatsNew: () => void;
  openTask: (ref: string) => void;
  loadPage: () => Promise<void>;
  closeTask: () => void;
  setDetailed: (v: boolean) => void;
  answer: (questionId: string, text: string) => Promise<boolean>;
  seen: (entryId: string) => Promise<void>;
  /** Takes Needs you cards off the list (the x on a card, or Clear older than a week). */
  dismiss: (entryIds: string[]) => Promise<void>;
  session: (taskId: string, action: SessionAction, sessionId?: string) => Promise<void>;
  /** Adds the suggested task or dismisses it. */
  decideSuggestion: (id: string, add: boolean) => Promise<void>;
  closeSuggestionPopup: (id: string) => void;
  clearAdded: () => void;
  openFile: (path: string) => Promise<void>;
  closeFile: () => void;
  /** Reloads whatever is on screen after the record changed. */
  refresh: () => void;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

export const useRecord = create<RecordState>((set, get) => ({
  home: null,
  pageRef: null,
  page: null,
  back: "home",
  detailed: readDetail(),
  file: null,
  notice: null,
  closedSuggestions: [],
  added: null,
  drawerOpen: false,
  spaceId: null,
  overview: null,
  overviewLife: null,
  overviewArchived: false,
  overviewQuery: "",
  seenVersion: readSeenVersion(),

  async loadHome() {
    try {
      set({ home: await api.recordHome() });
    } catch (e) {
      fail(e);
    }
  },

  setDrawer: (drawerOpen) => set({ drawerOpen }),

  openSpace(id) {
    set({ spaceId: id, drawerOpen: false });
    useStore.getState().setView("space");
  },

  openOverview() {
    set({ drawerOpen: false });
    useStore.getState().setView("overview");
    void get().loadOverview();
  },

  async loadOverview() {
    try {
      set({ overview: await api.recordOverview() });
    } catch (e) {
      fail(e);
    }
  },

  setOverviewLife: (overviewLife) => set({ overviewLife }),
  setOverviewArchived: (overviewArchived) => set({ overviewArchived }),
  setOverviewQuery: (overviewQuery) => set({ overviewQuery }),

  async archive(taskId, archived) {
    try {
      await api.recordArchive(taskId, archived);
    } catch (e) {
      fail(e);
    }
    get().refresh();
  },

  async hold(taskId, on) {
    try {
      await api.recordHold(taskId, on);
    } catch (e) {
      fail(e);
    }
    get().refresh();
  },

  async tell(taskId, text) {
    const body = text.trim();
    if (!body) return false;
    try {
      set({ notice: tellNotice(await api.recordTell(taskId, body)) });
      get().refresh();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  },

  openWhatsNew() {
    useStore.getState().setView("whatsnew");
    const seenVersion = APP_VERSION;
    writeSeenVersion(seenVersion);
    set({ seenVersion });
  },

  openTask(ref) {
    const { view, setView, selectTask } = useStore.getState();
    const back = view === "task" ? get().back : view;
    set({ pageRef: ref, page: get().page?.task.id === ref ? get().page : null, back, notice: null, drawerOpen: false });
    selectTask(null);
    setView("task");
    void get().loadPage();
  },

  async loadPage() {
    const ref = get().pageRef;
    if (!ref) return;
    try {
      const page = await api.recordTask(ref);
      if (get().pageRef !== ref) return;
      set({ page });
      // The owner is looking at the task, so its results no longer wait under Needs you. Steps for them stay until ticked.
      if (useStore.getState().view === "task") {
        for (const item of get().home?.needs_you ?? []) {
          if (item.kind === "result" && item.task_id === page.task.id) void get().seen(item.entry_id);
        }
      }
    } catch (e) {
      fail(e);
    }
  },

  closeTask() {
    useStore.getState().setView(get().back === "task" ? "home" : get().back);
    set({ notice: null });
  },

  setDetailed(detailed) {
    try {
      localStorage.setItem(DETAIL_KEY, detailed ? "detailed" : "simple");
    } catch {
      /* private mode: just keep it for this run */
    }
    set({ detailed });
  },

  async answer(questionId, text) {
    try {
      await api.recordAnswer(questionId, text.trim());
      get().refresh();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  },

  async seen(entryId) {
    const home = get().home;
    // Drop it from the list at once; the reload confirms.
    if (home) set({ home: { ...home, needs_you: home.needs_you.filter((x) => x.entry_id !== entryId) } });
    try {
      await api.recordSeen(entryId);
    } catch (e) {
      fail(e);
    }
    void get().loadHome();
  },

  async dismiss(entryIds) {
    if (entryIds.length === 0) return;
    const home = get().home;
    // Take them off the screen at once; the reload confirms.
    if (home) set({ home: { ...home, needs_you: home.needs_you.filter((x) => !entryIds.includes(x.entry_id)) } });
    try {
      await api.needsDismiss(entryIds);
    } catch (e) {
      fail(e);
    }
    void get().loadHome();
  },

  async session(taskId, action, sessionId) {
    try {
      const line = await api.recordSession(taskId, action, sessionId);
      set({ notice: line });
      get().refresh();
    } catch (e) {
      fail(e);
    }
  },

  async decideSuggestion(id, add) {
    const home = get().home;
    const sug = home?.suggestions.find((x) => x.id === id);
    // Take it off the screen at once; the reload confirms.
    if (home) set({ home: { ...home, suggestions: home.suggestions.filter((x) => x.id !== id) } });
    try {
      const slug = await api.suggestionDecide(id, add);
      if (add && slug) set({ added: { slug, title: sug?.title ?? "New task" } });
    } catch (e) {
      fail(e);
    }
    get().refresh();
  },

  closeSuggestionPopup: (id) => set({ closedSuggestions: [...get().closedSuggestions, id] }),
  clearAdded: () => set({ added: null }),

  async openFile(path) {
    set({ file: { path, view: get().file?.path === path ? get().file!.view : null, error: null } });
    try {
      // The open task lets a path that is not full be looked for in that task's folders.
      const taskId = useStore.getState().view === "task" ? (get().page?.task.id ?? get().pageRef ?? undefined) : undefined;
      const view = await api.readFile(path, taskId);
      if (get().file?.path === path) set({ file: { path, view, error: null } });
    } catch (e) {
      if (get().file?.path === path) set({ file: { path, view: null, error: api.errorMessage(e) } });
    }
  },

  closeFile: () => set({ file: null }),

  refresh() {
    void get().loadHome();
    const view = useStore.getState().view;
    if (view === "task") void get().loadPage();
    if ((view === "overview" || view === "tasks") && get().overview) void get().loadOverview();
  },
}));
