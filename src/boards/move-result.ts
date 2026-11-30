import type { ChangesRead, MoveAnswer } from "jira";

/** Whether an issue of the result is not known: its change can be checked or closed. */
export const isUnclear = (result: MoveAnswer): boolean => result.issues.some((issue) => issue.kind === "unclear");

/** The results of one board after a new answer, the newest first. The answer replaces the result of the
 * same change and every result that is not unclear. Only the person, or a check that settled the
 * change, removes an unclear one. */
export function addMoveResult(kept: readonly MoveAnswer[], answer: MoveAnswer): MoveAnswer[] {
  return [answer, ...kept.filter((one) => isUnclear(one) && (one.localId == null || one.localId !== answer.localId))];
}

/** A later successful move may clear an older unclear result only after a fresh saved read
 * proves that change is no longer unclear. A missing or failed read proves nothing. */
export async function canClearMoveResult(localId: string, read: () => Promise<ChangesRead>): Promise<boolean> {
  try {
    const now = await read();
    return now.problem === null && !now.changes.some((one) => one.localId === localId && (one.canCheck || one.canClose));
  } catch {
    return false;
  }
}
