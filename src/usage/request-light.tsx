import { Text, View } from "nsh";
import { Tooltip } from "nsh/base";
import type { RequestUse } from "jira";

import { FocusEnd } from "../ui/focus-end";

const LIGHT: Record<RequestUse["level"], string> = {
  noData: "bg-muted-foreground",
  ok: "bg-success",
  near: "bg-warning",
  limited: "bg-destructive",
};

/** The request light at the bottom of the rail (story 6.5): a color and a word, so color is not the only sign. The pointer or the
 * keyboard focus shows Rust's lines. It is not a button: a press does nothing, and it has no action. */
export function RequestLight(props: { use: RequestUse }) {
  return (
    <FocusEnd>
      <View
        testID="request-light"
        focusable
        accessible
        accessibilityLabel={props.use.name}
        class="h-9 w-14 items-center justify-center gap-1 rounded-md hover:bg-sidebar-accent/50 focus-visible:outline-2 focus-visible:outline-sidebar-ring"
        tooltip={
          <Tooltip testID="request-light:tooltip" placement="right" align="end" class="max-w-72 gap-0.5 rounded-md border border-border bg-popover px-2.5 py-2 shadow-md">
            <Each of={props.use.lines} key={(_, index) => index}>
              {(line, index) => <Text class={`text-xs tabular-nums text-popover-foreground ${index() === 0 ? "font-medium" : ""}`}>{line()}</Text>}
            </Each>
          </Tooltip>
        }
      >
        <View testID={`request-light:${props.use.level}`} class={`size-2 rounded-full ${LIGHT[props.use.level]}`} />
        <Text class="text-[11px] text-sidebar-foreground">{props.use.word}</Text>
      </View>
    </FocusEnd>
  );
}
