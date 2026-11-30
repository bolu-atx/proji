// The main area of the Gantt view: the header, the notice about old closed issues (it always shows), the
// chips of the active filters, and then what the state calls for: the timeline itself, a project to choose,
// or one sentence and one action. Every sentence that depends on data is Rust's.

import { effect, Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";

import { FilterChips } from "../issues/filter-chips";
import { FilterMenu } from "../issues/filter-menu";
import { IssueDetails } from "../issues/details";
import type { Issues } from "../issues/issues-state";
import { Loading, Message, Problem, Syncing } from "../issues/states";
import type { Layout } from "../layout/layout-state";
import type { Shortcuts } from "../shortcuts/bind";
import { SETTINGS_CLOSED_ID } from "../settings/settings-actions";
import { Button } from "../ui/button";
import { FocusEnd } from "../ui/focus-end";
import { TextTooltip } from "../ui/text-tooltip";
import { Icon } from "../ui/icon";
import { IconButton } from "../ui/icon-button";
import { GanttBody } from "./gantt-list";
import { HEADER_H, OVERLAY_W } from "./sizes";
import type { Timeline } from "./timeline-state";

/** The title, the buttons that change what the timeline shows, and the filter menu. Each button runs the
 * action of its key, so its tooltip shows the key. */
function Header(props: { timeline: Timeline; shortcuts: Shortcuts }) {
  const { timeline, shortcuts } = props;
  const run = (id: string) => () => shortcuts.run(id);
  const settings = () => timeline.settings();
  return (
    <View testID="view-header" class="shrink-0 flex-row items-center gap-3 border-b border-border px-4" style={{ height: HEADER_H }}>
      <Text testID="view-title" role="header" accessibilityLevel={1} class="text-[13px] font-medium text-foreground">
        {timeline.read()?.title ?? ""}
      </Text>
      <Text testID="view-count" class="text-xs tabular-nums text-muted-foreground">
        {timeline.read()?.countText ?? ""}
      </Text>
      <View class="flex-1" />
      <View role="group" accessibilityLabel="Names" class="flex-row items-center gap-1">
        <IconButton testID="names-narrower" icon="chevron-left" label={shortcuts.labelOf("timeline.names.narrower")} keys={shortcuts.keyOf("timeline.names.narrower")} onPress={run("timeline.names.narrower")} />
        <IconButton testID="names-wider" icon="chevron-right" label={shortcuts.labelOf("timeline.names.wider")} keys={shortcuts.keyOf("timeline.names.wider")} onPress={run("timeline.names.wider")} />
      </View>
      <View role="group" accessibilityLabel="Dates" class="flex-row items-center gap-1">
        <IconButton testID="zoom-out" icon="zoom-out" label={shortcuts.labelOf("timeline.zoom.out")} keys={shortcuts.keyOf("timeline.zoom.out")} disabled={settings().zoom === "quarter"} onPress={run("timeline.zoom.out")} />
        <Text testID="zoom-name" class="w-14 text-center text-xs capitalize text-muted-foreground">{settings().zoom}</Text>
        <IconButton testID="zoom-in" icon="zoom-in" label={shortcuts.labelOf("timeline.zoom.in")} keys={shortcuts.keyOf("timeline.zoom.in")} disabled={settings().zoom === "week"} onPress={run("timeline.zoom.in")} />
        <Button testID="today" label={shortcuts.labelOf("timeline.today")} keys={shortcuts.keyOf("timeline.today")} variant="ghost" onPress={run("timeline.today")} />
      </View>
      <View role="group" accessibilityLabel="Rows" class="flex-row items-center gap-1">
        <IconButton testID="close-all" icon="chevrons-down-up" label={shortcuts.labelOf("list.closeAll")} keys={shortcuts.keyOf("list.closeAll")} disabled={timeline.rowCount() === 0} onPress={run("list.closeAll")} />
        <IconButton testID="open-all" icon="chevrons-up-down" label={shortcuts.labelOf("list.openAll")} keys={shortcuts.keyOf("list.openAll")} disabled={timeline.rowCount() === 0} onPress={run("list.openAll")} />
        <IconButton testID="blockers" icon="link-2" label={shortcuts.labelOf("timeline.blockers")} keys={shortcuts.keyOf("timeline.blockers")} selected={settings().blockers} onPress={run("timeline.blockers")} />
        <IconButton testID="no-dates" icon="calendar-x" label={shortcuts.labelOf("timeline.noDates")} keys={shortcuts.keyOf("timeline.noDates")} selected={settings().noDates} onPress={run("timeline.noDates")} />
        <FilterMenu issues={timeline} shortcuts={shortcuts} />
      </View>
    </View>
  );
}

/** The notice about old closed issues, which always shows, and the message about the last action. */
function NoticeRow(props: { timeline: Timeline; issues: Issues; shortcuts: Shortcuts }) {
  const timeline = props.timeline;
  /** The message about the last action: the Issues state keeps the one of "Open in Jira" and "Copy issue key". */
  const message = () => timeline.notice() ?? props.issues.notice();
  return (
    <View class="shrink-0 flex-row items-center gap-3 border-b border-border px-4" style={{ height: 24 }}>
      <View tooltip={<TextTooltip text={timeline.read()?.notice ?? ""} />} class="min-w-0 flex-1">
        <Text testID="closed-notice" class="truncate text-xs text-muted-foreground">{timeline.read()?.notice ?? ""}</Text>
      </View>
      <FocusEnd>
        <BaseButton
          testID="closed-notice-change"
          role="link"
          accessibilityLabel="Change how long closed issues are kept, in Settings"
          onPress={() => props.shortcuts.run(SETTINGS_CLOSED_ID)}
          class="h-5 flex-row items-center rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-primary underline">Change</Text>
        </BaseButton>
      </FocusEnd>
      <View testID="notice" role="group" accessibilityLabel={message() ?? ""} accessibilityLiveRegion="polite" class="min-w-0 flex-1 items-end">
        <If when={message()}>
          {(text) => (
            <View tooltip={<TextTooltip text={text()} />} class="min-w-0 flex-1">
              <Text class="truncate text-xs text-muted-foreground">{text()}</Text>
            </View>
          )}
        </If>
      </View>
    </View>
  );
}

/** A problem above saved rows: Rust's words, and one button. It never hides the rows. */
function Banner(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <If when={props.issues.attention()}>
      {(attention) => (
        <View testID="banner" role="alert" class="shrink-0 flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <View class="flex-1 gap-0.5">
            <Text class="text-[13px] font-medium leading-5 text-foreground">{attention().problem.title}</Text>
            <Text class="text-xs leading-4 text-muted-foreground">{attention().problem.fix}</Text>
            <If when={props.issues.read()?.staleText}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
          </View>
          <Button
            testID="banner:action"
            label={props.shortcuts.labelOf(attention().setup ? "setup.check" : "sync.now")}
            onPress={() => props.shortcuts.run(attention().setup ? "setup.check" : "sync.now")}
          />
        </View>
      )}
    </If>
  );
}

