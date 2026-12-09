// The default layout, the sidebar choice and the themes, in a headless macOS window. NONE OF THESE
// TESTS HAVE BEEN RUN. Real window checks (title bar drag, window buttons, minimum window size,
// the look) are manual: see the packaged-app list in the story report.

import { expect, test } from "nsh/test";
import { layoutActions } from "./layout-actions";

import { frame, LARGE, near, paneShows, ready, SMALL, viewName } from "./test-driver";

test("the default layout at 1280x800 and 1000x640: title bar, rail, panes, hint bar", async () => {
  for (const size of [LARGE, SMALL]) {
    const app = await ready({ size });
    const bar = frame(app, "title-bar");
    expect(bar.y).toBe(0);
    near(bar.width, size.width);
    expect(bar.height).toBeGreaterThanOrEqual(36);
    const rail = frame(app, "rail");
    near(rail.x, 0);
    near(rail.width, 64);
    expect(rail.y).toBeGreaterThanOrEqual(bar.y + bar.height - 1);
    const sidebar = frame(app, "pane:sidebar");
    const main = frame(app, "pane:main");
    const details = frame(app, "pane:details");
    near(sidebar.x, 64);
    near(sidebar.width, 224);
    near(details.width, 320);
    near(details.x + details.width, size.width);
    near(main.x, sidebar.x + sidebar.width);
    near(main.width, size.width - 64 - 224 - 320);
    expect(main.width).toBeGreaterThanOrEqual(320);
    const hints = frame(app, "hint-bar");
    near(hints.height, 28);
    near(hints.y + hints.height, size.height);
    // Nothing is hidden or clipped away.
    for (const id of ["title-bar", "rail", "pane:sidebar", "pane:main", "pane:details", "hint-bar"]) {
      expect(frame(app, id).hidden).toBe(false);
    }
  }
});

test("the hint bar and the sidebar toggle show the sidebar action with its key from the list", async () => {
  const app = await ready();
  expect(app.shows("id:hint:sidebar.toggle")).toBe(true);
  expect(app.texts()).toContain("Show or hide the sidebar");
  expect(app.texts()).toContain("⌘\\");
});

test("Cmd+\\ hides and shows the sidebar, and saves the choice for the view", async () => {
  const app = await ready();
  expect(paneShows(app, "sidebar")).toBe(true);
  const before = frame(app, "pane:main").width;
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  expect(app.storage()).toEqual({ "sidebar.none": "hidden" });
  // The main area uses the room, and the rail stays.
  expect(frame(app, "pane:main").width).toBeGreaterThan(before + 200);
  near(frame(app, "rail").width, 64);
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => paneShows(app, "sidebar"));
  expect(app.storage()).toEqual({ "sidebar.none": "shown" });
  near(frame(app, "pane:main").width, before);
});

test("Cmd+Shift+\\ hides and shows the details pane, and saves the choice for the view", async () => {
  const app = await ready();
  expect(paneShows(app, "details")).toBe(true);
  const before = frame(app, "pane:main").width;
  await app.keyboard.press("mod+shift+\\");
  await app.waitUntil(() => !paneShows(app, "details"));
  expect(app.storage()).toEqual({ "details.none": "hidden" });
  expect(frame(app, "pane:main").width).toBeGreaterThan(before + 200);
  await app.keyboard.press("mod+shift+\\");
  await app.waitUntil(() => paneShows(app, "details"));
  expect(app.storage()).toEqual({ "details.none": "shown" });
  near(frame(app, "pane:main").width, before);
});

test("a side pane can grow past the old limits, and the main area keeps its minimum", async () => {
  const app = await ready({ size: LARGE });
  // Old limits: the sidebar at most 360, the details pane at most 480.
  await app.keyboard.press("f6"); // the sidebar has the focus (F6 goes from the main area to the details pane: twice back)
  for (let i = 0; i < 40; i++) await app.keyboard.press("mod+alt+right");
  const widths = () => ({ sidebar: frame(app, "pane:sidebar").width, details: frame(app, "pane:details").width, main: frame(app, "pane:main").width });
  const now = widths();
  expect(Math.max(now.sidebar, now.details)).toBeGreaterThan(480);
  expect(now.main).toBeGreaterThanOrEqual(320 - 1);
});

