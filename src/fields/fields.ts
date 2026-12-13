// The fields that a person can show in a list or on a card (story 7.4): the assignee, the due date,
// the labels and the pull request marker (story 6.11). The choice is kept for each Issues view and for each board in Planning and in
// Sprint. Rust writes every word of the values. This file keeps the choices and says what has room.
//
// Keys in NSH `Storage`: `issues.fields.<view>`, `planning.fields.<board>`, `sprint.fields.<board>`.
// Only the yes or no values are saved.

import { Storage } from "nsh";

export type Field = "assignee" | "due" | "labels" | "pulls";
export type Screen = "issues" | "planning" | "sprint";
export type Shown = Readonly<Record<Field, boolean>>;

/** The fields, in the order of the menu and of the columns. */
export const FIELDS: readonly Field[] = ["assignee", "due", "labels", "pulls"];
/** What the menu calls each field. */
export const FIELD_NAMES: Record<Field, string> = { assignee: "Assignee", due: "Due date", labels: "Labels", pulls: "Pull requests" };

/** What shows when nothing is saved: the screens as they were before the choice existed, and the pull request marker
 * (story 6.11), which is on where it fits. */
export const DEFAULT_SHOWN: Record<Screen, Shown> = {
  issues: { assignee: false, due: false, labels: true, pulls: true },
  planning: { assignee: false, due: false, labels: false, pulls: true },
  sprint: { assignee: true, due: false, labels: false, pulls: true },
};

/** The width of each column of a row, in points, with the gap before it. */
/** The pull request marker has no column: it sits in the markers' slot, which the title's room holds. */
export const COLUMN_W: Record<Field, number> = { assignee: 112, due: 112, labels: 120, pulls: 0 };
/** The room that a row keeps for its key, its title, its markers and its last column before another column shows. */
export const TITLE_ROOM = 440;

/** The order in which the columns get room: the labels, which a list had before the choice, then the added ones. The
 * pull request marker is not here: it sits in the blocker markers' slot, which is part of the title's room. */
const BY_ROOM: readonly Field[] = ["labels", "assignee", "due"];

/** The chosen fields that fit in a row `width` points wide. A field that does not fit hides, so that
 * the titles keep their room: the due date hides first, then the assignee, then the labels. The pull request marker
 * always shows when it is chosen, as the blocker markers do. */
export function fitting(shown: Shown, width: number): Shown {
  let room = width - TITLE_ROOM;
  const fits = { assignee: false, due: false, labels: false, pulls: shown.pulls };
  for (const field of BY_ROOM) {
    if (!shown[field]) continue;
    // The first field that has no room ends it, so that a wider list never shows fewer fields.
    if (COLUMN_W[field] > room) break;
    fits[field] = true;
    room -= COLUMN_W[field];
  }
  return fits;
}

/** The points that the columns take. */
export const columnsWidth = (shown: Shown): number => FIELDS.reduce((total, field) => total + (shown[field] ? COLUMN_W[field] : 0), 0);

/** The name of a row for screen readers, with the words of the chosen fields that its name does not hold yet. */
export function spokenName(name: string, shown: Shown, words: Partial<Record<Field, string>>): string {
  return [name, ...FIELDS.map((field) => (shown[field] ? (words[field] ?? "") : ""))].filter((part) => part !== "").join(" ");
}

/** A saved choice. A missing or bad value gives the default of the screen, field by field. */
export function parseShown(value: unknown, screen: Screen): Shown {
  const fallback = DEFAULT_SHOWN[screen];
  if (typeof value !== "string" || value.length > 100) return fallback;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return fallback;
    const record = data as Record<string, unknown>;
    const read = (field: Field) => (typeof record[field] === "boolean" ? (record[field] as boolean) : fallback[field]);
    return { assignee: read("assignee"), due: read("due"), labels: read("labels"), pulls: read("pulls") };
  } catch {
    return fallback;
  }
}

/** The text to save. */
export const shownText = (shown: Shown): string =>
  JSON.stringify({ assignee: shown.assignee, due: shown.due, labels: shown.labels, pulls: shown.pulls });

/** The key of one choice: `scope` is a view of Issues or a board number. */
export const fieldsKey = (screen: Screen, scope: string | number): string => `${screen}.fields.${scope}`;

/** Saves a choice. It applies until the app closes even if saving fails. */
export function saveShown(screen: Screen, scope: string | number, shown: Shown) {
  Storage.setItem(fieldsKey(screen, scope), shownText(shown)).catch((error: unknown) => {
    console.error(`proji: could not save the shown fields, so the choice will not survive a restart: ${error}`);
  });
}
