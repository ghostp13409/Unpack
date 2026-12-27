import { CirclePause, CirclePlay, Pause, Play } from "lucide-react";
import { useMoment, useValue } from "../clock";
import { Btn, In, Label, Leaf, Screen, State, Win, Working } from "../kit";
import { all, click, hide, light, set, show, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const AWAY: [string, number][] = [
  ["Fri", 12],
  ["Mon", 15],
  ["Wed", 17],
  ["Fri", 19],
  ["Mon", 22],
  ["Wed", 24],
];

function Scene() {
  const held = useValue("held", false);
  const live = useValue("live", false);
  const away = useMoment((tl, t) => t >= tl.steps[1].start && t < tl.steps[2].start);
  return (
    <>
      <In id="win" as="pop" className="k-layer">
        <Win start="home">
          <Screen name="home" start="home" className="pad">
            <div className="k-tp-head">
              <div>
                <h2>Harbor contract</h2>
                <div className="k-tp-sub">
                  <State id="a" /> Harbor <span className="k-faint">{live ? "Updated just now" : "Updated 12 June"}</span>
                </div>
              </div>
              <div className="k-tp-acts">
                <Btn id="open">
                  <Play size={11} /> Open session
                </Btn>
                <Btn>
                  <Pause size={11} /> Park
                </Btn>
                <Btn id="hold">
                  {held ? <CirclePlay size={11} /> : <CirclePause size={11} />} {held ? "Take off hold" : "Hold"}
                </Btn>
              </div>
            </div>
            <div className="k-two" data-g="where">
              <div className="k-box" data-g="stands">
                <Label>Where it stands</Label>
                Sam's changes are in. Two points are open: the notice period and who signs.
              </div>
              <div className="k-box" data-g="next">
                <Label>Next</Label>
                Ask Priya about the notice period. Then send Sam the final version.
              </div>
            </div>
            <Label>What was done</Label>
            <ul className="k-dots">
              <li>Compared the old and the new contract, line by line.</li>
              <li>Took in the eleven changes Sam asked for.</li>
              <li>Kept the 30 days for payment, because Jordan needs them.</li>
            </ul>
            <In id="session">
              <Label>Session</Label>
              <div className="pi-session" data-g="session.box">
                <b>New Claude session</b>
                <span>I have read the record. I am writing the question for Priya now. You will see it before it goes out.</span>
                <Working lines={2} />
              </div>
            </In>
          </Screen>
        </Win>
      </In>
      <div style={{ visibility: away ? undefined : "hidden" }}>
        {AWAY.map(([day, date], i) => (
          <Leaf key={date} id={`l${date}`} x={150 + i * 104} y={[120, 74, 132, 82, 126, 70][i]} day={day} date={date} tilt={[-7, 4, -3, 6, -5, 3][i]} />
        ))}
        <In id="note" as="pop" className="pi-note">
          <b>Harbor contract</b>
          <span>On hold since 12 June</span>
          <span>Where it stands, what is next, 11 changes, 3 files</span>
        </In>
      </div>
    </>
  );
}

export const pickup: Journey = {
  id: "pickup",
  title: "Put it down, pick it up weeks later",
  line: "Go on holiday, or restart the computer. You carry on where you stopped.",
  tint: "rose",
  Scene,
  preview: { step: 1, on: "l19", by: 1.5 },
  tryIt: { label: "Look at your tasks", go: "view", view: "home" },
  steps: [
    {
      title: "Put it aside",
      text: "Not now? Press Hold. The task moves out of your way, and nothing is started for it until you say so.",
      beats: [wait(0.6), zoom("hold", 1.2, 0.8), click("hold"), all(set("held", true), set("state:a", "hold")), wait(0.7), zoom(null)],
    },
    {
      title: "Two weeks go by",
      text: "Close every window, switch the computer off, go away. The task does not live in a window. It lives in the record.",
      beats: [hide("win"), show("note"), ...AWAY.flatMap(([, d]) => [show(`l${d}`)]), light("note", 1.6), wait(0.6)],
    },
    {
      title: "Read where it stands",
      text: "One look tells you where you were and what comes next. You do not have to remember anything.",
      beats: [all(hide("note", ...AWAY.map(([, d]) => `l${d}`)), show("win")), zoom("where", 1.2), light("stands", 1.5), wait(1.3), light("next", 1.5), wait(1)],
    },
    {
      title: "Carry on with one click",
      text: "Take it off hold and open the session. It reads the record first, and goes on from the next step.",
      beats: [
        zoom(null, 1, 0.7),
        click("hold"),
        all(set("held", false), set("state:a", "idle")),
        wait(0.3),
        click("open", 0.6),
        all(set("state:a", "starting"), show("session")),
        wait(0.4),
        all(set("state:a", "run"), set("live", true), light("session.box", 1.5)),
        wait(1.2),
      ],
    },
  ],
};
