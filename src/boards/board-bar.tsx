import { signal, Text, View } from "nsh";
import type { BoardScreen } from "jira";
import type { JSX } from "nsh/types";

import { FilterChips } from "../issues/filter-chips";
import type { FilterHost } from "../issues/filter-host";
import { LABELS_MIN_WIDTH, VIEW_HEADER_H } from "../issues/sizes";
import type { Shortcuts } from "../shortcuts/bind";
import { Icon } from "../ui/icon";
import { IconButton } from "../ui/icon-button";
import { BoardMenu, ProjectMenu } from "./board-menus";
import type { BoardChoice } from "./board-state";

/** The top of Planning and Sprint: the two choices (project, board), the board's name and how old its data is (Rust's words),
 * and the buttons that `extra` adds. "Refresh this board" is an action, so its tooltip shows its key. The message about
 * the last action is not here but on its own reserved row below (a `NoticeRow` in each main area): in a narrow window
 * this bar squeezes a notice to nothing. */
export function BoardBar(props: {
  choice: BoardChoice;
  shortcuts: Shortcuts;
  screen: () => BoardScreen | null;
  count: () => string;
  extra?: JSX.Element;
}) {
  const { choice, shortcuts } = props;
  const width = signal(0);
  /** With little room, the age goes on a second line, under the name, and the parts of the bar have less space between and beside them, so
   * that the buttons leave enough room for the texts. The age never goes away: it says when the data is old. */
  const narrow = () => width() > 0 && width() < LABELS_MIN_WIDTH; // 0: not measured yet
  return (
    <View
      testID="view-header"
      class="shrink-0 flex-row items-center border-b border-border"
      classList={{ "gap-3 px-4": !narrow(), "gap-0 px-2": narrow() }}
      style={{ height: VIEW_HEADER_H }}
      onLayout={({ bounds }) => width.set(bounds.size.width)}
    >
      <View role="group" accessibilityLabel="Project and board" class="flex-row items-center" classList={{ "gap-1": !narrow(), "gap-0": narrow() }}>
        <ProjectMenu choice={choice} shortcuts={shortcuts} />
        <BoardMenu choice={choice} shortcuts={shortcuts} />
      </View>
      <View class="min-w-0 flex-1" classList={{ "flex-row items-center gap-3": !narrow() }}>
        <View class="min-w-0 shrink flex-row items-center gap-2">
          <Text testID="view-title" role="header" accessibilityLevel={1} class="shrink truncate text-[13px] font-medium text-foreground">
            {props.screen()?.name ?? ""}
          </Text>
          <Text testID="view-count" class="truncate text-xs tabular-nums text-muted-foreground" style={{ flexShrink: 100 }}>
            {props.count()}
          </Text>
        </View>
        <Text testID="board-age" class="shrink-0 truncate text-xs leading-4 text-muted-foreground">
          {props.screen()?.ageText ?? ""}
        </Text>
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
