import { Scroll, Text, View } from "nsh";
import type { BoardSprint } from "jira";

import { SyncPanel } from "../issues/sidebar";
import type { Issues } from "../issues/issues-state";
import type { Shortcuts } from "../shortcuts/bind";
import { SidebarItem } from "../ui/sidebar-item";
import type { Sprint } from "./sprint-state";

function Entry(props: { item: () => BoardSprint; sprint: Sprint }) {
  return (
    <View class="gap-0.5">
      <SidebarItem
        testID={`sprint:${props.item().id}`}
        title={props.item().title}
        count={props.item().stateText}
        name={props.item().name}
        selected={props.item().current}
        onPress={() => props.sprint.controls.chooseSprint(props.item().id, props.item().active)}
      />
      <Text class="px-2 pb-1 text-[11px] text-muted-foreground">{props.item().datesText}</Text>
    </View>
  );
}

/** The sidebar of Sprint: the active, the future and the recent closed sprints (Rust's list), the note about the closed ones that are not kept,
 * and the sync status below. */
export function SprintSidebar(props: { sprint: Sprint; issues: Issues; shortcuts: Shortcuts }) {
  const sprint = props.sprint;
  return (
    <View testID="sidebar" class="flex-1">
      <Scroll class="flex-1" contentClass="gap-0.5 p-2">
        <Text role="header" accessibilityLevel={1} class="px-2 pb-1 pt-1 text-[13px] font-semibold text-foreground">Sprints</Text>
        <Each of={sprint.read()?.sprints ?? []} key={(item) => String(item.id)}>
          {(item) => <Entry item={item} sprint={sprint} />}
        </Each>
        <If when={sprint.read()?.limitText}>{(text) => <Text testID="closed-note" class="px-2 pt-2 text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
      </Scroll>
      <SyncPanel issues={props.issues} shortcuts={props.shortcuts} />
    </View>
  );
}
