/**
 * The guide's clock work. A journey is a list of steps, each a list of beats ("move here, click, type this").
 * `compile` lays them on one timeline; every question about a moment ("is this card in yet?", "where is the
 * pointer?") is then a pure function of the time, so any moment can be shown, replayed or jumped to.
 */

export type Value = string | number | boolean;

export type Beat =
  | { do: "wait"; s: number }
  | { do: "move"; to: string; s: number }
  | { do: "click"; on: string }
  | { do: "drag"; id: string; to: string; s: number }
  | { do: "type"; into: string; text: string; s: number }
  | { do: "show"; id: string; s: number }
  | { do: "hide"; id: string; s: number }
  | { do: "set"; key: string; to: Value }
  | { do: "zoom"; on: string | null; by: number; s: number }
  | { do: "light"; id: string; s: number }
  | { do: "flow"; id: string; s: number }
  | { do: "all"; beats: Beat[] }
  | { do: "seq"; beats: Beat[] };

/** Letters a second when no time is given: quick, but readable. */
const TYPE_RATE = 34;

export const wait = (s: number): Beat => ({ do: "wait", s });
export const move = (to: string, s = 0.75): Beat => ({ do: "move", to, s });
/** Moves to the thing, then presses it. */
export const click = (on: string, s = 0.75): Beat => ({ do: "seq", beats: [move(on, s), { do: "wait", s: 0.12 }, { do: "click", on }] });
export const drag = (id: string, to: string, s = 1): Beat => ({ do: "drag", id, to, s });
export const type = (into: string, text: string, s = Math.max(0.5, text.length / TYPE_RATE)): Beat => ({ do: "type", into, text, s });
/** One or more things arrive, one shortly after the other. */
export const show = (...ids: string[]): Beat => stagger(ids.map((id) => ({ do: "show", id, s: 0.5 })));
export const hide = (...ids: string[]): Beat => stagger(ids.map((id) => ({ do: "hide", id, s: 0.35 })));
export const set = (key: string, to: Value): Beat => ({ do: "set", key, to });
/** Goes closer to one thing; `zoom(null)` shows the whole picture again. */
export const zoom = (on: string | null, by = 1.4, s = 1): Beat => ({ do: "zoom", on, by: on ? by : 1, s });
/** A soft ring around a thing for a while. */
export const light = (id: string, s = 1.6): Beat => ({ do: "light", id, s });
/** Something travels along a thread. */
export const flow = (id: string, s = 0.9): Beat => ({ do: "flow", id, s });
export const all = (...beats: Beat[]): Beat => ({ do: "all", beats });
export const seq = (...beats: Beat[]): Beat => ({ do: "seq", beats });
export const stagger = (beats: Beat[], gap = 0.22): Beat => (beats.length === 1 ? beats[0] : all(...beats.map((b, i) => (i === 0 ? b : seq(wait(i * gap), b)))));

export interface Step {
  title: string;
  text: string;
  beats: Beat[];
}

type Leaf = Exclude<Beat, { do: "all" } | { do: "seq" } | { do: "wait" }>;
export type Event = Leaf & { t0: number; t1: number };

export interface StepSpan {
  start: number;
  /** When the picture stops changing; the still picture of the step. */
  rest: number;
  /** Rest plus the time to read the words. */
  end: number;
}

export interface Timeline {
  steps: StepSpan[];
  length: number;
  events: Event[];
  byKey: Map<string, Event[]>;
  pointer: Event[];
  camera: Event[];
}

/** How long a press takes: down, up, and the ring around it. */
export const PRESS = 0.32;

function durationOf(b: Leaf): number {
  if (b.do === "click") return PRESS;
  if (b.do === "set") return 0;
  return b.s;
}

function place(beat: Beat, t: number, out: Event[]): number {
  if (beat.do === "wait") return t + beat.s;
  if (beat.do === "seq") return beat.beats.reduce((at, b) => place(b, at, out), t);
  if (beat.do === "all") return beat.beats.reduce((end, b) => Math.max(end, place(b, t, out)), t);
  const t1 = t + durationOf(beat);
  out.push({ ...beat, t0: t, t1 } as Event);
  // A ring is decoration: the next beat does not wait for it.
  return beat.do === "light" ? t : t1;
}

