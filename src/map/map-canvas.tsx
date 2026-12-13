// The drawing of the relation map (story 10.1): one NSH `Canvas` with the edges and the nodes, and the pointer on it.
// Rust gave the positions, the states, the labels and box widths at this zoom, and the chain of blockers of the selected
// node. This file only turns world points into canvas points (the camera) and draws: the selected node and its chain go
// last, in front. Colors are theme tokens.
//
// The pointer: a click selects a node, or shows an edge's words (Rust's hit tests). A drag that starts on a node moves it
// and pins it where it is dropped; any other drag moves the map. The wheel moves the map; Control and the wheel, or a
// pinch, zooms about the pointer.

import { Canvas, token, View } from "nsh";
import type { CanvasRenderingContext2D } from "nsh";
import type { MapEdgeView, MapNodeView, NodeKind, PullTone } from "jira";

import { DRAG_START } from "../boards/card-drag";
import type { MapState } from "./map-state";

const DOT_R = 6;
const ARROW = 8;

const STATE_TOKEN: Record<NodeKind, "status-done" | "destructive" | "success" | "muted-foreground"> = {
  done: "status-done",
  blocked: "destructive",
  ready: "success",
  other: "muted-foreground",
};

/** The pull request dot of a node (story 6.11): the same colors as the marker of a row. */
const PULL_TOKEN: Record<PullTone, "success" | "primary" | "destructive" | "muted-foreground"> = {
  open: "success",
  merged: "primary",
  declined: "destructive",
  other: "muted-foreground",
};

/** Where the line from `from` to `to` meets the box around `to` (half sizes `hw`, `hh`). */
function boxEdge(from: { x: number; y: number }, to: { x: number; y: number }, hw: number, hh: number) {
  const dx = from.x - to.x;
  const dy = from.y - to.y;
  if (dx === 0 && dy === 0) return to;
  const t = Math.min(hw > 0 ? hw / Math.abs(dx || 1e-9) : Infinity, hh / Math.abs(dy || 1e-9), 1);
  return { x: to.x + dx * t, y: to.y + dy * t };
}

function draw(map: MapState, cx: CanvasRenderingContext2D, width: number, height: number) {
  const read = map.read();
  const labels = map.labels();
  if (read === null || labels === null || labels.stale) return;
  const camera = map.camera();
  const scale = labels.scale;
  const drag = map.dragging();
  const selected = map.selectedId();
  const chain = new Set(map.focusInfo()?.chain ?? []);
  const chosenEdge = map.edge();
  const at = (node: MapNodeView) =>
    drag !== null && drag.id === node.id ? { x: drag.x, y: drag.y } : { x: (node.x - camera.x) * scale + width / 2, y: (node.y - camera.y) * scale + height / 2 };
  const points = read.nodes.map(at);
  const front = (n: number) => read.nodes[n]!.id === selected || chain.has(n);
  const half = (n: number) => ({ hw: (labels.widths[n] ?? 0) / 2, hh: (labels.widths[n] ?? 0) > 0 ? labels.height / 2 : DOT_R });
  cx.font = `12px ${token("font-sans")}`;
  cx.textAlign = "center";
  cx.textBaseline = "middle";

  const edgeLine = (one: MapEdgeView, index: number) => {
    const a = points[one.from]!;
    const b = points[one.to]!;
    const end = boxEdge(a, b, half(one.to).hw, half(one.to).hh);
    const start = boxEdge(b, a, half(one.from).hw, half(one.from).hh);
    const strong = index === chosenEdge || (front(one.from) && front(one.to));
    cx.strokeStyle = index === chosenEdge ? token("primary") : one.look === "blocks" ? token("destructive") : token("muted-foreground");
    cx.fillStyle = cx.strokeStyle;
    cx.globalAlpha = strong ? 1 : 0.55;
    cx.lineWidth = strong ? 2 : 1;
    cx.setLineDash(one.look === "other" ? [4, 4] : []);
    cx.beginPath();
    cx.moveTo(start.x, start.y);
    cx.lineTo(end.x, end.y);
    cx.stroke();
    cx.setLineDash([]);
    const arrow = (tip: { x: number; y: number }, from: { x: number; y: number }) => {
      const angle = Math.atan2(tip.y - from.y, tip.x - from.x);
      cx.beginPath();
      cx.moveTo(tip.x, tip.y);
      cx.lineTo(tip.x - ARROW * Math.cos(angle - 0.4), tip.y - ARROW * Math.sin(angle - 0.4));
      cx.lineTo(tip.x - ARROW * Math.cos(angle + 0.4), tip.y - ARROW * Math.sin(angle + 0.4));
      cx.closePath();
      cx.fill();
    };
    if (one.arrowTo) arrow(end, start);
    if (one.arrowFrom) arrow(start, end);
    cx.globalAlpha = 1;
  };
  const nodeBox = (n: number) => {
    const node = read.nodes[n]!;
    const p = points[n]!;
    const w = labels.widths[n] ?? 0;
    const isSelected = node.id === selected;
    const ring = token(STATE_TOKEN[node.state]);
    cx.lineWidth = isSelected ? 2.5 : chain.has(n) ? 2 : 1.25;
    cx.strokeStyle = isSelected ? token("ring") : ring;
    cx.fillStyle = isSelected ? token("accent") : token("card");
    cx.beginPath();
    if (w > 0) cx.roundRect(p.x - w / 2, p.y - labels.height / 2, w, labels.height, 6);
    else cx.arc(p.x, p.y, DOT_R, 0, Math.PI * 2);
    cx.fill();
    cx.stroke();
    if (w > 0) {
      cx.fillStyle = token(node.state === "done" ? "muted-foreground" : "foreground");
      cx.fillText(labels.texts[n] ?? "", p.x, p.y);
      cx.fillStyle = ring;
      cx.beginPath();
      cx.arc(p.x - w / 2 + 7, p.y, 2.5, 0, Math.PI * 2);
      cx.fill();
    }
    // The pull request dot, at the bottom right, only on a node with a label: a bare dot has no room.
    if (w > 0 && node.pulls) {
      cx.fillStyle = token(PULL_TOKEN[node.pulls.tone]);
      cx.beginPath();
      cx.arc(p.x + w / 2 - 1, p.y + labels.height / 2 - 1, 3, 0, Math.PI * 2);
      cx.fill();
    }
    if (node.pinned) {
      cx.fillStyle = token("primary");
      cx.beginPath();
      cx.arc(p.x + Math.max(w / 2, DOT_R) - 1, p.y - Math.max(labels.height / 2, DOT_R) + 1, 3, 0, Math.PI * 2);
      cx.fill();
    }
  };
  const order = read.edges.map((_, i) => i);
  for (const i of order) if (!(front(read.edges[i]!.from) && front(read.edges[i]!.to)) && i !== chosenEdge) edgeLine(read.edges[i]!, i);
  for (const i of order) if ((front(read.edges[i]!.from) && front(read.edges[i]!.to)) || i === chosenEdge) edgeLine(read.edges[i]!, i);
  for (let n = 0; n < read.nodes.length; n++) if (!front(n)) nodeBox(n);
  for (let n = 0; n < read.nodes.length; n++) if (front(n) && read.nodes[n]!.id !== selected) nodeBox(n);
  for (let n = 0; n < read.nodes.length; n++) if (read.nodes[n]!.id === selected) nodeBox(n);
}

