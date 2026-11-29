import { Text, View } from "nsh";

import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import type { Notice, Onboarding, Step } from "./state";

/** The numbered steps that a person counts. `done` has no number. */
const COUNTED: readonly Step[] = ["connect", "confirm", "projects", "review"];

/** "Step 2 of 4". */
export function StepCount(props: { step: Step }) {
  return (
    <Text testID="onboarding-step-count" class="text-[11px] leading-4 text-muted-foreground">
      {`Step ${COUNTED.indexOf(props.step) + 1} of ${COUNTED.length}`}
    </Text>
  );
}

/** The title of a screen, with an optional lead under it. A heading for screen readers. */
export function Heading(props: { title: string; lead?: string | null; testID?: string }) {
  return (
    <View class="gap-1">
      <Text testID={props.testID ?? "onboarding-title"} role="header" class="text-lg font-semibold leading-6 text-foreground">
        {props.title}
      </Text>
      <If when={props.lead}>{(lead) => <Text class="text-[13px] leading-5 text-muted-foreground">{lead()}</Text>}</If>
    </View>
  );
}

/** A problem: an icon, a title and what to do. It is an alert, so a screen reader reads it when it
 * appears. The texts are Rust's. */
export function Callout(props: { notice: Notice | null }) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <View
          testID="onboarding-problem"
          role="alert"
          accessibilityLabel={`${notice().title}. ${notice().fix}`}
          class="flex-row items-start gap-2 rounded-md border border-destructive/40 bg-destructive/10 p-3"
        >
          <View class="pt-0.5">
            <Icon name="circle-x" tone="destructive" />
          </View>
          <View class="flex-1 gap-1">
            <Text testID="onboarding-problem-title" class="text-[13px] font-medium leading-5 text-foreground">{notice().title}</Text>
            <Text testID="onboarding-problem-fix" class="text-[13px] leading-5 text-foreground">{notice().fix}</Text>
          </View>
        </View>
      )}
    </If>
  );
}

/** Short paragraphs of Rust's text. */
export function Notes(props: { items: readonly string[]; testID: string }) {
  return (
    <View testID={props.testID} class="gap-1.5">
      <Each of={props.items.map((text, index) => ({ text, index }))} key={(note) => note.index}>
        {(note) => <Text class="text-xs leading-4 text-muted-foreground">{note().text}</Text>}
      </Each>
    </View>
  );
}

/** The buttons at the foot of a screen: Back, and the main one. The main one says why it cannot be
 * used. Both are disabled while something runs. */
export function Actions(props: {
  onboarding: Onboarding;
  primary: string;
  /** Why the main button is disabled, or `null`. */
  reason: string | null;
  onPrimary: () => void;
  /** The ref of the main button, to put the focus on it. */
  focusPrimary?: boolean;
  backLabel?: string;
}) {
  const state = props.onboarding;
  return (
    <View class="gap-2">
      <View class="flex-row items-center justify-end gap-2">
        <If when={state.canGoBack()}>
          <Button testID="onboarding-back" label={props.backLabel ?? "Back"} variant="ghost" disabled={state.busy() !== null} onPress={() => state.back()} />
        </If>
        <Button
          testID="onboarding-next"
          label={props.primary}
          variant="primary"
          disabled={props.reason !== null || state.busy() !== null}
          onPress={props.onPrimary}
          ref={props.focusPrimary ? (node) => setTimeout(() => node.focus(), 0) : undefined}
        />
      </View>
      <If when={props.reason}>
        {(reason) => (
          <Text testID="onboarding-reason" class="text-right text-xs leading-4 text-muted-foreground">{reason()}</Text>
        )}
      </If>
    </View>
  );
}
