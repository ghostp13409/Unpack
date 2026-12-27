import { Mail, MessageSquare } from "lucide-react";
import { useShown, useValue } from "../clock";
import { Btn, In, LooseFile, State, Thread, Threads, Working } from "../kit";
import { all, click, flow, hide, light, seq, set, show, stagger, wait, zoom } from "../timeline";
import type { Journey } from "../types";

function Note({ id, x, y, who, text, mail }: { id: string; x: number; y: number; who: string; text: string; mail?: boolean }) {
  const Icon = mail ? Mail : MessageSquare;
  return (
    <In id={id} as="pop" className="op-note" style={{ left: x, top: y }}>
      <span>
        <Icon size={11} /> {who}
      </span>
      {text}
    </In>
  );
}

function Task({ id, y, title }: { id: string; y: number; title: string }) {
  const session = useValue(`session:${id}`, "open");
  const now = useValue(`state:${id}`, "starting");
  return (
    <In id={id} as="pop" className={`op-task ${session}`} style={{ left: 690, top: y }}>
      <div className="op-task-h">
        <b>{title}</b>
        <State id={id} start="starting" />
      </div>
      <div className="op-session">
        <span className="op-tab">{session === "closed" ? "Session closed" : session === "new" ? "New Claude session" : "Claude session"}</span>
        {session !== "closed" && (now === "run" || now === "starting") ? <Working lines={3} /> : <span className="op-still" />}
      </div>
    </In>
  );
}

function Line({ id, children }: { id: string; children: string }) {
  const p = useShown(id);
  return (
    <span className="op-line" data-g={id} style={{ opacity: p, transform: `translateY(${(1 - p) * 10}px)` }}>
      {children}
    </span>
  );
}

function Scene() {
  const asked = useValue("asked", false);
  return (
    <>
      <Threads>
        <Thread id="in1" a={[142, 78]} b={[352, 190]} />
        <Thread id="in2" a={[226, 195]} b={[352, 222]} />
        <Thread id="in3" a={[226, 289]} b={[352, 254]} />
        <Thread id="in4" a={[142, 398]} b={[352, 286]} />
        <Thread id="t1" a={[590, 196]} b={[690, 82]} />
        <Thread id="t2" a={[590, 236]} b={[690, 222]} />
        <Thread id="t3" a={[590, 276]} b={[690, 362]} />
        <Thread id="rec" a={[720, 470]} b={[802, 418]} />
      </Threads>
      <LooseFile id="f1" name="Weekly review.txt" x={38} y={40} />
      <Note id="f2" x={40} y={164} who="Priya" text="Can we move the review to Thursday?" mail />
      <Note id="f3" x={40} y={258} who="Jordan" text="Atlas needs an owner by Friday." />
      <LooseFile id="f4" name="Q3 numbers.xlsx" x={38} y={358} />

      <div className="op-desk" data-g="desk">
        <div className="op-desk-h">
          <i /> Front desk
        </div>
        <div className="op-desk-b">
          <In id="d1">
            <p className="k-me">Here is everything from today.</p>
          </In>
          <In id="d2">
            <p className="k-it">Three things to do. I started all three.</p>
          </In>
          <In id="ask">
            <div className="k-card ask">
              <div className="k-q">Keep the June date for Atlas?</div>
              {asked ? (
                <div className="k-said">You said: Keep June</div>
              ) : (
                <div className="k-row">
                  <Btn id="ask.0" primary>
                    Keep June
                  </Btn>
                  <Btn>Move to July</Btn>
                </div>
              )}
            </div>
          </In>
          <In id="res">
            <p className="k-it">
              <b className="op-ok">Done.</b> The review is on Thursday at 10.
            </p>
          </In>
        </div>
      </div>

      <Task id="a" y={34} title="Move the review" />
      <Task id="b" y={174} title="Atlas launch plan" />
      <Task id="c" y={314} title="Read the Q3 numbers" />

      <In id="record" as="pop" className="op-record" style={{ left: 60, top: 470 }}>
        <b>The record</b>
        <span className="op-lines">
          <Line id="r1">Asked by Priya</Line>
          <Line id="r2">Decided: keep June</Line>
          <Line id="r3">Found: costs up 4%</Line>
          <Line id="r4">Next: compare regions</Line>
        </span>
      </In>
    </>
  );
}

export const opener: Journey = {
  id: "opener",
  title: "How it fits together",
  line: "One chat, many tasks, and nothing lost along the way.",
  tint: "sand",
  Scene,
  preview: { step: 2, on: null, by: 1 },
  tryIt: { label: "Open a front desk", go: "desk", say: "Hello. Tell me in a few lines what you can do for me, and ask me what I have on my plate today." },
  steps: [
    {
      title: "You hand things over",
      text: "A transcript, an email, a message, a file, or one line you type. It all goes to one chat, the front desk.",
      beats: [wait(0.4), show("f1", "f2", "f3", "f4"), show("in1", "in2", "in3", "in4"), stagger([flow("in1"), flow("in2"), flow("in3"), flow("in4")], 0.18), show("d1")],
    },
    {
      title: "It turns them into tasks",
      text: "Each task gets its own Claude session and starts by itself. They all work at the same time.",
      beats: [
        wait(0.3),
        show("d2"),
        show("t1", "t2", "t3"),
        all(stagger([flow("t1"), flow("t2"), flow("t3")]), seq(wait(0.5), show("a", "b", "c"))),
        wait(0.5),
        set("state:a", "run"),
        wait(0.25),
        set("state:b", "run"),
        wait(0.25),
        set("state:c", "run"),
        wait(1.4),
      ],
    },
    {
      title: "Only what needs you comes back",
      text: "A question, a message to approve, or a result. You answer in the same place and the work goes on.",
      beats: [
        wait(0.3),
        set("state:b", "you"),
        light("b", 1.4),
        flow("t2.back"),
        show("ask"),
        wait(0.3),
        zoom("desk", 1.45),
        click("ask.0"),
        set("asked", true),
        wait(0.7),
        zoom(null),
        flow("t2"),
        set("state:b", "run"),
        wait(0.4),
        set("state:a", "done"),
        flow("t1.back"),
        show("res"),
      ],
    },
    {
      title: "Nothing gets lost",
      text: "What was asked, decided and found is written down as it happens. When a session ends, the next one carries on from there.",
      beats: [
        wait(0.3),
        show("record"),
        show("r1", "r2", "r3", "r4"),
        wait(0.6),
        set("session:c", "closed"),
        set("state:c", "idle"),
        light("c", 1.3),
        wait(1.4),
        show("rec"),
        flow("rec"),
        set("session:c", "new"),
        set("state:c", "run"),
        wait(1.2),
        hide("rec"),
      ],
    },
  ],
};
