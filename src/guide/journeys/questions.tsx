import { Ask, In, State, Working } from "../kit";
import { useShown, useValue } from "../clock";
import { all, click, hide, light, set, show, stagger, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const TILES = [
  ["Atlas", "Launch plan"],
  ["Harbor", "Price list for March"],
  ["Beacon", "Staffing options"],
  ["Atlas", "Pilot feedback"],
  ["Hiring", "Interview notes"],
  ["Harbor", "Contract changes"],
  ["Beacon", "Status page"],
  ["Admin", "Travel costs"],
  ["Atlas", "Risks for the board"],
  ["Harbor", "Usage numbers"],
  ["Beacon", "Release notes"],
  ["Hiring", "Job description"],
];

function Tile({ i }: { i: number }) {
  const [space, title] = TILES[i];
  const state = useValue(`state:${i}`, "run");
  return (
    <div className={`qu-tile ${state}`} data-g={`tile${i}`}>
      <div className="qu-tile-h">
        <span>{space}</span>
        <State id={String(i)} />
      </div>
      <b>{title}</b>
      {state === "run" ? <Working lines={3} /> : <span className="op-still" />}
    </div>
  );
}

function Why() {
  const p = useShown("why");
  return (
    <div className="k-grow" style={{ gridTemplateRows: `${p}fr`, opacity: p }}>
      <div className="k-grow-in" data-g="why" style={{ overflow: "hidden" }}>
        <div className="qu-why">
          <h6>What this is about</h6>
          <p>Harbor pays one price in the North and a lower one in the South. Priya wants a single price for everyone.</p>
          <h6>Why it matters now</h6>
          <p>The price list for March goes out on Friday.</p>
          <div className="qu-opts">
            <div>
              <b>Switch now</b>
              <p>
                <em className="good">Good:</em> one price, less to explain.
              </p>
              <p>
                <em className="bad">Not so good:</em> the South pays more at once.
              </p>
            </div>
            <div>
              <b>Wait until March</b>
              <p>
                <em className="good">Good:</em> time to tell the South first.
              </p>
              <p>
                <em className="bad">Not so good:</em> two lists for a while.
              </p>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function Scene() {
  const n = useValue("bell", 0);
  return (
    <>
      <div className="qu-wall">
        {TILES.map((_, i) => (
          <Tile key={i} i={i} />
        ))}
      </div>
      <In id="list" as="pop" className="qu-list">
        <div className="k-drawer-head">
          <b>Needs you</b>
          <span className="k-bell-n" key={n}>
            {n}
          </span>
        </div>
        <div className="k-drawer-list" data-g="cards">
          <In id="first">
            <Ask
              id="q"
              from="Harbor › Price list for March"
              question="One price for Harbor now, or wait until March?"
              context="Priya asked for one price. The South pays less today."
              options={["Switch now", "Wait until March"]}
              suggested={1}
              explain={<Why />}
            />
          </In>
          <In id="second">
            <Ask id="q2" from="Hiring › Interview notes" question="Share the notes with Sam?" options={["Yes, share them", "Not yet"]} />
          </In>
        </div>
      </In>
    </>
  );
}

export const questions: Journey = {
  id: "questions",
  title: "Many things running, one place to answer",
  line: "Twelve tasks at work, and you only see the two that are stuck without you.",
  tint: "blue",
  Scene,
  preview: { step: 1, on: "list", by: 1.12 },
  tryIt: { label: "See what needs you", go: "needs" },
  steps: [
    {
      title: "Let many things run at once",
      text: "Twelve tasks, twelve sessions, all at work. You do not have to watch any of them.",
      beats: [wait(2.4)],
    },
    {
      title: "Questions come to one place",
      text: "A task that cannot go on without you asks. You see the question, a little background, and what it would pick.",
      beats: [
        set("state:1", "you"),
        light("tile1", 1.4),
        wait(0.6),
        all(show("list"), set("bell", 1), show("first")),
        wait(0.7),
        set("state:4", "you"),
        light("tile4", 1.4),
        wait(0.5),
        all(set("bell", 2), show("second")),
        wait(0.3),
      ],
    },
    {
      title: "Forgot what it was about?",
      text: "Press Explain this. It tells you the story so far, why it matters now, and what speaks for and against each answer.",
      beats: [zoom("list", 1.25), click("q.why"), show("why"), wait(1.4)],
    },
    {
      title: "Answer, and it goes on",
      text: "Press a button or write your own words. The task picks up where it stopped, and you never opened its session.",
      beats: [click("q.1"), set("said:q", "Wait until March"), zoom(null), all(set("bell", 1), stagger([set("state:1", "run"), light("tile1", 1.6)], 0.1)), wait(1), hide("first"), wait(0.8)],
    },
  ],
};
