import { create } from "zustand";
import * as api from "../lib/api";
import type { Schedule, ScheduleDraft } from "../lib/types";
import { useRecord } from "./useRecord";
import { useStore } from "./useStore";

/** What the "New schedule" sheet starts from: a schedule to edit, or a new one for a desk (or for whichever was used last). */
export interface SheetStart {
  schedule: Schedule | null;
  deskId: string | null;
}

interface SchedulesState {
  items: Schedule[];
  loaded: boolean;
  /** The sheet, or null when it is closed. */
  sheet: SheetStart | null;
  /** Suggested-schedule pop-ups closed with the x in this run of the app; they stay in Needs you. */
  closedPopups: string[];

  load: () => Promise<void>;
  openSheet: (start: SheetStart) => void;
  closeSheet: () => void;
  /** Saves the draft. Returns true when saved. */
  save: (draft: ScheduleDraft) => Promise<boolean>;
  setOn: (s: Schedule, on: boolean) => Promise<void>;
  remove: (id: string) => Promise<void>;
  run: (id: string) => Promise<void>;
  /** A suggested schedule: Add turns it on, No removes it. */
  decide: (id: string, add: boolean) => Promise<void>;
  closePopup: (id: string) => void;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

/** The draft a schedule stands for, for the on/off switch. */
function draftOf(s: Schedule, on: boolean): ScheduleDraft {
  return { id: s.id, desk_id: s.desk_id, title: s.title, prompt: s.prompt, kind: s.kind, every_minutes: s.every_minutes, at: s.at, days: s.days, on };
}

export const useSchedules = create<SchedulesState>((set, get) => ({
  items: [],
  loaded: false,
  sheet: null,
  closedPopups: [],

  async load() {
    try {
      set({ items: await api.scheduleList(), loaded: true });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  openSheet: (sheet) => set({ sheet }),
  closeSheet: () => set({ sheet: null }),

  async save(draft) {
    try {
      await api.scheduleSave(draft);
      await get().load();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  },

  async setOn(s, on) {
    set({ items: get().items.map((x) => (x.id === s.id ? { ...x, state: on ? "on" : "off" } : x)) });
    try {
      await api.scheduleSave(draftOf(s, on));
    } catch (e) {
      fail(e);
    }
    await get().load();
  },

  async remove(id) {
    set({ items: get().items.filter((x) => x.id !== id) });
    try {
      await api.scheduleDelete(id);
    } catch (e) {
      fail(e);
    }
    await get().load();
  },

  async run(id) {
    try {
      await api.scheduleRun(id);
    } catch (e) {
      fail(e);
    }
    await get().load();
  },

  async decide(id, add) {
    // Take it off the screen at once; the reload confirms.
    const home = useRecord.getState().home;
    if (home) useRecord.setState({ home: { ...home, schedule_suggestions: home.schedule_suggestions.filter((x) => x.id !== id) } });
    set({ items: add ? get().items.map((x) => (x.id === id ? { ...x, state: "on" as const } : x)) : get().items.filter((x) => x.id !== id) });
    try {
      await api.scheduleDecide(id, add);
    } catch (e) {
      fail(e);
    }
    await get().load();
    void useRecord.getState().loadHome();
  },

  closePopup: (id) => set({ closedPopups: [...get().closedPopups, id] }),
}));
