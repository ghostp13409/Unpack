import { Mail, Search } from "lucide-react";
import { useTyped, useTyping, useValue } from "../clock";
import { Btn, In, Label, Screen, State, Win } from "../kit";
import { all, click, light, set, show, type, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const CHIPS = ["All", "Decisions", "Findings", "Asks", "Results", "Files", "Messages", "Tasks"];

function Box() {
  const text = useTyped("q");
  const busy = useTyping("q");
  return (
    <div className="de-box" data-g="q">
      <Search size={14} />
      {text || (!busy && <span className="k-faint">Search the record</span>)}
      {busy && <span className="k-caret" />}
    </div>
  );
}

function Hit({ kind, when, children }: { kind: string; when: string; children: React.ReactNode }) {
  return (
    <div className="de-hit">
      <span className="k-faint">
        {kind} · Atlas · {when}
      </span>
      {children}
    </div>
  );
}

function Scene() {
  const chip = useValue("chip", "All");
  return (
    <Win start="home">
      <Screen name="home" start="home" className="pad">
        <h2>Good afternoon, Alex</h2>
        <div className="k-sub">Nothing needs you. 4 tasks are running.</div>
        <div className="de-blank" />
        <div className="k-spaces">
          {["Atlas", "Beacon", "Harbor"].map((s) => (
            <div className="k-space" key={s}>
              <b>{s}</b>
              <span>3 open</span>
            </div>
          ))}
        </div>
      </Screen>
      <Screen name="search" start="home" className="pad">
        <h2>Search</h2>
        <div className="k-sub" style={{ marginBottom: 10 }}>
          Everything in the record: asks, decisions, findings, files, messages.
        </div>
        <Box />
        <div className="de-chips">
          {CHIPS.map((c) => (
            <span key={c} className={chip === c ? "on" : ""} data-g={`chip.${c}`}>
              {c}
            </span>
          ))}
        </div>
        <In id="hits">
          <div className="k-list">
            {chip === "All" && (
              <Hit kind="Ask" when="3 Nov">
                <span>
                  Can we fix the <mark>launch date</mark> this week?
                </span>
              </Hit>
            )}
            <div data-g="hit">
              <Hit kind="Decision" when="12 Nov">
                <b>
                  <mark>Launch date</mark> for Atlas is 10 June.
                </b>
                <span className="k-muted">Why: the pilot teams need four weeks, and July is holiday season.</span>
                <span className="k-muted">Replaces: launch in May.</span>
                <span className="de-task" data-g="hit.task">
                  Atlas launch plan
                </span>
              </Hit>
            </div>
            {chip === "All" && (
              <Hit kind="Message" when="2 Dec">
                <span>
                  Sam: the <mark>launch date</mark> works for my team.
                </span>
              </Hit>
            )}
          </div>
        </In>
      </Screen>
      <Screen name="task" start="home" className="pad">
        <div className="k-tp-head">
          <div>
            <h2>Atlas launch plan</h2>
            <div className="k-tp-sub">
              <State id="a" /> Atlas <span className="k-faint">Updated 1:20 PM</span>
            </div>
          </div>
          <div className="k-tp-acts">
            <Btn>Ask about this</Btn>
            <Btn>Hold</Btn>
          </div>
        </div>
        <Label>Story</Label>
        <div className="de-story">
          <In id="s1">
            <div className="de-line">
              <i />
              <b>Asked</b>
              <span>
                Priya wants a date the teams can plan with.
                <In id="s1m">
                  <blockquote>
                    <Mail size={11} /> Priya, 3 Nov: "Can we fix the launch date this week? Sales is asking every day."
                  </blockquote>
                </In>
              </span>
              <em>3 Nov</em>
            </div>
          </In>
          <In id="s2">
            <div className="de-line">
              <i />
              <b>Found</b>
              <span>The pilot teams need four weeks, not two.</span>
              <em>10 Nov</em>
            </div>
          </In>
          <In id="s3">
            <div className="de-line on">
              <i />
              <b>Decided</b>
              <span>10 June instead of May. July is holiday season.</span>
              <em>12 Nov</em>
            </div>
          </In>
          <In id="s4">
            <div className="de-line">
              <i />
              <b>Done</b>
              <span>Every team has the date in its plan.</span>
              <em>2 Dec</em>
            </div>
          </In>
        </div>
      </Screen>
    </Win>
  );
}

export const decision: Journey = {
  id: "decision",
  title: "What did we decide, and why?",
  line: "Weeks later, the answer is still there. So is the reason.",
  tint: "rose",
  Scene,
  preview: { step: 1, on: "hit.task", by: 1.9 },
  tryIt: { label: "Search the record", go: "view", view: "search" },
  steps: [
    {
      title: "Type what you remember",
      text: "Two words are enough. It looks through every ask, decision, finding, file and message.",
      beats: [wait(0.3), click("rail.search"), set("screen", "search"), wait(0.2), zoom("q", 1.2, 0.8), type("q", "launch date", 0.9), show("hits"), wait(0.5)],
    },
    {
      title: "Find the decision, and the reason",
      text: "Press Decisions to see only those. Each one says why it was made and what it replaced.",
      beats: [click("chip.Decisions"), set("chip", "Decisions"), wait(0.3), zoom("hit", 1.35), light("hit", 1.8), wait(1.4)],
    },
    {
      title: "See how it came about",
      text: "Open the task and read the story: who asked, what was found, what was settled. The first message is there too.",
      beats: [click("hit.task"), all(set("screen", "task"), zoom(null)), wait(0.2), show("s1"), show("s2"), show("s3"), show("s4"), wait(0.3), show("s1m"), wait(0.4)],
    },
  ],
};
