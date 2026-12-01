import { Text, View } from "nsh";
import type { JSX } from "nsh/types";

import { Icon } from "../ui/icon";
import type { Notice } from "./settings-state";

/** A heading for one part of a tab. A heading for screen readers. The `first` part of a tab has no line above it: the tabs have one. */
export function Section(props: { title: string; testID: string; first?: boolean; children?: JSX.Element }) {
  return (
    <View testID={props.testID} role="group" accessibilityLabel={props.title} class={props.first ? "gap-3" : "gap-3 border-t border-border pt-4"}>
      <Text role="header" class="text-[13px] font-medium leading-5 text-foreground">{props.title}</Text>
      {props.children}
    </View>
  );
}

/** A problem: an icon, a title and what to do. An alert, so a screen reader reads it when it appears. */
export function ProblemBox(props: { notice: Notice | null }) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <View
          testID="settings-problem"
          role="alert"
          accessibilityLabel={`${notice().title}. ${notice().fix}`}
          class="flex-row items-start gap-2 rounded-md border border-destructive/40 bg-destructive/10 p-3"
        >
          <View class="pt-0.5">
            <Icon name="circle-x" tone="destructive" />
          </View>
          <View class="flex-1 gap-1">
            <Text testID="settings-problem-title" class="text-[13px] font-medium leading-5 text-foreground">{notice().title}</Text>
            <Text testID="settings-problem-fix" class="text-[13px] leading-5 text-foreground">{notice().fix}</Text>
          </View>
        </View>
      )}
    </If>
  );
}

/** A line of Rust's text that a screen reader reads when it appears (a result, a progress word). */
export function Live(props: { testID: string; text: string | null; muted?: boolean }) {
  return (
    <View testID={props.testID} role="group" accessibilityLabel={props.text ?? ""} accessibilityLiveRegion="polite">
      <If when={props.text}>
        {(text) => <Text class={`text-[13px] leading-5 ${props.muted ? "text-muted-foreground" : "text-foreground"}`}>{text()}</Text>}
      </If>
    </View>
  );
}

/** A label and a value, read-only. */
export function Fact(props: { testID: string; label: string; value: string }) {
  return (
    <View class="gap-0.5">
      <Text class="text-xs font-medium text-muted-foreground">{props.label}</Text>
      <Text testID={props.testID} class="text-[13px] leading-5 text-foreground">{props.value}</Text>
    </View>
  );
}

/** Short lines of Rust's text. */
export function Lines(props: { testID: string; items: readonly string[] }) {
  return (
    <View testID={props.testID} class="gap-1">
      <Each of={props.items.map((text, index) => ({ text, index }))} key={(line) => line.index}>
        {(line) => <Text class="text-[13px] leading-5 text-foreground">{line().text}</Text>}
      </Each>
    </View>
  );
}
