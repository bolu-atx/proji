// The date lane's shared layers: the grid and weekend bands behind the rows, the canvas bars of the
// `canvas` approach, and today's line, blocker lines and markers in front. None of them takes a
// press, so the list below keeps its clicks and its scrolling.

import { Canvas, Image, Text, View, token } from "nsh";
import type { CanvasRenderingContext2D } from "nsh";
import type { Block, DrawRow, Marker } from "timeline-native";

import outside from "./icons/outside.svg";

import { ISSUE_W, ROW_H, START_LINE } from "./metrics";
import { frame, laneWidth, offset, rowTop } from "./state";

/** The layer's box: the date lane, from the issue column to the right edge. */
const LANE = { left: ISSUE_W, right: 0, top: 0, bottom: 0 } as const;

/** The weekend bands, the grid lines and the selected row's band, behind the rows. */
export function LaneBackground() {
  return (
    <View class="absolute overflow-hidden" style={{ ...LANE, pointerEvents: "none" }} testID="lane-background">
      <If when={frame().selectedRow !== null}>
        <View
          class="absolute left-0 right-0 bg-accent"
          testID="lane-selected"
          style={{
            top: rowTop(frame().selectedRow!),
            height: ROW_H,
          }}
        />
      </If>
      <View
        class="absolute"
        style={{ left: -offset(), top: 0, width: frame().contentWidth, height: "100%" }}
      >
        <Each of={frame().weekends} key={(band) => band.x}>
          {(band) => (
            <View
              class="absolute"
              style={{
                left: band().x,
                top: 0,
                width: band().width,
                height: "100%",
                backgroundColor: token("muted"),
              }}
            />
          )}
        </Each>
        <Each of={frame().grid} key={(x) => x}>
          {(x) => (
            <View
              class="absolute"
              style={{
                left: x(),
                top: 0,
                width: 1,
                height: "100%",
                backgroundColor: token("border"),
              }}
            />
          )}
        </Each>
      </View>
    </View>
  );
}

/** The bars of the visible rows, drawn on one canvas in the `canvas` approach. */
export function LaneCanvas() {
  return (
    <View class="absolute overflow-hidden" style={{ ...LANE, pointerEvents: "none" }} testID="lane-canvas">
      <Canvas class="flex-1" draw={(cx) => drawBars(cx)} />
    </View>
  );
}

function drawBars(cx: CanvasRenderingContext2D) {
  const f = frame();
  const off = offset();
  const width = laneWidth();
  for (const row of f.rows) {
    const y = rowTop(row.index);
    const x = row.x - off;
    if (x > width + 8 || x + row.width < -8) continue;
    const color = barColor(row.statusCategory);
    if (row.kind === "bar") {
      cx.fillStyle = color;
      cx.beginPath();
      cx.roundRect(x, y + 9, Math.max(row.width, 2), 18, 4);
      cx.fill();
    } else if (row.kind === "calculated") {
      cx.strokeStyle = token("muted-foreground");
      cx.lineWidth = 1;
      cx.beginPath();
      cx.roundRect(x, y + 13, Math.max(row.width, 2), 10, 3);
      cx.stroke();
    } else if (row.kind === "due") {
      cx.fillStyle = color;
      cx.beginPath();
      cx.moveTo(x, y + 12);
      cx.lineTo(x + 6, y + 18);
      cx.lineTo(x, y + 24);
      cx.lineTo(x - 6, y + 18);
      cx.closePath();
      cx.fill();
    } else if (row.kind === "start") {
      cx.fillStyle = color;
      cx.beginPath();
      cx.roundRect(x, y + 12, 8, 12, 2);
      cx.fill();
      cx.globalAlpha = 0.4;
      cx.fillRect(x + 8, y + 17, START_LINE, 2);
      cx.globalAlpha = 1;
    }
    if (row.overdue) {
      const marker = row.kind === "bar" || row.kind === "calculated" ? x + row.width + 3 : x + 8;
      cx.fillStyle = token("warning");
      cx.beginPath();
      cx.moveTo(marker, y + 11);
      cx.lineTo(marker + 7, y + 11);
      cx.lineTo(marker + 3.5, y + 18);
      cx.closePath();
      cx.fill();
    }
  }
}

