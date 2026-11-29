// One row: the name column, which stays in place, and the date lane. In the `views` approach the
// lane's bars are views that move with one shared horizontal offset; in the `canvas` approach the
// lane is empty and the canvas layer draws it. A row keeps no state: it reads the open rows and the
// drawing by the row's issue ID, because a `List` reuses one cell for other issues.

import { Image, Text, View, token } from "nsh";
import type { DrawRow, Row } from "timeline-native";

import chevron from "./icons/chevron.svg";
import warning from "./icons/warning.svg";
import { closeRow, openRow, select } from "./actions";
import { ISSUE_W, ROW_H, START_LINE } from "./metrics";
import { approach, drawById, frame, offset, openRows, selectedId } from "./state";

/** The status category token of a bar. Never a fixed color. */
const BAR_TOKEN = {
  todo: "status-todo",
  progress: "status-progress",
  done: "status-done",
} as const;

function barColor(category: string): string {
  const name = category === "progress" || category === "done" ? category : "todo";
  return token(BAR_TOKEN[name]);
}

/** The arrow of a row with children. A press opens or closes it and leaves the selection. */
function Arrow(props: { id: string; hasChildren: boolean }) {
  const open = () => openRows().has(props.id);
  return (
    <View
      class="h-5 w-5 items-center justify-center"
      role={props.hasChildren ? "button" : undefined}
      accessibilityLabel={props.hasChildren ? (open() ? "Close" : "Open") : undefined}
      onPress={() => {
        if (!props.hasChildren) return;
        if (open()) closeRow(props.id);
        else openRow(props.id);
      }}
    >
      <If when={props.hasChildren}>
        <Image
          src={chevron}
          style={{
            width: 14,
            height: 14,
            tintColor: token("muted-foreground"),
            transform: [{ rotate: open() ? "90deg" : "0deg" }],
          }}
        />
      </If>
    </View>
  );
}

/** A bar, a diamond, a start marker or a calculated bracket, in views, in the lane's content. */
function Bar(props: { row: () => Row; drawing: () => DrawRow }) {
  const d = () => props.drawing();
  const color = () => barColor(props.row().statusCategory);
  const warnX = () => (d().kind === "bar" || d().kind === "calculated" ? d().x + d().width + 3 : d().x + 8);
  return (
    <View class="absolute inset-0">
      <If when={d().kind === "bar"}>
        <View
          class="absolute rounded"
          style={{
            left: d().x,
            top: 9,
            width: Math.max(d().width, 2),
            height: 18,
            backgroundColor: color(),
          }}
        />
      </If>
      <If when={d().kind === "calculated"}>
        <View
          class="absolute"
          style={{
            left: d().x,
            top: 13,
            width: Math.max(d().width, 2),
            height: 10,
            borderWidth: 1,
            borderColor: token("muted-foreground"),
            borderRadius: 3,
          }}
        />
      </If>
      <If when={d().kind === "due"}>
        <View
          class="absolute"
          style={{
            left: d().x - 5,
            top: 12,
            width: 10,
            height: 10,
            borderRadius: 2,
            backgroundColor: color(),
            transform: [{ rotate: "45deg" }],
          }}
        />
      </If>
      <If when={d().kind === "start"}>
        <View
          class="absolute"
          style={{
            left: d().x,
            top: 12,
            width: 8,
            height: 12,
            borderRadius: 2,
            backgroundColor: color(),
          }}
        />
        <View
          class="absolute"
          style={{
            left: d().x + 8,
            top: 17,
            width: START_LINE,
            height: 2,
            backgroundColor: color(),
            opacity: 0.4,
          }}
        />
      </If>
      <If when={d().overdue}>
        <Image
          src={warning}
          style={{ position: "absolute", left: warnX(), top: 11, width: 12, height: 12, tintColor: token("warning") }}
        />
      </If>
    </View>
  );
}

/** The bars of one row, in the lane's content points, moved by the shared horizontal offset. */
function LaneBars(props: { row: () => Row; drawing: () => DrawRow | undefined }) {
  return (
    <View
      class="absolute"
      testID={`bar-${props.row().id}`}
      style={{
        left: 0,
        top: 0,
        width: frame().contentWidth,
        height: ROW_H,
        transform: [{ translateX: -offset() }],
      }}
    >
      <If when={props.drawing() !== undefined}>
        <Bar row={props.row} drawing={() => props.drawing() as DrawRow} />
      </If>
    </View>
  );
}

/** One row of the timeline: a name that stays, and a clipped lane. */
export function RowView(props: { item: () => Row }) {
  const row = () => props.item();
  const selected = () => selectedId() === row().id;
  const drawing = () => drawById().get(row().id);
  const indent = () => Math.min(row().level, 4) * 16;
  const showsText = () => (drawing()?.text ?? "") !== "";
  return (
    <View
      class="flex-row items-center"
      style={{ height: ROW_H }}
      testID={`row-${row().id}`}
      role="treeitem"
      accessibilityLabel={row().accessibleName}
      accessibilityLevel={row().level + 1}
      accessibilityState={{
        selected: selected(),
        expanded: row().hasChildren ? openRows().has(row().id) : undefined,
      }}
      onPress={() => select(row().id)}
    >
      <View
        class="h-full flex-row items-center gap-2 border-r border-border px-4"
        style={{ width: ISSUE_W, flexShrink: 0 }}
        classList={{ "bg-accent": selected(), "hover:bg-accent/50": !selected() }}
      >
        <View style={{ width: indent(), flexShrink: 0 }} />
        <Arrow id={row().id} hasChildren={row().hasChildren} />
        <Text class="w-20 text-xs text-muted-foreground tabular-nums" style={{ flexShrink: 0 }}>
          {row().key}
        </Text>
        <Text class="flex-1 truncate text-sm text-foreground">{row().title}</Text>
        <If when={drawing()?.overdue === true}>
          <Image src={warning} style={{ width: 12, height: 12, tintColor: token("warning") }} />
        </If>
      </View>
      <View class="relative h-full flex-1 overflow-hidden" style={{ height: ROW_H }}>
        <If when={approach() === "views"}>
          <LaneBars row={row} drawing={drawing} />
        </If>
        <If when={showsText()}>
          <Text
            class="absolute left-2 text-xs"
            classList={{ "text-warning": drawing()?.warning === true, "text-muted-foreground": drawing()?.warning !== true }}
            style={{ top: 9 }}
          >
            {drawing()?.text ?? ""}
          </Text>
        </If>
      </View>
    </View>
  );
}
