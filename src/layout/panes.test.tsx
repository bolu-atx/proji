// Moving between panes with F6 and Shift+F6, the action context of each pane, and what happens when
// the focused pane hides. NONE OF THESE TESTS HAVE BEEN RUN. The headless driver has no query for
// the focused view, so these tests read the focus from what it changes: the hints of the focused
// pane, and which pane action runs on a plain `j`. The outline is checked in a macOS window
// (native/focus-visible.native.tsx) and by eye.

import { expect, test } from "nsh/test";

import { lastRun, paneShows, ready, SMALL, viewName, where, type TestApp } from "./test-driver";

async function showView(app: TestApp, key: string, name: string) {
  await app.keyboard.press(key);
  await app.waitUntil(() => viewName(app) === name);
}

test("F6 goes sidebar, main, details and wraps; Shift+F6 goes the other way", async () => {
  const app = await ready({ size: SMALL });
  await showView(app, "mod+1", "issues");
  expect(where(app)).toBe("list");
  await app.keyboard.press("f6");
  expect(where(app)).toBe("details");
  await app.keyboard.press("f6");
  expect(where(app)).toBe("sidebar");
  await app.keyboard.press("f6");
  expect(where(app)).toBe("list");
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("sidebar");
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("details");
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("list");
});

test("F6 skips the sidebar while it is hidden, in both directions", async () => {
  const app = await ready();
  await showView(app, "mod+1", "issues");
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  for (const key of ["f6", "f6", "f6", "shift+f6", "shift+f6", "shift+f6"]) {
    await app.keyboard.press(key);
    expect(where(app)).not.toBe("sidebar");
  }
  // Two steps in either direction come back to where they started.
  await app.keyboard.press("f6");
  await app.keyboard.press("f6");
  expect(where(app)).toBe("list");
});

test("hiding the sidebar while it has the focus moves the focus to the main area", async () => {
  const app = await ready();
  await showView(app, "mod+3", "sprint");
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("sidebar");
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  await app.waitUntil(() => where(app) === "sprint");
  // The focus is in the main area: F6 goes to the details pane, not around the hidden sidebar.
  await app.keyboard.press("f6");
  expect(where(app)).toBe("details");
});

test("hiding the sidebar does not move the focus from another pane", async () => {
  const app = await ready();
  await showView(app, "mod+1", "issues");
  await app.keyboard.press("f6");
  expect(where(app)).toBe("details");
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  expect(where(app)).toBe("details");
});

test("each pane has its own action context: the main area's is its view's", async () => {
  const app = await ready();
  expect(where(app)).toBe("global"); // no view: the main area has the global context
  for (const [key, view, context] of [
    ["mod+1", "issues", "list"],
    ["mod+2", "planning", "planning"],
    ["mod+3", "sprint", "sprint"],
    ["mod+4", "gantt", "timeline"],
  ] as const) {
    await showView(app, key, view);
    expect(where(app)).toBe(context);
    await app.keyboard.press("j");
    expect(lastRun(app)).toBe(`${context}.next`);
  }
});

test("a plain key runs the focused pane's action, and nothing in the sidebar", async () => {
  const app = await ready();
  await showView(app, "mod+1", "issues");
  await app.keyboard.press("f6");
  await app.keyboard.press("j");
  expect(lastRun(app)).toBe("details.next");
  await app.keyboard.press("f6"); // the sidebar
  await app.keyboard.press("mod+4");
  await app.waitUntil(() => viewName(app) === "gantt");
  expect(lastRun(app)).toBe("view.gantt");
  await app.keyboard.press("j"); // the sidebar has no `j` action
  expect(lastRun(app)).toBe("view.gantt");
  await app.keyboard.press("f6"); // the main area, now the Gantt view
  await app.keyboard.press("j");
  expect(lastRun(app)).toBe("timeline.next");
});

test("global actions run from every pane", async () => {
  const app = await ready();
  for (const pane of ["f6", "f6", "f6"]) {
    await app.keyboard.press(pane);
    await app.keyboard.press("mod+2");
    expect(lastRun(app)).toBe("view.planning");
    await app.keyboard.press("mod+1");
    expect(lastRun(app)).toBe("view.issues");
  }
});

test("F6 ends an open sequence and does not move the focus", async () => {
  const app = await ready();
  await showView(app, "mod+1", "issues");
  await app.keyboard.press("g");
  await app.waitFor("id:sequence-hints");
  await app.keyboard.press("f6");
  await app.waitUntil(() => !app.shows("id:sequence-hints"));
  expect(where(app)).toBe("list"); // the wrong key was consumed: pane.next did not run
  await app.keyboard.press("f6");
  expect(where(app)).toBe("details");
});

test("Tab reaches the title bar, the rail, the sidebar and the details pane", async () => {
  const app = await ready();
  const seen = new Set<string>();
  for (let i = 0; i < 30; i++) {
    await app.keyboard.press("tab");
    seen.add(where(app));
  }
  // The sidebar and the details pane are stops of Tab, so their context shows up.
  expect(seen.has("sidebar")).toBe(true);
  expect(seen.has("details")).toBe(true);
});

test("the panes are regions with names for screen readers", async () => {
  const app = await ready();
  for (const [id, name] of [["pane:sidebar:body", "Sidebar"], ["pane:main:body", "Main"], ["pane:details:body", "Details"]] as const) {
    const node = app.accessibility(`id:${id}`);
    expect(node?.role).toBe("region");
    expect(node?.label).toBe(name);
  }
  expect(app.accessibility("id:rail")?.role).toBe("navigation");
  expect(app.accessibility("id:rail")?.label).toBe("Views");
});

// With no view, the sidebar and the main area share the "global" context, so a context change
// cannot end a sequence. Only the pane's own focus handler can. The focus comes from a ref into a
// focusable view in the main area; a click does the same on macOS (native/pane-click.native.tsx).
test("focus that comes into another pane with the same context ends an open sequence", async () => {
  const app = await ready();
  await app.keyboard.press("shift+f6");
  await app.waitUntil(() => where(app) === "sidebar");
  await app.keyboard.press("g");
  await app.waitFor("id:sequence-hints"); // a plain press does not end it
  await app.press("id:focus:main"); // a plain button: its handler calls `focus()` on a view in the main area
  await app.waitUntil(() => app.texts().includes("pressed: 1"));
  await app.waitUntil(() => !app.shows("id:sequence-hints"));
  expect(lastRun(app)).toBe("none");
});

test("the focused pane is set by real focus: a pane that cannot take it leaves the context alone", async () => {
  // Only `onFocusIn` sets the context. With the sidebar hidden, the "sidebar" pane cannot be
  // focused, so Shift+F6 from the main area goes to the details pane and the context follows it.
  const app = await ready();
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("details");
});
