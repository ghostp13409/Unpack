import { Copy, Star } from "lucide-react";
import { useShown, useValue } from "../clock";
import { Btn, In, Label, Page, Screen, Win } from "../kit";
import { all, click, hide, light, set, show, wait, zoom } from "../timeline";
import type { Journey } from "../types";

function Grow({ id, from, to, max, unit }: { id: string; from: number; to: number; max: number; unit: string }) {
  const p = useShown(id);
  return (
    <div className="re-bars" data-g={id}>
      <span>Before</span>
      <i>
        <u style={{ width: `${(from / max) * 100 * p}%` }} />
      </i>
      <b>
        {Math.round(from * p)} {unit}
      </b>
      <span>After</span>
      <i>
        <u className="now" style={{ width: `${(to / max) * 100 * p}%` }} />
      </i>
      <b>
        {Math.round(to * p)} {unit}
      </b>
    </div>
  );
}

function Scene() {
  const kept = useValue("kept", false);
  const copied = useValue("copied", false);
  return (
    <>
      <Win start="achievements">
        <Screen name="achievements" start="achievements" className="pad">
          <div className="k-tp-head">
            <div>
              <h2>Achievements</h2>
              <div className="k-sub" style={{ marginBottom: 6 }}>
                Results you can show in a review.
              </div>
            </div>
            <Btn id="copy">
              <Copy size={11} /> {copied ? "Copied" : "Copy all for a review"}
            </Btn>
          </div>
          <In id="big">
            <Label>New big piece of work?</Label>
            <div className="k-box re-row">
              <span>
                <b>Shorter wait for Harbor customers</b>
                <span className="k-muted">Started 4 Aug · 3 tasks</span>
              </span>
              <Btn id="keep" primary>
                Keep
              </Btn>
              <Btn>Drop</Btn>
            </div>
          </In>
          <In id="follow">
            <Label>In progress</Label>
            <div className="k-box re-row" data-g="follow.box">
              <span>
                <b>Shorter wait for Harbor customers</b>
                <span className="k-muted">Started 4 Aug · 9 tasks</span>
              </span>
            </div>
          </In>
          <In id="story">
            <Label>{kept ? "November" : "To review"}</Label>
            <div className="k-box re-story" data-g="card">
              <div className="re-title">
                <Star size={13} /> Harbor customers wait 3 days instead of 11
                <span className="k-gap" />
                {!kept && (
                  <>
                    <Btn id="yes" primary>
                      Keep
                    </Btn>
                    <Btn>Edit</Btn>
                  </>
                )}
              </div>
              <div className="re-two">
                <div>
                  <h6>The problem</h6>
                  <p>New customers waited eleven days before they could start.</p>
                  <h6>What I did</h6>
                  <p>Found the three steps that waited on each other, and had two of them done at the same time.</p>
                  <h6>The result</h6>
                  <p>All four regions work this way now.</p>
                </div>
                <Grow id="bars" from={11} to={3} max={11} unit="days" />
              </div>
            </div>
          </In>
          <>
            <Label>September</Label>
            <div className="k-box re-row">
              <span>
                <b>One price list instead of six</b>
                <span className="k-muted">Beacon · 2 Jun to 18 Sep</span>
              </span>
            </div>
            <Label>May</Label>
            <div className="k-box re-row">
              <span>
                <b>Atlas pilot with four teams</b>
                <span className="k-muted">Atlas · 3 Mar to 22 May</span>
              </span>
            </div>
          </>
        </Screen>
      </Win>
      <In id="page" as="pop" className="re-page">
        <Page title="November" className="loose">
          <h5>Harbor customers wait 3 days instead of 11</h5>
          <p>New customers waited eleven days before they could start. I found the three steps that waited on each other and had two of them done at the same time. All four regions work this way now.</p>
          <h4>September</h4>
          <h5>One price list instead of six</h5>
          <p>Six teams kept their own list, and no two were the same. Now there is one, and Jordan keeps it.</p>
          <h4>May</h4>
          <h5>Atlas pilot with four teams</h5>
          <p>Four teams tried it for a month. Their eleven wishes are in the June version.</p>
        </Page>
      </In>
    </>
  );
}

export const review: Journey = {
  id: "review",
  title: "Months of work, ready for your review",
  line: "What you did, what came of it, and the numbers. Written down while it was fresh.",
  tint: "rose",
  Scene,
  preview: { step: 1, on: "bars", by: 1.9 },
  tryIt: { label: "Open Achievements", go: "view", view: "achievements" },
  steps: [
    {
      title: "Big pieces of work get noticed",
      text: "When many tasks add up to something bigger, a front desk asks if it should follow it. You say Keep or Drop.",
      beats: [wait(0.4), show("big"), wait(0.6), click("keep"), all(hide("big"), show("follow")), light("follow.box", 1.5), wait(0.8)],
    },
    {
      title: "It is written up when it is done",
      text: "The problem, what you did, and the result, with the real numbers from the work. You can change every word.",
      beats: [all(hide("follow"), show("story")), show("bars"), zoom("card", 1.2), wait(1.2), click("yes"), set("kept", true), wait(0.3)],
    },
    {
      title: "Copy it when you need it",
      text: "At review time, one click copies everything you kept as plain text. Paste it where you like.",
      beats: [zoom(null), click("copy"), set("copied", true), wait(0.3), show("page"), wait(0.8)],
    },
  ],
};
