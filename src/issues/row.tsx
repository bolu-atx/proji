// One row of the list: an issue or a status group header. A row keeps no state. A `List` gives one
// row component other rows as it scrolls, so every binding reads `props.row()`, and the selection
// and the layout are read by ID from the state.

import { Image, Text, View } from "nsh";

import type { ViewRow } from "jira";

import chevron from "../../assets/icons/chevron-right.svg";
import { spokenName } from "../fields/fields";
import { Icon } from "../ui/icon";
import { StatusIcon } from "../ui/status-icon";
import { TextTooltip } from "../ui/text-tooltip";
import type { Issues } from "./issues-state";
import { Markers } from "./markers";
import { HEADER_H, ROW_H } from "./sizes";

type RowProps = { row: () => ViewRow; issues: Issues };

/** The arrow of a parent or group. A press opens or closes it. A row that cannot open leaves the
 * same room empty, so keys line up. */
function Arrow(props: RowProps) {
  return (
    <View
      testID={`arrow:${props.row().id}`}
      class="size-5 items-center justify-center"
      role={props.row().canOpen ? "button" : undefined}
      accessibilityLabel={props.row().canOpen ? (props.row().open ? "Close" : "Open") : undefined}
      onPress={props.row().canOpen ? () => props.issues.toggleByArrow(props.row().id) : undefined}
    >
      <If when={props.row().canOpen}>
        <Image
          src={chevron}
          accessibilityElementsHidden
          class="size-3.5 tint-muted-foreground"
          style={{ transform: [{ rotate: props.row().open ? "90deg" : "0deg" }] }}
        />
      </If>
    </View>
  );
}

/** The tree's indent, the arrow and, below the indent's last level, the level number. */
function TreeLead(props: RowProps) {
  return (
    <View class="flex-row items-center gap-1">
      <View style={{ width: props.row().indent }} />
      <Arrow row={props.row} issues={props.issues} />
      <If when={props.row().levelText}>{(text) => <Text class="text-[11px] tabular-nums text-muted-foreground">{text()}</Text>}</If>
    </View>
  );
}

function Key(props: RowProps) {
  return <Text class="shrink-0 text-xs tabular-nums text-muted-foreground" classList={{ "w-20": !props.issues.tight(), "min-w-16": props.issues.tight() }}>{props.row().key}</Text>;
}

function Label(props: { text: string }) {
  return (
    <View class="h-5 min-w-0 shrink justify-center rounded-full border border-input px-2">
      <Text class="truncate text-[11px] text-muted-foreground">{props.text}</Text>
    </View>
  );
}

