// The drawing of the relation map (story 10.3): lane bands, column guides, curves, cards, then the sticky lane headers at
// the left and the column headers at the top. Rust gave every place, size, curve, word and title (`MapRead`, `MapLabels`)
// and the selected node's blocker chain. This file only turns world points into screen points with the camera and paints
// them with theme tokens. It takes the paint function as an argument, so a test can check what it draws.

import type { CanvasRenderingContext2D } from "nsh";
import type { MapCamera, MapEdgeView, MapLabels, MapLane, MapRead } from "jira";

import { drawCard, MONO, type Paint } from "./map-draw-card";

/** Everything one frame needs. */
export interface MapScene {
  read: MapRead;
  labels: MapLabels;
  camera: MapCamera;
  selected: string | null;
  /** The places in `nodes` of the selected node and its blocker chain, from Rust. They stay in full color. */
  chain: readonly number[];
  /** The chosen edge. */
  edge: number | null;
  /** The chosen lane. */
  lane: string | null;
}

const ARROW = 7;

/** Draws the whole map in a canvas of `width` by `height` points. */
export function drawMap(cx: CanvasRenderingContext2D, paint: Paint, scene: MapScene, width: number, height: number) {
  const { read, labels, camera } = scene;
  const scale = labels.scale;
  const sx = (x: number) => (x - camera.x) * scale + width / 2;
  const sy = (y: number) => (y - camera.y) * scale + height / 2;
  const selectedAt = read.nodes.findIndex((node) => node.id === scene.selected);
  // A lane head has no card: selecting an epic dims nothing.
  const dims = selectedAt >= 0 && !read.nodes[selectedAt]!.head && scene.chain.length > 0;
  const focus = new Set(scene.chain);
  const lit = (n: number) => !dims || focus.has(n);
  cx.textBaseline = "middle";
  cx.textAlign = "left";

  // Lane bands, with alternating quiet backgrounds, and the column guides inside open lanes.
  const band = (lane: MapLane, i: number) => ({ top: sy(lane.top), bottom: sy(lane.top + lane.height), odd: i % 2 === 1 });
  read.lanes.forEach((lane, i) => {
    const { top, bottom, odd } = band(lane, i);
    if (bottom < 0 || top > height) return;
    if (odd) {
      cx.globalAlpha = 0.45;
      cx.fillStyle = paint("muted");
      cx.fillRect(0, top, width, bottom - top);
      cx.globalAlpha = 1;
    }
    cx.fillStyle = paint("border");
    cx.fillRect(0, bottom - 0.5, width, 1);
  });
  const spans = read.banded ? read.lanes.filter((lane) => lane.open).map((lane) => [sy(lane.top), sy(lane.top + lane.height)] as const) : [[0, height] as const];
  cx.fillStyle = paint("border");
  for (const column of read.columns.slice(1)) {
    const x = Math.round(sx(column.guide)) + 0.5;
    if (x < 0 || x > width) continue;
    for (const [top, bottom] of spans) cx.fillRect(x - 0.5, top, 1, bottom - top);
  }

  // Curves: blocker links always; parent and other links only on the selected node. Dimmed ones first.
  const drawn = (edge: MapEdgeView) => edge.path.length === 8 && (edge.look === "blocks" || edge.from === selectedAt || edge.to === selectedAt);
  const edgeLit = (edge: MapEdgeView) => lit(edge.from) && lit(edge.to);
  const curve = (edge: MapEdgeView, index: number) => {
    const p = edge.path;
    const chosen = index === scene.edge;
    const strong = chosen || edge.critical;
    cx.strokeStyle = paint(chosen || (edge.critical && !edge.broken) ? "primary" : edge.broken ? "destructive" : "muted-foreground");
    cx.fillStyle = cx.strokeStyle;
    cx.globalAlpha = edgeLit(edge) ? (strong || edge.broken ? 1 : 0.7) : 0.12;
    cx.lineWidth = strong ? 2.5 : edge.look === "blocks" ? 1.5 : 1.25;
    cx.setLineDash(edge.broken ? [6, 4] : edge.look === "blocks" ? [] : [3, 4]);
    const [x0, y0, x1, y1, x2, y2, x3, y3] = [sx(p[0]!), sy(p[1]!), sx(p[2]!), sy(p[3]!), sx(p[4]!), sy(p[5]!), sx(p[6]!), sy(p[7]!)];
    cx.beginPath();
    cx.moveTo(x0, y0);
    cx.bezierCurveTo(x1, y1, x2, y2, x3, y3);
    cx.stroke();
    cx.setLineDash([]);
    const size = ARROW * Math.max(0.6, Math.min(1.2, scale));
    const arrow = (tipX: number, tipY: number, fromX: number, fromY: number) => {
      const angle = Math.atan2(tipY - fromY, tipX - fromX);
      cx.beginPath();
      cx.moveTo(tipX, tipY);
      cx.lineTo(tipX - size * Math.cos(angle - 0.45), tipY - size * Math.sin(angle - 0.45));
      cx.lineTo(tipX - size * Math.cos(angle + 0.45), tipY - size * Math.sin(angle + 0.45));
      cx.closePath();
      cx.fill();
    };
    if (edge.arrowTo) arrow(x3, y3, x2, y2);
    if (edge.arrowFrom) arrow(x0, y0, x1, y1);
    cx.globalAlpha = 1;
  };
  read.edges.forEach((edge, i) => drawn(edge) && !edgeLit(edge) && curve(edge, i));
  read.edges.forEach((edge, i) => drawn(edge) && edgeLit(edge) && i !== scene.edge && curve(edge, i));
  if (scene.edge !== null && read.edges[scene.edge] !== undefined && drawn(read.edges[scene.edge]!)) curve(read.edges[scene.edge]!, scene.edge);

  // Cards: dimmed ones first, then the chain, then the selected card in front.
  const card = (n: number) => {
    const node = read.nodes[n]!;
    if (node.head || node.w <= 0) return;
    const x = sx(node.x - node.w / 2);
    const y = sy(node.y - node.h / 2);
    const w = node.w * scale;
    const h = node.h * scale;
    if (x > width || y > height || x + w < 0 || y + h < -12) return;
    drawCard(cx, paint, node, { x, y, w, h, level: labels.level, title: labels.texts[n] ?? "", selected: n === selectedAt, lit: lit(n) });
  };
  for (let n = 0; n < read.nodes.length; n++) if (!lit(n)) card(n);
  for (let n = 0; n < read.nodes.length; n++) if (lit(n) && n !== selectedAt) card(n);
  if (selectedAt >= 0) card(selectedAt);

  // Lane headers: sticky at the left edge of an open lane; a folded lane is one summary row across the canvas.
  const headerW = labels.laneHeader;
  read.lanes.forEach((lane, i) => drawLaneHeader(cx, paint, lane, band(lane, i), { width, headerW, chosen: lane.id === scene.lane }));

  // Column headers: sticky at the top.
  const headerH = labels.columnHeader;
  cx.fillStyle = paint("background");
  cx.fillRect(0, 0, width, headerH);
  cx.fillStyle = paint("border");
  cx.fillRect(0, headerH - 0.5, width, 1);
  cx.font = `500 11px ${paint("font-sans")}`;
  for (const column of read.columns) {
    const x = sx(column.left);
    if (x > width || sx(column.right) < headerW) continue;
    cx.fillStyle = paint(column.label === "Done" ? "status-done" : "muted-foreground");
    cx.fillText(column.label, Math.max(x, headerW + 8), headerH / 2 + 0.5);
  }
  if (headerW > 0) {
    cx.fillStyle = paint("background");
    cx.fillRect(0, 0, headerW, headerH);
    cx.fillStyle = paint("border");
    cx.fillRect(headerW - 0.5, 0, 1, headerH);
  }
}

