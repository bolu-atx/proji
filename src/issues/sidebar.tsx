import { Scroll, Text, View } from "nsh";

import type { SidebarItem as Item } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { SidebarItem } from "../ui/sidebar-item";
import type { Issues } from "./issues-state";

function Entry(props: { item: () => Item; issues: Issues }) {
  return (
    <SidebarItem
      testID={`sidebar:${props.item().view}`}
      title={props.item().title}
      count={props.item().countText}
      name={props.item().name}
      selected={props.issues.view() === props.item().view}
      onPress={() => props.issues.controls.goTo(props.item().view)}
    />
  );
}

function Section(props: { title: string }) {
  return <Text role="header" accessibilityLevel={2} class="px-2 pb-1 pt-3 text-xs font-medium text-muted-foreground">{props.title}</Text>;
}

/** The sync status: Rust's sentences, and the "Sync now" action. A live region, so that a screen
 * reader hears a new failure. */
function SyncPanel(props: { issues: Issues; shortcuts: Shortcuts }) {
  const status = () => props.issues.status();
  return (
    <View testID="sync-panel" class="shrink-0 gap-2 border-t border-sidebar-border p-2">
      <View role="group" accessibilityLabel={status()?.summary ?? ""} accessibilityLiveRegion="polite" class="gap-1">
        <Text testID="sync-summary" class="text-xs leading-4 text-sidebar-foreground">{status()?.summary ?? ""}</Text>
        <Each of={status()?.lastSuccess?.warnings ?? []} key={(text) => text}>
          {(text) => <Text class="text-xs leading-4 text-warning">{text()}</Text>}
        </Each>
        <If when={status()?.lastFailure}>
          {(failure) => <Text testID="sync-failure" class="text-xs leading-4 text-muted-foreground">{failure().problem.fix}</Text>}
        </If>
      </View>
      <View class="flex-row">
        <Button
          testID="sync-now"
          label={props.shortcuts.labelOf("sync.now")}
          icon="refresh-cw"
          disabled={!props.issues.canSync()}
          onPress={() => props.shortcuts.run("sync.now")}
        />
      </View>
    </View>
  );
}

/** The sidebar of the Issues view: My Issues, All Issues, the saved projects (Rust's list and
 * counts) with the current one marked, and the sync status below. */
export function IssuesSidebar(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <View testID="sidebar" class="flex-1">
      <Scroll class="flex-1" contentClass="gap-0.5 p-2">
        <Text role="header" accessibilityLevel={1} class="px-2 pb-1 pt-1 text-[13px] font-semibold text-foreground">Issues</Text>
        <Each of={props.issues.read()?.views ?? []} key={(item) => item.view}>
          {(item) => <Entry item={item} issues={props.issues} />}
        </Each>
        <If when={(props.issues.read()?.projects.length ?? 0) > 0}>
          <Section title="Projects" />
        </If>
        <Each of={props.issues.read()?.projects ?? []} key={(item) => item.view}>
          {(item) => <Entry item={item} issues={props.issues} />}
        </Each>
      </Scroll>
      <SyncPanel issues={props.issues} shortcuts={props.shortcuts} />
    </View>
  );
}
