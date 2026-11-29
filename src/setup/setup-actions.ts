// The setup action for the one action list. No NSH calls.

import type { Action } from "../shortcuts/action";

/** What the setup action does. `setup-state.ts` makes the real ones. */
export interface SetupControls {
  /** Whether a check runs now. */
  isChecking(): boolean;
  /** Starts a check. Does nothing while one runs. */
  start(): void;
}

/** "Check setup again". It has no shortcut: Cmd+R is for sync. It is disabled while a check runs. */
export function setupActions(setup: SetupControls): Action[] {
  return [
    {
      id: "setup.check",
      label: "Check setup again",
      group: "Setup",
      keys: [],
      contexts: ["global"],
      enabled: () => !setup.isChecking(),
      run: () => setup.start(),
    },
  ];
}
