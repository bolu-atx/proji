import { Text, View } from "nsh";

import { keyLabels } from "../shortcuts/labels";

/** The key boxes of one entry of an action's `keys`: one box for each keystroke. `⌘K` is one box.
 * `g i` is two. The text comes from the key itself, never from typed text. */
export function Kbd(props: { keys: string }) {
  return (
    <View class="flex-row gap-0.5">
      <Each of={keyLabels(props.keys).map((label, index) => ({ label, index }))} key={(box) => box.index}>
        {(box) => (
          <View class="h-[18px] min-w-[18px] items-center justify-center rounded border border-input bg-muted px-1">
            <Text class="text-[11px] text-muted-foreground">{box().label}</Text>
          </View>
        )}
      </Each>
    </View>
  );
}
