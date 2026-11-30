// What the timeline probe's tests share: opening it, and reading what it shows. The status line and
// the rows' accessible names are built by Rust, so the tests read the data, not the drawing.

import { open, type App } from "nsh/test";

/** The window every probe test uses. Without it NSH tests run as a 390x844 phone. */
export const WINDOW = { platform: "macos", width: 1280, height: 800 } as const;

/** Opens the probe, and waits for its data: Rust makes it in the background (`Timeline.open`). */
export async function openProbe(): Promise<App> {
  const app = await open("../App.tsx", WINDOW);
  await app.waitFor("id:list");
  return app;
}

/** The status line: `5000 rows, 21 visible, month zoom, offset 480, selected APP-120`. */
export function summary(app: App): string {
  return app.texts().find((text) => /^\d+ rows, \d+ visible, \w+ zoom, offset -?\d+, selected /.test(text)) ?? "";
}

/** How many rows the open tree has. */
export function rowCount(app: App): number {
  return Number(/(\d+) rows/.exec(summary(app))?.[1] ?? -1);
}

/** How many rows the last frame drew. */
export function visibleCount(app: App): number {
  return Number(/(\d+) visible/.exec(summary(app))?.[1] ?? -1);
}

/** The zoom Rust named. */
export function zoomName(app: App): string {
  return /(\w+) zoom/.exec(summary(app))?.[1] ?? "";
}

/** The horizontal offset in points. */
export function offsetPoints(app: App): number {
  return Number(/offset (-?\d+)/.exec(summary(app))?.[1] ?? NaN);
}

/** The key of the selected issue. */
export function selectedKey(app: App): string {
  return /selected (\S+)$/.exec(summary(app))?.[1] ?? "";
}

/** Which drawing approach shows: `views drawing` or `canvas drawing`. */
export function drawing(app: App): string {
  return app.texts().find((text) => text === "views drawing" || text === "canvas drawing") ?? "";
}

type Node = NonNullable<ReturnType<App["accessibility"]>>;

/** The row nodes of the list, in order. */
export function rowNodes(app: App): Node[] {
  const tree = app.accessibility("id:list");
  if (tree === null) return [];
  const rows: Node[] = [];
  const walk = (node: Node) => {
    if (node.role === "treeitem") rows.push(node);
    node.children.forEach(walk);
  };
  walk(tree);
  return rows;
}

/** The accessible names of the rows, in order. */
export function rowNames(app: App): string[] {
  return rowNodes(app).map((node) => node.name);
}

/** The accessible names of the rows in view, in order. The list also makes some rows out of view, and how many changes. */
export function namesInView(app: App): string[] {
  return rowNames(app).filter((name) => app.layout(`text:${name.split(" ")[0]}`)?.clipped === false);
}

/** The selected row's node. */
export function selectedRow(app: App): Node | undefined {
  return rowNodes(app).find((node) => node.selected === true && node.level !== undefined);
}

/** Presses `key` `times` times. */
export async function press(app: App, key: string, times = 1) {
  for (let index = 0; index < times; index++) await app.keyboard.press(key);
}
