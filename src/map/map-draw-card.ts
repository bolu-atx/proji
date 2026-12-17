// One card of the relation map (story 10.3), drawn on the canvas at its place on the screen. Rust gave the place and size,
// the state, the title cut to fit, the initials and their color, the pull request marker, the "blocks N" pill and its
// tone, and the subtask count. This file only paints them with theme tokens. A subtask has a smaller card with one line.

import type { CanvasRenderingContext2D } from "nsh";
import type { MapNodeView, NodeKind, PillTone, PullTone } from "jira";

/** A theme token's value (a color, or `font-sans`). The app passes NSH's `token`; a test passes the name back. */
export type Paint = (name: string) => string;

/** How much a card outside the selected chain keeps of its color. */
export const DIM = 0.28;
/** The family of the keys. The theme has a sans token (`font-sans`, which the text uses through `paint`) but no mono
 * token, so the mono family is named here, once. */
export const MONO = "Menlo, monospace";

export const STATE_TOKEN: Record<NodeKind, string> = {
  done: "status-done",
  blocked: "destructive",
  ready: "success",
  other: "muted-foreground",
};

/** The pull request dot (story 6.11): the same colors as the marker of a row. */
const PULL_TOKEN: Record<PullTone, string> = {
  open: "success",
  merged: "primary",
  declined: "destructive",
  other: "muted-foreground",
};

/** The pill gets stronger as the node blocks more open work: warning, then danger. */
const PILL: Record<PillTone, { token: string; fill: number; ring: boolean }> = {
  low: { token: "warning", fill: 0.14, ring: false },
  mid: { token: "warning", fill: 0.26, ring: true },
  high: { token: "destructive", fill: 0.24, ring: true },
};

/** Where the card is on the screen, and how it reads. */
export interface CardBox {
  x: number;
  y: number;
  w: number;
  h: number;
  /** `title`, `key` or `dot` (Rust's level of detail). */
  level: string;
  /** Rust's title, cut to fit. */
  title: string;
  selected: boolean;
  /** Full color (false: the card dims outside the selected chain). */
  lit: boolean;
}

function dot(cx: CanvasRenderingContext2D, x: number, y: number, r: number, fill: string) {
  cx.fillStyle = fill;
  cx.beginPath();
  cx.arc(x, y, r, 0, Math.PI * 2);
  cx.fill();
}

/** The "blocks N" pill, over the top right corner of the card. */
function pill(cx: CanvasRenderingContext2D, paint: Paint, node: MapNodeView, box: CardBox, small: boolean) {
  if (node.pill === null || node.pill === undefined) return;
  const look = PILL[node.pillTone];
  cx.font = `500 ${small ? 9 : 10}px ${paint("font-sans")}`;
  const height = small ? 14 : 16;
  const width = cx.measureText(node.pill).width + (small ? 10 : 14);
  const x = box.x + box.w - width - (small ? 4 : 10);
  const y = box.y - height / 2;
  const radius = height / 2;
  cx.beginPath();
  cx.roundRect(x, y, width, height, radius);
  cx.fillStyle = paint("background");
  cx.fill();
  const alpha = box.lit ? 1 : DIM;
  cx.globalAlpha = alpha * look.fill;
  cx.fillStyle = paint(look.token);
  cx.fill();
  cx.globalAlpha = alpha;
  if (look.ring) {
    cx.lineWidth = 1;
    cx.strokeStyle = paint(look.token);
    cx.stroke();
  }
  cx.fillStyle = paint(look.token);
  cx.textAlign = "center";
  cx.fillText(node.pill, x + width / 2, y + height / 2 + 0.5);
  cx.textAlign = "left";
}

