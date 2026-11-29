import { Text, View } from "nsh";
import type { BoardScreen } from "jira";
import type { JSX } from "nsh/types";

import { FilterChips } from "../issues/filter-chips";
import type { FilterHost } from "../issues/filter-host";
import { VIEW_HEADER_H } from "../issues/sizes";
import type { Shortcuts } from "../shortcuts/bind";
import { Icon } from "../ui/icon";
import { IconButton } from "../ui/icon-button";
import { BoardMenu, ProjectMenu } from "./board-menus";
import type { BoardChoice } from "./board-state";

/** The top of Planning and Sprint: the two choices (project, board), the board's name and how old its data is (Rust's words), the
 * message about the last action, and the buttons that `extra` adds. "Refresh this board" is an action, so its tooltip shows its key. */
export function BoardBar(props: {
  choice: BoardChoice;
  shortcuts: Shortcuts;
  screen: () => BoardScreen | null;
  count: () => string;
  notice: () => string | null;
  extra?: JSX.Element;
}) {
  const { choice, shortcuts } = props;
  return (
    <View testID="view-header" class="shrink-0 flex-row items-center gap-3 border-b border-border px-4" style={{ height: VIEW_HEADER_H }}>
      <View role="group" accessibilityLabel="Project and board" class="flex-row items-center gap-1">
        <ProjectMenu choice={choice} shortcuts={shortcuts} />
        <BoardMenu choice={choice} shortcuts={shortcuts} />
      </View>
      <Text testID="view-title" role="header" accessibilityLevel={1} class="text-[13px] font-medium text-foreground">
        {props.screen()?.name ?? ""}
      </Text>
      <Text testID="view-count" class="text-xs tabular-nums text-muted-foreground">
        {props.count()}
      </Text>
      <Text testID="board-age" class="text-xs text-muted-foreground">
        {props.screen()?.ageText ?? ""}
      </Text>
      <View testID="notice" role="group" accessibilityLabel={props.notice() ?? ""} accessibilityLiveRegion="polite" class="flex-1">
        <If when={props.notice()}>{(text) => <Text class="truncate text-xs text-muted-foreground">{text()}</Text>}</If>
      </View>
      {props.extra}
      <IconButton
        testID="board-refresh"
        icon="refresh-cw"
        label={shortcuts.labelOf("board.refresh")}
        keys={shortcuts.keyOf("board.refresh")}
        disabled={!choice.canRefresh()}
        onPress={() => shortcuts.run("board.refresh")}
      />
    </View>
  );
}

/** A problem above saved data (a failed try, a board that Jira no longer lists): Rust's sentence. It never hides the data. */
export function BoardBanner(props: { screen: () => BoardScreen | null }) {
  return (
    <If when={props.screen()?.banner}>
      {(text) => (
        <View testID="banner" role="alert" class="shrink-0 flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <Text class="flex-1 text-xs leading-4 text-muted-foreground">{text()}</Text>
        </View>
      )}
    </If>
  );
}

/** The chips of the filters that are on, above the list. */
export function BoardChips(props: { host: FilterHost; shortcuts: Shortcuts }) {
  return <FilterChips issues={props.host} shortcuts={props.shortcuts} />;
}