/** Seconds a person needs for a line of text, over and above looking at the picture. */
export function readingTime(step: Pick<Step, "title" | "text">): number {
  const words = `${step.title} ${step.text}`.trim().split(/\s+/).length;
  return words / 3.6;
}

const keyOf = (e: Event): string | null => {
  switch (e.do) {
    case "show":
    case "hide":
      return `in:${e.id}`;
    case "type":
      return `type:${e.into}`;
    case "set":
      return `set:${e.key}`;
    case "light":
      return `light:${e.id}`;
    case "flow":
      return `flow:${e.id}`;
    case "click":
      return `click:${e.on}`;
    case "drag":
      return `drag:${e.id}`;
    default:
      return null;
  }
};

export function compile(steps: Step[]): Timeline {
  const events: Event[] = [];
  const spans: StepSpan[] = [];
  let t = 0;
  for (const step of steps) {
    const start = t;
    const rest = step.beats.reduce((at, b) => place(b, at, events), t);
    const end = Math.max(rest + 1.6, start + readingTime(step) + 1.2);
    spans.push({ start, rest, end });
    t = end;
  }
  events.sort((a, b) => a.t0 - b.t0);
  const byKey = new Map<string, Event[]>();
  for (const e of events) {
    const key = keyOf(e);
    if (!key) continue;
    const list = byKey.get(key);
    if (list) list.push(e);
    else byKey.set(key, [e]);
  }
  return {
    steps: spans,
    length: t,
    events,
    byKey,
    pointer: events.filter((e) => e.do === "move" || e.do === "drag" || e.do === "click"),
    camera: events.filter((e) => e.do === "zoom"),
  };
}

// ---------- what a moment looks like ----------

export const clamp01 = (x: number) => (x < 0 ? 0 : x > 1 ? 1 : x);
export const easeOut = (p: number) => 1 - (1 - p) ** 3;
export const easeInOut = (p: number) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2);

const part = (e: Event, t: number) => (e.t1 <= e.t0 ? 1 : clamp01((t - e.t0) / (e.t1 - e.t0)));

/** The last event of a list that has started by `t`. */
function latest(list: Event[] | undefined, t: number): Event | null {
  let found: Event | null = null;
  for (const e of list ?? []) {
    if (e.t0 > t) break;
    found = e;
  }
  return found;
}

/** 0 = not there, 1 = there. A thing that is shown at some point starts out hidden; all others are there. */
export function shownAt(tl: Timeline, id: string, t: number): number {
  const list = tl.byKey.get(`in:${id}`);
  if (!list) return 1;
  const e = latest(list, t);
  if (!e) return list[0].do === "show" ? 0 : 1;
  return e.do === "show" ? easeOut(part(e, t)) : 1 - easeInOut(part(e, t));
}

export function valueAt<T extends Value>(tl: Timeline, key: string, t: number, start: T): T {
  const e = latest(tl.byKey.get(`set:${key}`), t);
  return e?.do === "set" ? (e.to as T) : start;
}

/** What is in a text box, and whether it is being typed right now. */
export function typedAt(tl: Timeline, id: string, t: number): { text: string; busy: boolean } {
  const e = latest(tl.byKey.get(`type:${id}`), t);
  if (e?.do !== "type") return { text: "", busy: false };
  const p = part(e, t);
  return { text: e.text.slice(0, Math.round(e.text.length * p)), busy: p < 1 };
}

/** The ring: comes in quickly, fades out at the end. */
export function lightAt(tl: Timeline, id: string, t: number): number {
  const e = latest(tl.byKey.get(`light:${id}`), t);
  if (!e || t >= e.t1) return 0;
  return Math.min(clamp01((t - e.t0) / 0.3), clamp01((e.t1 - t) / 0.4));
}

/** How far a thing has travelled along its thread, or null when nothing travels. */
export function flowAt(tl: Timeline, id: string, t: number): number | null {
  const e = latest(tl.byKey.get(`flow:${id}`), t);
  if (!e || t >= e.t1) return null;
  return easeInOut(part(e, t));
}

