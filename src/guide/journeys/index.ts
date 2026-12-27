import type { Group, Journey } from "../types";
import { approve } from "./approve";
import { brief } from "./brief";
import { decision } from "./decision";
import { meeting } from "./meeting";
import { monday } from "./monday";
import { morning } from "./morning";
import { opener } from "./opener";
import { pickup } from "./pickup";
import { prep } from "./prep";
import { questions } from "./questions";
import { review } from "./review";
import { watch } from "./watch";

export { opener };

/** Grouped by what a person wants. A new journey is one file and one line here. */
export const GROUPS: Group[] = [
  { id: "hand", title: "Hand it over", line: "Give it what you have, and say what you want back.", journeys: [meeting, brief, prep] },
  { id: "top", title: "Stay on top of it", line: "A lot can run at once. You see only what needs you.", journeys: [morning, questions, approve] },
  { id: "alone", title: "Let it run by itself", line: "Ask once, and stop thinking about it.", journeys: [watch, monday] },
  { id: "later", title: "Come back to it later", line: "Days or months from now, it is all still there.", journeys: [decision, pickup, review] },
];

/** Every journey, in the order the player goes through them. */
export const JOURNEYS: Journey[] = [opener, ...GROUPS.flatMap((g) => g.journeys)];
