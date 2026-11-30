import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { ViewRef } from "nsh/types";

import { keyDescription } from "../shortcuts/labels";
import { ActionTooltip } from "./action-tooltip";
import { FocusEnd } from "./focus-end";
import { Icon, type IconName } from "./icon";
import { forwardRef } from "./forward-ref";

/** One view of the app rail: an icon with its name under it. The current view has a filled
 * background, a bar at its left edge and a medium label, so color is not the only sign. Screen
 * readers hear it as selected. `keys` is the action's key, for the tooltip and the hint. */
export function RailItem(props: {
  icon: IconName;
  label: string;
  selected: boolean;
  onPress: () => void;
  keys?: string;
  testID?: string;
  ref?: ViewRef | ((node: ViewRef) => void);
}) {
  return (
    <FocusEnd>
      <BaseButton
        testID={props.testID}
        ref={forwardRef(props)}
        accessibilityLabel={props.label}
        accessibilityHint={props.keys === undefined ? undefined : `Shortcut ${keyDescription(props.keys)}`}
        selected={props.selected}
        onPress={props.onPress}
        tooltip={<ActionTooltip label={props.label} keys={props.keys} side="right" testID={props.testID === undefined ? undefined : `${props.testID}:tooltip`} />}
        class="h-12 w-14 items-center justify-center gap-1 rounded-md hover:bg-sidebar-accent/50 selected:bg-sidebar-accent focus-visible:outline-2 focus-visible:outline-sidebar-ring"
      >
        <If when={props.selected}>
          <View testID={props.testID === undefined ? undefined : `${props.testID}:current`} class="absolute inset-y-2 left-0 w-0.5 rounded-full bg-foreground" />
        </If>
        <Icon name={props.icon} tone={props.selected ? "foreground" : "muted"} large />
        <Text class={`text-[11px] ${props.selected ? "font-medium text-sidebar-accent-foreground" : "text-sidebar-foreground"}`}>{props.label}</Text>
      </BaseButton>
    </FocusEnd>
  );
}
