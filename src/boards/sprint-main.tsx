import { Text, View } from "nsh";

import { DisplayMenu } from "../fields/display-menu";
import { FilterMenu } from "../issues/filter-menu";
import type { Issues } from "../issues/issues-state";
import { Message } from "../issues/states";
import { NoticeRow } from "../issues/view-header";
import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { BoardBanner, BoardBar, BoardChips } from "./board-bar";
import { BoardStates } from "./board-states";
import { ColumnMenu } from "./column-menu";
import { SprintLanes } from "./sprint-lanes";
import type { Sprint } from "./sprint-state";

/** The sprint's header, every word Rust's: dates, days left, points, blocked issues, and the warnings. */
function SprintHeader(props: { sprint: Sprint }) {
  const header = () => props.sprint.read()?.header ?? null;
  return (
    <If when={header()}>
      {(now) => (
        <View testID="sprint-header" role="group" accessibilityLabel={now().name} class="shrink-0 gap-1 border-b border-border px-4 py-2">
          <View class="flex-row flex-wrap items-center gap-x-4 gap-y-1">
            <Text testID="sprint-title" class="text-[13px] font-medium text-foreground">{now().title}</Text>
            <Text testID="sprint-dates" class="text-xs text-muted-foreground">{now().datesText}</Text>
            <If when={now().daysLeftText !== ""}>
              <Text testID="sprint-days-left" class="text-xs font-medium text-foreground">{now().daysLeftText}</Text>
            </If>
            <Text testID="sprint-points" class="text-xs tabular-nums text-muted-foreground">{now().pointsText}</Text>
            <Text testID="sprint-blocked" class="text-xs text-muted-foreground">{now().blockedText}</Text>
          </View>
          <If when={now().closedWarning}>
            {(text) => (
              <View testID="sprint-closed-warning" class="flex-row items-center gap-2">
                <Icon name="triangle-alert" tone="warning" small />
                <Text class="flex-1 text-xs text-muted-foreground">{text()}</Text>
              </View>
            )}
          </If>
          <If when={now().notAvailableText}>
            {(text) => (
              <View class="flex-row items-center gap-2">
                <Icon name="circle-question-mark" tone="muted" small />
                <Text class="flex-1 text-xs text-muted-foreground">{text()}</Text>
              </View>
            )}
          </If>
        </View>
      )}
    </If>
  );
}

/** The main area of Sprint. */
export function SprintMain(props: { sprint: Sprint; issues: Issues; shortcuts: Shortcuts }) {
  const { sprint, shortcuts } = props;
  const read = () => sprint.read();
  const shows = () => sprint.mode() === "ready" && read()?.sprint !== null && read()?.sprint !== undefined;
  return (
    <View class="flex-1">
      <BoardBar
        choice={sprint.choice}
        shortcuts={shortcuts}
        screen={() => read()?.screen ?? null}
        count={() => read()?.header?.title ?? ""}
        extra={
          <View role="group" accessibilityLabel="Filter" class="flex-row items-center gap-1">
            <ColumnMenu sprint={sprint} shortcuts={shortcuts} />
            <DisplayMenu display={sprint.display} shortcuts={shortcuts} note="Kept for this board. All cards have the same height." />
            <FilterMenu issues={sprint} shortcuts={shortcuts} />
          </View>
        }
      />
      <NoticeRow notice={() => sprint.choice.notice() ?? props.issues.notice()} />
      <BoardBanner screen={() => read()?.screen ?? null} />
      <BoardChips host={sprint} shortcuts={shortcuts} />
      <If when={shows()}>
        <SprintHeader sprint={sprint} />
        <If when={read()?.emptyText} else={<SprintLanes sprint={sprint} />}>
          {(text) => (
            <Message
              testID="state:empty"
              icon="list-checks"
              text={text()}
              button={sprint.filter.active() ? <Button testID="state:action" label={shortcuts.labelOf("list.filter.clear")} onPress={() => shortcuts.run("list.filter.clear")} /> : undefined}
            />
          )}
        </If>
      </If>
      <If when={sprint.mode() === "ready" && !shows()}>
        <Message testID="state:noSprint" icon="list-checks" text={read()?.notice ?? ""} detail="Choose a sprint in the sidebar." />
      </If>
      <BoardStates
        mode={sprint.mode}
        choice={sprint.choice}
        shortcuts={shortcuts}
        text={() => read()?.screen.text ?? ""}
        syncing={() => read()?.screen.syncingText ?? ""}
        failed={() => sprint.readError()}
      />
    </View>
  );
}
