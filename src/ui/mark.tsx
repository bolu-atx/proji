// The small marks beside words: a status icon, a priority dot, or a circle with a person's initials. Rust chooses what each one shows
// (`ext/jira/src/detail_view/marks.rs`). A mark is hidden from screen readers: the words beside it say the same.

import { Image, Text, View } from "nsh";
import type { Mark as MarkData, PriorityLevel } from "jira";

import circleDashed from "../../assets/icons/circle-dashed.svg";
import circleDot from "../../assets/icons/circle-dot.svg";
import { Icon } from "./icon";
import { StatusIcon } from "./status-icon";

// Class names are written out so that `nsh build` can check them.
const LEVELS: Record<PriorityLevel, { src: typeof circleDot; tint: string }> = {
  top: { src: circleDot, tint: "tint-destructive" },
  high: { src: circleDot, tint: "tint-warning" },
  middle: { src: circleDot, tint: "tint-status-done" },
  low: { src: circleDot, tint: "tint-status-todo" },
  unknown: { src: circleDashed, tint: "tint-muted-foreground" },
};

// The same six colors in light and dark: the initials are white on each of them.
const TONES = ["bg-avatar-1", "bg-avatar-2", "bg-avatar-3", "bg-avatar-4", "bg-avatar-5", "bg-avatar-6"] as const;

/** A person's circle, 20 points. Nobody has a person icon in a dashed circle, and an unknown person a question mark. */
function Avatar(props: { mark: MarkData }) {
  return (
    <View accessibilityElementsHidden class="size-5 shrink-0">
      <If when={props.mark.kind === "person"}>
        <View class={`size-5 items-center justify-center rounded-full ${TONES[props.mark.tone - 1] ?? TONES[0]}`}>
          <If when={props.mark.initials !== ""}>
            <Text class="text-[9px] font-semibold leading-3 text-primary-foreground">{props.mark.initials}</Text>
          </If>
          <If when={props.mark.initials === ""}>
            <Icon name="user" tone="primary" small />
          </If>
        </View>
      </If>
      <If when={props.mark.kind === "nobody"}>
        <View class="size-5 items-center justify-center rounded-full border border-dashed border-input">
          <Icon name="user" tone="muted" small />
        </View>
      </If>
      <If when={props.mark.kind === "unknownPerson"}>
        <View class="size-5 items-center justify-center">
          <Icon name="circle-question-mark" tone="muted" />
        </View>
      </If>
    </View>
  );
}

/** One mark. Put the words beside it. */
export function Mark(props: { mark: MarkData; testID?: string }) {
  return (
    <View testID={props.testID} accessibilityElementsHidden class="h-5 min-w-5 shrink-0 items-center justify-center">
      <If when={props.mark.kind === "status"}>
        <StatusIcon kind={props.mark.status} />
      </If>
      <If when={props.mark.kind === "priority"}>
        <Image src={LEVELS[props.mark.level].src} class={`size-3.5 ${LEVELS[props.mark.level].tint}`} />
      </If>
      <If when={props.mark.kind !== "status" && props.mark.kind !== "priority"}>
        <Avatar mark={props.mark} />
      </If>
    </View>
  );
}
