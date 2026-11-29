import { Text, View } from "nsh";

import { CheckboxRow } from "../ui/checkbox-row";
import { ProgressText } from "../ui/progress-text";
import { TextField } from "../ui/text-field";
import { Actions, Callout, Heading, StepCount } from "./parts";
import type { Onboarding } from "./state";

/** The third screen: the projects that the account can see, with a filter (Rust filters) and
 * checkboxes. Rows are keyed by project key. */
export function ProjectsStep(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  return (
    <View class="gap-5">
      <View class="gap-3">
        <StepCount step="projects" />
        <Heading title={state.copy.projectsTitle} lead={state.welcome() ? `${state.welcome()} ${state.copy.projectsLead}` : state.copy.projectsLead} />
      </View>
      <Callout notice={state.problem()} />
      <TextField
        testID="onboarding-filter"
        label={state.copy.filterLabel}
        value={state.filter()}
        placeholder={state.copy.filterPlaceholder}
        onChange={state.setFilter}
        autoFocus
        help={state.view()?.summary ?? null}
      />
      <View testID="onboarding-projects" role="list" accessibilityLabel="Projects" class="gap-1">
        <Each of={state.view()?.rows ?? []} key={(row) => row.key}>
          {(row) => (
            <CheckboxRow
              testID={`onboarding-project-${row().key}`}
              label={row().title}
              checked={row().selected}
              onChange={() => state.toggleProject(row().key)}
            />
          )}
        </Each>
      </View>
      <If when={state.view()?.empty}>
        {(message) => <Text testID="onboarding-empty" class="text-[13px] leading-5 text-muted-foreground">{message()}</Text>}
      </If>
      <If when={state.busy() === "review"}>
        <ProgressText testID="onboarding-progress" text="Checking the files…" />
      </If>
      <View class="gap-1 border-t border-border pt-3">
        <Text testID="onboarding-selected" accessibilityLiveRegion="polite" class="text-xs leading-4 text-muted-foreground">
          {state.view()?.selectedText ?? ""}
        </Text>
      </View>
      <Actions onboarding={state} primary="Continue" reason={state.view()?.canContinue ? null : (state.view()?.blocked ?? "Select at least one project.")} onPrimary={state.next} />
    </View>
  );
}
