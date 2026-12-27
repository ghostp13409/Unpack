import { useMoment } from "../clock";
import { Desk, FilePanel, In, LooseFile, Me, Page, Result, Screen, TaskCard, Win } from "../kit";
import { all, click, drag, flow, hide, move, seq, set, show, stagger, type, wait, zoom } from "../timeline";
import { Thread, Threads } from "../kit";
import type { Journey } from "../types";

const ASK = "I meet Priya about Harbor at 2. What do I need to know?";

const SLIPS: [string, string, string, string, number, number][] = [
  ["s1", "Asked", "3 Nov", "Priya wants one price for all regions.", 40, 48],
  ["s2", "Decided", "18 Nov", "Keep two prices until March.", 74, 144],
  ["s3", "Promised", "18 Nov", "Jordan sends the usage numbers.", 34, 240],
  ["s4", "Found", "9 Dec", "Usage is up 12% since August.", 78, 336],
  ["s5", "Waiting on", "since 9 Dec", "The new contract, from Sam.", 44, 432],
];

function Scene() {
  const gathering = useMoment((tl, t) => t >= tl.steps[1].start && t < tl.steps[2].start);
  return (
    <>
      <In id="win" as="pop" className="k-layer">
        <Win start="desk" x={128} w={800}>
          <Screen name="desk" start="desk">
            <div className="k-with-panel">
              <Desk name="Today" side={false} files={["Priya, Harbor.txt"]}>
                <Me id="me">{ASK}</Me>
                <TaskCard id="t" title="Get ready for Priya at 2" sub="Harbor" />
                <In id="res">
                  <Result id="r" from="Harbor › Get ready for Priya" file="Priya at 2.docx" check={["Decide on the March price before you go in."]}>
                    One page: what was agreed, what is still open, and two things to ask.
                  </Result>
                </In>
                <Me id="me2" files={["Priya, Harbor.txt"]}>
                  We are done. Here is the transcript.
                </Me>
                <TaskCard id="t2" title="Harbor pricing" sub="Priya agreed to two prices until March" passed />
                <TaskCard id="t3" title="Harbor contract" sub="Sam sends it on Monday" passed />
              </Desk>
              <FilePanel name="Priya at 2.docx" width={350}>
                <Page title="Priya, Harbor, 2 o'clock">
                  <h5>Where it stands</h5>
                  <p>Two prices until March. Usage is up 12% since August.</p>
                  <h5>What was promised</h5>
                  <ul>
                    <li>Jordan: the usage numbers. Sent on 9 December.</li>
                    <li>Sam: the new contract. Still open.</li>
                  </ul>
                  <h5>What to ask her</h5>
                  <ul>
                    <li>Is March still right for one price?</li>
                    <li>Who signs the contract on her side?</li>
                  </ul>
                </Page>
              </FilePanel>
            </div>
          </Screen>
        </Win>
      </In>
      <LooseFile id="file" name="Priya, Harbor.txt" x={2} y={210} />

      <div style={{ visibility: gathering ? undefined : "hidden" }}>
        <Threads>
          {SLIPS.map(([id, , , , x, y]) => (
            <Thread key={id} id={`l${id}`} a={[x + 262, y + 32]} b={[560, 270]} />
          ))}
        </Threads>
        {SLIPS.map(([id, kind, when, text, x, y]) => (
          <In key={id} id={id} as="pop" className="pr-slip" style={{ left: x, top: y }}>
            <span>
              <b>{kind}</b> {when}
            </span>
            {text}
          </In>
        ))}
        <In id="sum" as="pop" className="pr-sum">
          <h4>Priya, Harbor, 2 o'clock</h4>
          <In id="q1">
            <h5>Where it stands</h5>
            <p>Two prices until March. Usage is up 12%.</p>
          </In>
          <In id="q2">
            <h5>What was promised</h5>
            <p>Jordan's numbers came. Sam's contract is still open.</p>
          </In>
          <In id="q3">
            <h5>What to ask her</h5>
            <p>Is March still right for one price?</p>
          </In>
        </In>
      </div>
    </>
  );
}

export const prep: Journey = {
  id: "prep",
  title: "Walk into a meeting ready",
  line: "Say who you are meeting. Get one page with what was said, promised and left open.",
  tint: "sand",
  Scene,
  preview: { step: 1, on: "sum", by: 1.25 },
  tryIt: { label: "Get ready for a meeting", go: "desk", say: "I have a meeting with (who) about (what) at (when). What was said, what was promised, what is still open, and what should I ask? One page, please." },
  steps: [
    {
      title: "Say who you are meeting",
      text: "One line is enough. A few minutes before the meeting is early enough too.",
      beats: [wait(0.4), zoom("box", 1.3, 0.8), type("box", ASK, 1.8), click("box.send"), all(type("box", "", 0.01), show("me"), zoom(null)), show("t")],
    },
    {
      title: "It goes back through the record",
      text: "What was asked, decided and promised over the months is still there. It picks out what matters for this meeting.",
      beats: [
        hide("win"),
        show(...SLIPS.map((s) => s[0])),
        all(stagger(SLIPS.map((s) => show(`l${s[0]}`)), 0.12), seq(wait(0.5), show("sum"))),
        stagger(SLIPS.map((s) => flow(`l${s[0]}`)), 0.16),
        show("q1"),
        show("q2"),
        show("q3"),
        wait(0.4),
      ],
    },
    {
      title: "You walk in with one page",
      text: "Where things stand, who owes what, and what to ask. It opens beside the chat, ready to read.",
      beats: [all(hide(...SLIPS.map((s) => s[0]), "sum"), show("win")), set("state:t", "done"), show("res"), click("r.file"), show("panel"), wait(0.2), zoom("panel", 1.35), wait(0.6)],
    },
    {
      title: "Afterwards, hand over the transcript",
      text: "What was agreed goes to the tasks it belongs to. Next time, the page starts from there.",
      beats: [
        all(zoom(null), hide("panel")),
        show("file"),
        move("file"),
        drag("file", "box", 0.9),
        all(hide("file"), show("box.0")),
        type("box", "We are done. Here is the transcript.", 1),
        click("box.send"),
        all(type("box", "", 0.01), hide("box.0"), show("me2")),
        wait(0.3),
        show("t2"),
        show("t3"),
        zoom("t2", 1.3),
        wait(0.4),
      ],
    },
  ],
};
