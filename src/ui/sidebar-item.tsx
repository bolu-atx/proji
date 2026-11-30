import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { ViewRef } from "nsh/types";

import { FocusEnd } from "./focus-end";
import { forwardRef } from "./forward-ref";

/** One entry of the sidebar: a title and a count, 28 points high. The current entry has a fill, a
 * medium title and a bar at its left edge, so color is not the only sign. Screen readers hear
 * `name` and that it is selected. */
export function SidebarItem(props: {
  title: string;
  count: string;
  name: string;
  selected: boolean;
  onPress: () => void;
  testID?: string;
  ref?: ViewRef | ((node: ViewRef) => void);
}) {
  return (
    <FocusEnd>
      <BaseButton
        testID={props.testID}
        ref={forwardRef(props)}
        accessibilityLabel={props.name}
        selected={props.selected}
        onPress={props.onPress}
        class="h-7 flex-row items-center gap-2 rounded-md px-2 hover:bg-sidebar-accent/50 selected:bg-sidebar-accent focus-visible:outline-2 focus-visible:outline-sidebar-ring"
      >
        <If when={props.selected}>
          <View class="absolute inset-y-1 left-0 w-0.5 rounded-full bg-foreground" />
        </If>
        <Text class={`flex-1 truncate text-[13px] ${props.selected ? "font-medium text-sidebar-accent-foreground" : "text-sidebar-foreground"}`}>{props.title}</Text>
        <Text class="text-xs tabular-nums text-muted-foreground">{props.count}</Text>
      </BaseButton>
    </FocusEnd>
  );
}
