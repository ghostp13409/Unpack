/** Draws one moment of a journey at any size: the backdrop, the picture, the pointer, and where we look. */
import { useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { Clock, ClockContext } from "./clock";
import { cameraAt, clamp01, easeInOut, lightAt, lookAt, pathPoint, pointerAt, type Box } from "./timeline";
import type { Tint } from "./types";

export const PICTURE = { w: 960, h: 540 };
/** Where the pointer waits before its first move. */
const EDGE = { x: 900, y: 580 };

interface Props {
  clock: Clock;
  tint: Tint;
  children: ReactNode;
  /** Look at one thing all the time, for a small preview, instead of following the journey's own view. */
  look?: { on: string | null; by: number };
  /** Something on the stage moves by itself (the small signs that a session is working). */
  live: boolean;
  pointer?: boolean;
  /** Keep this part of the width, from the left, free of the picture (for words laid over the backdrop). */
  free?: number;
}

/** On a large stage everything is easy to read already, so it needs to go less close. */
const closeness = (by: number, base: number) => 1 + (by - 1) * Math.min(1, Math.max(0.55, 1.75 - base));

export function Stage({ clock, tint, children, look, live, pointer = true, free = 0 }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const world = useRef<HTMLDivElement>(null);
  const back = useRef<HTMLDivElement>(null);
  const hand = useRef<HTMLDivElement>(null);
  const rings = useRef<HTMLDivElement>(null);
  const lookOn = look?.on;
  const lookBy = look?.by;

  const paint = useMemo(() => {
    const boxes = new Map<string, Box>();
    let landed = { ...EDGE };
    let origin = { ...EDGE };
    let leg = -1;
    let lastT = clock.t;
    const lights = [...new Set(clock.tl.events.flatMap((e) => (e.do === "light" ? [e.id] : [])))];

    /** Where a thing is in the picture, with no regard to zoom or to it sliding in. A thing that is gone keeps its last place. */
    const boxOf = (id: string | null): Box => {
      if (!id) return { x: 0, y: 0, ...PICTURE };
      const el = world.current?.querySelector<HTMLElement>(`[data-g="${id}"]`);
      if (el && el.offsetParent) {
        let x = 0;
        let y = 0;
        for (let n: HTMLElement | null = el; n && n !== world.current; n = n.offsetParent as HTMLElement | null) {
          x += n.offsetLeft + (n === el ? 0 : n.clientLeft);
          y += n.offsetTop + (n === el ? 0 : n.clientTop);
        }
        boxes.set(id, { x, y, w: el.offsetWidth, h: el.offsetHeight });
      }
      return boxes.get(id) ?? { x: PICTURE.w / 2, y: PICTURE.h / 2, w: 0, h: 0 };
    };
    const mid = (b: Box) => ({ x: b.x + b.w / 2, y: b.y + b.h / 2 });

    return () => {
      if (!root.current || !world.current) return;
      const full = root.current.clientWidth;
      const left = full * free;
      const cw = full - left;
      const ch = root.current.clientHeight;
      if (!cw || !ch) return;
      const t = clock.t;
      const base = (free ? Math.min : Math.max)(cw / PICTURE.w, ch / PICTURE.h);

      // the view
      const view = (v: { on: string | null; by: number }) => {
        const box = boxOf(v.on);
        // Never so close that a wide thing is cut off at its sides.
        const z = lookBy ? base * v.by : Math.max(base, Math.min(base * closeness(v.by, base), cw / (box.w + 36)));
        return { z, ...lookAt(box, { w: cw / z, h: ch / z }, PICTURE) };
      };
      const cam = lookBy ? null : cameraAt(clock.tl, t);
      const a = view(cam ? cam.from : { on: lookOn ?? null, by: lookBy ?? 1 });
      const b = cam && cam.p > 0 ? view(cam.to) : a;
      const p = cam ? cam.p : 0;
      const z = a.z + (b.z - a.z) * p;
      const x = a.x + (b.x - a.x) * p;
      const y = a.y + (b.y - a.y) * p;
      const place = (px: number, py: number) => `translate(${left + (px - x) * z}px, ${(py - y) * z}px)`;
      world.current.style.transform = `${place(0, 0)} scale(${z})`;
      // The backdrop follows a little less, which gives the picture some depth.
      const bz = Math.max(full / PICTURE.w, ch / PICTURE.h) * (1 + (z / base - 1) * 0.35);
      if (back.current) back.current.style.transform = `scale(${bz}) translate(${-x * 0.35}px, ${-y * 0.35}px)`;

      // things that are being carried
      for (const e of clock.tl.pointer) {
        if (e.do !== "drag") continue;
        const el = world.current.querySelector<HTMLElement>(`[data-g="${e.id}"]`);
        if (!el) continue;
        if (t < e.t0) {
          el.style.translate = "";
          continue;
        }
        const from = mid(boxOf(e.id));
        const at = pathPoint(from, mid(boxOf(e.to)), easeInOut(clamp01((t - e.t0) / (e.t1 - e.t0))));
        el.style.translate = `${at.x - from.x}px ${at.y - from.y}px`;
      }

      // the pointer
      const hp = pointerAt(clock.tl, t);
      if (hand.current) {
        const jumped = t < lastT || (t - lastT > 0.5 && hp.leg !== leg);
        if (hp.leg !== leg || jumped) {
          origin = jumped ? (hp.from ? mid(boxOf(hp.from)) : { ...EDGE }) : hp.carry ? mid(boxOf(hp.carry)) : { ...landed };
          // Landed already: stay there even when things move underneath.
          if (jumped || hp.leg !== leg) landed = hp.to ? pathPoint(origin, mid(boxOf(hp.to)), hp.p) : { ...EDGE };
          leg = hp.leg;
        }
        if (hp.p < 1 && hp.to) landed = pathPoint(origin, mid(boxOf(hp.to)), hp.p);
        hand.current.style.transform = `${place(landed.x, landed.y)} scale(${Math.min(1.25, Math.max(0.62, base))})`;
        hand.current.style.opacity = pointer && hp.leg >= 0 ? "1" : "0";
        hand.current.dataset.down = String(hp.down);
        hand.current.style.setProperty("--ring", hp.ripple === null ? "1" : String(hp.ripple));
      }
      lastT = t;

      // soft rings
      if (rings.current) {
        lights.forEach((id, i) => {
          const el = rings.current!.children[i] as HTMLElement | undefined;
          if (!el) return;
          const on = pointer ? lightAt(clock.tl, id, t) : 0;
          el.style.opacity = String(on);
          if (on === 0) return;
          const box = boxOf(id);
          const pad = 3 + (1 - on) * 7;
          el.style.transform = place(box.x - pad, box.y - pad);
          el.style.width = `${(box.w + pad * 2) * z}px`;
          el.style.height = `${(box.h + pad * 2) * z}px`;
        });
      }
    };
  }, [clock, lookOn, lookBy, pointer, free]);

  useLayoutEffect(() => {
    paint();
    const off = clock.onPaint(paint);
    const ro = new ResizeObserver(paint);
    if (root.current) ro.observe(root.current);
    void document.fonts?.ready.then(paint);
    return () => {
      off();
      ro.disconnect();
    };
  }, [clock, paint]);

  const lights = useMemo(() => [...new Set(clock.tl.events.flatMap((e) => (e.do === "light" ? [e.id] : [])))], [clock]);

  return (
    <div className={`g-stage tint-${tint}`} ref={root} data-live={live} aria-hidden="true">
      <div className="g-back" ref={back}>
        <i />
        <i />
        <i />
      </div>
      <ClockContext.Provider value={clock}>
        <div className="g-world" ref={world}>
          {children}
        </div>
      </ClockContext.Provider>
      <div className="g-rings" ref={rings}>
        {lights.map((id) => (
          <span key={id} />
        ))}
      </div>
      <div className="g-hand" ref={hand}>
        <span className="g-hand-ring" />
        <svg width="22" height="26" viewBox="0 0 22 26">
          <path d="M3 2.2v17.6c0 .8 1 1.2 1.5.6l4-4.2 2.9 6.6c.3.6 1 .9 1.6.6l1.7-.7c.6-.3.9-1 .6-1.6l-2.9-6.5h5.7c.8 0 1.2-1 .6-1.5L4.5 1.6C3.9 1 3 1.4 3 2.2z" />
        </svg>
      </div>
    </div>
  );
}
