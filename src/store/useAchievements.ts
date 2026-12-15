import { create } from "zustand";
import * as api from "../lib/api";
import type { Achievement } from "../lib/types";
import { useRecord } from "./useRecord";
import { useStore } from "./useStore";

interface AchievementsState {
  items: Achievement[];
  loaded: boolean;
  load: () => Promise<void>;
  /** id null adds one by hand (kept at once). Returns true when saved. */
  save: (id: string | null, title: string, background: string, value: string, happenedOn: string) => Promise<boolean>;
  decide: (id: string, keep: boolean) => Promise<void>;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

export const useAchievements = create<AchievementsState>((set, get) => ({
  items: [],
  loaded: false,

  async load() {
    try {
      set({ items: await api.achievementsList(), loaded: true });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  async save(id, title, background, value, happenedOn) {
    try {
      await api.achievementSave(id, title.trim(), background.trim(), value.trim(), happenedOn);
      await get().load();
      void useRecord.getState().loadHome();
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  },

  async decide(id, keep) {
    // Take it off the screen at once; the reload confirms.
    set({ items: keep ? get().items.map((a) => (a.id === id ? { ...a, status: "kept" as const } : a)) : get().items.filter((a) => a.id !== id) });
    try {
      await api.achievementDecide(id, keep);
    } catch (e) {
      fail(e);
    }
    await get().load();
    void useRecord.getState().loadHome();
  },
}));
