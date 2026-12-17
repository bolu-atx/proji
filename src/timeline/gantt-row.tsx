// One row of the timeline: the name column, which stays in place, and the date lane. A row keeps no
// state: a `List` gives one row component other rows as it scrolls, so every binding reads the frame by
// the row's NUMBER (the key of the list), and the selection by issue ID. The bars are views inside the
// lane. They move with one shared horizontal offset, and with the List's own vertical scroll, so they can
// never come apart from the names.

import { Image, Text, View } from "nsh";
import type { WireRow } from "jira";

import chevron from "../../assets/icons/chevron-right.svg";
import { Icon } from "../ui/icon";
import { StatusIcon } from "../ui/status-icon";
import { TextTooltip } from "../ui/text-tooltip";
import { BAR_H, BAR_TOP, ROW_H } from "./sizes";
import type { Timeline } from "./timeline-state";

// Class names are written out so that `nsh build` can check them. Bars use the status tokens. The shape
// and the status icon in the name column say the same, so color is not the only sign.
const FILL = {
  todo: "bg-status-todo",
  progress: "bg-status-progress",
  done: "bg-status-done",
  unknown: "bg-muted-foreground",
} as const;

type Props = { row: () => WireRow; timeline: Timeline };

/** The arrow of a parent. A press opens or closes it. A row that cannot open leaves the room empty. */
function Arrow(props: Props) {
  return (
    <View
      testID={`arrow:${props.row().id}`}
      class="size-5 shrink-0 items-center justify-center"
      role={props.row().canOpen ? "button" : undefined}
      accessibilityLabel={props.row().canOpen ? (props.row().open ? "Close" : "Open") : undefined}
      onPress={props.row().canOpen ? () => props.timeline.toggleByArrow(props.row().id) : undefined}
    >
      <If when={props.row().canOpen}>
        <Image src={chevron} accessibilityElementsHidden class="size-3.5 tint-muted-foreground" style={{ transform: [{ rotate: props.row().open ? "90deg" : "0deg" }] }} />
      </If>
    </View>
  );
}

function NameCell(props: Props) {
  const selected = () => props.row().selected;
  return (
    <View
      testID={`name:${props.row().id}`}
      class="shrink-0 flex-row items-center gap-1 border-r border-border pl-3 pr-2"
      classList={{ "bg-accent": selected(), "hover:bg-accent/50": !selected(), "opacity-60": props.row().dimmed }}
      style={{ width: props.timeline.settings().names, height: ROW_H }}
    >
      <If when={selected()}>
        <View class="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      </If>
      <View style={{ width: props.row().indent }} class="shrink-0" />
      <Arrow row={props.row} timeline={props.timeline} />
      <If when={props.row().levelText}>{(text) => <Text class="text-[11px] tabular-nums text-muted-foreground">{text()}</Text>}</If>
      <StatusIcon kind={props.row().statusKind} />
      <Text class="w-[72px] shrink-0 text-xs tabular-nums text-muted-foreground">{props.row().key}</Text>
      <View class="flex-1" tooltip={<TextTooltip testID={`title-tip:${props.row().id}`} text={`${props.row().key} ${props.row().title}`} />}>
        <Text class={`truncate text-[13px] text-foreground ${props.row().canOpen ? "font-medium" : ""}`}>{props.row().title}</Text>
      </View>
      <If when={props.row().treeWarning}>
        {(warning) => (
          <View tooltip={<TextTooltip text={warning()} />} class="shrink-0">
            <Icon name="triangle-alert" tone="warning" small />
          </View>
        )}
      </If>
      <If when={props.row().countText}>
        {(count) => (
          <View tooltip={<TextTooltip text={props.row().countTip ?? ""} />} class="shrink-0">
            <Text class="text-xs tabular-nums text-muted-foreground">{count()}</Text>
          </View>
        )}
      </If>
    </View>
  );
}

