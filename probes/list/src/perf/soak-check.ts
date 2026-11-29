// The final check of a soak run. It lives here, apart from the run, so a headless test can call it.
// It never asks for a read itself: a missed update must stay missed, so the check can fail on it.
import { issues } from "../state";
import { shownRevision, type Session } from "../background";

/** What the check found. Errors are counted, not hidden by a later success. */
export interface FinalResult {
  databaseRevision: number;
  shownRevision: number;
  events: number;
  lastEventRevision: number | null;
  readErrors: number;
  failedSaves: number;
  exactIssues: boolean;
}

/** Waits until `done()` is true, up to `ms`, polling between frames. No fixed wait: it returns at once
 * when `done()` is true. */
async function until(done: () => boolean, ms: number) {
  const end = performance.now() + ms;
  while (!done() && performance.now() < end) await new Promise<void>((resolve) => setTimeout(resolve, 20));
}

/** Pauses the writer, reads the final database revision on its own, waits up to `wait` ms for TSX to
 * reach it through the normal change events, then for the reader to settle, and checks. Throws one
 * error that lists every problem, with both revisions. */
export async function finalCheck(session: Session, wait = 10000): Promise<FinalResult> {
  const feed = session.feed!;
  await feed.pause();
  const final = await feed.list();
  await until(() => shownRevision() >= final.revision, wait);
  await session.settled();
  const last = session.events[session.events.length - 1];
  const result: FinalResult = {
    databaseRevision: final.revision,
    shownRevision: shownRevision(),
    events: session.events.length,
    lastEventRevision: last ? last.revision : null,
    readErrors: session.readFailures,
    failedSaves: session.failedSaves,
    exactIssues: JSON.stringify(issues()) === JSON.stringify(final.issues.map((r) => r.issue)),
  };
  const problems: string[] = [];
  if (result.shownRevision !== result.databaseRevision) problems.push(`TSX shows revision ${result.shownRevision}, the database is at ${result.databaseRevision}`);
  if (result.events === 0) problems.push("no change event arrived");
  else if (result.lastEventRevision !== result.databaseRevision) problems.push(`the last event was for revision ${result.lastEventRevision}, the database is at ${result.databaseRevision}`);
  if (result.readErrors > 0) problems.push(`${result.readErrors} read error(s) happened`);
  if (result.failedSaves > 0) problems.push(`${result.failedSaves} failed save(s) happened`);
  if (!result.exactIssues) problems.push("TSX issues differ from the database");
  if (problems.length > 0) throw new Error(`soak check failed: ${problems.join("; ")} ${JSON.stringify(result)}`);
  return result;
}
