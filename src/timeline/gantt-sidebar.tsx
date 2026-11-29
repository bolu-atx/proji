import { Scroll, Text, View } from "nsh";

import type { Issues } from "../issues/issues-state";
import { SyncPanel } from "../issues/sidebar";
import type { Shortcuts } from "../shortcuts/bind";
import { SidebarItem } from "../ui/sidebar-item";
import type { Timeline } from "./timeline-state";

/** The sidebar of the Gantt view: the saved projects (Rust's list and counts) with the current one marked, and the
 * sync status below. It is the same panel as in the Issues view, because there is one session and one sync. */
export function GanttSidebar(props: { timeline: Timeline; issues: Issues; shortcuts: Shortcuts }) {
  return (
    <View testID="sidebar" class="flex-1">
      <Scroll class="flex-1" contentClass="gap-0.5 p-2">
        <Text role="header" accessibilityLevel={1} class="px-2 pb-1 pt-1 text-[13px] font-semibold text-foreground">Gantt</Text>
        <Text role="header" accessibilityLevel={2} class="px-2 pb-1 pt-3 text-xs font-medium text-muted-foreground">Projects</Text>
        <Each of={props.timeline.projects()} key={(item) => item.view}>
          {(item) => (
            <SidebarItem
              testID={`sidebar:${item().view}`}
              title={item().title}
              count={item().countText}
              name={item().name}
              selected={props.timeline.project() === item().view.slice("project:".length)}
              onPress={() => props.timeline.controls.chooseProject(item().view.slice("project:".length))}
            />
          )}
        </Each>
      </Scroll>
      <SyncPanel issues={props.issues} shortcuts={props.shortcuts} />
    </View>
  );
}
