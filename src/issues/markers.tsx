// The blocker markers of a row (story 4.5). Rust decides which markers a row has and writes their
// label and their words: the count of open blockers, the keys, "not known". This file only draws
// them. Each marker has its own icon shape (never color alone), a tooltip and an accessible name
// with Rust's words. They are fixed-size, so they never shrink: the title and the labels give way
// first.

import { Text, View } from "nsh";

import type { Marker } from "jira";

import { Icon, type IconName, type IconTone } from "../ui/icon";
import { TextTooltip } from "../ui/text-tooltip";

type MarkProps = { testID: string; icon: IconName; tone: IconTone; marker: Marker; below?: boolean };

/** One marker: an icon and Rust's short label, with Rust's words as the tooltip and the name. */
function Mark(props: MarkProps) {
  return (
    <View
      testID={props.testID}
      role="group"
      accessibilityLabel={props.marker.tip}
      tooltip={<TextTooltip text={props.marker.tip} testID={`${props.testID}:tip`} />}
      class="h-5 shrink-0 flex-row items-center gap-1"
      classList={{ "rounded-md bg-secondary px-1.5": props.below === true }}
    >
      <Icon name={props.icon} tone={props.tone} small />
      <If when={props.marker.label !== ""}>
        <Text class="text-xs tabular-nums text-muted-foreground">{props.marker.label}</Text>
      </If>
    </View>
  );
}

/** What the markers need from a row: Planning rows and Sprint cards have these fields too. */
export interface MarkerRow {
  id: string;
  blocked?: Marker | null;
  blockedUnknown?: Marker | null;
  blocking?: Marker | null;
  belowBlocked?: Marker | null;
}

/** The markers of a row, right-aligned in a fixed-width slot so that they line up from row to row
 * next to the labels and the date. In a narrow list, and in Planning rows, there is no slot. Nothing shows for a row with no marker. Planning rows have no
 * labels or date after the markers, so they sit directly after the title with no reserved slot.
 * The blocking lane stays reserved in fixed slots, so it cannot move the blocked/unknown marker. */
export function Markers(props: { row: () => MarkerRow; fixedSlot?: boolean }) {
  const any = () => Boolean(props.row().blocked ?? props.row().blockedUnknown ?? props.row().blocking ?? props.row().belowBlocked);
  return (
    <If when={any()}>
      <View class="shrink-0 flex-row items-center justify-end gap-2" classList={{ "min-w-28": props.fixedSlot !== false }}>
        <If when={props.row().belowBlocked}>
          {(marker) => <Mark testID={`below:${props.row().id}`} icon="corner-down-right" tone="muted" marker={marker()} below />}
        </If>
        <If when={props.row().blocked}>{(marker) => <Mark testID={`blocked:${props.row().id}`} icon="octagon-x" tone="destructive" marker={marker()} />}</If>
        <If when={props.row().blockedUnknown}>
          {(marker) => <Mark testID={`unknown:${props.row().id}`} icon="circle-question-mark" tone="warning" marker={marker()} />}
        </If>
        <If when={props.fixedSlot !== false || props.row().blocking}>
          <View class="shrink-0 flex-row justify-end" classList={{ "w-8": props.fixedSlot !== false }}>
            <If when={props.row().blocking}>{(marker) => <Mark testID={`blocking:${props.row().id}`} icon="arrow-right-to-line" tone="warning" marker={marker()} />}</If>
          </View>
        </If>
      </View>
    </If>
  );
}
