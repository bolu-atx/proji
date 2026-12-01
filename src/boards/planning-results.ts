// The results of Planning's moves (story 8.4): what a move answered when it was not all done, and the message of a thrown error.
// Each belongs to the BOARD it was sent from, shows only there, and stays until the person dismisses it (`move-result.ts` has the
// rules). `planning-state.ts` sends the moves and adds their results here.

import { signal, untracked } from "nsh";
import type { MoveAnswer } from "jira";

import type { Issues } from "../issues/issues-state";
import { canClearMoveResult, isUnclear } from "./move-result";

export function createMoveResults(options: { issues: Issues; board: () => number | null; closed: () => boolean; focusMain: () => void }) {
  const { issues, board } = options;
  const session = () => issues.session();
  /** The thrown error of a move, for the BOARD it was sent from, until the person dismisses it. A
   * move belongs to the board it was built for: its error never shows as another board's. */
  const moveErrors = signal<Record<number, string>>({});
  /** The last move answer that was not all done, for the BOARD it was sent from: Rust's summary and
   * each issue's words, until the person dismisses them. A `done` answer clears that board's entry,
   * unless an older banner is still about an unclear change, and only says its summary. A board
   * switch keeps it (the newest one for each board), and it shows only on its own board. */
  const moveResults = signal<Record<number, readonly MoveAnswer[]>>({});
  /** The move error of the board on screen, or `null`. */
  const moveError = (): string | null => {
    const id = board();
    return id === null ? null : (moveErrors()[id] ?? null);
  };
  /** The move results of the board on screen, the newest first (`addMoveResult` has the rule). */
  const results = (): readonly MoveAnswer[] => {
    const id = board();
    return id === null ? [] : (moveResults()[id] ?? []);
  };
  /** A done move clears the board's results, except the ones that are unclear: each stays until
   * the person dismisses it or its change is no longer unclear. When the open changes are not
   * known, they stay too. */
  async function clearDoneMoveResult(id: number) {
    setMoveResults(id, (kept) => kept.filter(isUnclear));
    const open = untracked(session);
    for (const old of untracked(moveResults)[id] ?? []) {
      if (!old.localId || open === null || !(await canClearMoveResult(old.localId, () => open.readChanges("")))) continue;
      if (options.closed()) return;
      // By the object: a newer result that came while the read ran stays.
      setMoveResults(id, (kept) => kept.filter((one) => one !== old));
    }
  }
  /** Changes the results of one board; other boards keep theirs. */
  function setMoveResults(id: number, change: (kept: readonly MoveAnswer[]) => readonly MoveAnswer[]) {
    moveResults.update((all) => ({ ...all, [id]: change(all[id] ?? []) }));
  }
  /** The same for the thrown-error message. */
  function setMoveError(id: number, text: string | null) {
    moveErrors.update((all) => {
      const next = { ...all };
      if (text === null) delete next[id];
      else next[id] = text;
      return next;
    });
  }
  /** Whether a result's change can be checked or closed now: it is unclear and nothing works on it. */
  const resultReady = (result: MoveAnswer): boolean => {
    const changes = issues.changes();
    return result.localId != null && changes !== null && isUnclear(result) && !changes.busy().includes(result.localId);
  };
  /** The result that the check and close actions act on: the first one on screen that can be. */
  const readyResult = (): MoveAnswer | undefined => results().find(resultReady);
  /** A result to dismiss: the banner shows one for this board (also one with no change). */
  const canResultDismiss = (): boolean => moveError() !== null || results().length > 0;


  const controls = {
    /** Dismisses the thrown-error message of this board. Only this does: no read clears it. */
    dismissMoveError() {
      const id = untracked(board);
      if (id !== null) setMoveError(id, null);
      options.focusMain();
    },
    /** Checks a result's change again, by its local ID. A button gives its own result. For the action:
     * the first result on screen that can be checked. */
    resultCheck(result = untracked(readyResult)) {
      if (result?.localId != null) issues.changes()?.controls.check(result.localId);
    },
    /** The same for closing without checking: Rust's warning and a yes, never skipped. */
    resultClose(result = untracked(readyResult)) {
      if (result?.localId != null) issues.changes()?.controls.askClose(result.localId);
    },
    /** Dismisses a result and the message of its change (for the action: the first on screen). Only this and a
     * settled change remove an unclear result: no read does. */
    resultDismiss(one?: MoveAnswer) {
      if (one === undefined && untracked(moveError) !== null) return controls.dismissMoveError(); // it is above the results
      const result = one ?? untracked(results)[0];
      const id = untracked(board);
      if (id === null || result === undefined) return;
      if (result.localId != null) issues.changes()?.controls.dismiss(result.localId);
      setMoveResults(id, (kept) => kept.filter((one) => one !== result));
      options.focusMain();
    },
  };

  return { controls, moveError, results, clearDoneMoveResult, setMoveResults, setMoveError, resultReady, readyResult, canResultDismiss };
}
