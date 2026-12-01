import { Scroll, Text, View } from "nsh";
import type { BoardEpic } from "jira";

import { SyncPanel } from "../issues/sidebar";
import type { Issues } from "../issues/issues-state";
import type { Shortcuts } from "../shortcuts/bind";
import { SidebarItem } from "../ui/sidebar-item";
import type { Planning } from "./planning-state";

/** One epic: its title and its progress (Rust's words), and a bar for the done share. A press filters by it. The bar has a
 * text beside it, so color is not the only sign. */
function Epic(props: { epic: () => BoardEpic; planning: Planning }) {
  const chosen = () => props.epic().filter !== null && props.epic().filter !== undefined && props.planning.filter.filters().epics.includes(props.epic().filter!);
  return (
    <View testID={`epic-box:${props.epic().id}`} class="gap-0.5">
      <SidebarItem
        testID={`epic:${props.epic().id}`}
        title={props.epic().title}
        count={props.epic().progressText}
        name={props.epic().name}
        selected={chosen()}
        onPress={() => {
          const filter = props.epic().filter;
          if (filter !== null && filter !== undefined) props.planning.controls.chooseEpic(filter);
        }}
      />
      <View class="mx-2 h-1 rounded-full bg-sidebar-border" accessibilityElementsHidden>
        <View class="h-1 rounded-full bg-foreground" style={{ width: `${props.epic().percent}%` }} />
      </View>
      {/* The row's spoken name says it too. A line of its own, so that the title keeps its room. */}
      <If when={props.epic().note}>{(note) => <Text testID={`epic-note:${props.epic().id}`} class="px-2 text-xs leading-4 text-muted-foreground" accessibilityElementsHidden>{note()}</Text>}</If>
    </View>
  );
}

/** The sidebar of Planning: the epics with their progress, and the sync status below. */
export function PlanningSidebar(props: { planning: Planning; issues: Issues; shortcuts: Shortcuts }) {
  const planning = props.planning;
  const epics = () => planning.read()?.epics ?? [];
  const noEpicFilter = () => planning.filter.filters().epics.length === 0;
  return (
    <View testID="sidebar" class="flex-1">
      <Scroll class="flex-1" contentClass="gap-0.5 p-2">
        <Text role="header" accessibilityLevel={1} class="px-2 pb-1 pt-1 text-[13px] font-semibold text-foreground">Epics</Text>
        <SidebarItem testID="epic:all" title="All epics" count={planning.read()?.countText ?? ""} name="All epics" selected={noEpicFilter()} onPress={() => planning.controls.chooseEpic(null)} />
        <Each of={epics()} key={(epic) => epic.id}>
          {(epic) => <Epic epic={epic} planning={planning} />}
        </Each>
        <If when={planning.read()?.epicsHidden}>{(text) => <Text testID="epics-hidden" class="px-2 pt-1 text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
      </Scroll>
      <SyncPanel issues={props.issues} shortcuts={props.shortcuts} />
    </View>
  );
}
