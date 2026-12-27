/**
 * Browser stand-in for the message watch. Used only outside Tauri, through mockApi.
 * The list lives in `record.extra.listeners` so Home can offer the suggested ones. All names are made up.
 */
import type { makeRecord } from "./mockDesk";
import type { Listener, ListenerDraft } from "./types";

type MockRecord = ReturnType<typeof makeRecord>;

const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
const inMin = (min: number) => new Date(Date.now() + min * 60_000).toISOString();
let n = 0;

export function makeListeners(record: MockRecord) {
  const list = record.extra.listeners;
  const make = (over: Partial<Listener> & Pick<Listener, "title" | "source">): Listener => ({
    id: `lis-${++n}`,
    state: "on",
    desk_id: null,
    desk_name: null,
    people: [],
    words: [],
    note: "",
    base_minutes: 5,
    config: {},
    last_check_at: null,
    last_news_at: null,
    next_check_at: null,
    last_status: null,
    wakes: 0,
    model_checks: 0,
    free: false,
    waiting: 0,
    ...over,
  });

  list.push(
    make({ title: "Email", source: "email", free: true, last_check_at: ago(2), next_check_at: inMin(58), wakes: 3 }),
    make({ title: "Teams from Jordan and Priya", source: "teams", people: ["Jordan", "Priya"], free: true, desk_id: "desk-1", desk_name: "Alex's importer ask", last_check_at: ago(6), last_news_at: ago(6), next_check_at: inMin(3), wakes: 8, model_checks: 11, waiting: 2 }),
    make({ title: "Team relay", source: "connector", config: { name: "Team relay", tools: ["mcp__relay__check_inbox"] }, last_check_at: ago(12), next_check_at: inMin(20), last_status: "The connector needs you to sign in again.", model_checks: 40 }),
    make({ title: "Teams messages to me", source: "teams", state: "suggested", free: true, note: "Pass on what belongs to a task." }),
    make({ title: "Email to me", source: "email", state: "suggested", free: true, note: "Offer what looks new." }),
  );

  const find = (id: string) => {
    const l = list.find((x) => x.id === id);
    if (!l) throw "That watch is gone.";
    return l;
  };

  return {
    async listenerList(): Promise<Listener[]> {
      await wait();
      return list.map((l) => ({ ...l }));
    },
    async listenerSave(d: ListenerDraft): Promise<Listener> {
      await wait();
      const { id, on, ...fields } = d;
      let l: Listener;
      if (id) {
        l = find(id);
        Object.assign(l, fields, { state: on ? (l.state === "suggested" ? "suggested" : "on") : "off" });
      } else {
        l = make({ ...fields, state: on ? "on" : "off", free: d.source !== "connector" });
        list.push(l);
      }
      l.next_check_at = l.state === "on" ? inMin(l.base_minutes) : null;
      record.notifyChanged();
      return { ...l };
    },
    async listenerDelete(id: string) {
      await wait();
      list.splice(list.indexOf(find(id)), 1);
      record.notifyChanged();
    },
    async listenerDecide(id: string, add: boolean) {
      await wait();
      const l = find(id);
      if (add) l.state = "on";
      else list.splice(list.indexOf(l), 1);
      record.notifyChanged();
    },
    async listenerCheck(id: string): Promise<string> {
      const l = find(id);
      await wait(900);
      l.last_check_at = new Date().toISOString();
      l.next_check_at = inMin(l.base_minutes);
      record.notifyChanged();
      return l.last_status ? "Could not look" : "Nothing new";
    },
  };
}
