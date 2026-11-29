import { Text } from "nsh";
import { Tooltip } from "nsh/base";

/** A tooltip with one sentence, as the `tooltip` of a view. */
export function TextTooltip(props: { text: string; testID?: string }) {
  return (
    <Tooltip testID={props.testID} placement="bottom" class="max-w-64 rounded-md border border-border bg-popover px-2 py-1 shadow-md">
      <Text class="text-xs text-popover-foreground">{props.text}</Text>
    </Tooltip>
  );
}
