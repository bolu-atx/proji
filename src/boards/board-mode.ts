// What the main area of Planning and Sprint shows, from the board choice and the answer of Rust. One rule for both views, so
// they never disagree. Every sentence is Rust's (`screen.text`, `noProjectText`, `noBoardsText`) or a message of a failed call.

import type { BoardScreen, SyncStatus } from "jira";

import type { BoardChoice } from "./board-state";

/** What shows: a state with one sentence, a choice, or the board itself. */
export type BoardMode =
  | "loading"
  | "failed"
  | "noProject"
  | "chooseProject"
  | "noBoards"
  | "chooseBoard"
  | "syncing"
  | "state"
  | "ready";

export function boardMode(input: {
  choice: BoardChoice;
  screen: BoardScreen | null;
  readError: string | null;
  loading: boolean;
  status: SyncStatus | null;
}): BoardMode {
  const { choice, screen } = input;
  const picker = choice.picker();
  if (picker === null) return choice.pickerError() !== null ? "failed" : "loading";
  if (picker.projects.length === 0) return "noProject";
  if (choice.project() === null) return "chooseProject";
  if (choice.board() === null) return picker.boards.length === 0 ? "noBoards" : "chooseBoard";
  if (screen === null) return input.readError !== null ? "failed" : "loading";
  if (screen.kind === "ready") return "ready";
  // Nothing is saved for the board yet: while a sync runs, it may be reading this board now.
  if (screen.kind === "neverSynced" && input.status?.busy === true) return "syncing";
  return "state";
}
