import { Text, View } from "nsh";

import { Kbd } from "../ui/kbd";

/** One row of the command palette or of the shortcut help: the action's label on the left, its
 * keys at the right. `Command` draws the row around this (its height, padding and highlight) and
 * gives it the action's name for screen readers, so the label here is only what a person sees. */
export function CommandRow(props: { label: string; keys: readonly string[]; disabled: boolean }) {
  return (
    <View class="w-full flex-row items-center gap-2">
      <Text class={`flex-1 truncate text-[13px] ${props.disabled ? "text-muted-foreground" : "text-popover-foreground"}`}>{props.label}</Text>
      <View class="shrink-0 flex-row gap-1">
        <Each of={props.keys} key={(key) => key}>
          {(key) => <Kbd keys={key()} />}
        </Each>
      </View>
    </View>
  );
}
