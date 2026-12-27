import { useMoment } from "../clock";
import { Bars, Desk, FilePanel, In, It, Leaf, Me, Offer, Page, Result, Row, Screen, Win } from "../kit";
import { all, click, hide, light, set, show, type, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const ASK = "Every Monday at 8, write me one page on Atlas, Beacon and Harbor.";
const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONDAYS = [1, 8, 15, 22];

function Scene() {
  const month = useMoment((tl, t) => t >= tl.steps[2].start && t < tl.steps[3].start);
  return (
    <>
      <In id="win" as="pop" className="k-layer">
        <Win start="desk" x={48} w={864}>
          <Screen name="desk" start="desk">
            <div className="k-with-panel">
              <Desk name="Weekly report" side={false}>
                <Me id="me">{ASK}</Me>
                <It id="it">I can do that every week. The schedule is waiting for your yes.</It>
                <Me id="auto" by="Monday report">
                  Write one page on Atlas, Beacon and Harbor.
                </Me>
                <In id="res">
                  <Result id="r" from="Weekly report" file="Monday 22.docx" check={["Harbor: say yes to the March price."]}>
                    Atlas is on time. Beacon waits for a person. Harbor needs one decision from you.
                  </Result>
                </In>
              </Desk>
              <FilePanel name="Monday 22.docx" width={350}>
                <Page title="Where things stand" sub="Monday 22, for Alex">
                  <h5>
                    <i className="mo-dot ok" /> Atlas is on time
                  </h5>
                  <p>The pilot group is chosen. The June date holds.</p>
                  <h5>
                    <i className="mo-dot warn" /> Beacon waits for a person
                  </h5>
                  <p>Two good interviews last week. Sam decides on Wednesday.</p>
                  <h5>
                    <i className="mo-dot you" /> Harbor needs you
                  </h5>
                  <p>The March price has to be settled before Friday.</p>
                  <h5>Since last Monday</h5>
                  <p>Seven things finished, two new ones started.</p>
                </Page>
              </FilePanel>
            </div>
            <Offer id="offer" kind="Schedule" title="New schedule: Monday report" note="Nothing runs unless you say so.">
              Mondays at 8:00
            </Offer>
          </Screen>
          <Screen name="schedules" start="desk" className="pad">
            <h2>Schedules</h2>
            <div className="k-sub">Schedules run while Unpack is open.</div>
            <div className="k-list">
              <Row id="row" title="Monday report" when={["Mon at 8:00", "Weekly report", "Not run yet"]} />
              <Row title="Look at chat and email" when={["Every hour", "Messages", "9:04 AM"]} />
              <Row title="Wrap up the day" when={["Weekdays at 17:00", "Morning updates", "Not run yet"]} off />
            </div>
          </Screen>
        </Win>
      </In>
      <div style={{ visibility: month ? undefined : "hidden" }}>
        <In id="month" as="pop" className="mo-month">
          <div className="mo-days">
            {DAYS.map((d) => (
              <span key={d}>{d}</span>
            ))}
          </div>
          <div className="mo-grid">
            {Array.from({ length: 28 }, (_, i) => (
              <span key={i} data-g={i % 7 === 0 ? `day${i + 1}` : undefined}>
                {i + 1}
              </span>
            ))}
          </div>
        </In>
        {MONDAYS.map((d, i) => (
          <In key={d} id={`pg${d}`} as="fall" className="mo-page" style={{ left: 176, top: 116 + i * 90, rotate: `${[-4, 3, -2, 5][i]}deg` }}>
            <b>Monday {d}</b>
            <Bars of={[92, 74, 84, 50]} />
          </In>
        ))}
        <Leaf id="leaf" x={792} y={18} day="Monday" date="8:00" tilt={7} />
      </div>
    </>
  );
}

export const monday: Journey = {
  id: "monday",
  title: "A report every Monday morning",
  line: "Ask for it once. It is written every week, before you sit down.",
  tint: "green",
  Scene,
  preview: { step: 2, on: "pg15", by: 1.9 },
  tryIt: { label: "Ask for a weekly report", go: "desk", say: "Every Monday at 8, write me one page on my open projects: what moved, what is stuck, and what needs me." },
  steps: [
    {
      title: "Ask for it once",
      text: "Say what you want and when. A front desk understands every Monday, every hour, or weekdays at five.",
      beats: [wait(0.4), zoom("box", 1.25, 0.8), type("box", ASK, 2), click("box.send", 0.6), all(type("box", "", 0.01), show("me"), zoom(null)), wait(0.2), show("it")],
    },
    {
      title: "Say yes to the schedule",
      text: "Nothing runs until you press Add. Later you can change it, run it now, or switch it off.",
      beats: [show("offer"), wait(0.5), click("offer.add"), hide("offer"), click("rail.schedules"), set("screen", "schedules"), wait(0.2), light("row", 1.8), wait(1.2)],
    },
    {
      title: "Monday comes, and Monday again",
      text: "It runs by itself while Unpack is open. If Unpack was closed at 8, it catches up when you open it.",
      beats: [
        hide("win"),
        show("month"),
        show("leaf"),
        ...MONDAYS.flatMap((d) => [light(`day${d}`, 0.8), show(`pg${d}`), wait(0.15)]),
        wait(0.5),
      ],
    },
    {
      title: "Your page is waiting",
      text: "Three projects on one page: what moved, what is stuck, and the one thing that needs you.",
      beats: [
        all(hide("month", "leaf", ...MONDAYS.map((d) => `pg${d}`)), show("win"), set("screen", "desk")),
        show("auto"),
        show("res"),
        click("r.file"),
        show("panel"),
        wait(0.2),
        zoom("panel", 1.35),
        wait(0.6),
      ],
    },
  ],
};
