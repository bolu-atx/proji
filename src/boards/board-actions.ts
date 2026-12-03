// The actions of Planning and Sprint for the one action list (docs/shortcuts.md). No NSH calls: the state gives the functions, so a test
// can check the list with stand-ins. The tree, filter, details and issue actions are the list's actions: they also work in the
// `planning` and `sprint` contexts (`issues/issue-actions.ts`).

import type { Action } from "../shortcuts/action";

/** What the actions do. `issues-app.tsx` makes the real ones. */
export interface BoardControls {
  /** Goes to Planning (`Cmd+2`, `g p`). It uses saved data: it never waits for the network or starts a sync. */
  showPlanning(): void;
  /** Goes to Sprint (`Cmd+3`, `g s`). The same rule. */
  showSprint(): void;
  /** Opens the board menu. */
  chooseBoard(): void;
  /** Opens the project menu. */
  chooseProject(): void;
  /** Reads the chosen board from Jira now. */
  refreshBoard(): void;
  /** Whether a board is chosen. */
  hasBoard(): boolean;
  /** Whether a project can be chosen. */
  hasProjects(): boolean;
  /** Shows the next (1) or the previous (-1) sprint of the sidebar. */
  stepSprint(by: 1 | -1): void;
  /** Whether the sprint list has a sprint to step to. */
  canStepSprint(by: 1 | -1): boolean;
  /** Groups the view on screen (Planning or Sprint) by person, or stops it (stories 7.6 and 7.7). */
  toggleByPerson(): void;
  /** Puts the width of the Sprint lanes back to 288. */
  resetLaneWidth(): void;
  /** Whether there is a board to group. */
  canByPerson(): boolean;
  /** Hides or shows the completed issues or epics of Planning (story 7.8). */
  toggleHide(what: "issues" | "epics"): void;
  /** Whether Planning has a board. */
  canHide(): boolean;
}

export function boardActions(controls: BoardControls): Action[] {
  return [
    { id: "view.planning", label: "Go to Planning", group: "View", keys: ["mod+2", "g p"], contexts: ["global"], run: () => controls.showPlanning() },
    { id: "view.sprint", label: "Go to Sprint", group: "View", keys: ["mod+3", "g s"], contexts: ["global"], run: () => controls.showSprint() },
    { id: "board.choose", label: "Choose a board", group: "Boards", keys: ["b"], contexts: ["planning", "sprint"], enabled: () => controls.hasProjects(), run: () => controls.chooseBoard() },
    { id: "board.project", label: "Choose a project for the boards", group: "Boards", keys: [], contexts: ["planning", "sprint"], enabled: () => controls.hasProjects(), run: () => controls.chooseProject() },
    { id: "board.refresh", label: "Refresh this board", group: "Boards", keys: [], contexts: ["planning", "sprint"], enabled: () => controls.hasBoard(), run: () => controls.refreshBoard() },
    { id: "board.byPerson", label: "Turn Group by person on or off", group: "Boards", keys: [], contexts: ["planning", "sprint"], enabled: () => controls.canByPerson(), run: () => controls.toggleByPerson() },
    { id: "plan.hideIssues", label: "Turn Hide completed issues on or off", group: "Boards", keys: [], contexts: ["planning"], enabled: () => controls.canHide(), run: () => controls.toggleHide("issues") },
    { id: "plan.hideEpics", label: "Turn Hide completed epics on or off", group: "Boards", keys: [], contexts: ["planning"], enabled: () => controls.canHide(), run: () => controls.toggleHide("epics") },
    { id: "sprint.lane.reset", label: "Reset the lane width", group: "Sprint", keys: [], contexts: ["sprint"], enabled: () => controls.hasBoard(), run: () => controls.resetLaneWidth() },
    { id: "sprint.next", label: "Show the next sprint", group: "Sprint", keys: [], contexts: ["sprint"], enabled: () => controls.canStepSprint(1), run: () => controls.stepSprint(1) },
    { id: "sprint.previous", label: "Show the previous sprint", group: "Sprint", keys: [], contexts: ["sprint"], enabled: () => controls.canStepSprint(-1), run: () => controls.stepSprint(-1) },
  ];
}