/** A line above the dates: no issue has dates, or no issue without dates. */
function Hint(props: { timeline: Timeline }) {
  const timeline = props.timeline;
  const text = () => {
    const read = timeline.read();
    if (read === null) return null;
    if (timeline.settings().noDates && read.noDatesRows === 0) return read.noneWithoutDates;
    return read.noDatesHint ?? null;
  };
  return (
    <If when={text()}>
      {(line) => (
        <View testID="gantt-hint" class="shrink-0 flex-row items-center gap-2 border-b border-border px-4 py-1.5">
          <Icon name="calendar-x" tone="muted" small />
          <Text class="text-xs text-muted-foreground">{line()}</Text>
        </View>
      )}
    </If>
  );
}

/** The projects to choose from, when there is no current one. */
function ChooseProject(props: { timeline: Timeline; shortcuts: Shortcuts }) {
  const timeline = props.timeline;
  return (
    <View testID="state:choose" class="flex-1 items-center justify-center gap-3 p-4">
      <Icon name="chart-gantt" tone="muted" />
      <Text class="text-center text-[13px] leading-5 text-foreground">
        {timeline.read()?.found === false && timeline.projects().length > 0 ? "This project is not saved. Choose another." : timeline.projects().length > 0 ? "Choose a project to see its timeline." : "No projects are saved yet. Run a sync to load them from Jira."}
      </Text>
      <View class="max-w-md flex-row flex-wrap items-center justify-center gap-2">
        <Each of={timeline.projects()} key={(item) => item.view}>
          {(item) => (
            <Button testID={`choose:${item().view}`} label={`${item().title} (${item().countText})`} onPress={() => timeline.controls.chooseProject(item().view.slice("project:".length))} />
          )}
        </Each>
        <If when={timeline.projects().length === 0}>
          <Button testID="state:action" label={props.shortcuts.labelOf("sync.now")} icon="refresh-cw" onPress={() => props.shortcuts.run("sync.now")} />
        </If>
      </View>
    </View>
  );
}