/** A small triangle: pointing down for an open lane, right for a folded one. */
function chevron(cx: CanvasRenderingContext2D, x: number, y: number, open: boolean) {
  cx.beginPath();
  if (open) {
    cx.moveTo(x - 3.5, y - 2);
    cx.lineTo(x + 3.5, y - 2);
    cx.lineTo(x, y + 2.5);
  } else {
    cx.moveTo(x - 2, y - 3.5);
    cx.lineTo(x + 2.5, y);
    cx.lineTo(x - 2, y + 3.5);
  }
  cx.closePath();
  cx.fill();
}

/** A thin progress bar. */
function progress(cx: CanvasRenderingContext2D, paint: Paint, x: number, y: number, w: number, part: number) {
  cx.fillStyle = paint("border");
  cx.beginPath();
  cx.roundRect(x, y, w, 4, 2);
  cx.fill();
  if (part <= 0) return;
  cx.fillStyle = paint("status-done");
  cx.beginPath();
  cx.roundRect(x, y, Math.max(4, w * Math.min(1, part)), 4, 2);
  cx.fill();
}

function drawLaneHeader(
  cx: CanvasRenderingContext2D,
  paint: Paint,
  lane: MapLane,
  band: { top: number; bottom: number; odd: boolean },
  options: { width: number; headerW: number; chosen: boolean },
) {
  const { top, bottom, odd } = band;
  const height = bottom - top;
  if (bottom < 0 || height <= 0) return;
  const right = lane.open ? options.headerW : options.width;
  cx.save();
  cx.beginPath();
  cx.rect(0, top, right, height);
  cx.clip();
  cx.fillStyle = paint("background");
  cx.fillRect(0, top, right, height);
  if (odd) {
    cx.globalAlpha = 0.45;
    cx.fillStyle = paint("muted");
    cx.fillRect(0, top, right, height);
    cx.globalAlpha = 1;
  }
  if (options.chosen) {
    cx.globalAlpha = 0.7;
    cx.fillStyle = paint("accent");
    cx.fillRect(0, top, right, height);
    cx.globalAlpha = 1;
    cx.fillStyle = paint("primary");
    cx.fillRect(0, top, 2, height);
  }
  cx.fillStyle = paint("border");
  cx.fillRect(0, bottom - 0.5, right, 1);
  if (lane.open) cx.fillRect(right - 0.5, top, 1, height);
  cx.textBaseline = "middle";
  cx.textAlign = "left";
  const muted = paint("muted-foreground");
  if (!lane.open) {
    if (height >= 14) {
      const mid = top + height / 2;
      cx.fillStyle = muted;
      chevron(cx, 14, mid, false);
      let x = 26;
      if (lane.key !== "") {
        cx.font = `11px ${MONO}`;
        cx.fillText(lane.key, x, mid + 0.5);
        x += cx.measureText(lane.key).width + 8;
      }
      cx.font = `500 13px ${paint("font-sans")}`;
      cx.fillStyle = paint("foreground");
      cx.fillText(lane.name, x, mid + 0.5);
      x += cx.measureText(lane.name).width + 12;
      progress(cx, paint, x, mid - 2, 48, lane.progress);
      x += 60;
      cx.font = `12px ${paint("font-sans")}`;
      cx.fillStyle = muted;
      cx.fillText(lane.summary, x, mid + 0.5);
    }
    cx.restore();
    return;
  }
  // An open lane's header: key, name, progress bar, counts. A line shows only if it fits in the band.
  const pad = 14;
  const fits = (y: number) => y + 7 <= bottom;
  let y = top + 16;
  if (fits(y)) {
    cx.fillStyle = muted;
    chevron(cx, pad, y, true);
    cx.font = `11px ${MONO}`;
    cx.fillText(lane.key === "" ? "—" : lane.key, pad + 10, y + 0.5);
  }
  y += 19;
  if (fits(y)) {
    cx.font = `500 13px ${paint("font-sans")}`;
    cx.fillStyle = paint("foreground");
    cx.fillText(lane.name, pad, y + 0.5);
  }
  y += 17;
  if (fits(y)) progress(cx, paint, pad, y - 2, options.headerW - pad * 2, lane.progress);
  y += 15;
  if (fits(y)) {
    cx.font = `11px ${paint("font-sans")}`;
    cx.fillStyle = muted;
    cx.fillText(lane.counts, pad, y + 0.5);
    cx.textAlign = "right";
    cx.fillText(lane.doneText, options.headerW - pad, y + 0.5);
    cx.textAlign = "left";
  }
  cx.restore();
}
