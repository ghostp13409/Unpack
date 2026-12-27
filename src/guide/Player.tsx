/** One journey, large: the moving picture, what it shows in a line or two, and the way through it. */
import { ArrowLeft, ArrowRight, ArrowUpRight, Pause, Play, RotateCcw, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "../components/Button";
import { useRecord } from "../store/useRecord";
import { useStore } from "../store/useStore";
import { Clock, useFrames, useMoment, useReducedMotion, useSeen } from "./clock";
import { JOURNEYS } from "./journeys";
import { Preview } from "./Preview";
import { Stage } from "./Stage";
import { clamp01, compile, stepAt } from "./timeline";
import type { Journey } from "./types";
import { focusBack, tryIt, useGuide } from "./useGuide";

/** Pressing Next in the middle of a step runs the rest of it quickly, so nothing just jumps into place. */
const HURRY = 0.32;

export function Player({ journey }: { journey: Journey }) {
  const play = useGuide((s) => s.play);
  const markWatched = useGuide((s) => s.markWatched);
  const reduced = useReducedMotion();
  const box = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const bars = useRef<HTMLDivElement>(null);
  const clock = useMemo(() => {
    const tl = compile(journey.steps);
    return new Clock(tl, reduced ? tl.steps[0].rest : 0);
  }, [journey, reduced]);
  const { steps } = clock.tl;
  const last = steps.length - 1;

  const step = useMoment((tl, t) => stepAt(tl, t), clock);
  /** auto: goes on to the next step by itself. */
  const [auto, setAuto] = useState(!reduced);
  const [running, setRunning] = useState(!reduced);
  const [ended, setEnded] = useState(false);
  const [cut, setCut] = useState(0);
  const hurry = useRef<{ to: number; rate: number } | null>(null);
  const seen = useSeen(stage);

  const index = JOURNEYS.indexOf(journey);
  const next = JOURNEYS[(index + 1) % JOURNEYS.length];

  const finish = useCallback(() => {
    setRunning(false);
    setEnded(true);
    markWatched(journey.id);
  }, [journey, markWatched]);

  useFrames(running && seen, (dt) => {
    const rush = hurry.current;
    if (rush) {
      const t = clock.t + dt * rush.rate;
      if (t < rush.to) return clock.set(t);
      hurry.current = null;
      return clock.set(steps[step + 1].start);
    }
    const now = steps[step];
    const t = clock.t + dt;
    if (!auto && t >= now.rest) {
      clock.set(now.rest);
      setRunning(false);
    } else if (t >= now.end && step === last) {
      clock.set(now.rest);
      finish();
    } else clock.set(t);
  });

  const go = useCallback(
    (to: number) => {
      hurry.current = null;
      setEnded(false);
      setCut((n) => n + 1);
      clock.set(reduced ? steps[to].rest : steps[to].start);
      if (!reduced) setRunning(true);
    },
    [clock, reduced, steps],
  );
  const forward = useCallback(() => {
    if (ended) return play(next.id);
    if (step === last) {
      clock.set(steps[last].rest);
      return finish();
    }
    if (reduced) return go(step + 1);
    const { rest, start } = { rest: steps[step].rest, start: steps[step + 1].start };
    if (clock.t < rest - 0.05) hurry.current = { to: rest, rate: Math.max(1, (rest - clock.t) / HURRY) };
    else clock.set(start);
    setRunning(true);
  }, [ended, step, last, steps, clock, reduced, finish, go, play, next]);
  const back = useCallback(() => {
    if (ended) return go(last);
    if (step > 0) go(step - 1);
  }, [ended, step, last, go]);
  const toggle = useCallback(() => {
    if (reduced) return;
    if (ended) return go(0);
    if (running) {
      setRunning(false);
      setAuto(false);
      return;
    }
    setAuto(true);
    setRunning(true);
  }, [running, ended, reduced, go]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      // Something was opened over the player (Needs you, Capture): the keys are for that.
      if (useRecord.getState().drawerOpen || useStore.getState().captureOpen) return;
      const onButton = (e.target as HTMLElement | null)?.closest?.("button");
      if (e.key === "ArrowRight") forward();
      else if (e.key === "ArrowLeft") back();
      else if (e.key === "Escape") play(null);
      else if (e.key === " " && !onButton) toggle();
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [forward, back, toggle, play]);

  // The focus goes into the player, stays in it, and goes back where it was.
  useEffect(() => {
    box.current?.focus();
    const keep = (e: FocusEvent) => {
      // Only the side bar is still behind it; the title bar and what it opens stay usable.
      if ((e.target as HTMLElement | null)?.closest?.(".rail")) box.current?.focus();
    };
    document.addEventListener("focusin", keep);
    return () => {
      document.removeEventListener("focusin", keep);
      focusBack();
    };
  }, []);

  useEffect(() => {
    const paint = () => {
      steps.forEach((s, i) => {
        const el = bars.current?.children[i]?.firstElementChild as HTMLElement | undefined;
        if (el) el.style.transform = `scaleX(${reduced ? (clock.t >= s.start ? 1 : 0) : clamp01((clock.t - s.start) / (s.end - s.start))})`;
      });
    };
    paint();
    return clock.onPaint(paint);
  }, [clock, steps, reduced]);

  const now = journey.steps[step];
  return (
    <div className={`g-player tint-${journey.tint}`} role="dialog" aria-modal="true" aria-label={journey.title} ref={box} tabIndex={-1}>
      <header className="g-player-top">
        <h2>{journey.title}</h2>
        <div className="g-bars" ref={bars}>
          {journey.steps.map((s, i) => (
            <button key={s.title} onClick={() => go(i)} aria-label={`Step ${i + 1}: ${s.title}`} aria-current={i === step ? "step" : undefined} title={s.title}>
              <i style={ended ? { transform: "scaleX(1)" } : undefined} />
            </button>
          ))}
        </div>
        <button className="icon-btn" onClick={() => play(null)} aria-label="Close" title="Close (Esc)">
          <X size={17} />
        </button>
      </header>

      <div className="g-player-mid">
        <div className="g-frame" ref={stage}>
          <Stage clock={clock} tint={journey.tint} live={running && seen}>
            <journey.Scene />
          </Stage>
          {cut > 0 && <span className="g-cut" key={cut} />}
          {ended && (
            <div className="g-end">
              <div className="g-end-try">
                <h3>Your turn</h3>
                <p>{journey.tryIt.go === "desk" ? "This opens a front desk with a message ready. You can change it, and nothing is sent until you press Send." : "This opens the real screen."}</p>
                <Button variant="primary" onClick={() => void tryIt(journey.tryIt)}>
                  {journey.tryIt.label} <ArrowUpRight size={14} />
                </Button>
              </div>
              <button className="g-end-next" onClick={() => play(next.id)}>
                <Preview journey={next} playing />
                <span>
                  <small>Next</small>
                  <b>{next.title}</b>
                </span>
                <ArrowRight size={16} />
              </button>
            </div>
          )}
        </div>
      </div>

      <footer className="g-player-low">
        <div className="g-words" key={step} aria-live="polite">
          <h3>{now.title}</h3>
          <p>{now.text}</p>
        </div>
        <div className="g-controls">
          <button className="icon-btn" onClick={() => go(ended ? 0 : step)} aria-label={ended ? "Watch again" : "Play this step again"} title={ended ? "Watch again" : "Play this step again"}>
            <RotateCcw size={16} />
          </button>
          {!reduced && (
            <button className="icon-btn" onClick={toggle} aria-label={running ? "Pause" : "Play"} title={running ? "Pause (Space)" : "Play (Space)"}>
              {running ? <Pause size={16} /> : <Play size={16} />}
            </button>
          )}
          <Button onClick={back} disabled={step === 0 && !ended}>
            <ArrowLeft size={14} /> Back
          </Button>
          <Button variant="primary" onClick={forward}>
            {ended ? "Next journey" : step === last ? "Finish" : "Next"} <ArrowRight size={14} />
          </Button>
        </div>
      </footer>
    </div>
  );
}
