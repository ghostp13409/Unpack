import { useValue } from "../clock";
import { Ask, Composer, Dot, Draft, Drawer, In, Label, Result, Screen, Win } from "../kit";
import { all, click, hide, light, move, set, show, wait, zoom } from "../timeline";
import type { Journey } from "../types";

function Scene() {
  const n = useValue("bell", 3);
  const running = useValue("running", 3);
  return (
    <Win start="home" bell={3}>
      <Screen name="home" start="home" className="pad mo-home">
        <h2>Good morning, Alex</h2>
        <div className="k-sub" data-g="line">
          <b key={n}>{n === 0 ? "Nothing needs you" : n === 1 ? "1 thing needs you" : `${n} things need you`}</b>. {running} tasks are running.
        </div>
        <Composer id="box" hint="Tell Unpack anything, or drop a message, email or transcript…" />
        <Label>Spaces</Label>
        <div className="k-spaces">
          {[
            ["Atlas", n > 2 ? "1 needs you · 4 open" : "2 running · 4 open", n > 2],
            ["Beacon", n > 1 ? "1 needs you · 3 open" : "1 running · 2 open", n > 1],
            ["Harbor", n > 0 ? "1 needs you · 1 running · 5 open" : "2 running · 5 open", n > 0],
            ["Hiring", "1 running · 2 open", false],
            ["Admin", "1 open", null],
          ].map(([name, line, you]) => (
            <div className="k-space" key={name as string}>
              <b>
                <Dot tone={you === null ? "idle" : you ? "you" : "run"} /> {name}
              </b>
              <span>{line}</span>
            </div>
          ))}
        </div>
      </Screen>
      <Drawer start={3} width={400}>
        <In id="c1">
          <Ask id="q" from="Atlas › Launch plan" question="Keep the June date, or move it to July?" context="The pilot teams asked for two more weeks. June still works if the first group is smaller." options={["Keep June", "Move to July"]} suggested={0} />
        </In>
        <In id="c2">
          <Result id="r" from="Beacon › Staffing options" buttons>
            Three options, side by side. The second one fits the budget.
          </Result>
        </In>
        <In id="c3">
          <Draft id="d" via="Teams message" to={["Jordan"]} about="The usage numbers for Harbor" body={["Hi Jordan, could you send me the usage numbers for Harbor by noon?", "Thank you!"]} compact />
        </In>
      </Drawer>
    </Win>
  );
}

export const morning: Journey = {
  id: "morning",
  title: "Start the day from one list",
  line: "Questions, results and messages to approve, from every project, in one place.",
  tint: "blue",
  Scene,
  preview: { step: 1, on: "q.0", by: 1.7 },
  tryIt: { label: "Open your list", go: "needs" },
  steps: [
    {
      title: "Start with one look",
      text: "Home tells you how many things need you and what is running. That is the whole round.",
      beats: [wait(0.5), zoom("line", 1.35), light("line", 1.8), wait(1.4), zoom(null)],
    },
    {
      title: "Open the list",
      text: "Everything that waits for you is behind this one button, whichever project it comes from.",
      beats: [click("bell"), all(set("drawer", true), show("drawer")), wait(0.3), zoom("drawer", 1.25), wait(0.5)],
    },
    {
      title: "Go down the list",
      text: "Answer, read, say yes. Each card leaves the list when you are done with it.",
      beats: [
        click("q.0", 0.6),
        set("said:q", "Keep June"),
        wait(0.6),
        all(hide("c1"), set("bell", 2), set("running", 4)),
        wait(0.2),
        click("r.ok", 0.6),
        set("said:r", "Read"),
        wait(0.5),
        all(hide("c2"), set("bell", 1)),
        wait(0.2),
        click("d.send", 0.6),
        set("draft:d", "done"),
        wait(0.6),
        all(hide("c3"), set("bell", 0), set("running", 6)),
      ],
    },
    {
      title: "And you are done",
      text: "Nothing waits for you, and the work is moving again. Something new in the meantime? Press Check for updates.",
      beats: [all(hide("drawer"), set("drawer", false), zoom(null)), wait(0.2), light("line", 1.5), wait(0.9), move("box.check")],
    },
  ],
};
