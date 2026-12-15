/**
 * Browser stand-in for schedules. Used only outside Tauri, through mockApi.
 * The list lives in `record.extra.schedules` so Home can offer the suggested one. All names are made up.
 */
import type { makeDeskApi, makeRecord } from "./mockDesk";
import { whenWords } from "./schedules";
import type { Schedule, ScheduleDraft } from "./types";

type MockRecord = ReturnType<typeof makeRecord>;
type MockDesks = ReturnType<typeof makeDeskApi>;

const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
const inMin = (min: number) => new Date(Date.now() + min * 60_000).toISOString();
let n = 0;

export function makeSchedules(record: MockRecord, desks: MockDesks) {
  const list = record.extra.schedules;
  const nameOf = (id: string | null) => (id ? (desks.desksNow().find((d) => d.id === id)?.name ?? null) : null);
  const make = (over: Partial<Schedule> & Pick<Schedule, "title" | "prompt" | "kind">): Schedule => {
    const s: Schedule = { id: `sch-${++n}`, desk_id: null, desk_name: null, every_minutes: null, at: null, days: [], state: "on", last_run_at: null, last_status: null, next_run_at: null, when: "", ...over };
    s.when = whenWords(s);
    return s;
  };

  list.push(
    make({ title: "Look at chat and email", prompt: "Check my chat and email for anything new and pass it to the right task.", kind: "every", every_minutes: 60, next_run_at: inMin(35) }),
    make({ title: "Morning check", prompt: "Check for updates on every task and tell me what needs me.", kind: "daily", at: "08:30", days: [1, 2, 3, 4, 5], desk_id: "desk-2", last_run_at: ago(60 * 5), last_status: "sent", next_run_at: inMin(60 * 19) }),
    make({ title: "Wrap up the day", prompt: "List what moved today on Atlas and Beacon, in three lines.", kind: "daily", at: "17:00", desk_id: "desk-3", state: "off" }),
    make({ title: "Friday pricing check", prompt: "Look at the Pricing tasks and tell me what is still open before the weekend.", kind: "daily", at: "16:00", days: [5], desk_id: "desk-3", state: "suggested" }),
  );

  /** Same as the real thing: the desk, else the most recently used open desk, else a new "Schedules" desk. */
  async function target(s: Schedule): Promise<string> {
    if (s.desk_id && desks.desksNow().some((d) => d.id === s.desk_id)) return s.desk_id;
    const latest = desks.desksNow()[0];
    return latest ? latest.id : (await desks.deskCreate("Schedules")).id;
  }

  const view = (s: Schedule): Schedule => ({ ...s, desk_name: nameOf(s.desk_id) });

  return {
    async scheduleList(): Promise<Schedule[]> {
      await wait();
      return list.map(view);
    },
    async scheduleSave(d: ScheduleDraft): Promise<Schedule> {
      await wait();
      if (!d.title.trim()) throw "Give it a name.";
      if (!d.prompt.trim()) throw "Say what to do each time.";
      if (d.kind === "every" && (d.every_minutes ?? 0) < 5) throw "The shortest is every 5 minutes.";
      const fields = { desk_id: d.desk_id, title: d.title.trim(), prompt: d.prompt.trim(), kind: d.kind, every_minutes: d.every_minutes, at: d.at, days: d.days };
      let s = d.id ? list.find((x) => x.id === d.id) : undefined;
      if (d.id && !s) throw "That schedule is gone.";
      if (s) Object.assign(s, fields, { state: d.on ? (s.state === "suggested" ? "suggested" : "on") : "off" });
      else {
        s = make({ ...fields, state: d.on ? "on" : "off" });
        list.push(s);
      }
      s.when = whenWords(s);
      s.next_run_at = s.state === "on" ? inMin(s.every_minutes ?? 60) : null;
      record.notifyChanged();
      return view(s);
    },
    async scheduleDelete(id: string) {
      await wait();
      const i = list.findIndex((x) => x.id === id);
      if (i >= 0) list.splice(i, 1);
      record.notifyChanged();
    },
    async scheduleDecide(id: string, add: boolean) {
      await wait();
      const i = list.findIndex((x) => x.id === id);
      if (i < 0) throw "That suggestion is gone.";
      if (add) list[i].state = "on";
      else list.splice(i, 1);
      record.notifyChanged();
    },
    /** Sends the prompt to the desk as a turn marked scheduled. */
    async scheduleRun(id: string) {
      const s = list.find((x) => x.id === id);
      if (!s) throw "That schedule is gone.";
      const deskId = await target(s);
      await desks.deskSend(deskId, s.prompt, s.title);
      s.last_run_at = new Date().toISOString();
      s.last_status = "sent";
      record.notifyChanged();
    },
  };
}
