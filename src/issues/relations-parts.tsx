// The relationships in the details pane: a title for each section, a title for each group of "Other
// links", and one row for each issue. Each is a row of the pane's `List`, so only the rows near the
// viewport exist. Rust made every row and every text (`ext/jira/src/relations.rs`): this file draws them. The
// entry with the cursor has a fill and a bar at its left edge (shape, not colour alone). The cursor
// shows only while the relationships have the keyboard focus.

import { Text, View } from "nsh";
import type { RelEntry, RelRow } from "jira";

import { Icon } from "../ui/icon";
import { StatusIcon } from "../ui/status-icon";
import { TextTooltip } from "../ui/text-tooltip";
import type { Shown } from "./relations-state";

function SectionTitle(props: { row: () => RelRow }) {
  return (
    <View testID={`rel:${props.row().id}`} class="gap-0.5 px-4 pt-3">
      <View class="flex-row items-baseline gap-2">
        <Text role="header" accessibilityLevel={2} class="text-[13px] font-medium text-foreground">{props.row().text}</Text>
        <If when={props.row().countText}>
          {(count) => (
            <View tooltip={<TextTooltip text={props.row().countTip ?? ""} />}>
              <Text class="text-xs tabular-nums text-muted-foreground">{count()}</Text>
            </View>
          )}
        </If>
      </View>
      <If when={props.row().summary}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
      <If when={props.row().note}>
        {(text) => (
          <View class="flex-row items-start gap-2">
            <Icon name="triangle-alert" tone="warning" />
            <Text class="flex-1 text-xs leading-4 text-muted-foreground">{text()}</Text>
          </View>
        )}
      </If>
    </View>
  );
}

function GroupTitle(props: { row: () => RelRow }) {
  return (
    <View testID={`rel:${props.row().id}`} class="px-4 pt-2">
      <Text class="text-xs font-medium text-muted-foreground">{props.row().text}</Text>
    </View>
  );
}

function Entry(props: { entry: () => RelEntry; shown: Shown }) {
  const active = () => props.shown.focused() && props.shown.active() === props.entry().entryId;
  return (
    <View
      testID={`rel:${props.entry().entryId}`}
      role="button"
      accessibilityLabel={props.entry().name}
      accessibilityState={{ selected: active() }}
      class="mx-2 gap-0.5 rounded-md px-2 py-1.5"
      classList={{ "bg-accent": active(), "hover:bg-accent/50": !active() }}
      onPress={() => props.shown.openEntry(props.entry())}
    >
      <If when={active()}>
        <View class="absolute inset-y-1 left-0 w-0.5 bg-primary" />
      </If>
      <View class="flex-row items-center gap-2">
        <StatusIcon kind={props.entry().statusKind} />
        <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">{props.entry().key}</Text>
        <Text class="flex-1 truncate text-[13px] text-foreground">{props.entry().title}</Text>
        <If when={props.entry().countText}>
          {(count) => (
            <View tooltip={<TextTooltip text={props.entry().countTip ?? ""} />} class="shrink-0">
              <Text class="text-xs tabular-nums text-muted-foreground">{count()}</Text>
            </View>
          )}
        </If>
      </View>
      <View class="flex-row flex-wrap gap-x-2 pl-[22px]">
        <Text class="text-xs text-muted-foreground">{props.entry().statusName}</Text>
        <If when={props.entry().stateText}>{(text) => <Text testID={`rel:${props.entry().entryId}:state`} class="text-xs font-medium text-foreground">{text()}</Text>}</If>
      </View>
      <View class="gap-0.5 pl-[22px]">
        <If when={props.entry().notSavedText}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <If when={props.entry().linkDataText}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <If when={props.entry().note}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
      </View>
    </View>
  );
}

/** One row of the relationships. */
export function RelationsRow(props: { row: () => RelRow; shown: Shown }) {
  return (
    <View>
      <If when={props.row().kind === "section"}>
        <SectionTitle row={props.row} />
      </If>
      <If when={props.row().kind === "group"}>
        <GroupTitle row={props.row} />
      </If>
      <If when={props.row().kind === "entry" ? props.row().entry : null}>{(entry) => <Entry entry={entry} shown={props.shown} />}</If>
    </View>
  );
}
