import { create } from "zustand";
import * as api from "../lib/api";
import type { Achievement, AchievementInput, Goal, GoalState } from "../lib/types";
import { useRecord } from "./useRecord";
import { useStore } from "./useStore";

interface AchievementsState {
  items: Achievement[];
  goals: Goal[];
  loaded: boolean;
  load: () => Promise<void>;
  /** input.id null adds one by hand (kept at once). Returns true when saved. */
  save: (input: AchievementInput) => Promise<boolean>;
  decide: (id: string, keep: boolean) => Promise<void>;
  /** A suggested piece of work becomes active (keep) or is dropped. */
  decideGoal: (id: string, keep: boolean) => Promise<void>;
  setGoalState: (id: string, state: GoalState) => Promise<void>;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));
const home = () => void useRecord.getState().loadHome();

export const useAchievements = create<AchievementsState>((set, get) => ({
  items: [],
  goals: [],
  loaded: false,

  async load() {
    try {
      const page = await api.achievementsList();
      set({ items: page.achievements, goals: page.goals, loaded: true });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  async save(input) {
    try {
      await api.achievementSave(input);
      await get().load();
      home();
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
    home();
  },

  async decideGoal(id, keep) {
    set({ goals: keep ? get().goals.map((g) => (g.id === id ? { ...g, state: "active" as const } : g)) : get().goals.filter((g) => g.id !== id) });
    try {
      await api.goalDecide(id, keep);
    } catch (e) {
      fail(e);
    }
    await get().load();
    home();
  },

  async setGoalState(id, state) {
    set({ goals: get().goals.map((g) => (g.id === id ? { ...g, state } : g)) });
    try {
      await api.goalSetState(id, state);
    } catch (e) {
      fail(e);
    }
    await get().load();
    home();
  },
}));
