import { Bell, MessageSquare } from "lucide-react";
import { useMoment, useShown, useValue } from "../clock";
import { Desk, In, It, Me, Offer, Row, Screen, TaskCard, Thread, Threads, Win } from "../kit";
import { all, click, flow, hide, light, seq, set, show, stagger, type, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const ASK = "Tell me when Priya or Jordan write. The rest can wait.";

const MAIL: [string, string, boolean][] = [
  ["Newsletter", "Ten tips for better meetings", false],
  ["Sam", "Thanks!", false],
  ["Priya", "Can we see the new prices today?", true],
  ["Travel desk", "Your booking is confirmed", false],
  ["All hands", "Slides from Monday", false],
  ["Jordan", "The usage numbers are wrong", true],
  ["Calendar", "Room changed to 4B", false],
  ["Newsletter", "This week in charts", false],
];

function Item({ i }: { i: number }) {
  const [who, text, matters] = MAIL[i];
  const sorted = useValue("sorted", false);
  return (
    <In id={`m${i}`} as="fall" className={`wa-item ${sorted ? (matters ? "yes" : "no") : ""}`}>
      <span className="wa-face">{who[0]}</span>
      <span>
        <b>{who}</b>
        {text}
      </span>
    </In>
  );
}

/** The morning goes by, and nothing happens. */
function Now() {
  const p = useShown("now");
  return <b data-g="now" style={{ left: `${2 + p * 80}%` }} />;
}

function Scene() {
  const flood = useMoment((tl, t) => t < tl.steps[1].start);
  return (
    <>
      <div style={{ visibility: flood ? undefined : "hidden" }}>
        <Threads>
          <Thread id="w1" a={[430, 175]} b={[622, 240]} />
          <Thread id="w2" a={[430, 355]} b={[622, 290]} />
        </Threads>
        <div className="wa-flood">
          {MAIL.map((_, i) => (
            <Item key={i} i={i} />
          ))}
        </div>
        <In id="you" as="pop" className="wa-you">
          <span className="wa-you-h">
            <Bell size={13} /> What you hear about
          </span>
          <In id="y1">
            <div className="wa-you-l">
              <b>Priya</b> Can we see the new prices today?
            </div>
          </In>
          <In id="y2">
            <div className="wa-you-l">
              <b>Jordan</b> The usage numbers are wrong
            </div>
          </In>
        </In>
      </div>
      <In id="win" as="pop" className="k-layer">
        <Win start="desk">
          <Screen name="desk" start="desk">
            <Desk name="Messages">
              <Me id="me">{ASK}</Me>
              <It id="it">I can watch Teams for the two of them. It is waiting for your yes.</It>
              <Me id="new" by="Teams messages from Priya and Jordan" watch>
                New on Teams: Priya, 10:42. "Can we see the new prices today?"
              </Me>
              <TaskCard id="t" title="Harbor pricing" sub="Priya wants to see the new prices today" passed />
              <It id="it2">Priya asked for the new prices. The list is ready, and a reply is waiting for you to approve.</It>
            </Desk>
            <Offer id="offer" kind="Message watch" title="New message watch: Teams messages from Priya and Jordan" note="Nothing is watched unless you say so.">
              Teams · Only from Priya, Jordan
            </Offer>
          </Screen>
          <Screen name="schedules" start="desk" className="pad">
            <h2>Message watch</h2>
            <div className="k-sub">A front desk wakes only when something new arrives.</div>
            <div className="k-list">
              <Row id="row" icon={<MessageSquare size={15} />} title="Teams messages from Priya and Jordan" when={["Only from Priya, Jordan", "Last looked 2 min ago · nothing new"]} />
            </div>
            <In id="quiet" as="fade" className="wa-quiet">
              <i />
              <span>9:00</span>
              <span>9:30</span>
              <span>10:00</span>
              <span>10:30</span>
              <Now />
            </In>
          </Screen>
        </Win>
      </In>
    </>
  );
}

export const watch: Journey = {
  id: "watch",
  title: "Only hear about what matters",
  line: "Name the people you never want to miss. Everything else stays quiet.",
  tint: "green",
  Scene,
  preview: { step: 0, on: null, by: 1.1 },
  tryIt: { label: "Set up a message watch", go: "desk", say: "Tell me when (who) write to me on Teams or by email. The rest can wait." },
  steps: [
    {
      title: "Most messages can wait",
      text: "Newsletters, thank yous, room changes. And in between, the two you should not miss.",
      beats: [
        wait(0.3),
        show(...MAIL.map((_, i) => `m${i}`)),
        wait(0.5),
        set("sorted", true),
        show("you"),
        show("w1", "w2"),
        all(stagger([flow("w1"), flow("w2")], 0.4), seq(wait(0.6), show("y1", "y2"))),
        wait(0.4),
      ],
    },
    {
      title: "Say who matters",
      text: "Tell the front desk in one line. It offers to keep watch, and starts only when you say Add.",
      beats: [
        all(hide("you", ...MAIL.map((_, i) => `m${i}`)), show("win")),
        zoom("box", 1.25, 0.8),
        type("box", ASK, 1.4),
        click("box.send", 0.6),
        all(type("box", "", 0.01), show("me")),
        wait(0.3),
        all(show("it"), zoom(null)),
        show("offer"),
        wait(0.4),
        click("offer.add"),
        hide("offer"),
      ],
    },
    {
      title: "Then it stays quiet",
      text: "It looks every few minutes while Unpack is open. As long as neither of them writes, you hear nothing.",
      beats: [click("rail.schedules", 0.7), set("screen", "schedules"), wait(0.3), zoom("row", 1.2), show("quiet"), light("row", 1.8), { do: "show", id: "now", s: 3 }, wait(0.3)],
    },
    {
      title: "Priya writes, and it is taken care of",
      text: "Her message goes to the task it belongs to. You get one or two lines about it, and nothing is answered without you.",
      beats: [zoom(null, 1, 0.7), set("screen", "desk"), show("new"), wait(0.5), show("t"), wait(0.4), show("it2"), all(zoom("t", 1.25), light("t", 1.6)), wait(0.6)],
    },
  ],
};
