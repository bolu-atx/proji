// "Changes on this Jira site" (story 8.6): what is allowed, a choice of one project and some changes, the review of that choice, and
// "Turn off". Every sentence about what is allowed is Rust's. While something is allowed, the form is behind "Change what's allowed".

import { Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { CheckboxRow } from "../ui/checkbox-row";
import type { RealChanges } from "./real-state";
import { Lines, Live, Section } from "./settings-parts";

export function RealSection(props: { real: RealChanges; shortcuts: Shortcuts }) {
  const real = props.real;
  const run = (id: string) => () => props.shortcuts.run(id);
  return (
    <Section title="Changes on this Jira site" testID="settings-real" first>
      <Text testID="settings-real-state" class="text-[13px] leading-5 text-foreground">{real.view()?.text ?? ""}</Text>
      <Live testID="settings-real-problem" text={real.failure() ?? real.view()?.problem ?? null} />
      <If when={real.view()?.on}>
        <View class="gap-2">
          <Lines testID="settings-real-lines" items={real.view()?.lines ?? []} />
        </View>
      </If>
      <View class="flex-row items-center gap-2">
        <If when={real.view()?.on && !real.editing()}>
          <Button testID="settings-real-edit" label="Change what's allowed" disabled={!real.canEdit()} onPress={run("settings.realEdit")} />
        </If>
        <Button testID="settings-real-off" label="Turn off changes" disabled={!real.canOff()} onPress={run("settings.realOff")} />
      </View>
      <If when={real.formShows()}>
        <View testID="settings-real-form" class="gap-3">
          <View testID="settings-real-projects" role="group" accessibilityLabel="The one project that can change" class="gap-1.5">
            <Text class="text-xs font-medium text-foreground">The one project that can change</Text>
            <Each of={real.view()?.projects ?? []} key={(project) => project.id}>
              {(project) => <CheckboxRow testID={`settings-real-project-${project().id}`} label={project().text} checked={real.project() === project().id} onChange={() => real.choose(project().id)} />}
            </Each>
          </View>
          <View testID="settings-real-actions" role="group" accessibilityLabel="The changes to allow" class="gap-1.5">
            <Text class="text-xs font-medium text-foreground">The changes to allow</Text>
            <Each of={real.view()?.actions ?? []} key={(action) => action.word}>
              {(action) => <CheckboxRow testID={`settings-real-action-${action().word}`} label={action().text} checked={real.actions().includes(action().word)} onChange={() => real.toggle(action().word)} />}
            </Each>
          </View>
          <View class="flex-row items-center gap-2">
            <Button testID="settings-real-review" label="Review" disabled={!real.canReview()} onPress={run("settings.realReview")} />
            <Button testID="settings-real-allow" label="Allow changes" variant="primary" disabled={!real.canAllow()} onPress={run("settings.realAllow")} />
            <If when={real.editing()}>
              <Button testID="settings-real-cancel" label="Cancel" disabled={real.busy()} onPress={run("settings.realCancel")} />
            </If>
          </View>
          <If when={real.view()?.review}>
            {(review) => (
              <View testID="settings-real-reviewed" role="group" accessibilityLabel="What will be allowed" accessibilityLiveRegion="polite" class="gap-2 rounded-md border border-border p-3">
                <Lines testID="settings-real-review-lines" items={review().lines} />
              </View>
            )}
          </If>
        </View>
      </If>
    </Section>
  );
}
