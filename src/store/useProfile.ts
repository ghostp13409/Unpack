import { create } from "zustand";
import * as api from "../lib/api";
import type { Profile, TerminalCheck } from "../lib/types";
import { useStore } from "./useStore";

interface ProfileState {
  profile: Profile | null;
  loaded: boolean;
  /** What the last terminal check found; null until asked. */
  check: TerminalCheck | null;
  checking: boolean;

  load: () => Promise<void>;
  /** Saves the whole profile; true when it worked. */
  save: (profile: Profile) => Promise<boolean>;
  /** Saves part of the profile on top of what is there. */
  update: (patch: Partial<Profile>) => Promise<boolean>;
  recheck: () => Promise<void>;
}

const fail = (e: unknown) => useStore.getState().setError(api.errorMessage(e));

export const useProfile = create<ProfileState>((set, get) => ({
  profile: null,
  loaded: false,
  check: null,
  checking: false,

  async load() {
    try {
      set({ profile: await api.profileGet(), loaded: true });
    } catch (e) {
      set({ loaded: true });
      fail(e);
    }
  },

  async save(profile) {
    const before = get().profile;
    set({ profile });
    try {
      await api.profileSave(profile);
      return true;
    } catch (e) {
      set({ profile: before });
      fail(e);
      return false;
    }
  },

  async update(patch) {
    const base = get().profile;
    if (!base) return false;
    return get().save({ ...base, ...patch });
  },

  async recheck() {
    if (get().checking) return;
    set({ checking: true });
    try {
      set({ check: await api.terminalCheck() });
    } catch (e) {
      fail(e);
    } finally {
      set({ checking: false });
    }
  },
}));