/** What the Planning move actions do. `issues-app.tsx` makes the real ones from the Planning state. */
export interface MoveControls {
  /** Adds the highlighted row to the move selection, or removes it. */
  toggleSelect(): void;
  /** Whether the highlighted row can be chosen for a move. */
  canToggleSelect(): boolean;
  /** Opens the "Move to…" menu. */
  openMoveTo(): void;
  /** Whether "Move to…" can open: rows are chosen and another group exists. */
  canMoveTo(): boolean;
  /** Moves the rows up, down, to the top or to the bottom of their group. */
  moveUp(): void;
  moveDown(): void;
  moveFirst(): void;
  moveLast(): void;
  /** Whether a rank move can start on the rows. Never while they are grouped by person. */
  canMove(): boolean;
  /** Whether a result's change can be checked (or closed): it is unclear and nothing works on it. */
  canResultCheck(): boolean;
  canResultClose(): boolean;
  /** Whether there is a move result to dismiss. */
  canResultDismiss(): boolean;
  /** Checks the change of the first result that can be, closes it (Rust's warning first), or dismisses the first result. */
  resultCheck(): void;
  resultClose(): void;
  resultDismiss(): void;
}

/** What the Sprint column move needs. `issues-app.tsx` makes it from the Sprint state. */
export interface ColumnControls {
  /** Opens "Move to column…" for the selected card. */
  openColumn(): void;
  /** Whether the selected card can move to another column. */
  canColumn(): boolean;
}

/** The Sprint column move (story 8.4, point 3). `m` is free in the `sprint` context (Planning's
 * `plan.moveTo` is `planning` only). One card only: first the column, then Rust's list, then the
 * person's choice. */
export function columnActions(controls: ColumnControls): Action[] {
  return [
    { id: "sprint.column", label: "Move to column…", group: "Sprint", keys: ["m"], contexts: ["sprint"], enabled: () => controls.canColumn(), run: () => controls.openColumn() },
  ];
}

/** The Planning move actions (story 8.4, points 2 and 5). The keys are free in the `planning`
 * context: `x` and `m` are unused single keys, and no `shift` combination with an arrow,
 * `home` or `end` is taken there. "Move to…" opens a menu of the other groups. No move
 * action repeats: holding the key must never send again (`plan.ts` only repeats an action
 * with `repeat: true`, and a second press while a move runs is blocked by the state).
 * While a move is locked or being sent the state disables every move action (and the same
 * functions disable the banner's buttons), so the keyboard, the mouse and the palette agree. */
export function moveActions(controls: MoveControls): Action[] {
  return [
    { id: "plan.select", label: "Select or unselect the row for a move", group: "Boards", keys: ["x"], contexts: ["planning"], enabled: () => controls.canToggleSelect(), run: () => controls.toggleSelect() },
    { id: "plan.moveTo", label: "Move the rows", group: "Boards", keys: ["m"], contexts: ["planning"], enabled: () => controls.canMoveTo(), run: () => controls.openMoveTo() },
    { id: "plan.moveUp", label: "Move the rows up", group: "Boards", keys: ["shift+up"], contexts: ["planning"], enabled: () => controls.canMove(), run: () => controls.moveUp() },
    { id: "plan.moveDown", label: "Move the rows down", group: "Boards", keys: ["shift+down"], contexts: ["planning"], enabled: () => controls.canMove(), run: () => controls.moveDown() },
    { id: "plan.moveFirst", label: "Move the rows to the top", group: "Boards", keys: ["shift+home"], contexts: ["planning"], enabled: () => controls.canMove(), run: () => controls.moveFirst() },
    { id: "plan.moveLast", label: "Move the rows to the bottom", group: "Boards", keys: ["shift+end"], contexts: ["planning"], enabled: () => controls.canMove(), run: () => controls.moveLast() },
    // The move result's own actions (point 7): the banner's buttons, the keyboard (the palette) and
    // the palette run these. No key is taken: a palette entry without a key is enough. Check and
    // close act on the result's local change ID through the existing change actions, and closing
    // still asks Rust's warning first (never skipped).
    { id: "plan.resultCheck", label: "Check the move's change again", group: "Boards", keys: [], contexts: ["planning"], enabled: () => controls.canResultCheck(), run: () => controls.resultCheck() },
    { id: "plan.resultClose", label: "Close the move's change without checking", group: "Boards", keys: [], contexts: ["planning"], enabled: () => controls.canResultClose(), run: () => controls.resultClose() },
    { id: "plan.resultDismiss", label: "Dismiss the move result", group: "Boards", keys: [], contexts: ["planning"], enabled: () => controls.canResultDismiss(), run: () => controls.resultDismiss() },
  ];
}
