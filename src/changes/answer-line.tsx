// An answer of Rust to a request, as words with an icon (never only a color): the title and what to do. A live region says it to screen readers.

import { Text, View } from "nsh";
import type { WriteAnswer } from "jira";

import { Icon, type IconName } from "../ui/icon";

const ICON: Record<WriteAnswer["kind"], { name: IconName; tone: "success" | "warning" | "destructive" | "muted" }> = {
  queued: { name: "clock", tone: "muted" },
  done: { name: "circle-check", tone: "success" },
  rejected: { name: "circle-x", tone: "destructive" },
  notSent: { name: "circle-minus", tone: "muted" },
  unclear: { name: "circle-question-mark", tone: "warning" },
  needsConfirmation: { name: "triangle-alert", tone: "warning" },
  notMade: { name: "circle-x", tone: "destructive" },
  closed: { name: "circle-minus", tone: "muted" },
};

/** The answer of a change, in Rust's words. */
export function AnswerLine(props: { testID: string; answer: WriteAnswer }) {
  const look = () => ICON[props.answer.kind];
  return (
    <View testID={props.testID} role="group" accessibilityLabel={props.answer.screenName} accessibilityLiveRegion="polite" class="flex-row items-start gap-2 px-3 py-2">
      <View class="pt-0.5">
        <Icon name={look().name} tone={look().tone} small />
      </View>
      <View class="flex-1 gap-0.5">
        <Text class="text-[13px] font-medium leading-5 text-popover-foreground">{props.answer.title}</Text>
        <Text class="text-xs leading-4 text-muted-foreground">{props.answer.whatToDo}</Text>
      </View>
    </View>
  );
}

/** A plain sentence of Rust's (a problem, "not available"), with an icon. */
export function NoteLine(props: { testID: string; text: string; icon?: IconName }) {
  return (
    <View testID={props.testID} role="group" accessibilityLabel={props.text} accessibilityLiveRegion="polite" class="flex-row items-start gap-2 px-3 py-2">
      <View class="pt-0.5">
        <Icon name={props.icon ?? "triangle-alert"} tone="warning" small />
      </View>
      <Text class="flex-1 text-xs leading-4 text-muted-foreground">{props.text}</Text>
    </View>
  );
}
