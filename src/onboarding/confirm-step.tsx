import { Text, View } from "nsh";

import { ProgressText } from "../ui/progress-text";
import { Actions, Heading, StepCount } from "./parts";
import type { Onboarding } from "./state";

/** The second screen: the address that the token will go to. Nothing is sent before the person
 * presses Connect here. Rust wrote the sentence and the address. */
export function ConfirmStep(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  return (
    <View class="gap-5">
      <View class="gap-3">
        <StepCount step="confirm" />
        <Heading title={state.copy.confirmTitle} lead={state.form().confirm ?? null} />
      </View>
      <View testID="onboarding-confirm" class="gap-3 rounded-md border border-border p-4">
        <View class="gap-0.5">
          <Text class="text-[11px] leading-4 text-muted-foreground">Jira address</Text>
          <Text testID="onboarding-address" class="text-lg font-semibold leading-6 text-foreground">{state.form().site.address ?? ""}</Text>
        </View>
        <View class="gap-0.5">
          <Text class="text-[11px] leading-4 text-muted-foreground">Email</Text>
          <Text testID="onboarding-confirm-email" class="text-[13px] leading-5 text-foreground">{state.email().trim()}</Text>
        </View>
        <If when={state.form().site.notice}>
          {(notice) => <Text testID="onboarding-notice" class="text-xs leading-4 text-foreground">{notice()}</Text>}
        </If>
      </View>
      <If when={state.busy() === "signin"}>
        <ProgressText testID="onboarding-progress" text="Signing in…" />
      </If>
      <If when={state.busy() === "projects"}>
        <ProgressText testID="onboarding-progress" text="Reading your projects…" />
      </If>
      <Actions onboarding={state} primary="Connect" reason={null} onPrimary={state.next} focusPrimary />
    </View>
  );
}
