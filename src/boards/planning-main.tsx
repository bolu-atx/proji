import { View } from "nsh";

import { FilterMenu } from "../issues/filter-menu";
import type { Issues } from "../issues/issues-state";
import { IconButton } from "../ui/icon-button";
import type { Shortcuts } from "../shortcuts/bind";
import { BoardBanner, BoardBar, BoardChips } from "./board-bar";
import { BoardStates } from "./board-states";
import { MoveMenu } from "./move-menu";
import { PlanList } from "./plan-list";
import type { Planning } from "./planning-state";

/** The main area of Planning: the bar, the banner and the chips above the groups, then what the state calls for. */
export function PlanningMain(props: { planning: Planning; issues: Issues; shortcuts: Shortcuts }) {
  const { planning, shortcuts } = props;
  const read = () => planning.read();
  return (
    <View class="flex-1">
      <BoardBar
        choice={planning.choice}
        shortcuts={shortcuts}
        screen={() => read()?.screen ?? null}
        count={() => read()?.countText ?? ""}
        notice={() => planning.choice.notice() ?? props.issues.notice()}
        extra={
          <View role="group" accessibilityLabel="Groups and filter" class="flex-row items-center gap-1">
            <IconButton testID="close-all" icon="chevrons-down-up" label={shortcuts.labelOf("list.closeAll")} keys={shortcuts.keyOf("list.closeAll")} disabled={planning.mode() !== "ready"} onPress={() => shortcuts.run("list.closeAll")} />
            <IconButton testID="open-all" icon="chevrons-up-down" label={shortcuts.labelOf("list.openAll")} keys={shortcuts.keyOf("list.openAll")} disabled={planning.mode() !== "ready"} onPress={() => shortcuts.run("list.openAll")} />
            <MoveMenu planning={planning} shortcuts={shortcuts} />
            <FilterMenu issues={planning} shortcuts={shortcuts} />
          </View>
        }
      />
      <BoardBanner screen={() => read()?.screen ?? null} />
      <BoardChips host={planning} shortcuts={shortcuts} />
      <If when={planning.mode() === "ready"}>
        <PlanList planning={planning} />
      </If>
      <BoardStates
        mode={planning.mode}
        choice={planning.choice}
        shortcuts={shortcuts}
        text={() => read()?.screen.text ?? ""}
        syncing={() => read()?.screen.syncingText ?? ""}
        failed={() => planning.readError()}
      />
    </View>
  );
}
