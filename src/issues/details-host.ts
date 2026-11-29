// What the details pane needs from the view that shows it. The Issues view and the timeline both
// give it, so the pane and its code are the same in both (story 5.1).

import type { ViewRow } from "jira";

import type { Details } from "./details-state";

/** The timeline's words about the selected issue, from Rust: its dates, the problems with them and its
 * date conflicts. They show in the pane also when nothing is drawn on screen. */
export interface TimelineNotes {
  dates: string;
  warnings: readonly string[];
  conflicts: readonly string[];
}

/** The view that shows the details pane. */
export interface DetailsHost {
  details: Details;
  selectedRow: () => ViewRow | null;
  focus: { details: () => void };
  /** The timeline's words about the selected issue. The Issues view has none. */
  notes?: () => TimelineNotes | null;
}
