import { Scroll, Text, View } from "nsh";

import type { SidebarItem as Item } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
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

/** The sync status. Every sentence is Rust's. `sidebarText` comes first: it already holds the progress, a
 * queue, a wait, a pause, a failure or the time of the last success, so a line below shows only what it
 * does not say. A quiet delta changes no field that shows here (`busy` stays false). The live region
 * speaks `announcement`, which changes only when the kind of state changes: not on progress, and not
 * every 30 seconds. */
export function SyncPanel(props: { issues: Issues; shortcuts: Shortcuts }) {
  const status = () => props.issues.status();
  const sidebar = () => status()?.sidebarText ?? "";
  /** A line of the status that `sidebarText` does not already say. */
  const extra = (text: string | null | undefined) => (text === null || text === undefined || text === "" || sidebar().includes(text) ? null : text);
  /** Not color alone: the icon shows for a failure or a pause, and the text says it. */
  const icon = () => {
    const now = status();
    if (now === null) return null;
    if (now.busy || now.queued) return "loader-circle" as const;
    return now.paused || (now.lastFailure !== null && now.lastFailure !== undefined) ? ("triangle-alert" as const) : null;
  };
  return (
    <View testID="sync-panel" class="shrink-0 gap-2 border-t border-sidebar-border p-2">
      <View testID="sync-live" role="group" accessibilityLabel={props.issues.announcement()} accessibilityLiveRegion="polite" class="gap-1">
        <View class="flex-row items-start gap-2">
          <If when={icon()}>{(name) => <Icon name={name()} tone={name() === "triangle-alert" ? "warning" : "muted"} />}</If>
          <Text testID="sync-summary" class="flex-1 text-xs leading-4 text-sidebar-foreground">{sidebar()}</Text>
        </View>
        <If when={extra(status()?.pausedText)}>{(text) => <Text testID="sync-paused" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <If when={extra(status()?.lastSuccess?.removedText)}>{(text) => <Text testID="sync-removed" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <Each of={status()?.lastSuccess?.warnings ?? []} key={(text) => text}>
          {(text) => <Text class="text-xs leading-4 text-warning">{text()}</Text>}
        </Each>
        <If when={status()?.busy === true ? null : status()?.lastFailure}>
          {(failure) => (
            <View testID="sync-failure" class="flex-row items-start gap-2">
              <Icon name="triangle-alert" tone="warning" />
              <Text class="flex-1 text-xs leading-4 text-muted-foreground">{`Failed at ${failure().atText}. ${failure().problem.fix}`}</Text>
            </View>
          )}
        </If>
      </View>
      <View class="flex-row">
        <Button
          testID="sync-now"
          label={props.shortcuts.labelOf("sync.now")}
          icon="refresh-cw"
          keys={props.shortcuts.keyOf("sync.now")}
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
