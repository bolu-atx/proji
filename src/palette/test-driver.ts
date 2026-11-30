// What the palette tests share: opening the real app layout of the layout test app, opening the
// palette or the help, and reading the rows and the state of the test app.

import type { AccessibilityNode } from "nsh/test";

import { frame, LARGE, lastRun, ready as readyAt, SMALL, viewName, where, type TestApp } from "../layout/test-driver";

export { frame, LARGE, lastRun, SMALL, viewName, where, type TestApp };

/** Opens the layout test app. `open` takes its path relative to the test file, which sits in this folder. */
export const ready = (options: Parameters<typeof readyAt>[0] = {}) => readyAt({ path: "../layout/test-app.tsx", ...options });

/** The words the search fields are called by (their `searchAccessibilityLabel`). */
export const SEARCH = {
  palette: "label:Search actions",
  help: "label:Search shortcuts and keys",
} as const;

/** The key that shows each view of the layout test app. */
const VIEW_KEYS: Record<string, string> = { issues: "mod+1", planning: "mod+2", sprint: "mod+3", gantt: "mod+4" };

/** Puts the keyboard focus in the main area of a view, so that the action context is the view's.
 * `issues` is the list's (`mainContext`). */
export async function focusView(app: TestApp, id = "issues") {
  await app.keyboard.press(VIEW_KEYS[id]);
  await app.waitUntil(() => viewName(app) === id);
  await app.press("id:focus:main"); // a plain button in the sidebar: its handler calls `focus()`
  await app.waitUntil(() => where(app) !== "global");
}

/** Opens the palette with its own key and waits for its search field. */
export async function openPalette(app: TestApp) {
  await app.keyboard.press("mod+k");
  await app.waitFor("id:palette-command");
  await app.waitFor(SEARCH.palette);
}

/** Opens the help with its own key and waits for its search field. */
export async function openHelp(app: TestApp) {
  await app.keyboard.press("shift+/");
  await app.waitFor("id:help-command");
  await app.waitFor(SEARCH.help);
}

/** The rows that screen readers hear: a row's name is the action's name, and a row that cannot be
 * chosen is disabled. Only the rows in view are made, so a test filters first. */
export function rows(app: TestApp): { name: string; disabled: boolean }[] {
  const found: { name: string; disabled: boolean }[] = [];
  const walk = (node: AccessibilityNode) => {
    if (node.role === "option") found.push({ name: node.name, disabled: node.disabled });
    for (const child of node.children) walk(child);
  };
  const root = app.accessibility();
  if (root !== null) walk(root);
  return found;
}

/** The row of the action labelled `label`, or `undefined` when it does not show. */
export const row = (app: TestApp, label: string) => rows(app).find((r) => r.name === label);

/** How often the actions of the test app ran. */
export function runs(app: TestApp): number {
  return Number(app.texts().find((text) => text.startsWith("runs: "))?.slice("runs: ".length));
}

/** How often the main area took the keyboard focus. The focus going back to it counts one more. */
export function focuses(app: TestApp): number {
  return Number(app.texts().find((text) => text.startsWith("main focus: "))?.slice("main focus: ".length));
}
