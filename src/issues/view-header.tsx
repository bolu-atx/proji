import { signal, Text, View } from "nsh";

import { DisplayMenu } from "../fields/display-menu";
import type { Shortcuts } from "../shortcuts/bind";
import { IconButton } from "../ui/icon-button";
import { FilterMenu } from "./filter-menu";
import { SortMenu } from "./sort-menu";
import type { Issues } from "./issues-state";
import { LABELS_MIN_WIDTH, VIEW_HEADER_H } from "./sizes";

/** The top of the main area: the view's title and count (Rust's text), the row buttons, the sort
 * and filter menus, and the layout buttons. The buttons run the layout actions, so their tooltips
 * show the keys. The current layout is a pressed (selected) button, so color is not the only sign.
 * Messages about actions are toasts (`src/toasts/`), not part of this row. */
export function ViewHeader(props: { issues: Issues; shortcuts: Shortcuts }) {
  const layout = () => props.issues.layout();
  const width = signal(0);
  /** With little room, less space between the parts, so that every button stays in the pane. The count gets shorter before the title. */
  const narrow = () => width() > 0 && width() < LABELS_MIN_WIDTH; // 0: not measured yet
  return (
    <View
      testID="view-header"
      class="shrink-0 flex-row items-center border-b border-border"
      classList={{ "gap-3 px-4": !narrow(), "gap-1 px-2": narrow() }}
      style={{ height: VIEW_HEADER_H }}
      onLayout={({ bounds }) => width.set(bounds.size.width)}
    >
      <Text testID="view-title" role="header" accessibilityLevel={1} class="min-w-0 shrink truncate text-[13px] font-medium text-foreground">
        {props.issues.read()?.title ?? ""}
      </Text>
      <Text testID="view-count" class="min-w-0 truncate text-xs tabular-nums text-muted-foreground" style={{ flexShrink: 100 }}>
        {props.issues.read()?.countText ?? ""}
      </Text>
      <View class="flex-1" />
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
      <View role="group" accessibilityLabel="Fields, sort and filter" class="flex-row items-center gap-1">
        <DisplayMenu display={props.issues.display} shortcuts={props.shortcuts} note="Kept for this view. A narrow window hides columns, so that titles stay readable." />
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
