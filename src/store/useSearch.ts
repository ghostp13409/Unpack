import { create } from "zustand";
import * as api from "../lib/api";
import { filterKinds } from "../lib/search";
import type { SearchHit } from "../lib/types";
import { useStore } from "./useStore";

const LIMIT = 50;

interface SearchState {
  query: string;
  /** One of the filter ids in lib/search.ts. */
  filter: string;
  hits: SearchHit[];
  /** True once the first answer for the current box has come back. */
  ready: boolean;
  /** The query the shown hits belong to, for the "Nothing found for" line and the marks. */
  shownQuery: string;
  busy: boolean;

  setQuery: (q: string) => void;
  setFilter: (id: string) => void;
  run: () => Promise<void>;
}

let ticket = 0;

export const useSearch = create<SearchState>((set, get) => ({
  query: "",
  filter: "all",
  hits: [],
  ready: false,
  shownQuery: "",
  busy: false,

  setQuery: (query) => set({ query }),
  setFilter: (filter) => set({ filter }),

  async run() {
    const { query, filter } = get();
    const mine = ++ticket;
    set({ busy: true });
    try {
      const hits = await api.recordSearch(query.trim(), filterKinds(filter), LIMIT);
      // A newer search was started meanwhile: let that one answer.
      if (mine === ticket) set({ hits, ready: true, shownQuery: query.trim(), busy: false });
    } catch (e) {
      if (mine === ticket) {
        set({ busy: false });
        useStore.getState().setError(api.errorMessage(e));
      }
    }
  },
}));
