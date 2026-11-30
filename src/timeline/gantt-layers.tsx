// The layers of the date lane that are not part of one row. BEHIND the rows: weekend bands, grid lines and
// the selected row's band. IN FRONT: today's line, the blocker lines and their markers. Every layer
// follows the List's own scroll offset (`timeline.scrollY`, the offset that the List reports, in points),
// not just its first row: a layer is one view moved by `translate`, and its children sit at their row
// number times the row height, so they stay level with the rows between whole rows too.
//
// Nothing in front takes a press. A layer is `box-none`: only its small children that have a tooltip take
// the pointer (a marker, a conflict icon), and the lines take none. So a bar below can always be clicked.

import { Text, View } from "nsh";
import type { WireLine, WireMarker } from "jira";

import { Icon } from "../ui/icon";
import { TextTooltip } from "../ui/text-tooltip";
import { ROW_H } from "./sizes";
import type { Timeline } from "./timeline-state";

/** The box of the date lane: from the end of the name column to the right edge. */
const lane = (timeline: Timeline) => ({ left: timeline.settings().names, right: 0, top: 0, bottom: 0 });

/** Weekend bands (week zoom), grid lines and the selected row's band, behind the rows. */
export function LaneBack(props: { timeline: Timeline }) {
  const timeline = props.timeline;
  const frame = () => timeline.frame();
  /** The selected row's number in an object, so that row 0 is not "nothing". */
  const selected = () => {
    const at = frame()?.selectedRow;
    return at === null || at === undefined ? null : { at };
  };
  return (
    <View testID="lane-back" class="absolute overflow-hidden" style={{ ...lane(timeline), pointerEvents: "none" }}>
      <If when={selected()}>
        {(row) => (
          <View class="absolute left-0 right-0" style={{ top: 0, height: ROW_H, transform: [{ translateY: row().at * ROW_H - timeline.scrollY() }] }}>
            <View testID="lane-selected" class="absolute inset-0 bg-accent" />
          </View>
        )}
      </If>
      <View class="absolute" style={{ left: 0, top: 0, width: frame()?.contentWidth ?? 0, height: "100%", transform: [{ translateX: -timeline.offset() }] }}>
        <Each of={frame()?.weekends ?? []} key={(band) => band.x}>
          {(band) => <View class="absolute bg-muted" style={{ left: band().x, top: 0, width: band().width, height: "100%" }} />}
        </Each>
        <Each of={frame()?.grid ?? []} key={(x) => x}>
          {(x) => <View class="absolute w-px bg-border" style={{ left: x(), top: 0, height: "100%" }} />}
        </Each>
      </View>
    </View>
  );
}

/** One elbow line from the end of a blocker's dates to the start of the blocked issue's: out to the right,
 * down or up to the other row, then along it. Three thin views. It takes no press. */
function Elbow(props: { line: () => WireLine }) {
  const line = () => props.line();
  const y1 = () => line().fromRow * ROW_H + ROW_H / 2;
  const y2 = () => line().toRow * ROW_H + ROW_H / 2;
  const mid = () => line().fromX + 8;
  const tone = () => (line().conflict === null || line().conflict === undefined ? "bg-muted-foreground" : "bg-warning");
  return (
    <View testID={`line:${line().fromKey}:${line().toKey}`} role="image" accessibilityLabel={line().conflict ?? line().text} class="absolute inset-0" style={{ pointerEvents: "none" }}>
      <View class={`absolute h-px ${tone()}`} style={{ left: Math.min(line().fromX, mid()), top: y1(), width: Math.abs(mid() - line().fromX) }} />
      <View class={`absolute w-px ${tone()}`} style={{ left: mid(), top: Math.min(y1(), y2()), height: Math.abs(y2() - y1()) }} />
      <View class={`absolute h-px ${tone()}`} style={{ left: Math.min(mid(), line().toX), top: y2(), width: Math.abs(line().toX - mid()) }} />
      <View class={`absolute size-1.5 rounded-full ${tone()}`} style={{ left: line().toX - 3, top: y2() - 3 }} />
    </View>
  );
}

/** The icon of a date conflict, next to the blocked issue's bar: an icon, a tooltip, and the sentence in the details. */
function Conflict(props: { line: () => WireLine }) {
  return (
    <If when={props.line().conflict}>
      {(text) => (
        <View
          testID={`conflict:${props.line().toKey}`}
          role="image"
          accessibilityLabel={text()}
          tooltip={<TextTooltip text={text()} />}
          class="absolute"
          style={{ left: Math.max(2, props.line().toX - 20), top: props.line().toRow * ROW_H + ROW_H / 2 - 8 }}
        >
          <Icon name="triangle-alert" tone="warning" small />
        </View>
      )}
    </If>
  );
}

/** The marker of a blocker whose other end has no place: the other issue's key, and why. */
function Marker(props: { marker: () => WireMarker; timeline: Timeline }) {
  const marker = () => props.marker();
  return (
    <View
      testID={`marker:${marker().row}:${marker().key}`}
      role="image"
      accessibilityLabel={marker().conflict ?? marker().text}
      tooltip={<TextTooltip text={marker().conflict === null || marker().conflict === undefined ? marker().text : `${marker().text}. ${marker().conflict}`} />}
      class="absolute h-5 flex-row items-center gap-1 rounded-md border border-border bg-popover px-1.5"
      style={{ left: marker().x === null || marker().x === undefined ? props.timeline.offset() + 12 : marker().x! + 4, top: marker().row * ROW_H + ROW_H / 2 - 10 }}
    >
      <Icon name={marker().conflict === null || marker().conflict === undefined ? "link-2" : "triangle-alert"} tone={marker().conflict === null || marker().conflict === undefined ? "muted" : "warning"} small />
      <Text class="text-[11px] tabular-nums text-muted-foreground">{marker().key === "" ? "not saved" : marker().key}</Text>
    </View>
  );
}

