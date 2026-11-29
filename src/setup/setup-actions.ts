// The setup action for the one action list. No NSH calls.

import type { Action } from "../shortcuts/action";

/** What the setup action does. `setup-state.ts` makes the real ones. */
export interface SetupControls {
  /** Whether a check runs now. */
  isChecking(): boolean;
  /** Starts a check. Does nothing while one runs. */
  start(): void;
  /** Opens first-run onboarding again. Only the real window has it: with none, there is no "Set up again" action. */
  again?(): void;
}

/** "Check setup again", and "Set up again" if the window can open onboarding. They have no shortcut:
 * Cmd+R is for sync. The check is disabled while it runs. */
export function setupActions(setup: SetupControls): Action[] {
  const again = setup.again;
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
    ...(again === undefined
      ? []
      : [
          {
            id: "setup.again",
            label: "Set up again",
            group: "Setup",
            keys: [],
            contexts: ["global"],
            run: () => again(),
          } satisfies Action,
        ]),
  ];
}
