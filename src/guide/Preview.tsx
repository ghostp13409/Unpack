/** A small picture of one journey. Still, until the pointer rests on its card or the card has the focus. */
import { useEffect, useMemo, useRef } from "react";
import { Clock, useFrames, useReducedMotion, useSeen } from "./clock";
import { Stage } from "./Stage";
import { compile } from "./timeline";
import type { Journey } from "./types";

export function Preview({ journey, playing }: { journey: Journey; playing: boolean }) {
  const root = useRef<HTMLDivElement>(null);
  const reduced = useReducedMotion();
  const { clock, span } = useMemo(() => {
    const tl = compile(journey.steps);
    const span = tl.steps[journey.preview.step];
    return { clock: new Clock(tl, span.rest), span };
  }, [journey]);
  const on = useSeen(root) && playing && !reduced;
  const began = useRef(false);

  useEffect(() => {
    if (on) {
      began.current = true;
      const id = setTimeout(() => clock.set(span.start), 0);
      return () => clearTimeout(id);
    }
    if (!began.current) return;
    began.current = false;
    const id = setTimeout(() => clock.set(span.rest), 0);
    return () => clearTimeout(id);
  }, [on, clock, span]);

  // Plays its step, rests a little, and starts over for as long as the pointer stays.
  useFrames(on, (dt) => {
    const t = clock.t + dt;
    clock.set(t > span.rest + 2.2 ? span.start : t);
  });

  return (
    <div className={`g-preview tint-${journey.tint}`} ref={root}>
      <Stage clock={clock} tint={journey.tint} look={journey.preview} live={on} pointer={on}>
        <journey.Scene />
      </Stage>
      <span className="g-cut" key={on ? "on" : "off"} />
    </div>
  );
}
