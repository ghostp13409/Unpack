/** The running time of one picture, and the hooks its parts read it with. */
import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type RefObject } from "react";
import { flushSync } from "react-dom";
import { flowAt, pointerAt, pressedAt, shownAt, typedAt, valueAt, type Timeline, type Value } from "./timeline";

export class Clock {
  t: number;
  private parts = new Set<() => void>();
  private painters = new Set<() => void>();

  constructor(
    readonly tl: Timeline,
    t = 0,
  ) {
    this.t = t;
  }

  /** Parts are React; they are only drawn again when what they read has changed. */
  subscribe = (fn: () => void) => {
    this.parts.add(fn);
    return () => void this.parts.delete(fn);
  };

  /** Painters run after the parts: the pointer and the view depend on where things ended up. */
  onPaint(fn: () => void) {
    this.painters.add(fn);
    return () => void this.painters.delete(fn);
  }

  set(t: number) {
    this.t = t;
    flushSync(() => this.parts.forEach((fn) => fn()));
    this.painters.forEach((fn) => fn());
  }
}

export const ClockContext = createContext<Clock | null>(null);

/** Reads something about this moment. `read` must give a plain value, so an unchanged one draws nothing. */
export function useMoment<T extends Value | null>(read: (tl: Timeline, t: number) => T, of?: Clock): T {
  const near = useContext(ClockContext);
  const clock = of ?? near;
  if (!clock) throw new Error("A guide part was drawn outside a stage");
  const get = () => read(clock.tl, clock.t);
  return useSyncExternalStore(clock.subscribe, get, get);
}

const round = (p: number) => Math.round(p * 500) / 500;
export const useShown = (id: string | undefined) => useMoment((tl, t) => (id ? round(shownAt(tl, id, t)) : 1));
/** "open" as a start value means any text later on. */
type Wide<T extends Value> = T extends string ? string : T extends number ? number : boolean;
export const useValue = <T extends Value>(key: string, start: T) => useMoment((tl, t) => valueAt<Value>(tl, key, t, start)) as Wide<T>;
export const useTyped = (id: string) => useMoment((tl, t) => typedAt(tl, id, t).text);
export const useTyping = (id: string) => useMoment((tl, t) => typedAt(tl, id, t).busy);
export const usePressed = (id: string | undefined) => useMoment((tl, t) => (id ? pressedAt(tl, id, t) : false));
export const useFlow = (id: string) => useMoment((tl, t) => flowAt(tl, id, t));
export const useHover = (id: string | undefined) =>
  useMoment((tl, t) => {
    if (!id) return false;
    const at = pointerAt(tl, t);
    return at.to === id && at.p > 0.9;
  });

/** True while the element is on screen and the window is not hidden. */
export function useSeen(ref: RefObject<HTMLElement | null>): boolean {
  const [onScreen, setOnScreen] = useState(false);
  const [awake, setAwake] = useState(() => typeof document === "undefined" || !document.hidden);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver(([e]) => setOnScreen(e.isIntersecting), { threshold: 0.15 });
    io.observe(el);
    const wake = () => setAwake(!document.hidden);
    document.addEventListener("visibilitychange", wake);
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", wake);
    };
  }, [ref]);
  return onScreen && awake;
}

export function useReducedMotion(): boolean {
  const query = "(prefers-reduced-motion: reduce)";
  return useSyncExternalStore(
    (fn) => {
      const m = matchMedia(query);
      m.addEventListener("change", fn);
      return () => m.removeEventListener("change", fn);
    },
    () => matchMedia(query).matches,
    () => false,
  );
}

/** Calls `frame` with the seconds since the last one while `on`. */
export function useFrames(on: boolean, frame: (dt: number) => void) {
  const latest = useRef(frame);
  useLayoutEffect(() => {
    latest.current = frame;
  });
  useEffect(() => {
    if (!on) return;
    let last: number | null = null;
    let id = requestAnimationFrame(function tick(now) {
      // A long gap (a busy moment) slows the picture down instead of making it jump.
      const dt = last === null ? 0 : Math.min((now - last) / 1000, 0.05);
      last = now;
      id = requestAnimationFrame(tick);
      latest.current(dt);
    });
    return () => cancelAnimationFrame(id);
  }, [on]);
}
