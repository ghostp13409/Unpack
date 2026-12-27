/** The Guide page: one journey that plays by itself, then the others, each with a small picture of its own. */
import { Check, Play } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { Button } from "../components/Button";
import { Clock, useFrames, useMoment, useReducedMotion, useSeen } from "./clock";
import { GROUPS, opener } from "./journeys";
import { Preview } from "./Preview";
import { Stage } from "./Stage";
import { compile, stepAt } from "./timeline";
import type { Journey } from "./types";
import { useGuide } from "./useGuide";

/** "4 steps · under a minute" */
export function lengthOf(journey: Journey): string {
  const s = compile(journey.steps).length;
  return `${journey.steps.length} steps · ${s < 55 ? `${Math.round(s / 10) * 10} seconds` : s < 75 ? "1 minute" : s < 105 ? "1½ minutes" : "2 minutes"}`;
}

function Seen({ id }: { id: string }) {
  const watched = useGuide((s) => s.watched.includes(id));
  if (!watched) return null;
  return (
    <span className="g-seen">
      <Check size={11} strokeWidth={2.75} /> Watched
    </span>
  );
}

function Hero({ paused }: { paused: boolean }) {
  const play = useGuide((s) => s.play);
  const reduced = useReducedMotion();
  const root = useRef<HTMLDivElement>(null);
  const clock = useMemo(() => {
    const tl = compile(opener.steps);
    return new Clock(tl, reduced ? tl.steps[2].rest : 0);
  }, [reduced]);
  const seen = useSeen(root) && !paused && !reduced;
  // There is less to read here than in the player, so it goes on a little sooner.
  useFrames(seen, (dt) => {
    const { steps } = clock.tl;
    const i = stepAt(clock.tl, clock.t);
    const t = clock.t + dt;
    clock.set(t < steps[i].rest + 2.2 ? t : (steps[i + 1]?.start ?? 0));
  });
  const step = useMoment((tl, t) => stepAt(tl, t), clock);
  return (
    <section className="g-hero tint-sand" ref={root}>
      <div className="g-hero-stage" onClick={() => play(opener.id)}>
        <Stage clock={clock} tint="sand" live={seen} free={0.36}>
          <opener.Scene />
        </Stage>
      </div>
      <div className="g-hero-say">
        <h1>Hand it over. Get back only what needs you.</h1>
        <ol className="g-hero-steps">
          {opener.steps.map((s, i) => (
            <li key={s.title} className={i === step ? "on" : ""}>
              {s.title}
            </li>
          ))}
        </ol>
        <div className="g-hero-go">
          <Button variant="primary" onClick={() => play(opener.id)}>
            <Play size={13} fill="currentColor" /> {opener.title}
          </Button>
          <Seen id={opener.id} />
        </div>
      </div>
    </section>
  );
}

function Card({ journey }: { journey: Journey }) {
  const play = useGuide((s) => s.play);
  const [over, setOver] = useState(false);
  return (
    <button
      className={`g-card tint-${journey.tint}`}
      onClick={() => play(journey.id)}
      onPointerEnter={() => setOver(true)}
      onPointerLeave={() => setOver(false)}
      onFocus={(e) => e.currentTarget.matches(":focus-visible") && setOver(true)}
      onBlur={() => setOver(false)}
    >
      <Preview journey={journey} playing={over} />
      <span className="g-card-words">
        <b>{journey.title}</b>
        <span className="g-card-line">{journey.line}</span>
        <span className="g-card-meta">
          {lengthOf(journey)}
          <Seen id={journey.id} />
        </span>
      </span>
    </button>
  );
}

export function GuideHome() {
  const open = useGuide((s) => s.open);
  return (
    <div className="g-home">
      <Hero paused={open !== null} />
      {GROUPS.map((g) => (
        <section key={g.id} className="g-group">
          <header>
            <h2>{g.title}</h2>
            <p>{g.line}</p>
          </header>
          <div className={`g-cards of-${g.id}`}>
            {g.journeys.map((j) => (
              <Card key={j.id} journey={j} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
