// The onboarding actions for the one action list. No NSH calls. Return runs the main button
// (`Input` reports it as `onSubmit`, and a focused button keeps Return itself), so there is no key
// for "next": the action has none.

import type { Action } from "../shortcuts/action";
import type { Onboarding } from "./state";

/** The layer that is open while onboarding shows. `dialog` actions run only while a layer is open. */
export const ONBOARDING_LAYER = { id: "onboarding" } as const;

/** "Go back" (Esc), and "Continue" (no key). Esc goes back, and ends an open sequence first: the
 * shortcut code's own Esc binding is newer than this one, so it wins while a sequence is open. */
export function onboardingActions(onboarding: Onboarding): Action[] {
  return [
    {
      id: "onboarding.back",
      label: "Go back",
      group: "Setup",
      keys: ["escape"],
      contexts: ["dialog"],
      when: "always",
      enabled: () => onboarding.canGoBack(),
      run: () => onboarding.back(),
    },
    {
      id: "onboarding.next",
      label: "Continue",
      group: "Setup",
      keys: [],
      contexts: ["dialog"],
      run: () => onboarding.next(),
    },
  ];
}
