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
}

export function boardActions(controls: BoardControls): Action[] {
  return [
    { id: "view.planning", label: "Go to Planning", group: "View", keys: ["mod+2", "g p"], contexts: ["global"], run: () => controls.showPlanning() },
    { id: "view.sprint", label: "Go to Sprint", group: "View", keys: ["mod+3", "g s"], contexts: ["global"], run: () => controls.showSprint() },
    { id: "board.choose", label: "Choose a board", group: "Boards", keys: ["b"], contexts: ["planning", "sprint"], enabled: () => controls.hasProjects(), run: () => controls.chooseBoard() },
    { id: "board.project", label: "Choose a project for the boards", group: "Boards", keys: [], contexts: ["planning", "sprint"], enabled: () => controls.hasProjects(), run: () => controls.chooseProject() },
    { id: "board.refresh", label: "Refresh this board", group: "Boards", keys: [], contexts: ["planning", "sprint"], enabled: () => controls.hasBoard(), run: () => controls.refreshBoard() },
    { id: "sprint.next", label: "Show the next sprint", group: "Sprint", keys: [], contexts: ["sprint"], enabled: () => controls.canStepSprint(1), run: () => controls.stepSprint(1) },
    { id: "sprint.previous", label: "Show the previous sprint", group: "Sprint", keys: [], contexts: ["sprint"], enabled: () => controls.canStepSprint(-1), run: () => controls.stepSprint(-1) },
  ];
}
