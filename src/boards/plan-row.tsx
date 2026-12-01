// One item of the Planning list: a group header, a person's heading, an issue row or the sentence of an empty group. An item keeps no state: a `List`
// gives one component other items as it scrolls, so every binding reads `props.id()` through `planning.itemOf` (Rust's memory),
// and the selection is read by ID.

import { Image, Text, View } from "nsh";
import type { BoardGroup, BoardRow, PersonHeading } from "jira";

import chevron from "../../assets/icons/chevron-right.svg";
import { spokenName } from "../fields/fields";
import { Markers } from "../issues/markers";
import { Icon } from "../ui/icon";
import { StatusIcon } from "../ui/status-icon";
import type { Planning } from "./planning-state";
import { PLAN_H } from "./sizes";

type Props = { id: () => string; planning: Planning };

function Header(props: Props & { group: () => BoardGroup }) {
  const selected = () => props.planning.selectedId() === props.id();
  return (
    <View
      testID={`row:${props.id()}`}
      role="treeitem"
      accessibilityLabel={props.group().name}
      accessibilityLevel={1}
      accessibilityState={{ selected: selected(), expanded: !props.group().collapsed }}
      class="flex-row items-center gap-2 border-b border-border bg-muted px-4"
      classList={{ "bg-accent": selected() }}
      style={{ height: PLAN_H }}
      onPress={() => props.planning.select(props.id())}
    >
      <If when={selected()}>
        <View class="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      </If>
      <View testID={`arrow:${props.id()}`} class="size-5 items-center justify-center" role="button" accessibilityLabel={props.group().collapsed ? "Open" : "Close"} onPress={() => props.planning.toggleByArrow(props.id())}>
        <Image src={chevron} accessibilityElementsHidden class="size-3.5 tint-muted-foreground" style={{ transform: [{ rotate: props.group().collapsed ? "0deg" : "90deg" }] }} />
      </View>
      <Text class="text-[13px] font-medium text-foreground">{props.group().title}</Text>
      <Text class="flex-1 truncate text-xs tabular-nums text-muted-foreground">{props.group().metaText}</Text>
      <Text testID={`points:${props.id()}`} class="shrink-0 text-xs tabular-nums text-muted-foreground">{props.group().pointsText}</Text>
    </View>
  );
}

/** The heading of one person inside a sprint or the backlog (story 7.6). It cannot be selected: a press does nothing. */
function Person(props: Props & { person: () => PersonHeading }) {
  return (
    <View testID={`row:${props.id()}`} role="treeitem" accessibilityLabel={props.person().name} accessibilityLevel={2} class="flex-row items-center gap-2 px-4" style={{ height: PLAN_H }}>
      <Icon name="user" tone="muted" small />
      <Text class="min-w-0 shrink truncate text-xs font-medium text-foreground">{props.person().title}</Text>
      <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">{String(props.person().count)}</Text>
    </View>
  );
}

/** An issue row. It is one level lower while the rows on screen are under people. */
function Issue(props: Props & { row: () => BoardRow }) {
  const selected = () => props.planning.selectedId() === props.id();
  const chosen = () => props.planning.isSelected(props.id());
  const named = () => {
    const words = props.row().fields;
    return spokenName(props.row().name, props.planning.display.shown(), { assignee: words.assigneeSpoken, due: words.dueSpoken, labels: words.labelsSpoken });
  };
  const label = () => (chosen() ? `${named()} Selected for the move.` : named());
  const toggle = () => {
    props.planning.select(props.id());
    props.planning.toggleSelect();
  };
  return (
    <View
      testID={`row:${props.id()}`}
      role="treeitem"
      accessibilityLabel={label()}
      accessibilityLevel={props.planning.rankOff() === null ? 2 : 3}
      accessibilityState={{ selected: selected() || chosen() }}
      class="flex-row items-center gap-2 px-4"
      classList={{ "bg-accent": selected(), "hover:bg-accent/50": !selected(), "opacity-60": props.row().unavailable }}
      style={{ height: PLAN_H }}
      onPress={() => props.planning.select(props.id())}
    >
      <If when={selected()}>
        <View class="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      </If>
      <If when={!props.row().unavailable}>
        <View
          testID={`select:${props.id()}`}
          role="checkbox"
          accessibilityLabel={chosen() ? "Remove this row from the move" : "Add this row to the move"}
          accessibilityState={{ selected: chosen() }}
          class="size-5 items-center justify-center rounded-sm border border-border"
          classList={{ "border-primary": chosen() }}
          onPress={toggle}
        >
          <If when={chosen()}>
            <Icon name="check" small />
          </If>
        </View>
      </If>
      <If when={props.row().unavailable} else={<StatusIcon kind={props.row().statusKind} />}>
        <Icon name="circle-question-mark" tone="muted" />
      </If>
      <Text class="w-20 shrink-0 text-xs tabular-nums text-muted-foreground">{props.row().key}</Text>
      <Text testID={`title:${props.id()}`} class="flex-1 truncate text-[13px] text-foreground">{props.row().moveNote === null || props.row().moveNote === undefined ? props.row().title : `${props.row().title} (${props.row().moveNote})`}</Text>
      <Markers row={props.row} fixedSlot={false} />
      <If when={props.planning.epicsShown()}>
        <Text class="w-40 shrink-0 truncate text-xs text-muted-foreground">{props.row().epic}</Text>
      </If>
      <If when={props.planning.columns().assignee}>
        <Text testID={`assignee:${props.id()}`} class="w-26 shrink-0 truncate text-xs text-muted-foreground">{props.row().fields.assignee}</Text>
      </If>
      <If when={props.planning.columns().due}>
        <Text testID={`due:${props.id()}`} class="w-26 shrink-0 truncate text-xs tabular-nums text-muted-foreground">{props.row().fields.due}</Text>
      </If>
      <If when={props.planning.columns().labels}>
        <Text testID={`labels:${props.id()}`} class="w-28 shrink-0 truncate text-xs text-muted-foreground">{props.row().fields.labels}</Text>
      </If>
      <Text testID={`estimate:${props.id()}`} classList={{ "w-28": props.planning.epicsShown() }} class="shrink-0 text-right text-xs tabular-nums text-muted-foreground">{props.row().points ?? ""}</Text>
    </View>
  );
}

/** One item. It draws nothing until Rust's memory has it. */
export function PlanItemView(props: Props) {
  const item = () => props.planning.itemOf(props.id());
  return (
    <If when={item()}>
      {(now) => (
        <>
          <If when={now().group}>{(group) => <Header id={props.id} planning={props.planning} group={group} />}</If>
          <If when={now().person}>{(person) => <Person id={props.id} planning={props.planning} person={person} />}</If>
          <If when={now().row}>{(row) => <Issue id={props.id} planning={props.planning} row={row} />}</If>
          <If when={now().text}>
            {(text) => (
              <View testID={`empty:${props.id()}`} class="flex-row items-center px-4" style={{ height: PLAN_H }}>
                <Text class="pl-7 text-xs text-muted-foreground">{text()}</Text>
              </View>
            )}
          </If>
        </>
      )}
    </If>
  );
}