function IssueRow(props: RowProps) {
  const selected = () => props.issues.selectedId() === props.row().id;
  const tree = () => props.issues.layout() === "tree";
  /** A column that a person added shows: then the title keeps at least some room. */
  const added = () => props.issues.columns().assignee || props.issues.columns().due;
  return (
    <View
      testID={`row:${props.row().id}`}
      role="treeitem"
      accessibilityLabel={spokenName(props.row().name, props.issues.display.shown(), { assignee: props.row().assigneeSpoken, due: props.row().dueSpoken, pulls: props.row().pulls?.tip })}
      accessibilityLevel={props.row().level}
      accessibilityState={{ selected: selected(), expanded: props.row().canOpen ? props.row().open : undefined }}
      class="flex-row items-center"
      classList={{ "gap-2 px-4": !props.issues.tight(), "gap-1 px-2": props.issues.tight(), "bg-accent": selected(), "hover:bg-accent/50": !selected(), "opacity-60": props.row().dimmed }}
      style={{ height: ROW_H }}
      onPress={() => props.issues.select(props.row().id)}
    >
      <If when={selected()}>
        <View class="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      </If>
      <If when={tree()}>
        <TreeLead row={props.row} issues={props.issues} />
      </If>
      <If when={!tree()}>
        <Key row={props.row} issues={props.issues} />
      </If>
      <StatusIcon kind={props.row().statusKind} />
      <If when={tree()}>
        <Key row={props.row} issues={props.issues} />
      </If>
      <Text testID={`title:${props.row().id}`} class={`flex-1 truncate text-[13px] text-foreground ${props.row().canOpen ? "font-medium" : ""}`} classList={{ "min-w-24": added() }}>{props.row().title}</Text>
      <If when={props.row().warning}>
        {(warning) => (
          <View class="shrink-0 flex-row items-center gap-1">
            <Icon name="triangle-alert" tone="warning" small />
            <Text class="text-xs text-warning">{warning()}</Text>
          </View>
        )}
      </If>
      <If when={props.row().listParent}>{(key) => <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">{key()}</Text>}</If>
      <If when={props.row().countText}>
        {(count) => (
          <View tooltip={<TextTooltip text={props.row().countTip ?? ""} />} class="shrink-0">
            <Text class="text-xs tabular-nums text-muted-foreground">{count()}</Text>
          </View>
        )}
      </If>
      <If when={props.issues.columns().labels}>
        {/* Beside an added column, the labels keep to their own column and give way, so that they never take the title's room. */}
        <View testID={`label-column:${props.row().id}`} class="flex-row items-center justify-end gap-1" classList={{ "shrink-0": !added(), "w-28 min-w-0 shrink overflow-hidden": added() }}>
          <Each of={props.row().labels} key={(label) => label}>
            {(label) => <Label text={label()} />}
          </Each>
          <If when={props.row().labelsNote !== ""}>
            <Text testID={`labels-note:${props.row().id}`} class="min-w-0 truncate text-[11px] text-muted-foreground">{props.row().labelsNote}</Text>
          </If>
        </View>
      </If>
      <Markers row={props.row} fixedSlot={!props.issues.tight()} pulls={props.issues.columns().pulls ? props.row().pulls : null} />
      <If when={props.issues.columns().assignee}>
        <Text testID={`assignee:${props.row().id}`} class="w-26 shrink-0 truncate text-xs text-muted-foreground">{props.row().assigneeText}</Text>
      </If>
      <If when={props.issues.columns().due}>
        <Text testID={`due:${props.row().id}`} class="w-26 shrink-0 truncate text-right text-xs tabular-nums text-muted-foreground">{props.row().dueColumn}</Text>
      </If>
      <Text testID={`date:${props.row().id}`} class="shrink-0 text-right text-xs tabular-nums text-muted-foreground" classList={{ "w-24": !props.issues.tight() }}>{props.row().dateText}</Text>
    </View>
  );
}

function GroupRow(props: RowProps) {
  const selected = () => props.issues.selectedId() === props.row().id;
  return (
    <View
      testID={`row:${props.row().id}`}
      role="treeitem"
      accessibilityLabel={props.row().name}
      accessibilityLevel={1}
      accessibilityState={{ selected: selected(), expanded: props.row().open }}
      class="flex-row items-center gap-2 border-b border-border bg-muted px-4"
      classList={{ "bg-accent": selected() }}
      style={{ height: HEADER_H }}
      onPress={() => props.issues.select(props.row().id)}
    >
      <If when={selected()}>
        <View class="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      </If>
      <Arrow row={props.row} issues={props.issues} />
      <If when={props.row().icon}>
        <StatusIcon kind={props.row().statusKind} />
      </If>
      <Text class="text-[13px] font-medium text-foreground">{props.row().title}</Text>
      <Text class="text-xs tabular-nums text-muted-foreground">{props.row().countText ?? ""}</Text>
    </View>
  );
}

/** One row of either layout. */
export function RowContent(props: RowProps) {
  return (
    <If when={props.row().kind === "group"} else={<IssueRow row={props.row} issues={props.issues} />}>
      <GroupRow row={props.row} issues={props.issues} />
    </If>
  );
}
