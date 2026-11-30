import { effect, Scroll, untracked, View } from "nsh";
import type { ScrollRef } from "nsh/types";

import { ConfirmStep } from "./confirm-step";
import { ConnectStep } from "./connect-step";
import { DoneStep } from "./done-step";
import { ProjectsStep } from "./projects-step";
import { ReviewStep } from "./review-step";
import type { Onboarding } from "./state";

/** Past the end of the first screen: the scroll stops at its end. */
const FORM_END = 10_000;

/** The first-run screen: one step at a time, in a column that scrolls. Make the state with
 * `createOnboarding` (in a component), give it to `onboardingActions` for Esc, and show this in
 * a layer (`ONBOARDING_LAYER`). Tab moves through the fields and buttons, Return goes on and Esc
 * goes back. */
export function OnboardingScreen(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  // The form is at the end of a long first screen. When it shows an error, the fields with their errors and the main
  // button come into view: the focus alone shows only the edge of the field.
  let scroll: ScrollRef | undefined;
  effect(() => {
    if (state.step() !== "connect" || (state.problem() === null && !state.submitted())) return;
    requestAnimationFrame(() => untracked(() => scroll?.scrollTo({ y: FORM_END, animated: false })));
  });
  return (
    <Scroll
      ref={(node) => {
        scroll = node;
      }}
      testID="onboarding-screen"
      role="region"
      accessibilityLabel="Set up proji"
      class="flex-1 bg-background"
      contentClass="items-center px-4 py-8"
    >
      <View class="w-full max-w-xl">
        <If when={state.step() === "connect"}>
          <ConnectStep onboarding={state} />
        </If>
        <If when={state.step() === "confirm"}>
          <ConfirmStep onboarding={state} />
        </If>
        <If when={state.step() === "projects"}>
          <ProjectsStep onboarding={state} />
        </If>
        <If when={state.step() === "review"}>
          <ReviewStep onboarding={state} />
        </If>
        <If when={state.step() === "done"}>
          <DoneStep onboarding={state} />
        </If>
      </View>
    </Scroll>
  );
}