/** The words of a row without a bar, and the icon of dates that are outside the dates shown. They sit
 * in front of the rows, above today's line, so the line never crosses them. They follow the List's
 * own scroll offset like the lines and markers do. */
function LaneWords(props: { timeline: Timeline; height: () => number }) {
  const timeline = props.timeline;
  return (
    <View testID="lane-words" class="absolute" style={{ left: 0, top: 0, right: 0, height: props.height(), transform: [{ translateY: -timeline.scrollY() }], pointerEvents: "box-none" }}>
      <Each of={timeline.frame()?.rows ?? []} key={(row) => row.row}>
        {(row) => (
          <>
            <If when={row().shape === "noDates"}>
              <Text testID={`nodates:${row().id}`} class="absolute left-3 bg-background text-xs text-muted-foreground" style={{ top: row().row * ROW_H + ROW_H / 2 - 8 }}>{row().text}</Text>
            </If>
            <If when={row().shape === "invalid"}>
              <View testID={`invalid:${row().id}`} class="absolute left-3 flex-row items-center gap-1 bg-background" style={{ top: row().row * ROW_H + ROW_H / 2 - 8 }}>
                <Icon name="triangle-alert" tone="warning" small />
                <Text class="text-xs text-warning">{row().text}</Text>
              </View>
            </If>
            <If when={row().outOfRange}>
              {(text) => (
                <View
                  testID={`range:${row().id}`}
                  tooltip={<TextTooltip text={text()} />}
                  class="absolute"
                  style={text().startsWith("Dates after") ? { right: 8, top: row().row * ROW_H + ROW_H / 2 - 8 } : { left: 8, top: row().row * ROW_H + ROW_H / 2 - 8 }}
                >
                  <Icon name={text().startsWith("Dates after") ? "arrow-right-to-line" : "arrow-left-to-line"} tone="warning" small />
                </View>
              )}
            </If>
          </>
        )}
      </Each>
    </View>
  );
}

/** Today's line, the blocker lines and the markers, in front of the rows. */
export function LaneFront(props: { timeline: Timeline }) {
  const timeline = props.timeline;
  const frame = () => timeline.frame();
  const height = () => (timeline.rowCount() + 1) * ROW_H;
  return (
    <View testID="lane-front" class="absolute overflow-hidden" style={{ ...lane(timeline), pointerEvents: "box-none" }}>
      <If when={frame()?.todayX}>
        {(x) => (
          <View
            testID="today-line"
            role="image"
            accessibilityLabel="Today"
            class="absolute w-px bg-primary"
            style={{ left: 0, top: 0, height: "100%", transform: [{ translateX: x() - timeline.offset() }], pointerEvents: "none" }}
          />
        )}
      </If>
      <If when={frame()?.todayX}>
        {(x) => (
          <View testID="today-label" class="absolute items-center bg-background px-1" style={{ left: Math.max(2, x() - timeline.offset() - 22), top: 2, width: 44, pointerEvents: "none" }}>
            <Text class="text-[11px] font-medium text-primary">Today</Text>
          </View>
        )}
      </If>
      <LaneWords timeline={timeline} height={height} />
      <If when={frame()?.leftOutText}>
        {(text) => (
          <View testID="left-out" role="group" accessibilityLabel={text()} class="absolute bottom-2 right-3 flex-row items-center gap-1 rounded-md border border-border bg-popover px-2 py-1" style={{ pointerEvents: "none" }}>
            <Icon name="link-2" tone="muted" small />
            <Text class="text-[11px] text-muted-foreground">{text()}</Text>
          </View>
        )}
      </If>
      <View
        testID="lane-lines"
        class="absolute"
        style={{ left: 0, top: 0, width: frame()?.contentWidth ?? 0, height: height(), transform: [{ translateX: -timeline.offset() }, { translateY: -timeline.scrollY() }], pointerEvents: "box-none" }}
      >
        <Each of={frame()?.lines ?? []} key={(line) => `${line.fromRow}:${line.toRow}:${line.fromKey}:${line.toKey}`}>
          {(line) => (
            <>
              <Elbow line={line} />
              <Conflict line={line} />
            </>
          )}
        </Each>
        <Each of={frame()?.markers ?? []} key={(marker) => `${marker.row}:${marker.key}:${marker.reason}`}>
          {(marker) => <Marker marker={marker} timeline={timeline} />}
        </Each>
      </View>
    </View>
  );
}

/** The date headings, fixed at the top of the lane. They move sideways with the dates and never scroll up or down. */
export function Headings(props: { timeline: Timeline }) {
  const timeline = props.timeline;
  const frame = () => timeline.frame();
  return (
    <View testID="headings" class="shrink-0 flex-row border-b border-border" style={{ height: 32 }}>
      <View class="shrink-0 justify-center border-r border-border pl-3" style={{ width: timeline.settings().names }}>
        <Text class="text-xs font-medium text-muted-foreground">Issue</Text>
      </View>
      <View class="flex-1 overflow-hidden">
        <View class="absolute" style={{ left: 0, top: 0, width: frame()?.contentWidth ?? 0, height: 32, transform: [{ translateX: -timeline.offset() }] }}>
          <Each of={frame()?.headings ?? []} key={(heading) => heading.x}>
            {(heading) => (
              <View class="absolute justify-center border-l border-border pl-2" style={{ left: heading().x, top: 0, width: heading().width, height: 32 }}>
                <Text class="text-xs tabular-nums text-muted-foreground">{heading().label}</Text>
              </View>
            )}
          </Each>
        </View>
      </View>
    </View>
  );
}
