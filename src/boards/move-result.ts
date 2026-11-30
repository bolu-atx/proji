import type { ChangesRead } from "jira";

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
