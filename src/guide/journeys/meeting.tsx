import { Desk, FilePanel, It, In, LooseFile, Me, Page, Result, Screen, TaskCard, Win } from "../kit";
import { all, click, drag, hide, light, move, set, show, type, wait, zoom } from "../timeline";
import type { Journey } from "../types";

function Scene() {
  return (
    <>
      <Win start="desk" x={128} w={800}>
        <Screen name="desk" start="desk">
          <div className="k-with-panel">
            <Desk name="Weekly review" side={false} files={["Weekly review.txt"]}>
              <Me id="me" files={["Weekly review.txt"]}>
                This is from today's weekly. Start my follow-ups.
              </Me>
              <It id="it">You took on three things. Two are new, one belongs to a task you already have.</It>
              <TaskCard id="t1" title="Atlas: tell the teams about the new dates" sub="You said you would do it by Thursday" start="starting" />
              <TaskCard id="t2" title="Beacon: compare the staffing options" sub="Sam needs a choice before the budget call" start="starting" />
              <TaskCard id="t3" title="Harbor pricing" sub="Jordan agreed to share the old price list" passed />
              <In id="res">
                <Result id="r" from="Beacon › Compare the staffing options" check={["Pick one before the budget call on Friday."]} file="Staffing options.docx">
                  Three ways to staff Beacon, side by side on cost and start date. The second one fits the budget.
                </Result>
              </In>
            </Desk>
            <FilePanel name="Staffing options.docx" width={336}>
              <Page title="Staffing options for Beacon" sub="From the weekly review, for the budget call">
                <table className="k-table">
                  <tbody>
                    <tr>
                      <th />
                      <th>Cost</th>
                      <th>Start</th>
                    </tr>
                    <tr>
                      <td>Hire two people</td>
                      <td>210k</td>
                      <td>May</td>
                    </tr>
                    <tr className="on">
                      <td>One hire, one move</td>
                      <td>140k</td>
                      <td>March</td>
                    </tr>
                    <tr>
                      <td>Outside help</td>
                      <td>185k</td>
                      <td>February</td>
                    </tr>
                  </tbody>
                </table>
                <h5>What I would pick</h5>
                <p>One hire and one person moving over from Atlas. It stays inside the budget Sam named, and work starts in March.</p>
                <h5>What to watch</h5>
                <p>Atlas loses a person six weeks before its launch.</p>
              </Page>
            </FilePanel>
          </div>
        </Screen>
      </Win>
      <LooseFile id="file" name="Weekly review.txt" x={2} y={196} />
    </>
  );
}

export const meeting: Journey = {
  id: "meeting",
  title: "From a meeting to work in motion",
  line: "Drop in the transcript. Your follow-ups are found, sorted and started.",
  tint: "sand",
  Scene,
  preview: { step: 1, on: "t1", by: 1.22 },
  tryIt: { label: "Hand over a transcript", go: "desk", say: "Here is the transcript of my meeting. Find what I agreed to do, pass on what belongs to a task I already have, and start the rest." },
  steps: [
    {
      title: "Drop in the transcript",
      text: "No need to write up notes first. Drop the file in and say what you want in your own words.",
      beats: [
        wait(0.5),
        show("file"),
        move("file", 0.8),
        wait(0.15),
        drag("file", "box", 1.2),
        all(hide("file"), show("box.0")),
        zoom("box", 1.35),
        type("box", "This is from today's weekly. Start my follow-ups."),
        wait(0.2),
        click("box.send"),
        all(type("box", "", 0.01), hide("box.0"), show("me")),
      ],
    },
    {
      title: "It finds what you took on",
      text: "Each follow-up becomes a task. If one belongs to something you already have, it goes there instead of starting twice.",
      beats: [zoom(null, 1, 0.9), show("it"), wait(0.4), show("t1"), wait(0.3), show("t2"), wait(0.3), show("t3"), zoom("t2", 1.4), light("t3", 1.8), wait(1)],
    },
    {
      title: "The work starts at once",
      text: "Every task gets its own Claude session. You can close the chat, or ask for the next thing.",
      beats: [wait(0.5), set("state:t1", "run"), light("t1", 1), wait(0.7), set("state:t2", "run"), light("t2", 1), wait(1.6), set("state:t2", "done"), wait(0.4)],
    },
    {
      title: "Results come to you",
      text: "When something is finished, it lands in the same chat: a short answer, what is left for you, and the file.",
      beats: [zoom(null, 1, 0.8), show("res"), zoom("res", 1.4), light("res", 1.6), wait(0.8), move("r.file")],
    },
    {
      title: "Read it right there",
      text: "Click a file and it opens beside the chat. Want it different? Say so, and the task changes it.",
      beats: [click("r.file", 0.4), all(zoom(null, 1, 0.8), show("panel")), wait(0.3), zoom("panel", 1.35), wait(0.6)],
    },
  ],
};
