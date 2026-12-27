import { X } from "lucide-react";
import { Desk, Draft, In, Me, Screen, Win } from "../kit";
import { all, click, hide, light, move, set, show, type, wait, zoom } from "../timeline";
import type { Journey } from "../types";

const PRICES = [
  ["Plan", "North", "South"],
  ["Starter", "29", "24"],
  ["Team", "49", "41"],
  ["Company", "79", "68"],
];

function Scene() {
  return (
    <>
      <Win start="desk" bell={1}>
        <Screen name="desk" start="desk">
          <Desk name="Harbor pricing">
            <Me id="me">Send Priya and Jordan the new price list.</Me>
            <In id="card">
              <Draft
                id="d"
                via="Email"
                to={["Priya", "Jordan"]}
                subject="Harbor price list for March"
                about="The new prices, as agreed on Tuesday"
                body={["Hi Priya, hi Jordan,", "Here is the new price list for Harbor. Both prices stay as they are until March.", "Best, Alex"]}
                file="Harbor prices.xlsx"
              />
            </In>
          </Desk>
        </Screen>
      </Win>
      <In id="sheet" as="pop" className="br-sheet ap-sheet">
        <b>
          Harbor prices.xlsx <X size={12} data-g="sheet.x" />
        </b>
        <table>
          <tbody>
            {PRICES.map((r, i) => (
              <tr key={r[0]}>
                <th>{i + 1}</th>
                {r.map((c, j) => (
                  <td key={j}>{c}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
        <span className="ap-x" data-g="sheet.close" />
      </In>
    </>
  );
}

export const approve: Journey = {
  id: "approve",
  title: "Nothing goes out without your yes",
  line: "See who gets it, the exact words and the files. Then decide.",
  tint: "blue",
  Scene,
  preview: { step: 0, on: "d.body", by: 1.45 },
  tryIt: { label: "Have a message written", go: "desk", say: "Write a message to (who) about (what). Show it to me before anything is sent." },
  steps: [
    {
      title: "It writes, you decide",
      text: "Before anything leaves in your name, you see it here: who gets it, the exact words, and the files.",
      beats: [wait(0.5), show("card"), zoom("card", 1.25), light("d.body", 1.6), wait(1.1)],
    },
    {
      title: "Look at what goes with it",
      text: "Open the attachment first. No surprises about which file it was.",
      beats: [click("d.open"), show("sheet"), wait(1.5), click("sheet.close", 0.6), hide("sheet")],
    },
    {
      title: "Change what you like",
      text: "Edit the words yourself, or ask for a change in one line and get a new version.",
      beats: [click("d.editb"), set("draft:d", "edit"), wait(0.2), move("d.edit", 0.5), type("d.edit", "Please send me your questions by Friday.", 1.5), wait(0.5)],
    },
    {
      title: "Say yes, and it goes out",
      text: "It is sent word for word. If a file is yours to attach, the card waits until you have done that too.",
      beats: [click("d.send"), set("draft:d", "attach"), light("d.file", 1.5), wait(1.5), click("d.done"), all(set("draft:d", "done"), set("bell", 0)), wait(0.4)],
    },
  ],
};
