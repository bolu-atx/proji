import { Text, View } from "nsh";

import { CheckboxRow } from "../ui/checkbox-row";
import { ProgressText } from "../ui/progress-text";
import { Actions, Callout, Heading, Notes, StepCount } from "./parts";
import type { Onboarding } from "./state";

/** The fourth screen: which files will be written, and a yes if a real file would be replaced.
 * It shows the file names and paths, never what is in them. Rust wrote every line. */
export function ReviewStep(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  return (
    <View class="gap-5">
      <View class="gap-3">
        <StepCount step="review" />
        <Heading title={state.copy.reviewTitle} />
      </View>
      <Callout notice={state.problem()} />
      <View testID="onboarding-files" class="gap-3">
        <Each of={state.review()?.files ?? []} key={(file) => file.name}>
          {(file) => (
            <View testID={`onboarding-file-${file().name}`} class="gap-0.5 rounded-md border border-border p-3">
              <View class="flex-row items-center justify-between gap-2">
                <Text class="text-[13px] font-medium leading-5 text-foreground">{file().name}</Text>
                <Text class="text-xs leading-4 text-muted-foreground">{file().action}</Text>
              </View>
              <Text class="text-xs leading-4 text-muted-foreground">{file().path}</Text>
              <Text class="text-xs leading-4 text-foreground">{file().note}</Text>
            </View>
          )}
        </Each>
      </View>
      <Notes testID="onboarding-review-notes" items={state.review()?.notes ?? []} />
      <If when={state.review()?.confirmText}>
        {(question) => (
          <View class="border-t border-border pt-3">
            <CheckboxRow testID="onboarding-confirm-replace" label={question()} checked={state.confirmed()} onChange={state.setConfirmed} />
          </View>
        )}
      </If>
      <If when={state.busy() === "saving"}>
        <ProgressText testID="onboarding-progress" text="Saving…" />
      </If>
      <Actions
        onboarding={state}
        primary={state.review()?.localTest ? "Finish the test" : "Save"}
        reason={state.review()?.needsConfirmation && !state.confirmed() ? (state.review()?.yesNeeded ?? null) : null}
        onPrimary={state.next}
      />
    </View>
  );
}