/** The canvas and its pointer. The node list in the sidebar and the card say the same in words for screen readers. */
export function MapCanvas(props: { map: MapState }) {
  const map = props.map;
  /** The pointer now: where it went down on the canvas, the page point of the canvas's corner, the node under it (if
   * any), whether it moved past `DRAG_START`, and where it was last. */
  let gesture: { x0: number; y0: number; ox: number; oy: number; node: string | null; moved: boolean; lastX: number; lastY: number } | null = null;
  return (
    <View
      testID="map-canvas"
      class="relative flex-1 overflow-hidden bg-background"
      accessibilityElementsHidden
      style={{ cursor: "grab" }}
      onLayout={({ bounds }) => map.setSize(bounds.size.width, bounds.size.height)}
      onPress={(e) => map.pressAt(e.position.x, e.position.y)}
      onWheel={(e) => {
        const unit = e.deltaMode === "lines" ? 16 : 1;
        if (e.modifiers.control || e.modifiers.platform) map.zoomBy(Math.exp(-e.delta.y * unit * 0.01), e.position);
        else map.panBy(e.delta.x * unit, e.delta.y * unit);
      }}
      onPinch={(e) => map.zoomBy(1 + e.delta, e.position)}
      onStartShouldSetResponder={() => true}
      onResponderGrant={(e) => {
        const x0 = e.locationX;
        const y0 = e.locationY;
        gesture = { x0, y0, ox: e.pageX - x0, oy: e.pageY - y0, node: map.nodeAt(x0, y0), moved: false, lastX: x0, lastY: y0 };
        return true;
      }}
      onResponderMove={(e) => {
        const now = gesture;
        if (now === null) return;
        const x = e.pageX - now.ox;
        const y = e.pageY - now.oy;
        if (!now.moved && Math.hypot(x - now.x0, y - now.y0) <= DRAG_START) return;
        now.moved = true;
        if (now.node !== null) map.setDragging({ id: now.node, x, y });
        else map.panBy(now.lastX - x, now.lastY - y);
        now.lastX = x;
        now.lastY = y;
      }}
      onResponderRelease={(e) => {
        const done = gesture;
        gesture = null;
        map.setDragging(null);
        if (done === null) return;
        // A press that did not move is a click (the same as `onPress`, which may not come once this view is the responder).
        if (!done.moved) map.pressAt(done.x0, done.y0);
        else if (done.node !== null) map.pinAt(done.node, e.pageX - done.ox, e.pageY - done.oy);
      }}
      onResponderTerminate={() => {
        gesture = null;
        map.setDragging(null);
      }}
      onResponderTerminationRequest={() => false}
    >
      <Canvas testID="map-drawing" class="flex-1" draw={(cx, size) => draw(map, cx, size.width, size.height)} />
    </View>
  );
}
