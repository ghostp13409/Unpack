import { create } from "zustand";
import { latestDesk } from "../lib/desks";
import { useDesks } from "../store/useDesks";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import type { TryIt } from "./types";

const KEY = "unpack.guideWatched";

export function readWatched(): string[] {
  try {
    const got: unknown = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(got) ? got.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

let cameFrom: HTMLElement | null = null;
/** Puts the focus back on the card or button that opened the player. */
export const focusBack = () => cameFrom?.isConnected && cameFrom.focus({ preventScroll: true });

interface GuideState {
  tab: "guide" | "new";
  /** The journey in the player, by id. */
  open: string | null;
  watched: string[];
  setTab: (tab: GuideState["tab"]) => void;
  play: (id: string | null) => void;
  markWatched: (id: string) => void;
}

export const useGuide = create<GuideState>((set, get) => ({
  tab: "guide",
  open: null,
  watched: readWatched(),
  setTab: (tab) => set({ tab }),
  play(open) {
    // Taken here: once the player is up, the page behind it has already lost the focus.
    if (open && !get().open) cameFrom = document.activeElement as HTMLElement | null;
    set({ open });
  },
  markWatched(id) {
    if (get().watched.includes(id)) return;
    const watched = [...get().watched, id];
    set({ watched });
    try {
      localStorage.setItem(KEY, JSON.stringify(watched));
    } catch {
      /* private mode: just keep it for this run */
    }
  },
}));

/** Goes to the real screen. A message is only filled in, never sent, and never over one the person had begun. */
export async function tryIt(t: TryIt) {
  useGuide.getState().play(null);
  if (t.go === "view") useStore.getState().setView(t.view);
  else if (t.go === "needs") {
    useStore.getState().setView("home");
    useRecord.getState().setDrawer(true);
  } else {
    const { desks, drafts, open, prepare } = useDesks.getState();
    const desk = latestDesk(desks);
    if (desk && drafts[desk.id]?.trim()) open(desk.id);
    else await prepare(t.say);
  }
}
