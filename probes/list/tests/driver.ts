// What the probe's tests share: opening the app, and reading what it shows.

import { expect, open, type App } from "nsh/test";

/** The three ways to see the issues. */
export type Variant = "flat-list" | "nsh-tree" | "status" | "rust-list" | "rust-status";

export const VARIANTS: readonly Variant[] = ["flat-list", "nsh-tree", "status", "rust-list", "rust-status"];

/** The window size every probe test uses. Without it NSH tests run as a 390x844 phone. */
export const WINDOW = { platform: "macos", width: 1280, height: 800 } as const;

/** The top and the height of the list area below the toolbar (44) and above the hint bar (28). */
export const LIST_TOP = 44;
export const LIST_BOTTOM = 800 - 28;

/** The ID of the first issue of the fixture. */
export const FIRST = "10000";

/** Opens the probe in `variant`, with the first row selected. `modules` can replace Rust exports. */
export async function openProbe(variant: Variant = "flat-list", modules?: Record<string, Record<string, {} | null | ((...args: any[]) => unknown)>>) {
  // NSH 0.8.0: a quit listener keeps the headless driver from ever being idle, so each step waits 100 ms. No test that
  // uses this driver needs the listener.
  const app = await open("../App.tsx", { ...WINDOW, modules: { "nsh/desktop": { "Application.on": null }, ...modules } });
  if (variant === "rust-list" || variant === "rust-status") await app.press("id:impl-rust");
  if (variant === "nsh-tree") await app.press("id:impl-tree");
  if (variant === "status" || variant === "rust-status") await app.press("id:layout-status");
  return app;
}

/** The ID of the selected row: an issue ID, a header's `status:` ID, or `none`. */
const seenKeys = new WeakMap<App, Map<string, string>>();

export function selected(app: App): string {
  const found = app.texts().find((t) => t.startsWith("id "));
  if (found === undefined) throw new Error("no selected ID on screen");
  const id = found.slice(3);
  let keys = seenKeys.get(app);
  if (!keys) { keys = new Map(); seenKeys.set(app, keys); }
  keys.set(id, selectedKey(app));
  return id;
}

/** The key of the selected issue, from the status line. */
export function selectedKey(app: App): string {
  const status = app.texts().find((t) => t.includes(" rows, selected "));
  return /selected ([^\s,]+)/.exec(status ?? "")?.[1] ?? "";
}

/** How many rows the layout has now, from the status line. */
export function rowCount(app: App): number {
  const status = app.texts().find((t) => t.includes(" rows, selected "));
  return Number(/(\d+) rows/.exec(status ?? "")?.[1]);
}

/** The place of the selected row, from the status line: 1 is the first row. */
export function rowNumber(app: App): number {
  const status = app.texts().find((t) => t.includes(" rows, selected "));
  return Number(/row (\d+)$/.exec(status ?? "")?.[1]);
}

/** Presses `key` `times` times. */
export async function pressTimes(app: App, key: string, times: number) {
  for (let i = 0; i < times; i++) await app.keyboard.press(key);
}

/** Checks that row `id` is on screen and inside the list area, whole. */
export function expectInView(app: App, id: string) {
  const box = app.layout(rowSelector(app, id));
  expect(box).not.toBeNull();
  expect(box?.hidden).toBe(false);
  expect(box?.y ?? -1).toBeGreaterThanOrEqual(LIST_TOP);
  expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(LIST_BOTTOM);
}

/** A small set of issues for tests of the ends of the list. Build the tree: 1 > 2 > 4, 1 > 3, 5. */
export const TINY = [
  ["1", "APP-1", null, 0, "Epic", "To Do", "todo", "Epic one"],
  ["2", "APP-2", "1", 1, "Story", "In Progress", "progress", "Story under one"],
  ["3", "APP-3", "1", 1, "Story", "Done", "done", "Another story under one"],
  ["4", "APP-4", "2", 2, "Task", "To Do", "todo", "Task under two"],
  ["5", "OPS-1", null, 0, "Story", "Done", "done", "A story with no parent"],
].map(([id, key, parentId, level, issueType, status, statusCategory, title]) => ({
  id,
  key,
  project: String(key).split("-")[0],
  parentId,
  level,
  issueType,
  status,
  statusCategory,
  title,
}));

/** `modules` for `openProbe`: Rust gives `issues` instead of the fixture. */
export function withIssues(issues: unknown) {
  return { "list-native": { "Fixture.issues": issues as {}, "Fixture.dataset": issues === TINY ? "tiny" : Array.isArray(issues) && issues.length === 0 ? "empty" : "error" } };
}

/** Rust's test_id is static per cell, so find its row by accessible name; TSX keeps ID selectors.
 * The name comes from the accessibility snapshot, which can hold a stale node. The name must also
 * match a real node, and counts and layouts come from the real node tree. */
export function rowSelector(app: App, id: string): string {
  if (app.count("id:rust-row") === 0) return `id:row-${id}`;
  const key = seenKeys.get(app)?.get(id) ?? TINY.find((r) => r.id === id)?.key ?? (id === "10000" ? "APP-100" : "");
  const prefix = id.startsWith("status:") ? `${id.slice(7)}, ` : `${key} `;
  const names: string[] = [];
  const walk = (node: NonNullable<ReturnType<App["accessibility"]>>) => {
    if (node.role === "treeitem" && node.name.startsWith(prefix)) names.push(node.name);
    node.children.forEach(walk);
  };
  const tree = app.accessibility("id:list");
  if (tree) walk(tree);
  const name = names.find((n) => app.count(`label:${n}`) > 0);
  return name === undefined ? `id:missing-row-${id}` : `label:${name}`;
}

export function arrowSelector(app: App, id: string): string {
  return app.count("id:rust-row") > 0 ? `${rowSelector(app, id)} >> role:button` : `id:arrow-${id}`;
}
