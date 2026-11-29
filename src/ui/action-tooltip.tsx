import { Text } from "nsh";
import { Tooltip } from "nsh/base";

import { Kbd } from "./kbd";

/** Where a tooltip goes against its control. */
export type TooltipSide = "top" | "bottom" | "left" | "right";

/** The tooltip of a control that runs an action: its name, then its shortcut if it has one. Give it
 * as the control's `tooltip`. It shows after the pointer rests on the control, and at once when the
 * keyboard moves the focus there. */
export function ActionTooltip(props: { label: string; keys?: string; side?: TooltipSide; testID?: string }) {
  return (
    <Tooltip
      testID={props.testID}
      placement={props.side ?? "bottom"}
      class="flex-row items-center gap-2 rounded-md border border-border bg-popover px-2 py-1 shadow-md"
    >
      <Text class="text-xs text-popover-foreground">{props.label}</Text>
      <If when={props.keys}>{(keys) => <Kbd keys={keys()} />}</If>
    </Tooltip>
  );
}
