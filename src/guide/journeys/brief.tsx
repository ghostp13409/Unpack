import { useMoment } from "../clock";
import { Bars, Desk, FilePanel, In, It, LooseFile, Me, Page, Result, Screen, TaskCard, Thread, Threads, Win } from "../kit";
import { all, click, drag, flow, hide, light, move, seq, set, show, type, wait, zoom } from "../timeline";
import { useValue } from "../clock";
import type { Journey } from "../types";

const ASK = "Make me a one-page brief for Thursday. Show where each number comes from.";

const ROWS = [
  ["Region", "Q2", "Q3"],
  ["North", "412", "428"],
  ["South", "388", "341"],
  ["East", "290", "296"],
  ["West", "505", "512"],
];

function Brief({ short }: { short: boolean }) {
  return short ? (
    <Page title="Harbor: decide the price" sub="For Thursday">
      <h5>The question</h5>
      <p>Do we match the 9% discount in the South, or keep the price and add support?</p>
      <h5>Why now</h5>
      <p>
        South fell from 388 to 341. <span className="k-src">Q3 numbers, row 3</span>
      </p>
      <p>
        The deck still shows last year's price. <span className="k-src">Slide 12</span>
      </p>
    </Page>
  ) : (
    <Page title="Harbor before Thursday" sub="From Q3 numbers.xlsx and Harbor sales deck.pptx">
      <h5>What changed</h5>
      <ul>
        <li>
          South fell from 388 to 341. <span className="k-src">Q3 numbers, row 3</span>
        </li>
        <li>
          The other three regions grew a little. <span className="k-src">Rows 2, 4, 5</span>
        </li>
      </ul>
      <h5>What does not match</h5>
      <p>
        The deck still shows last year's price. <span className="k-src">Slide 12</span>
      </p>
      <h5>What to ask</h5>
      <ul>
        <li>Do we match the 9% discount in the South?</li>
        <li>Who updates the deck before it goes out?</li>
      </ul>
    </Page>
  );
}

function Scene() {
  const short = useValue("short", false);
  const reading = useMoment((tl, t) => t >= tl.steps[1].start && t < tl.steps[2].start);
  return (
    <>
      <In id="win" as="pop" className="k-layer">
        <Win start="desk" x={128} w={800}>
          <Screen name="desk" start="desk">
            <div className="k-with-panel">
              <Desk name="Harbor" side={false} files={["Q3 numbers.xlsx", "Harbor sales deck.pptx"]}>
                <Me id="me" files={["Q3 numbers.xlsx", "Harbor sales deck.pptx"]}>
                  {ASK}
                </Me>
                <TaskCard id="t" title="One-page brief on Harbor" sub="For Thursday" />
                <In id="res">
                  <Result id="r" from="Harbor › One-page brief" file="Harbor brief.docx">
                    South is the only region that fell, and the deck shows an old price. Both are on the page.
                  </Result>
                </In>
                <Me id="me2">Shorter, and put the price question first.</Me>
                <It id="it2">Passed on. The new page is ready.</It>
              </Desk>
              <FilePanel name="Harbor brief.docx" width={350}>
                <Brief short={short} />
              </FilePanel>
            </div>
          </Screen>
        </Win>
      </In>

      <LooseFile id="f1" name="Q3 numbers.xlsx" x={2} y={130} />
      <LooseFile id="f2" name="Harbor deck.pptx" x={2} y={270} />

      <div style={{ visibility: reading ? undefined : "hidden" }}>
        <Threads>
          <Thread id="l1" a={[374, 144]} b={[540, 172]} />
          <Thread id="l2" a={[374, 400]} b={[540, 256]} />
        </Threads>
        <In id="sheet" as="pop" className="br-sheet">
          <b>Q3 numbers.xlsx</b>
          <table>
            <tbody>
              {ROWS.map((r, i) => (
                <tr key={r[0]}>
                  <th>{i + 1}</th>
                  {r.map((c, j) => (
                    <td key={j} data-g={i === 2 && j === 2 ? "cell" : undefined}>
                      {c}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </In>
        <In id="slide" as="pop" className="br-slide">
          <small>12</small>
          <h4>Harbor pricing</h4>
          <div className="br-slide-row">
            <Bars of={[90, 70, 82, 40]} />
            <span className="br-price" data-g="price">
              49 <small>per seat, last year</small>
            </span>
          </div>
        </In>
        <In id="page" as="pop" className="br-page">
          <h4>Harbor before Thursday</h4>
          <h5>What changed</h5>
          <In id="p1">
            <p>South fell from 388 to 341.</p>
          </In>
          <h5>What does not match</h5>
          <In id="p2">
            <p>The deck still shows last year's price.</p>
          </In>
          <h5>What to ask</h5>
          <In id="p3">
            <p>Do we match the 9% discount in the South?</p>
          </In>
          <In id="p4">
            <p>Who updates the deck before it goes out?</p>
          </In>
        </In>
      </div>
    </>
  );
}

export const brief: Journey = {
  id: "brief",
  title: "Two files in, one page out",
  line: "A spreadsheet and a sales deck become a brief you can read in a minute.",
  tint: "sand",
  Scene,
  preview: { step: 1, on: "page", by: 1.25 },
  tryIt: { label: "Ask for a brief", go: "desk", say: "Make me a one-page brief from the files I attach: what changed, what does not match, and what to ask. Show where each number comes from." },
  steps: [
    {
      title: "Give it the files and one line",
      text: "Drop in the spreadsheet and the deck. Then say what you want out of them.",
      beats: [
        wait(0.4),
        show("f1", "f2"),
        move("f1"),
        drag("f1", "box", 0.9),
        all(hide("f1"), show("box.0")),
        move("f2", 0.7),
        drag("f2", "box", 0.9),
        all(hide("f2"), show("box.1"), zoom("box", 1.3)),
        type("box", ASK, 1.9),
        click("box.send", 0.6),
        all(type("box", "", 0.01), hide("box.0", "box.1"), show("me"), zoom(null)),
        show("t"),
      ],
    },
    {
      title: "It reads both for you",
      text: "It finds the numbers that moved and holds them against the deck. You do not have to open either one.",
      beats: [
        hide("win"),
        show("sheet", "slide", "page"),
        wait(0.3),
        light("cell", 1.8),
        wait(0.4),
        show("l1"),
        all(flow("l1"), seq(wait(0.6), show("p1"))),
        wait(0.3),
        light("price", 1.8),
        wait(0.4),
        show("l2"),
        all(flow("l2"), seq(wait(0.6), show("p2"))),
        wait(0.3),
        show("p3"),
        show("p4"),
        wait(0.4),
      ],
    },
    {
      title: "One page comes back",
      text: "What changed, what does not match, and what to ask. Next to each number it says where it was found.",
      beats: [all(hide("sheet", "slide", "page"), show("win")), set("state:t", "done"), show("res"), click("r.file"), show("panel"), wait(0.2), zoom("panel", 1.35), wait(0.6)],
    },
    {
      title: "Change it in plain words",
      text: "Shorter, warmer, in another order. Say it the way you would say it to a colleague.",
      beats: [
        zoom(null),
        type("box", "Shorter, and put the price question first."),
        click("box.send"),
        all(type("box", "", 0.01), show("me2")),
        wait(0.9),
        show("it2"),
        set("short", true),
        light("panel", 1.3),
        zoom("panel", 1.35),
        wait(0.5),
      ],
    },
  ],
};
