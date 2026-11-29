import { Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { IconButton } from "../ui/icon-button";
import { FilterMenu } from "./filter-menu";
import { SortMenu } from "./sort-menu";
import type { Issues } from "./issues-state";
import { VIEW_HEADER_H } from "./sizes";

/** The top of the main area: the view's title and count (Rust's text), the message about the last
 * action, and the two layout buttons. The buttons run the layout actions, so their tooltips show
 * the keys. The current layout is a pressed (selected) button, so color is not the only sign. */
export function ViewHeader(props: { issues: Issues; shortcuts: Shortcuts }) {
  const layout = () => props.issues.layout();
  return (
    <View testID="view-header" class="shrink-0 flex-row items-center gap-3 border-b border-border px-4" style={{ height: VIEW_HEADER_H }}>
      <Text testID="view-title" role="header" accessibilityLevel={1} class="text-[13px] font-medium text-foreground">
        {props.issues.read()?.title ?? ""}
      </Text>
      <Text testID="view-count" class="text-xs tabular-nums text-muted-foreground">
        {props.issues.read()?.countText ?? ""}
      </Text>
      <View testID="notice" role="group" accessibilityLabel={props.issues.notice() ?? ""} accessibilityLiveRegion="polite" class="flex-1">
        <If when={props.issues.notice()}>{(text) => <Text class="truncate text-xs text-muted-foreground">{text()}</Text>}</If>
      </View>
      <View role="group" accessibilityLabel="Rows" class="flex-row items-center gap-1">
        <IconButton
          testID="close-all"
          icon="chevrons-down-up"
          label={props.shortcuts.labelOf("list.closeAll")}
          keys={props.shortcuts.keyOf("list.closeAll")}
          disabled={props.issues.rows().length === 0}
          onPress={() => props.shortcuts.run("list.closeAll")}
        />
        <IconButton
          testID="open-all"
          icon="chevrons-up-down"
          label={props.shortcuts.labelOf("list.openAll")}
          keys={props.shortcuts.keyOf("list.openAll")}
          disabled={props.issues.rows().length === 0}
          onPress={() => props.shortcuts.run("list.openAll")}
        />
      </View>
      <View role="group" accessibilityLabel="Sort and filter" class="flex-row items-center gap-1">
        <SortMenu issues={props.issues} shortcuts={props.shortcuts} />
        <FilterMenu issues={props.issues} shortcuts={props.shortcuts} />
      </View>
      <View role="group" accessibilityLabel="Layout" class="flex-row items-center gap-1">
        <IconButton
          testID="layout:tree"
          icon="list-tree"
          label={props.shortcuts.labelOf("list.layout.tree")}
          keys={props.shortcuts.keyOf("list.layout")}
          selected={layout() === "tree"}
          onPress={() => props.shortcuts.run("list.layout.tree")}
        />
        <IconButton
          testID="layout:status"
          icon="list"
          label={props.shortcuts.labelOf("list.layout.status")}
          keys={props.shortcuts.keyOf("list.layout")}
          selected={layout() === "status"}
          onPress={() => props.shortcuts.run("list.layout.status")}
        />
      </View>
    </View>
  );
}
