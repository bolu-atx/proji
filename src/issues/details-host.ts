// What the details pane needs from the view that shows it. The Issues view and the timeline both
// give it, so the pane and its code are the same in both (stories 4.2 and 5.1): each view has its OWN shown issue and
// history (`relations-state.ts`).

import type { ViewRow } from "jira";

import type { Changes } from "../changes/changes-state";

import type { Details } from "./details-state";
import type { Shown } from "./relations-state";

/** The timeline's words about the issue that the pane SHOWS, from Rust: its dates, the problems with them and its date
 * conflicts. They show in the pane also when nothing is drawn on screen. A host gives them only for the shown issue. */
export interface TimelineDates {
  dates: string;
  warnings: readonly string[];
  conflicts: readonly string[];
}

/** What the pane needs about a row to show an issue before its details are here. Planning and Sprint (stories 7.2 and 7.3)
 * give it from Rust's `IssueFacts`; the other views give their `ViewRow`. `note` is Rust's sentence about where the data comes from
 * (an issue that only a board holds). */
export type DetailsRow = Pick<ViewRow, "key" | "title" | "statusKind" | "statusName" | "parentKey" | "dateText" | "updatedText" | "dueText" | "labelsText"> & { note?: string | null };

/** The view that shows the details pane. */
export interface DetailsHost {
  details: Details;
  /** The issue the pane shows, its relationships and the history of this view. */
  shown: Shown;
  focus: { details: () => void };
  /** The row of an issue that this view shows, or `null`. */
  rowOf: (id: string) => DetailsRow | null;
  /** Whether this view's rows show the issue. */
  inRows: (id: string) => boolean;
  /** The selected row, for a group (the Issues status layout). */
  selectedRow: () => ViewRow | null;
  /** Whether the pane's own buttons can run: the shown issue has a key. */
  hasShownKey: () => boolean;
  controls: { openInJira(of: "shown"): void | Promise<void>; copyKey(of: "shown"): void | Promise<void>; copyLink(of: "shown"): void | Promise<void> };
  /** The window's change screens (stories 8.1 to 8.3), if there are any: the pane shows the changes of the shown issue. */
  changes?: () => Changes | null;
  /** The timeline's words about the shown issue. The Issues view has none. */
  dates?: () => TimelineDates | null;
}
