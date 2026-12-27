import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Clock, ClockContext } from "./clock";
import { JOURNEYS } from "./journeys";
import { all, cameraAt, click, compile, drag, flow, flowAt, hide, lightAt, light, lookAt, move, pointerAt, pressedAt, seq, set, show, shownAt, stepAt, targetsOf, type, typedAt, valueAt, wait, zoom, type Beat } from "./timeline";

const one = (...beats: Beat[]) => compile([{ title: "A step", text: "Some words.", beats }]);

describe("the timeline", () => {
  it("runs beats one after the other, and `all` at the same time", () => {
    const tl = one(wait(1), all(set("a", 1), seq(wait(2), set("b", 1))), set("c", 1));
    expect(tl.events.map((e) => (e.do === "set" ? [e.key, e.t0] : null))).toEqual([["a", 1], ["b", 3], ["c", 3]]);
  });

  it("gives every step time to rest and to be read, and starts the next one where it ended", () => {
    const words = Array(36).fill("word").join(" ");
    const tl = compile([
      { title: "One", text: words, beats: [wait(1)] },
      { title: "Two", text: "Short.", beats: [wait(5)] },
    ]);
    expect(tl.steps[0].rest).toBe(1);
    expect(tl.steps[0].end).toBeGreaterThan(10);
    expect(tl.steps[1].start).toBe(tl.steps[0].end);
    expect(tl.steps[1].end).toBeCloseTo(tl.steps[1].rest + 1.6);
    expect(stepAt(tl, 0)).toBe(0);
    expect(stepAt(tl, tl.steps[1].start)).toBe(1);
    expect(stepAt(tl, 999)).toBe(1);
  });

  it("hides a thing until it is shown, and only then", () => {
    const tl = one(wait(1), show("card"), wait(1), hide("card"), hide("other"));
    expect(shownAt(tl, "card", 0)).toBe(0);
    expect(shownAt(tl, "card", 1.6)).toBe(1);
    expect(shownAt(tl, "card", tl.length)).toBe(0);
    expect(shownAt(tl, "other", 0)).toBe(1);
    expect(shownAt(tl, "never named", 0)).toBe(1);
  });

  it("types letter by letter", () => {
    const tl = one(type("box", "abcd", 1));
    expect(typedAt(tl, "box", 0.5)).toEqual({ text: "ab", busy: true });
    expect(typedAt(tl, "box", 2)).toEqual({ text: "abcd", busy: false });
  });

  it("moves the pointer, presses, and carries things", () => {
    const tl = one(move("a", 1), click("b", 1), drag("file", "box", 1));
    expect(pointerAt(tl, 0.99)).toMatchObject({ from: null, to: "a", down: false });
    expect(pointerAt(tl, 1.5)).toMatchObject({ from: "a", to: "b" });
    const press = tl.events.find((e) => e.do === "click")!.t0;
    expect(pointerAt(tl, press + 0.05).down).toBe(true);
    expect(pressedAt(tl, "b", press + 0.05)).toBe(true);
    expect(pressedAt(tl, "a", press + 0.05)).toBe(false);
    const lift = tl.events.find((e) => e.do === "drag")!.t0;
    expect(pointerAt(tl, lift + 0.5)).toMatchObject({ carry: "file", to: "box" });
    expect(pointerAt(tl, lift + 1).carry).toBeNull();
  });

  it("goes closer and back, and knows values, rings and threads", () => {
    const tl = one(zoom("a", 2, 1), set("n", 3), all(flow("t", 1), light("a", 1)));
    expect(cameraAt(tl, 0.5).p).toBeCloseTo(0.5);
    expect(cameraAt(tl, 2)).toMatchObject({ to: { on: "a", by: 2 }, p: 1 });
    expect(valueAt(tl, "n", 0.5, 0)).toBe(0);
    expect(valueAt(tl, "n", 1, 0)).toBe(3);
    expect(flowAt(tl, "t", 1.5)).toBeCloseTo(0.5);
    expect(flowAt(tl, "t", 2.1)).toBeNull();
    expect(lightAt(tl, "a", 1.5)).toBe(1);
  });

  it("keeps the view inside the picture", () => {
    const whole = { w: 960, h: 540 };
    expect(lookAt({ x: 0, y: 0, w: 10, h: 10 }, { w: 480, h: 270 }, whole)).toEqual({ x: 0, y: 0 });
    expect(lookAt({ x: 950, y: 530, w: 10, h: 10 }, { w: 480, h: 270 }, whole)).toEqual({ x: 480, y: 270 });
    expect(lookAt({ x: 0, y: 0, w: 960, h: 540 }, { w: 960, h: 700 }, whole)).toEqual({ x: 0, y: -80 });
  });
});

describe("the journeys", () => {
  it("have ids of their own", () => {
    expect(new Set(JOURNEYS.map((j) => j.id)).size).toBe(JOURNEYS.length);
  });

  for (const j of JOURNEYS) {
    describe(j.id, () => {
      const tl = compile(j.steps);
      /** Every id in the picture, at the still end of every step. */
      const ids = tl.steps.map((s) => {
        const html = renderToStaticMarkup(createElement(ClockContext.Provider, { value: new Clock(tl, s.rest) }, createElement(j.Scene)));
        return new Set([...html.matchAll(/data-g="([^"]+)"/g)].map((m) => m[1]));
      });
      const anywhere = new Set<string>();
      for (const e of [tl.length, ...tl.events.map((x) => x.t0)]) {
        const html = renderToStaticMarkup(createElement(ClockContext.Provider, { value: new Clock(tl, Math.max(0, e - 0.001)) }, createElement(j.Scene)));
        for (const m of html.matchAll(/data-g="([^"]+)"/g)) anywhere.add(m[1]);
      }

      it("has 3 to 6 steps, each with something to see and plain words", () => {
        expect(j.steps.length).toBeGreaterThanOrEqual(3);
        expect(j.steps.length).toBeLessThanOrEqual(6);
        for (const s of j.steps) {
          expect(s.title.trim()).not.toBe("");
          expect(s.text.trim()).not.toBe("");
          expect(s.text.length).toBeLessThanOrEqual(150);
          expect(s.beats.length).toBeGreaterThan(0);
          expect(`${s.title} ${s.text} ${j.title} ${j.line} ${j.tryIt.label}`).not.toMatch(/[\u2013\u2014]/);
        }
        expect(tl.length).toBeLessThan(75);
      });

      it("only points at things that are in the picture", () => {
        expect(targetsOf(tl).filter((id) => !anywhere.has(id))).toEqual([]);
      });

      it("can press what it presses at that moment", () => {
        for (const e of tl.events) {
          if (e.do !== "click") continue;
          const html = renderToStaticMarkup(createElement(ClockContext.Provider, { value: new Clock(tl, e.t0) }, createElement(j.Scene)));
          expect(html, `${j.id}: ${e.on}`).toContain(`data-g="${e.on}"`);
        }
      });

      it("has a preview of a thing that is there", () => {
        expect(j.steps[j.preview.step]).toBeDefined();
        if (j.preview.on) expect(ids[j.preview.step].has(j.preview.on)).toBe(true);
      });
    });
  }
});
