/**
 * Browser preview only (dev server, no Tauri): sets up a screen from the URL hash so
 * screenshots can show any state, e.g. `#view=desks&desk=desk-2&send=Hi&theme=dark`.
 * Keys: theme, detail (1|0), view, task, space (id), drawer (1), desk, send, file, scroll (bottom), q (search words), kind (search chip id), quiet (1 = hide the pop-up), sheet (new = the New schedule sheet), welcome (1 = show the welcome sheet), logins (1 = two logins set up), noherdr (1 = no Herdr found); `view=import` opens the bring-in screen.
 */
import { useDesks } from "../store/useDesks";
import { useListeners } from "../store/useListeners";
import { useProfile } from "../store/useProfile";
import { useRecord } from "../store/useRecord";
import { useSchedules } from "../store/useSchedules";
import { useSearch } from "../store/useSearch";
import { useStore, type View } from "../store/useStore";
import * as api from "./api";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function applyDevHash() {
  const q = new URLSearchParams(location.hash.slice(1));
  if ([...q.keys()].length === 0) return;
  const theme = q.get("theme");
  if (theme) {
    const s = await api.getSettings();
    await api.saveSettings({ ...s.settings, theme });
    await useStore.getState().loadSettings();
  }
  if (q.has("detail")) useRecord.getState().setDetailed(q.get("detail") === "1");
  await Promise.all([useSchedules.getState().load(), useDesks.getState().load(), useRecord.getState().loadHome(), useProfile.getState().load()]);
  if (q.get("quiet") === "1") for (const s of useRecord.getState().home?.suggestions ?? []) useRecord.getState().closeSuggestionPopup(s.id);
  if (q.get("quiet") === "1") for (const s of useRecord.getState().home?.schedule_suggestions ?? []) useSchedules.getState().closePopup(s.id);
  if (q.get("quiet") === "1") for (const l of useRecord.getState().home?.listener_suggestions ?? []) useListeners.getState().closePopup(l.id);
  const task = q.get("task");
  const desk = q.get("desk");
  const view = q.get("view") as View | null;
  const space = q.get("space");
  if (task) useRecord.getState().openTask(task);
  else if (space) useRecord.getState().openSpace(space);
  else if (desk) useDesks.getState().open(desk);
  else if (view) useStore.getState().setView(view);
  if (q.get("sheet") === "new") useSchedules.getState().openSheet({ schedule: null, deskId: q.get("desk") });
  if (q.get("drawer") === "1") useRecord.getState().setDrawer(true);
  if (q.has("q")) useSearch.getState().setQuery(q.get("q") ?? "");
  if (q.has("kind")) useSearch.getState().setFilter(q.get("kind") ?? "all");
  const send = q.get("send");
  if (send) {
    await wait(300);
    await useDesks.getState().send(send);
  }
  const file = q.get("file");
  if (file) await useRecord.getState().openFile(file);
  if (q.get("scroll") === "bottom") {
    await wait(400);
    document.querySelectorAll(".page, .conv-scroll").forEach((el) => (el.scrollTop = el.scrollHeight));
  }
}