test("the sidebar button in the title bar and the hint run the same action", async () => {
  const app = await ready();
  await app.press("id:sidebar-toggle");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  await app.press("id:hint:sidebar.toggle");
  await app.waitUntil(() => paneShows(app, "sidebar"));
  const listed = layoutActions({ toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => false, resize() {}, resetSidebar() {} }).find((a) => a.id === "sidebar.toggle");
  expect(app.accessibility("id:sidebar-toggle")?.name).toBe(listed?.label);
});

test("a saved hidden sidebar stays hidden after a restart, and never shows first", async () => {
  const app = await ready({ storage: { "sidebar.none": "hidden" }, sidebar: "any" });
  expect(paneShows(app, "sidebar")).toBe(false);
  // A real wait, longer than the read limit (300 ms): the sidebar must not show by default later.
  await app.wait(500);
  expect(paneShows(app, "sidebar")).toBe(false);
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => paneShows(app, "sidebar"));
});

test("a missing, empty or bad saved value shows the sidebar", async () => {
  const cases: Record<string, string>[] = [{}, { "sidebar.none": "" }, { "sidebar.none": "garbage" }, { "sidebar.none": "Hidden" }, { "sidebar.none": "shown" }];
  for (const storage of cases) {
    const app = await ready({ storage });
    expect(paneShows(app, "sidebar")).toBe(true);
  }
});

test("each view keeps its own sidebar choice", async () => {
  // The choice of "issues" is saved. With no view, the sidebar shows.
  const app = await ready({ storage: { "sidebar.issues": "hidden" } });
  expect(paneShows(app, "sidebar")).toBe(true);
  await app.keyboard.press("mod+1");
  await app.waitUntil(() => viewName(app) === "issues");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  // Another view has no saved choice, so it shows the sidebar.
  await app.keyboard.press("mod+2");
  await app.waitUntil(() => viewName(app) === "planning");
  await app.waitUntil(() => paneShows(app, "sidebar"));
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  expect(app.storage()).toEqual({ "sidebar.issues": "hidden", "sidebar.planning": "hidden" });
  await app.keyboard.press("mod+1");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
});

test("hiding the hint bar gives its height to the panes", async () => {
  const app = await ready();
  near(frame(app, "pane:main").height + frame(app, "title-bar").height + frame(app, "hint-bar").height, LARGE.height);
  await app.keyboard.press("mod+/");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  near(frame(app, "pane:main").height + frame(app, "title-bar").height, LARGE.height);
});

test("both themes use the theme tokens, in light and dark, at both sizes", async () => {
  const tokens = {
    light: { root: "#ffffffff", rail: "#f7f7f8ff", sidebar: "#f7f7f8ff" },
    dark: { root: "#101113ff", rail: "#0b0c0eff", sidebar: "#0b0c0eff" },
  } as const;
  for (const size of [LARGE, SMALL]) {
    for (const colorScheme of ["light", "dark"] as const) {
      const app = await ready({ size, colorScheme });
      expect(app.viewStyle("id:root")?.backgroundColor).toBe(tokens[colorScheme].root);
      expect(app.viewStyle("id:rail")?.backgroundColor).toBe(tokens[colorScheme].rail);
      expect(app.viewStyle("id:pane:sidebar")?.backgroundColor).toBe(tokens[colorScheme].sidebar);
      expect(app.viewStyle("id:pane:main")?.backgroundColor).toBe(tokens[colorScheme].root);
    }
  }
});

test("a theme change at run time changes the layout colors", async () => {
  const app = await ready();
  expect(app.viewStyle("id:rail")?.backgroundColor).toBe("#f7f7f8ff");
  await app.setColorScheme("dark");
  await app.waitUntil(() => app.viewStyle("id:rail")?.backgroundColor === "#0b0c0eff");
  expect(app.viewStyle("id:root")?.backgroundColor).toBe("#101113ff");
});