/** The main area. `layout` gives the width of the panes together, for the choice between a details pane
 * beside the dates and one over them. */
export function GanttMain(props: { timeline: Timeline; issues: Issues; shortcuts: Shortcuts; layout: Layout }) {
  const { timeline, issues, shortcuts } = props;
  effect(() => timeline.setGroupWidth(props.layout.groupWidth()));
  return (
    <View class="relative flex-1">
      <View class="flex-1">
        <Header timeline={timeline} shortcuts={shortcuts} />
        <NoticeRow timeline={timeline} issues={issues} shortcuts={shortcuts} />
        <Banner issues={issues} shortcuts={shortcuts} />
        <FilterChips issues={timeline} shortcuts={shortcuts} />
        <If when={timeline.mode() === "timeline"}>
          <Hint timeline={timeline} />
          <GanttBody timeline={timeline} />
        </If>
        <If when={timeline.mode() === "loading"}>
          <Loading />
        </If>
        <If when={timeline.mode() === "choose"}>
          <ChooseProject timeline={timeline} shortcuts={shortcuts} />
        </If>
        <If when={timeline.mode() === "syncing"}>
          <Syncing issues={issues} />
        </If>
        <If when={timeline.mode() === "error"}>
          <Problem issues={issues} shortcuts={shortcuts} />
        </If>
        <If when={timeline.mode() === "empty"}>
          <Message
            testID="state:empty"
            icon="list-checks"
            text={timeline.read()?.empty?.text ?? ""}
            button={<Button testID="state:action" label={shortcuts.labelOf("sync.now")} onPress={() => shortcuts.run("sync.now")} />}
          />
        </If>
        <If when={timeline.mode() === "noMatches"}>
          <Message
            testID="state:empty"
            icon="list-checks"
            text={timeline.read()?.empty?.text ?? ""}
            button={<Button testID="state:action" label={shortcuts.labelOf("list.filter.clear")} onPress={() => shortcuts.run("list.filter.clear")} />}
          />
        </If>
        <If when={timeline.mode() === "failed"}>
          <Message
            testID="state:failed"
            icon="triangle-alert"
            text={timeline.readError() ?? ""}
            button={<Button testID="state:action" label={shortcuts.labelOf("list.reload")} onPress={() => shortcuts.run("list.reload")} />}
          />
        </If>
      </View>
      <If when={timeline.overlay() && timeline.detailsOpen()}>
        <View testID="details-overlay" class="absolute inset-y-0 right-0 border-l border-border bg-background shadow-lg" style={{ width: OVERLAY_W }} onFocusIn={() => timeline.controls.setOverlayFocus(true)} onFocusOut={() => timeline.controls.setOverlayFocus(false)}>
          <IssueDetails issues={timeline} shortcuts={shortcuts} />
        </View>
      </If>
    </View>
  );
}
