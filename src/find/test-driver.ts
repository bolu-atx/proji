// What the find tests share: the real app with a stand-in session (`openList`), opening the window, typing, and
// reading the rows that screen readers hear. NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import type { AccessibilityNode } from "nsh/test";

import { openList, type ListApp } from "../issues/test-driver";

export { hold, openList, selected, shownIds, type ListApp } from "../issues/test-driver";

/** The search field of the find window (its `searchAccessibilityLabel`). */
export const FIELD = "label:Find an issue";

/** Opens the window with Cmd+F and waits for its search field. */
export async function openFind(app: ListApp) {
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.waitFor(FIELD);
}

/** Types into the field (it replaces the text). */
export async function typeFind(app: ListApp, text: string) {
  await app.clear(FIELD);
  if (text !== "") await app.type(FIELD, text);
}

/** The rows that screen readers hear in the window, in order: a row's name is Rust's `name`. */
export function findRows(app: ListApp): { name: string; selected: boolean; disabled: boolean }[] {
  const found: { name: string; selected: boolean; disabled: boolean }[] = [];
  const walk = (node: AccessibilityNode) => {
    if (node.role === "option") found.push({ name: node.name, selected: node.selected === true, disabled: node.disabled });
    for (const child of node.children) walk(child);
  };
  const root = app.accessibility("id:find-command");
  if (root !== null) walk(root);
  return found;
}

export const rowNames = (app: ListApp) => findRows(app).map((row) => row.name);
export const highlightedName = (app: ListApp) => findRows(app).find((row) => row.selected)?.name ?? null;

/** Opens the app in All Issues, tree layout, with the stand-in the test made. */
export const inAll = (options: Parameters<typeof openList>[0] = {}) =>
  openList({ ...options, storage: { "issues.view": "all", "issues.layout.all": "tree", ...options.storage } });
