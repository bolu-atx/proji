// The date headings, fixed at the top of the date lane, and the issue column's header. The
// headings move sideways with the same offset as the rows and never scroll with them.

import { Text, View } from "nsh";

import { HEADING_H, ISSUE_W } from "./metrics";
import { frame, offset } from "./state";

/** One fixed row of date headings above the rows. */
export function Headings() {
  return (
    <View class="flex-row border-b border-border" style={{ height: HEADING_H }} testID="headings">
      <View
        class="h-full flex-row items-center border-r border-border px-4"
        style={{ width: ISSUE_W, flexShrink: 0 }}
      >
        <Text class="text-xs font-medium text-muted-foreground">Issue</Text>
      </View>
      <View class="relative h-full flex-1 overflow-hidden">
        <View
          class="absolute"
          style={{ left: -offset(), top: 0, width: frame().contentWidth, height: HEADING_H }}
        >
          <Each of={frame().headings} key={(heading) => heading.x}>
            {(heading) => (
              <View
                class="absolute justify-center border-l border-border pl-2"
                style={{ left: heading().x, top: 0, width: heading().width, height: HEADING_H }}
              >
                <Text class="text-xs text-muted-foreground tabular-nums">{heading().label}</Text>
              </View>
            )}
          </Each>
          <If when={frame().todayX !== null}>
            <View
              class="absolute h-4 items-center"
              style={{ left: frame().todayX! - 16, top: 2, width: 32 }}
            >
              <Text class="text-xs text-primary">Today</Text>
            </View>
          </If>
        </View>
      </View>
    </View>
  );
}
