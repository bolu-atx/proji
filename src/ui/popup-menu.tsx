import { cleanup } from "nsh";
import { Button as BaseButton, Popover } from "nsh/base";
import type { JSX } from "nsh/types";

import { keyDescription } from "../shortcuts/labels";
import { ActionTooltip } from "./action-tooltip";
import { FocusEnd } from "./focus-end";
import { Icon, type IconName } from "./icon";

/** A header button that opens a popup under it (a `Popover` on `nsh/base`): an icon button 28
 * points square with an accessible name and a tooltip, like `IconButton`. The caller owns `open`
 * (it is a signal that the shortcut layer reads) and hears every change in `onOpenChange`.
 *
 * Escape does not close the popup by itself (`closeOnEscape` is off). `onCancel` hears the
 * attempt, and the caller closes one thing at a time: a search text, a step back, the popup. NSH
 * puts the keyboard focus back on the button when the popup closes (as it does for a select).
 *
 * `selected` is a toggle that is on: the button has a fill and a border, so color is not the only
 * sign, and screen readers say it is selected. The popup is as wide as `width` points. */
export function PopupMenu(props: {
  testID: string;
  label: string;
  icon: IconName;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCancel: () => void;
  width: number;
  children: JSX.Element;
  keys?: string;
  selected?: boolean;
  disabled?: boolean;
  /** Called when the popup is shown: move the keyboard focus into it. */
  onOpen?: () => void;
}) {
  cleanup(() => props.onOpenChange(false));
  return (
    <FocusEnd>
      <Popover
        testID={`${props.testID}:popover`}
        open={props.open}
        placement="bottom"
        align="end"
        offset={4}
        closeOnEscape={false}
        onOpenChange={(event) => props.onOpenChange(event.open)}
        onCancel={props.onCancel}
        onOpen={props.onOpen}
        popupClass="rounded-md border border-border bg-popover shadow-lg"
        popupStyle={{ width: props.width }}
        trigger={
          <BaseButton
            testID={props.testID}
            accessibilityLabel={props.label}
            accessibilityHint={props.keys === undefined ? undefined : `Shortcut ${keyDescription(props.keys)}`}
            selected={props.selected}
            disabled={props.disabled}
            tooltip={<ActionTooltip label={props.label} keys={props.keys} testID={`${props.testID}:tooltip`} />}
            class="size-7 items-center justify-center rounded-md border border-transparent hover:bg-accent selected:border-input selected:bg-accent focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
          >
            <Icon name={props.icon} tone="muted" />
          </BaseButton>
        }
      >
        {props.children}
      </Popover>
    </FocusEnd>
  );
}