/** The assignee's initials in a circle of their color, and the pull request dot to its left. */
function people(cx: CanvasRenderingContext2D, paint: Paint, node: MapNodeView, right: number, mid: number, r: number) {
  let x = right - r;
  if (node.initials !== "" && node.avatar > 0) {
    dot(cx, x, mid, r, paint(`avatar-${node.avatar}`));
    cx.fillStyle = paint("primary-foreground");
    cx.font = `600 ${r > 8 ? 9 : 8}px ${paint("font-sans")}`;
    cx.textAlign = "center";
    cx.fillText(node.initials, x, mid + 0.5);
    cx.textAlign = "left";
    x -= r + 8;
  }
  if (node.pulls) dot(cx, x, mid, 3.5, paint(PULL_TOKEN[node.pulls.tone]));
}

/** Draws one card. */
export function drawCard(cx: CanvasRenderingContext2D, paint: Paint, node: MapNodeView, box: CardBox) {
  const { x, y, w, h } = box;
  if (w <= 0) return;
  const state = paint(STATE_TOKEN[node.state]);
  const done = node.state === "done";
  cx.save();
  cx.globalAlpha = box.lit ? 1 : DIM;
  cx.textBaseline = "middle";
  cx.textAlign = "left";
  const radius = Math.max(2, Math.min(10, h / 6));
  cx.beginPath();
  cx.roundRect(x, y, w, h, radius);
  if (box.level === "dot") {
    cx.fillStyle = state;
    cx.globalAlpha = (box.lit ? 1 : DIM) * 0.8;
    cx.fill();
    cx.globalAlpha = box.lit ? 1 : DIM;
    if (box.selected) {
      cx.lineWidth = 2;
      cx.strokeStyle = paint("ring");
      cx.stroke();
    }
    cx.restore();
    return;
  }
  cx.fillStyle = paint(box.selected ? "accent" : "card");
  cx.fill();
  cx.lineWidth = box.selected ? 2 : node.critical ? 1.5 : 1;
  cx.strokeStyle = paint(box.selected ? "ring" : node.critical ? "primary" : "border");
  cx.stroke();
  // The state's color as a bar at the left edge, so the state shows at a glance (the words say it too).
  cx.save();
  cx.clip();
  cx.fillStyle = state;
  cx.fillRect(x, y, 3, h);
  cx.restore();
  const keyColor = paint("muted-foreground");
  const textColor = paint(done ? "muted-foreground" : "foreground");
  if (box.level === "key") {
    dot(cx, x + 12, y + h / 2, 3, state);
    cx.fillStyle = textColor;
    cx.font = `11px ${MONO}`;
    cx.fillText(node.key, x + 20, y + h / 2 + 0.5);
    pill(cx, paint, node, box, true);
    cx.restore();
    return;
  }
  if (node.sub) {
    const mid = y + h / 2;
    dot(cx, x + 13, mid, 3, state);
    cx.font = `10.5px ${MONO}`;
    cx.fillStyle = keyColor;
    cx.fillText(node.key, x + 21, mid + 0.5);
    const after = x + 21 + cx.measureText(node.key).width + 7;
    cx.font = `12px ${paint("font-sans")}`;
    cx.fillStyle = textColor;
    cx.fillText(box.title, after, mid + 0.5);
    people(cx, paint, node, x + w - 8, mid, 7);
  } else {
    const top = y + Math.min(17, h * 0.3);
    dot(cx, x + 14, top, 3.5, state);
    cx.font = `11px ${MONO}`;
    cx.fillStyle = keyColor;
    cx.fillText(node.key, x + 23, top + 0.5);
    if (node.subtasks !== null && node.subtasks !== undefined) {
      const after = x + 23 + cx.measureText(node.key).width + 8;
      cx.font = `11px ${paint("font-sans")}`;
      cx.fillText(`· ${node.subtasks}`, after, top + 0.5);
    }
    people(cx, paint, node, x + w - 10, top, 9);
    cx.font = `500 12.5px ${paint("font-sans")}`;
    cx.fillStyle = textColor;
    cx.fillText(box.title, x + 14, y + h - Math.min(17, h * 0.3) + 0.5);
  }
  pill(cx, paint, node, box, false);
  cx.restore();
}
