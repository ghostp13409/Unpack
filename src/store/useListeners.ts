import { create } from "zustand";
import * as api from "../lib/api";
import type { Listener, ListenerDraft } from "../lib/types";
import { useRecord } from "./useRecord";
import { useStore } from "./useStore";

interface ListenersState {
  items: Listener[];
  loaded: boolean;
  /** The sheet: a watch to edit, a new one (`listener: null`), or closed (null). */
  sheet: { listener: Listener | null } | null;
  /** Suggestion pop-ups closed with the x in this run of the app; they stay in Needs you. */
  closedPopups: string[];
  /** What the last "Look now" said, per watch. */
  looked: Record<string, string>;
  /** Watches being looked at right now. */
  looking: Record<string, boolean>;

  load: () => Promise<void>;
  openSheet: (listener: Listener | null) => void;
  closeSheet: () => void;
  save: (draft: ListenerDraft) => Promise<boolean>;
  setOn: (l: Listener, on: boolean) => Promise<void>;
  remove: (id: string) => Promise<void>;
  check: (id: string) => Promise<void>;
  decide: (id: string, add: boolean) => Promise<void>;
  closePopup: (id: string) => void;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

function draftOf(l: Listener, on: boolean): ListenerDraft {
  return { id: l.id, title: l.title, source: l.source, desk_id: l.desk_id, people: l.people, words: l.words, note: l.note, base_minutes: l.base_minutes, config: l.config, on };
}

export const useListeners = create<ListenersState>((set, get) => ({
  items: [],
  loaded: false,
  sheet: null,
  closedPopups: [],
  looked: {},
  looking: {},

  async load() {
    try {
      set({ items: await api.listenerList(), loaded: true });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  openSheet: (listener) => set({ sheet: { listener } }),
  closeSheet: () => set({ sheet: null }),

  async save(draft) {
    try {
      await api.listenerSave(draft);
      await get().load();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  },

  async setOn(l, on) {
    set({ items: get().items.map((x) => (x.id === l.id ? { ...x, state: on ? "on" : "off" } : x)) });
    try {
      await api.listenerSave(draftOf(l, on));
    } catch (e) {
      fail(e);
    }
    await get().load();
  },

  async remove(id) {
    set({ items: get().items.filter((x) => x.id !== id) });
    try {
      await api.listenerDelete(id);
    } catch (e) {
      fail(e);
    }
    await get().load();
  },

  async check(id) {
    if (get().looking[id]) return;
    set({ looking: { ...get().looking, [id]: true } });
    try {
      const said = await api.listenerCheck(id);
      set({ looked: { ...get().looked, [id]: said } });
    } catch (e) {
      fail(e);
    } finally {
      set({ looking: { ...get().looking, [id]: false } });
    }
    await get().load();
  },

  async decide(id, add) {
    // Take it off the screen at once; the reload confirms.
    const home = useRecord.getState().home;
    if (home) useRecord.setState({ home: { ...home, listener_suggestions: home.listener_suggestions.filter((x) => x.id !== id) } });
    set({ items: add ? get().items.map((x) => (x.id === id ? { ...x, state: "on" as const } : x)) : get().items.filter((x) => x.id !== id) });
    try {
      await api.listenerDecide(id, add);
    } catch (e) {
      fail(e);
    }
    await get().load();
    void useRecord.getState().loadHome();
  },

  closePopup: (id) => set({ closedPopups: [...get().closedPopups, id] }),
}));
