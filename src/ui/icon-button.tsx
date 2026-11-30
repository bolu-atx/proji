import { Button as BaseButton } from "nsh/base";
import type { ViewRef } from "nsh/types";

import { keyDescription } from "../shortcuts/labels";
import { ActionTooltip, type TooltipSide } from "./action-tooltip";
import { FocusEnd } from "./focus-end";
import { Icon, type IconName } from "./icon";
import { forwardRef } from "./forward-ref";

/** A button with only an icon, 28 points square. It has an accessible name and a tooltip with the
 * name and the shortcut (`keys` is the action's key, from `Shortcuts.keyOf`). `selected` is a toggle
 * that is on: screen readers say so, and the button gets a fill and a 1 point border, so color is
 * not the only sign. */
export function IconButton(props: {
  icon: IconName;
  label: string;
  onPress: () => void;
  keys?: string;
  selected?: boolean;
  disabled?: boolean;
  side?: TooltipSide;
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
        disabled={props.disabled}
        onPress={props.onPress}
        tooltip={<ActionTooltip label={props.label} keys={props.keys} side={props.side} testID={props.testID === undefined ? undefined : `${props.testID}:tooltip`} />}
        class="size-7 items-center justify-center rounded-md border border-transparent hover:bg-accent selected:border-input selected:bg-accent focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
      >
        <Icon name={props.icon} tone="muted" />
      </BaseButton>
    </FocusEnd>
  );
}
