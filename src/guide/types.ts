import type { ReactNode } from "react";
import type { View } from "../store/useStore";
import type { Step } from "./timeline";

export type Tint = "sand" | "blue" | "green" | "rose";

/** What "Try it" does. A front desk message is only filled in; the person sends it. */
export type TryIt = { label: string; go: "desk"; say: string } | { label: string; go: "needs" } | { label: string; go: "view"; view: View };

export interface Journey {
  id: string;
  title: string;
  /** One line under the title on the Guide page. */
  line: string;
  tint: Tint;
  steps: Step[];
  /** The picture. It stays the same thing for the whole journey; the beats change it. */
  Scene: () => ReactNode;
  /** The moment and the place the small preview shows: a step (counted from 0) and what to look at. */
  preview: { step: number; on: string | null; by: number };
  tryIt: TryIt;
}

export interface Group {
  id: string;
  title: string;
  line: string;
  journeys: Journey[];
}
