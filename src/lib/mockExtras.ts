/**
 * Browser stand-in for search and achievements. Used only outside Tauri, through mockApi.
 * All names are made up.
 */
import type { Achievement, SearchHit, SearchKind } from "./types";
import type { makeRecord } from "./mockDesk";

type MockRecord = ReturnType<typeof makeRecord>;

const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
const DEFAULT_KINDS: SearchKind[] = ["decision", "finding"];

export function makeExtras(record: MockRecord) {
  /** Everything the mock record knows, as search hits. */
  function allHits(): SearchHit[] {
    const hits: SearchHit[] = [];
    for (const r of record.records) {
      const base = { task_id: r.task.id, slug: r.slug, task_title: r.task.title, space: r.space, why: null, replaced: null, path: null, sender: null };
      hits.push({ ...base, kind: "task", ref_id: r.task.id, text: r.task.title, when: r.task.created_at });
      for (const e of r.entries) {
        hits.push({ ...base, kind: e.kind as SearchKind, ref_id: e.id, text: e.body, why: e.why, replaced: e.replaced_body, when: e.created_at });
        if (e.source) hits.push({ ...base, kind: "source", ref_id: e.source.id, text: e.source.body, sender: e.source.sender, path: e.source.file_path, when: e.source.received_at ?? e.created_at });
      }
      for (const f of r.files) hits.push({ ...base, kind: "file", ref_id: f.id, text: f.summary || f.title, path: f.path, when: f.created_at });
    }
    return hits.sort((a, b) => b.when.localeCompare(a.when));
  }

  return {
    async recordSearch(query: string, kinds: string[], limit: number): Promise<SearchHit[]> {
      await wait(120);
      const q = query.trim().toLowerCase();
      const words = q.split(/\s+/).filter(Boolean);
      const want = kinds.length ? kinds : q ? null : DEFAULT_KINDS;
      return allHits()
        .filter((h) => (want ? want.includes(h.kind) : true))
        .filter((h) => {
          if (!words.length) return true;
          const hay = [h.text, h.why, h.replaced, h.task_title, h.path, h.sender].filter(Boolean).join(" ").toLowerCase();
          return words.every((w) => hay.includes(w));
        })
        .slice(0, limit);
    },

    async achievementsList(): Promise<Achievement[]> {
      await wait();
      return record.extra.achievements.slice().sort((a, b) => b.happened_on.localeCompare(a.happened_on)).map((a) => ({ ...a }));
    },

    async achievementSave(id: string | null, title: string, background: string, value: string, happenedOn: string): Promise<Achievement> {
      await wait();
      if (!title.trim()) throw "Give it a title.";
      const list = record.extra.achievements;
      if (id === null) {
        const a: Achievement = { id: `ach-new-${list.length + 1}`, task_id: null, slug: null, task_title: "", space: "", title: title.trim(), background: background.trim(), value: value.trim(), happened_on: happenedOn, status: "kept", files: [], messages: 0 };
        list.push(a);
        record.notifyChanged();
        return { ...a };
      }
      const a = list.find((x) => x.id === id);
      if (!a) throw "That achievement is gone.";
      Object.assign(a, { title: title.trim(), background: background.trim(), value: value.trim(), happened_on: happenedOn });
      record.notifyChanged();
      return { ...a };
    },

    async achievementDecide(id: string, keep: boolean): Promise<void> {
      await wait();
      const list = record.extra.achievements;
      const i = list.findIndex((x) => x.id === id);
      if (i < 0) throw "That achievement is gone.";
      if (keep) list[i].status = "kept";
      else list.splice(i, 1);
      record.notifyChanged();
    },
  };
}
