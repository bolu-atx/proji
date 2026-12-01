// The app rail, with the test app's four views: keyboard, mouse, tooltips with shortcuts, the
// current view without color, screen readers, and the real app's rail. Tooltip tests rely on the keyboard focus showing a tooltip at once (NSH docs for
// `tooltip`).

import { expect, test } from "nsh/test";

import { openStart, StartClient } from "../start/start-bridge-client";

import { frame, lastRun, LARGE, near, ready, viewName, where, type TestApp } from "./test-driver";

const VIEWS = [
  ["issues", "Issues"],
  ["planning", "Planning"],
  ["sprint", "Sprint"],
  ["gantt", "Gantt"],
] as const;

test("the rail shows every view it is given, in order, inside its 64 points", async () => {
  const app = await ready();
  const tops = VIEWS.map(([id]) => frame(app, `rail:${id}`).y);
  expect([...tops].sort((a, b) => a - b)).toEqual(tops);
  for (const [id, label] of VIEWS) {
    const item = frame(app, `rail:${id}`);
    expect(item.x).toBeGreaterThanOrEqual(0);
    expect(item.x + item.width).toBeLessThanOrEqual(64);
    expect(app.texts()).toContain(label);
  }
  near(frame(app, "rail").width, 64);
});

test("Cmd+1 to Cmd+4 switch views, and the rail marks the current one", async () => {
  const app = await ready();
  for (const [index, [id, label]] of VIEWS.entries()) {
    await app.keyboard.press(`mod+${index + 1}`);
    await app.waitUntil(() => viewName(app) === id);
    expect(lastRun(app)).toBe(`view.${id}`);
    for (const [other] of VIEWS) {
      const node = app.accessibility(`id:rail:${other}`);
      expect(node?.selected).toBe(other === id);
      expect(app.shows(`id:rail:${other}:current`)).toBe(other === id);
    }
    expect(app.accessibility(`id:rail:${id}`)?.name).toBe(label);
  }
});

test("a click on a rail item switches views, as its key does", async () => {
  const app = await ready();
  for (const [id] of VIEWS) {
    await app.press(`id:rail:${id}`);
    await app.waitUntil(() => viewName(app) === id);
    expect(lastRun(app)).toBe(`view.${id}`);
  }
});

test("the current view does not depend on color alone: a bar and a medium label mark it", async () => {
  const app = await ready();
  expect(app.shows("id:rail:issues:current")).toBe(false);
  await app.keyboard.press("mod+1");
  await app.waitUntil(() => app.shows("id:rail:issues:current"));
  const bar = frame(app, "rail:issues:current");
  expect(bar.width).toBeLessThanOrEqual(2);
  expect(bar.height).toBeGreaterThan(16);
  // A different background as well.
  const selected = app.viewStyle("id:rail:issues")?.backgroundColor;
  const other = app.viewStyle("id:rail:planning")?.backgroundColor;
  expect(selected).not.toBe(other);
});

test("every rail item has an accessible name, a role and a shortcut hint", async () => {
  const app = await ready();
  for (const [id, label] of VIEWS) {
    const node = app.accessibility(`id:rail:${id}`);
    expect(node?.role).toBe("button");
    expect(node?.label).toBe(label);
    expect(node?.disabled).toBe(false);
  }
  // `app.accessibility()` shows no hint field (docs/nsh.md, story 2.1), so the shortcut text is
  // checked in the tooltip test below.
});

test("a rail item shows its name and shortcut in a tooltip when the keyboard focuses it", async () => {
  const app = await ready();
  // Tab until a rail item has the focus: the title bar button comes first.
  for (let i = 0; i < 8 && !app.shows("id:rail:issues:tooltip"); i++) await app.keyboard.press("tab");
  await app.waitFor("id:rail:issues:tooltip");
  expect(app.texts()).toContain("⌘1");
});

test("the title bar's sidebar button shows its name and shortcut in a tooltip on keyboard focus", async () => {
  const app = await ready();
  await app.keyboard.press("tab");
  await app.waitFor("id:sidebar-toggle:tooltip");
  expect(app.texts()).toContain("⌘\\");
  expect(app.texts().filter((t) => t === "Show or hide the sidebar").length).toBeGreaterThanOrEqual(1);
});

test("a rail item is a stop of Tab and Space or Return runs it", async () => {
  const app = await ready();
  for (let i = 0; i < 8 && !app.shows("id:rail:issues:tooltip"); i++) await app.keyboard.press("tab");
  expect(app.shows("id:rail:issues:tooltip")).toBe(true);
  await app.keyboard.press("enter");
  await app.waitUntil(() => viewName(app) === "issues");
  expect(where(app)).toBe("global"); // the focus is in the rail, which is no pane
});

test("the rail's width is the same at 1000x640 and in both themes", async () => {
  for (const size of [LARGE, { platform: "macos", width: 1000, height: 640 } as const]) {
    for (const colorScheme of ["light", "dark"] as const) {
      const app = await ready({ size, colorScheme });
      near(frame(app, "rail").width, 64);
      near(frame(app, "rail").x, 0);
    }
  }
});

test("the app's rail has its four views and then Settings, and each one's key selects it and only it", async () => {
  const app = await openStart(new StartClient({ stands: [{}] }), { wait: "id:list" });
  expect(app.layout("id:rail")?.width).toBe(64);
  const items = [...VIEWS, ["settings", "Settings"]] as const;
  const keys = ["mod+1", "mod+2", "mod+3", "mod+4", "mod+,"]; // docs/views.md
  for (const [id, name] of items) expect(app.accessibility(`id:rail:${id}`)?.name).toBe(name);
  const tops = items.map(([id]) => app.layout(`id:rail:${id}`)!.y);
  expect([...tops].sort((a, b) => a - b)).toEqual(tops);
  const selected = () => items.map(([id]) => id).filter((id) => app.accessibility(`id:rail:${id}`)?.selected === true);
  expect(selected()).toEqual(["issues"]);
  for (const at of [3, 1, 2, 0, 4]) {
    await app.keyboard.press(keys[at]!);
    await app.waitUntil(() => selected().join() === items[at]![0]);
  }
});

/** How many texts on screen read like `⌘3`, for each digit. */
function shortcutTexts(app: TestApp) {
  const counts: Record<string, number> = {};
  for (const text of app.texts()) if (/^⌘\d$/.test(text)) counts[text] = (counts[text] ?? 0) + 1;
  return counts;
}

test("the shortcut that a rail item shows is the key that runs it", async () => {
  // Nothing here knows the keys: the test reads the shortcut from the item's tooltip and presses it.
  const app = await ready();
  await app.keyboard.press("tab"); // the sidebar button in the title bar
  await app.keyboard.press("tab"); // the light and dark button
  await app.waitFor("id:color-scheme-toggle:tooltip");
  for (const [id] of VIEWS) {
    const before = shortcutTexts(app);
    await app.keyboard.press("tab"); // the next rail item
    await app.waitFor(`id:rail:${id}:tooltip`);
    const after = shortcutTexts(app);
    const shown = Object.keys(after).filter((text) => after[text]! > (before[text] ?? 0));
    expect(shown.length).toBe(1); // the tooltip added one shortcut
    await app.keyboard.press(`mod+${shown[0]!.slice(1)}`); // "⌘3" is Cmd+3
    await app.waitUntil(() => viewName(app) === id);
    expect(lastRun(app)).toBe(`view.${id}`);
  }
});