export function pressedAt(tl: Timeline, id: string, t: number): boolean {
  const e = latest(tl.byKey.get(`click:${id}`), t);
  return !!e && t < e.t0 + PRESS * 0.55;
}

export interface PointerAt {
  /** Null means its resting place at the edge of the picture. */
  from: string | null;
  to: string | null;
  p: number;
  /** The move that is on, by its place in `tl.pointer`; a new number means a new path. */
  leg: number;
  down: boolean;
  ripple: number | null;
  /** The thing that is being carried. */
  carry: string | null;
}

export function pointerAt(tl: Timeline, t: number): PointerAt {
  let from: string | null = null;
  let to: string | null = null;
  let p = 1;
  let leg = -1;
  let down = false;
  let ripple: number | null = null;
  let carry: string | null = null;
  for (let i = 0; i < tl.pointer.length; i++) {
    const e = tl.pointer[i];
    if (e.t0 > t) break;
    if (e.do === "click") {
      if (t < e.t0 + 0.6) {
        ripple = clamp01((t - e.t0) / 0.6);
        down = t < e.t0 + PRESS * 0.55;
      }
    } else if (e.do === "move") {
      from = to;
      to = e.to;
      p = easeInOut(part(e, t));
      leg = i;
      carry = null;
    } else if (e.do === "drag") {
      from = e.id;
      to = e.to;
      p = easeInOut(part(e, t));
      leg = i;
      carry = t < e.t1 ? e.id : null;
      down = t < e.t1;
    }
  }
  return { from, to, p, leg, down, ripple, carry };
}

export interface CameraAt {
  from: { on: string | null; by: number };
  to: { on: string | null; by: number };
  p: number;
}

export function cameraAt(tl: Timeline, t: number): CameraAt {
  let from: CameraAt["from"] = { on: null, by: 1 };
  let to: CameraAt["to"] = { on: null, by: 1 };
  let p = 1;
  for (const e of tl.camera) {
    if (e.t0 > t || e.do !== "zoom") break;
    from = to;
    to = { on: e.on, by: e.by };
    p = easeInOut(part(e, t));
  }
  return { from, to, p };
}

export function stepAt(tl: Timeline, t: number): number {
  const i = tl.steps.findIndex((s) => t < s.end);
  return i < 0 ? tl.steps.length - 1 : i;
}

/** Every id the beats point at, for the check that they are all in the picture. */
export function targetsOf(tl: Timeline): string[] {
  const ids = new Set<string>();
  for (const e of tl.events) {
    if (e.do === "move" || e.do === "drag") ids.add(e.to);
    if (e.do === "drag" || e.do === "show" || e.do === "hide" || e.do === "light" || e.do === "flow") ids.add(e.id);
    if (e.do === "click") ids.add(e.on);
    if (e.do === "type") ids.add(e.into);
    if (e.do === "zoom" && e.on) ids.add(e.on);
  }
  return [...ids];
}

// ---------- geometry ----------

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * The corner of the part of the picture that is seen when looking at `box`, `seen` wide and high.
 * It stays inside the picture where it can.
 */
export function lookAt(box: Box, seen: { w: number; h: number }, whole: { w: number; h: number }): { x: number; y: number } {
  const fit = (mid: number, size: number, full: number) => (size >= full ? (full - size) / 2 : Math.min(Math.max(mid - size / 2, 0), full - size));
  return { x: fit(box.x + box.w / 2, seen.w, whole.w), y: fit(box.y + box.h / 2, seen.h, whole.h) };
}

/** A hand does not move in a straight line: a small bow to one side. */
export function pathPoint(a: { x: number; y: number }, b: { x: number; y: number }, p: number): { x: number; y: number } {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const far = Math.hypot(dx, dy) || 1;
  const bow = Math.sin(p * Math.PI) * Math.min(26, far * 0.1);
  return { x: a.x + dx * p + (dy / far) * bow, y: a.y + dy * p - (dx / far) * bow };
}