/** The bar, diamond, start marker or bracket of a row, and the icons after it, in content points. */
function Shape(props: Props) {
  const row = () => props.row();
  const after = () => row().x + Math.max(row().width, row().shape === "dueOnly" ? 8 : 12) + 6;
  return (
    <>
      <If when={row().shape === "bar"}>
        <View
          testID={`bar:${row().id}`}
          tooltip={<TextTooltip text={row().name} />}
          class={`absolute overflow-hidden rounded-sm ${row().progress === null ? FILL[row().statusKind] : "bg-muted"}`}
          style={{ left: row().x, top: BAR_TOP, width: Math.max(row().width, 3), height: BAR_H }}
        >
          <If when={row().progress}>
            {(share) => <View testID={`fill:${row().id}`} class={`absolute inset-y-0 left-0 ${FILL[row().statusKind]}`} style={{ width: Math.max(row().width, 3) * share() }} />}
          </If>
        </View>
      </If>
      <If when={row().shape === "calculated"}>
        <View
          testID={`bracket:${row().id}`}
          tooltip={<TextTooltip text={`${row().text}. ${row().calculatedTip ?? ""}`} />}
          class="absolute overflow-hidden rounded-sm border border-muted-foreground"
          style={{ left: row().x, top: ROW_H / 2 - 4, width: Math.max(row().width, 3), height: 8 }}
        >
          <If when={row().progress}>
            {(share) => <View testID={`fill:${row().id}`} class="absolute inset-y-0 left-0 bg-muted-foreground" style={{ width: Math.max(row().width, 3) * share() }} />}
          </If>
        </View>
      </If>
      <If when={row().shape === "dueOnly"}>
        <View
          testID={`diamond:${row().id}`}
          tooltip={<TextTooltip text={row().name} />}
          class={`absolute rounded-sm ${FILL[row().statusKind]}`}
          style={{ left: row().x - 6, top: ROW_H / 2 - 6, width: 12, height: 12, transform: [{ rotate: "45deg" }] }}
        />
      </If>
      <If when={row().shape === "startOnly"}>
        <View
          testID={`start:${row().id}`}
          tooltip={<TextTooltip text={row().name} />}
          class={`absolute rounded-sm ${FILL[row().statusKind]}`}
          style={{ left: row().x, top: ROW_H / 2 - 7, width: 6, height: 14 }}
        />
        <View class={`absolute h-0.5 w-12 opacity-40 ${FILL[row().statusKind]}`} style={{ left: row().x + 6, top: ROW_H / 2 - 1 }} />
      </If>
      <If when={row().shape === "bar" || row().shape === "calculated" || row().shape === "dueOnly" || row().shape === "startOnly"}>
        <View class="absolute flex-row items-center gap-1" style={{ left: after(), top: ROW_H / 2 - 8, height: 16 }}>
          <If when={row().progressText}>
            {(text) => (
              <View testID={`percent:${row().id}`} tooltip={<TextTooltip text={row().progressTip ?? ""} />}>
                <Text class="text-xs tabular-nums text-muted-foreground">{text()}</Text>
              </View>
            )}
          </If>
          <If when={row().overdueTip}>
            {(tip) => (
              <View testID={`overdue:${row().id}`} tooltip={<TextTooltip text={tip()} />}>
                <Icon name="clock" tone="warning" small />
              </View>
            )}
          </If>
          <If when={row().outsideTip}>
            {(tip) => (
              <View testID={`outside:${row().id}`} tooltip={<TextTooltip text={tip()} />}>
                <Icon name="triangle-alert" tone="warning" small />
              </View>
            )}
          </If>
        </View>
      </If>
    </>
  );
}

/** The icon of dates that are outside the dates shown. It does not move sideways. */
function OutOfRange(props: Props) {
  return (
    <If when={props.row().outOfRange}>
      {(text) => (
        <View
          testID={`range:${props.row().id}`}
          tooltip={<TextTooltip text={text()} />}
          class="absolute"
          style={text().startsWith("Dates after") ? { right: 8, top: ROW_H / 2 - 8 } : { left: 8, top: ROW_H / 2 - 8 }}
        >
          <Icon name={text().startsWith("Dates after") ? "arrow-right-to-line" : "arrow-left-to-line"} tone="warning" small />
        </View>
      )}
    </If>
  );
}

/** One row of the `List`. `at` is the row's number. */
export function GanttRow(props: { at: () => number; timeline: Timeline }) {
  const timeline = props.timeline;
  const row = () => timeline.rowAt(props.at());
  return (
    <View style={{ height: ROW_H }}>
      <If when={row()}>
        {(shown) => (
          <View
            testID={`row:${shown().id}`}
            role="treeitem"
            accessibilityLabel={shown().name}
            accessibilityLevel={shown().level}
            accessibilityState={{ selected: shown().selected, expanded: shown().canOpen ? shown().open : undefined }}
            class="flex-row"
            style={{ height: ROW_H }}
            onPress={() => timeline.select(shown().id)}
          >
            <NameCell row={shown} timeline={timeline} />
            <View class="flex-1 overflow-hidden" style={{ height: ROW_H }}>
              <View class="absolute" style={{ left: 0, top: 0, width: timeline.frame()?.contentWidth ?? 0, height: ROW_H, transform: [{ translateX: -timeline.offset() }] }}>
                <Shape row={shown} timeline={timeline} />
              </View>
              <OutOfRange row={shown} timeline={timeline} />
            </View>
          </View>
        )}
      </If>
    </View>
  );
}
