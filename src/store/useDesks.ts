import { create } from "zustand";
import * as api from "../lib/api";
import { dropDeltas, hasPending, nextState } from "../lib/chat/deskState";
import { latestDesk } from "../lib/desks";
import { CHECK_FOR_UPDATES } from "../lib/record";
import type { Desk, DeskEvent, DeskTask, PermissionDecision } from "../lib/types";
import { useRecord } from "./useRecord";
import { useStore } from "./useStore";

interface DesksState {
  desks: Desk[];
  loaded: boolean;
  currentId: string | null;
  /** Events per desk: stored history first, then what came in live. */
  events: Record<string, DeskEvent[]>;
  /** Desks whose stored history has been read. */
  history: Record<string, boolean>;
  /** Unsent text per desk, so switching desks keeps it. */
  drafts: Record<string, string>;

  load: () => Promise<void>;
  /** Opens a new front desk; `account` is the login ("" = the standard one, omitted = the default). */
  create: (account?: string) => Promise<Desk | null>;
  rename: (id: string, name: string) => Promise<void>;
  /** Moves a desk to another login. Returns null when done, else the plain reason it was refused. */
  setAccount: (id: string, account: string) => Promise<string | null>;
  close: (id: string) => Promise<void>;
  /** Opens a desk on the front desks screen. */
  open: (id: string) => void;
  /** Opens the desk in a Herdr tab (`open`), or brings it back to the chat here. */
  terminal: (id: string, open: boolean) => Promise<void>;
  /** A task listed under a desk: opens its task page; a new result counts as seen. */
  openDeskTask: (task: DeskTask) => void;
  send: (text: string) => Promise<boolean>;
  stop: () => Promise<void>;
  permission: (id: string, decision: PermissionDecision) => Promise<void>;
  /** Tells the back end the owner has seen what is new on a desk, then reads its state again. */
  seen: (id: string) => Promise<void>;
  /** Check for updates, on the current desk (else the latest, else a new one). */
  checkForUpdates: () => Promise<void>;
  /** Home's type box: sends to the most recently used desk (a new one when none is open) and shows it. */
  sendToLatest: (text: string) => Promise<boolean>;
  /** Task page: opens the latest desk (or a new one) with the box pre-filled and nothing sent. */
  prepare: (text: string) => Promise<void>;
  setDraft: (id: string, text: string) => void;
  onEvent: (e: DeskEvent) => void;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

function previewOf(e: DeskEvent): string | null {
  if (e.kind === "user") return e.body.text.trim() === CHECK_FOR_UPDATES ? "Check for updates" : e.body.text;
  if (e.kind === "assistant") {
    const t = e.body.content.find((b) => b.type === "text");
    return t?.type === "text" ? t.text : null;
  }
  if (e.kind === "update") return `${e.body.entry_kind === "question" ? "Question" : e.body.entry_kind === "guide" ? "Steps" : "Report"} from ${e.body.title}`;
  if (e.kind === "permission") return `Wants to use ${e.body.tool}`;
  return null;
}

export const useDesks = create<DesksState>((set, get) => ({
  desks: [],
  loaded: false,
  currentId: null,
  events: {},
  history: {},
  drafts: {},

  async load() {
    try {
      const desks = await api.deskList();
      const cur = get().currentId;
      set({ desks, loaded: true, currentId: cur && desks.some((d) => d.id === cur) ? cur : null });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  async create(account) {
    try {
      const desk = await api.deskCreate(undefined, account);
      set({ desks: [desk, ...get().desks.filter((d) => d.id !== desk.id)], events: { ...get().events, [desk.id]: [] }, history: { ...get().history, [desk.id]: true } });
      get().open(desk.id);
      return desk;
    } catch (e) {
      fail(e);
      return null;
    }
  },

  async rename(id, name) {
    const clean = name.trim();
    if (!clean) return;
    set({ desks: get().desks.map((d) => (d.id === id ? { ...d, name: clean } : d)) });
    try {
      await api.deskRename(id, clean);
    } catch (e) {
      fail(e);
      void get().load();
    }
  },

  async setAccount(id, account) {
    try {
      const desk = await api.deskSetAccount(id, account);
      set({ desks: get().desks.map((d) => (d.id === id ? { ...d, account: desk.account } : d)) });
      return null;
    } catch (e) {
      return api.errorMessage(e);
    }
  },

  async close(id) {
    try {
      await api.deskClose(id);
      const desks = get().desks.filter((d) => d.id !== id);
      set({ desks, currentId: get().currentId === id ? (desks[0]?.id ?? null) : get().currentId });
      const next = get().currentId;
      if (next) get().open(next);
    } catch (e) {
      fail(e);
    }
  },

  open(id) {
    set({ currentId: id });
    const { view, setView } = useStore.getState();
    if (view !== "desks") setView("desks");
    if (get().history[id]) return;
    set({ history: { ...get().history, [id]: true } });
    api
      .deskHistory(id)
      .then((stored) => {
        // Anything that came in live while the history loaded goes after it; the fold drops repeats.
        const seen = new Set(stored.map((e) => e.seq));
        const live = (get().events[id] ?? []).filter((e) => e.seq === 0 || !seen.has(e.seq));
        set({ events: { ...get().events, [id]: [...stored, ...live] } });
      })
      .catch((e) => {
        set({ history: { ...get().history, [id]: false } });
        fail(e);
      });
  },

  async terminal(id, open) {
    try {
      await api.deskTerminal(id, open);
      await get().load();
    } catch (e) {
      fail(e);
    }
  },

  openDeskTask(task) {
    useRecord.getState().openTask(task.task_id);
    if (task.state !== "result" || !task.entry_id) return;
    // A result is seen once the owner opens it: take it off the list now; the reload confirms.
    set({ desks: get().desks.map((d) => ({ ...d, tasks: d.tasks.filter((t) => !(t.task_id === task.task_id && t.entry_id === task.entry_id)) })) });
    void useRecord
      .getState()
      .seen(task.entry_id)
      .then(() => get().load());
  },

  async send(text) {
    const body = text.trim();
    if (!body) return false;
    let id = get().currentId;
    // The front desk is still answering: do nothing and keep the draft in the box.
    if (id && get().desks.find((d) => d.id === id)?.state === "working") return false;
    if (!id) id = (await get().create())?.id ?? null;
    if (!id) return false;
    set({ drafts: { ...get().drafts, [id]: "" } });
    try {
      await api.deskSend(id, body);
      // The back end names a new desk from its first message; read the list again to show it.
      if (/^Front desk \d+$/.test(get().desks.find((d) => d.id === id)?.name ?? "")) void get().load();
      return true;
    } catch (e) {
      set({ drafts: { ...get().drafts, [id]: body } });
      fail(e);
      return false;
    }
  },

  async stop() {
    const id = get().currentId;
    if (!id) return;
    try {
      await api.deskStop(id);
    } catch (e) {
      fail(e);
    }
  },

  async permission(id, decision) {
    try {
      await api.deskPermission(id, decision);
    } catch (e) {
      fail(e);
    }
  },

  async seen(id) {
    const d = get().desks.find((x) => x.id === id);
    if (!d || d.state !== "needs_you" || hasPending(get().events[id] ?? [])) return;
    try {
      await api.deskSeen(id);
      await get().load();
    } catch (e) {
      fail(e);
    }
  },

  async checkForUpdates() {
    const target = get().currentId ?? latestDesk(get().desks)?.id ?? null;
    if (target) get().open(target);
    await get().send(CHECK_FOR_UPDATES);
  },

  async sendToLatest(text) {
    const latest = latestDesk(get().desks);
    if (latest?.state === "working") {
      fail(`${latest.name} is still answering. Wait a moment, or stop it first.`);
      return false;
    }
    const target = latest?.id ?? (await get().create())?.id ?? null;
    if (!target) return false;
    get().open(target);
    return get().send(text);
  },

  async prepare(text) {
    const target = latestDesk(get().desks)?.id ?? (await get().create())?.id ?? null;
    if (!target) return;
    get().open(target);
    get().setDraft(target, text);
  },

  setDraft: (id, text) => set({ drafts: { ...get().drafts, [id]: text } }),

  onEvent(e) {
    const list = get().events[e.desk_id] ?? [];
    if (e.seq > 0 && list.some((x) => x.seq === e.seq)) return;
    // The finished message replaces the live text pieces, so they need not be kept.
    const next = [...(e.kind === "assistant" ? dropDeltas(list) : list), e];
    const open = get().currentId === e.desk_id && useStore.getState().view === "desks";
    const known = get().desks.some((d) => d.id === e.desk_id);
    set({
      events: { ...get().events, [e.desk_id]: next },
      desks: get().desks.map((d) => {
        if (d.id !== e.desk_id) return d;
        const preview = previewOf(e);
        return { ...d, state: nextState(d.state, e, next, open), preview: preview ?? d.preview, last_used_at: e.kind === "user" ? e.created_at : d.last_used_at };
      }),
    });
    if (!known) void get().load();
    if (e.kind === "update") {
      useRecord.getState().refresh();
      if (open) void api.deskSeen(e.desk_id).catch(() => undefined);
    }
  },
}));

/** True when any open front desk is waiting on the owner. */
export const anyDeskNeedsYou = (s: DesksState) => s.desks.some((d) => d.state === "needs_you");