function barColor(category: string): string {
  if (category === "progress") return token("status-progress");
  if (category === "done") return token("status-done");
  return token("status-todo");
}

/** One blocker line, in front of the rows. Its y comes from the row indexes the frame returns. */
function BlockLine(props: { block: () => Block }) {
  const y = (row: number) => rowTop(row) + ROW_H / 2;
  const x1 = () => props.block().fromX - offset();
  const x2 = () => props.block().toX - offset();
  const left = () => Math.min(x1(), x2());
  const top = () => Math.min(y(props.block().fromRow), y(props.block().toRow));
  const length = () => Math.hypot(x2() - x1(), y(props.block().toRow) - y(props.block().fromRow));
  const angle = () =>
    (Math.atan2(y(props.block().toRow) - y(props.block().fromRow), x2() - x1()) * 180) / Math.PI;
  return (
    <If when={length() >= 0.5}>
      <View
        class="absolute"
        testID={`block-${props.block().fromKey}-${props.block().toKey}`}
        accessibilityLabel={`${props.block().fromKey} blocks ${props.block().toKey}`}
        style={{
          left: left(),
          top: top(),
          width: length(),
          height: 1,
          backgroundColor: token("muted-foreground"),
          transformOrigin: [0, 0],
          transform: [{ rotate: `${angle()}deg` }],
        }}
      />
    </If>
  );
}

/** A marker for a blocker whose other end is not visible, with that issue's key. */
function MarkerChip(props: { marker: () => Marker }) {
  return (
    <View
      class="absolute h-4 flex-row items-center rounded border border-border bg-popover px-1"
      testID={`marker-${props.marker().key}`}
      accessibilityLabel={`${props.marker().key} is not in view`}
      style={{
        left: props.marker().x - offset() - 2,
        top: rowTop(props.marker().row) + ROW_H / 2 - 8,
      }}
    >
      <Text class="text-xs text-muted-foreground tabular-nums">{props.marker().key}</Text>
    </View>
  );
}

/** Where a row's extra marker goes: after its bar, or after its single date. */
function markerX(row: DrawRow): number {
  return row.kind === "bar" || row.kind === "calculated" ? row.x + row.width + 3 : row.x + 8;
}

/** Today's line, the blocker lines and the markers, in front of the rows. */
export function LaneFront() {
  return (
    <View class="absolute overflow-hidden" style={{ ...LANE, pointerEvents: "none" }} testID="lane-front">
      <If when={frame().todayX !== null}>
        <View
          class="absolute"
          testID="today-line"
          accessibilityLabel="Today"
          style={{
            left: frame().todayX! - offset(),
            top: 0,
            width: 1,
            height: "100%",
            backgroundColor: token("primary"),
          }}
        />
      </If>
      <Each of={frame().blocks} key={(block) => `${block.fromKey}-${block.toKey}-${block.fromRow}-${block.toRow}`}>
        {(block) => <BlockLine block={block} />}
      </Each>
      <Each of={frame().markers} key={(marker) => `${marker.row}-${marker.key}-${marker.x}`}>
        {(marker) => <MarkerChip marker={marker} />}
      </Each>
      <Each of={frame().rows} key={(row) => `outside-${row.id}`}>
        {(row) => (
          <If when={row().outside}>
            <Image
              src={outside}
              testID={`outside-${row().id}`}
              style={{
                position: "absolute",
                left: markerX(row()) - offset(),
                top: rowTop(row().index) + 12,
                width: 12,
                height: 12,
                tintColor: token("warning"),
              }}
            />
          </If>
        )}
      </Each>
    </View>
  );
}
