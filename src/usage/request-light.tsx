import { Text, View } from "nsh";
import { Tooltip } from "nsh/base";
import type { RequestUse } from "jira";

import { FocusEnd } from "../ui/focus-end";

/** The lamps from the left. Only the one of the level is on, so its place says the level too. `caution` is yellow: the `warning` color is
 * too much like red in the light theme. */
const LAMPS = [
  { level: "ok", on: "bg-success" },
  { level: "near", on: "bg-caution" },
  { level: "limited", on: "bg-destructive" },
] as const;

/** The request light at the bottom of the rail (story 6.5): three lamps and a word, so color is not the only sign. With no data no lamp is on. The pointer shows
 * Rust's lines; the keyboard focus shows none on macOS. It is not a button: a press does nothing, and it has no action. */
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
        <View class="flex-row gap-1">
          <Each of={LAMPS} key={(lamp) => lamp.level}>
            {(lamp) => (
              <View testID={`request-light:${lamp().level}`} class="size-2 rounded-full bg-input/60">
                <If when={props.use.level === lamp().level}>
                  <View testID={`request-light:${lamp().level}:on`} class={`size-2 rounded-full ${lamp().on}`} />
                </If>
              </View>
            )}
          </Each>
        </View>
        <Text class="text-[11px] text-sidebar-foreground">{props.use.word}</Text>
      </View>
    </FocusEnd>
  );
}
