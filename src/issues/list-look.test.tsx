// Accessibility, sizes and both themes of the list. NONE OF THESE TESTS HAS BEEN RUN. The look itself
// is checked by eye with native/screenshots.test.tsx (see the report).

import { expect, test } from "nsh/test";

import { listQuery, SAMPLES, sampleRead } from "./sample-data";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const TREE = { "issues.view": "all", "issues.layout.all": "tree" };
const STATUS = { "issues.view": "all", "issues.layout.all": "status" };

test("the list is a tree, and every row says its level, whether it is open, and whether it is selected", async () => {
  const { app } = await openList({ storage: TREE });
  expect(app.accessibility("id:list")?.role).toBe("tree");
  await app.press("id:row:143");
  const subtask = app.accessibility("id:row:143")!;
  expect(subtask.role).toBe("treeitem");
  expect(subtask.level).toBe(3);
  expect(subtask.selected).toBe(true);
  expect(subtask.expanded ?? null).toBeNull(); // a leaf has no open state
  const parent = app.accessibility("id:row:142")!;
  expect(parent.level).toBe(2);
  expect(parent.expanded).toBe(true);
  expect(parent.selected).toBe(false);
  // The name has Rust's words: key, title, status, parent, count and labels.
  expect(parent.label).toContain("APP-142, Keep the selected issue");
  expect(parent.label).toContain("Status: In Progress.");
});

test("group headers and counts have names, and the arrow is a button with a name", async () => {
  const { app } = await openList({ storage: STATUS });
  const group = app.accessibility("id:row:status:new:To Do")!;
  expect(group.label).toMatch(/^To Do, \d+ issues, expanded$/);
  expect(group.level).toBe(1);
  expect(group.expanded).toBe(true);
  expect(app.accessibility("id:arrow:status:new:To Do")?.role).toBe("button");
  expect(app.accessibility("id:arrow:status:new:To Do")?.label).toBe("Close");
  expect(app.accessibility("id:sidebar:all")?.name).toBe("All Issues, 25 issues");
});

test("row heights are 36 and group headers 32, and the view header is 44 high", async () => {
  const { app } = await openList({ storage: STATUS });
  expect(app.layout("id:row:143")?.height).toBe(36);
  expect(app.layout("id:row:status:new:To Do")?.height).toBe(32);
  expect(app.layout("id:view-header")?.height).toBe(44);
});

test("the tree indents 20 points a level, and a level number shows below the last indent", async () => {
  // The base chain has seven levels. Give it a saved parent to exercise level eight.
  const stand = createStandIn({ samples: SAMPLES.map((sample) => sample.id === "170" ? { ...sample, parent: "110" } : sample) });
  const { app } = await openList({ stand, storage: TREE });
  const x = (id: string) => app.layout(`id:arrow:${id}`)?.x ?? 0;
  expect(x("142") - x("100")).toBe(20);
  // The chain of eight levels: the indent stops at the fifth level, and the level number shows.
  expect(app.shows("id:row:176")).toBe(true);
  expect(app.accessibility("id:row:176")?.level).toBe(8);
  expect(app.texts()).toContain("L8");
  expect(app.texts()).not.toContain("L5");
});

test("a long title is cut short and never pushes the date out of the row", async () => {
  const { app } = await openList({ storage: { "issues.view": "mine", "issues.layout.mine": "status" } });
  const row = app.layout("id:row:170")!;
  const main = app.layout("id:pane:main")!;
  expect(row.x + row.width).toBeLessThanOrEqual(main.x + main.width + 1);
  expect(row.height).toBe(36);
});

test("labels hide in a narrow main area and show in a wide one, before the title gets too short", async () => {
  const wide = await openList({ storage: STATUS, width: 1280, height: 800 });
  expect(wide.app.texts()).toContain("export");
  const narrow = await openList({ storage: STATUS, width: 1000, height: 640 });
  expect(narrow.app.texts()).not.toContain("export");
  expect(narrow.app.shows("id:row:170")).toBe(true);
});

test("every row keeps its title and stays inside the list, also with markers, a warning, a parent's key or a deep indent", async () => {
  for (const layout of ["tree", "status"] as const) {
    const rows = sampleRead(listQuery("all", layout)).rows.filter((row) => row.kind === "issue");
    for (const width of [1000, 1100, 1200, 1280]) {
      const { app } = await openList({ storage: { "issues.view": "all", "issues.layout.all": layout }, width, height: 1600 });
      await app.waitFor(`id:title:${rows[0]!.id}`);
      const list = app.layout("id:list")!;
      const bad: string[] = [];
      for (const row of rows) {
        const title = app.layout(`id:title:${row.id}`);
        if (title === null || title.width < 48) bad.push(`${row.key}: title ${title?.width ?? "none"}`);
        const date = app.layout(`id:date:${row.id}`);
        if (date === null || date.x + date.width > list.x + list.width + 1) bad.push(`${row.key}: date ${date === null ? "none" : "cut off"}`);
      }
      expect({ layout, width, bad }).toEqual({ layout, width, bad: [] });
      app.dispose();
    }
  }
});

test("both themes draw the list, with the selected row in the accent color of the theme", async () => {
  for (const [colorScheme, accent] of [["light", "#e9e9eeff"], ["dark", "#25262cff"]] as const) {
    const { app } = await openList({ storage: TREE, colorScheme });
    await app.press("id:row:142");
    expect(app.viewStyle("id:row:142")?.backgroundColor).toBe(accent);
    expect(app.viewStyle("id:row:144")?.backgroundColor ?? null).not.toBe(accent);
  }
});

test("the state texts do not show a made-up account ID, and no key of the settings", async () => {
  const { app } = await openList({ storage: TREE });
  const all = app.texts().join("\n") + JSON.stringify(app.storage());
  expect(all).not.toContain("stand-in-account-0001");
  expect(Object.keys(app.storage()).every((key) => key.startsWith("issues.") || key === "hintBar" || key.startsWith("sidebar."))).toBe(true);
});

test("the sidebar names the saved projects and marks the current one by more than color", async () => {
  const { app } = await openList({ stand: createStandIn({ samples: SAMPLES }), storage: TREE });
  expect(app.texts()).toContain("Mobile App");
  expect(app.texts()).toContain("Operations");
  expect(app.accessibility("id:sidebar:all")?.selected).toBe(true);
  expect(app.accessibility("id:sidebar:mine")?.selected).toBe(false);
});
