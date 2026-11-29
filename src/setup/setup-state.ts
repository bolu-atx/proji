// The state of the setup check: the last result, whether a check runs, and why a check could not
// finish. It runs `Setup.check()` (passed in as `run`), which does all the work and writes all the
// texts in Rust. This file only keeps the result and orders the calls.

import { cleanup, signal } from "nsh";
import type { Report } from "jira";

import type { SetupControls } from "./setup-actions";

/** Makes the check state. `run` is `() => Setup.check()` in the app. It starts the first check now,
 * unless `auto` is false: the issue list starts it only when a setup problem shows. Call it in a
 * component: the result of a check that ends after the component is gone is dropped. */
export function createSetupCheck(run: () => Promise<Report>, options: { auto?: boolean } = {}) {
  /** The last result. It stays on screen while the next check runs. */
  const report = signal<Report | null>(null);
  /** Why the last check could not finish, from Rust's rejection, or `null`. An object, so that an
   * empty message still counts as a failure. */
  const failure = signal<{ message: string } | null>(null);
  const checking = signal(false);

  let latest = 0; // the number of the newest check
  let closed = false;
  cleanup(() => {
    closed = true;
  });

  function start() {
    if (closed || checking()) return; // one check at a time
    const mine = ++latest;
    checking.set(true);
    let pending: Promise<Report>;
    try {
      pending = run();
    } catch (error) {
      pending = Promise.reject(error);
    }
    pending.then(
      (result) => {
        if (closed || mine !== latest) return; // a window that is gone, or an older check
        report.set(result);
        failure.set(null);
        checking.set(false);
      },
      (error: unknown) => {
        if (closed || mine !== latest) return;
        // The text is Rust's. A rejection is the only case where the check did not finish.
        report.set(null);
        failure.set({ message: error instanceof Error ? error.message : String(error) });
        checking.set(false);
      },
    );
  }

  const controls: SetupControls = { isChecking: () => checking(), start };
  if (options.auto !== false) start(); // the first check, without waiting for the first frame
  return {
    report: report as () => Report | null,
    failure: failure as () => { message: string } | null,
    checking: checking as () => boolean,
    controls,
  };
}

/** What the screen needs. */
export type SetupCheck = ReturnType<typeof createSetupCheck>;
