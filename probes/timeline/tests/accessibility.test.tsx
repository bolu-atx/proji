// What screen readers get: each row's name comes from Rust, contains the key, title, level, status
// and dates (and the warnings), and does not depend on how the lane is drawn.

import { expect, test } from "nsh/test";

import { namesInView, openProbe, rowNodes, rowNames, selectedRow } from "./driver";

test("a row's name is the one Rust built for it", async () => {
  const app = await openProbe();
  const rows = rowNodes(app);
  expect(rows.length).toBeGreaterThan(5);
  const first = rows[0];
  expect(first.role).toBe("treeitem");
  expect(first.name.startsWith("APP-100 ")).toBe(true);
  expect(first.name).toContain("level 1");
  // APP-100 has no dates of its own: its name says that the range is calculated.
  expect(first.name).toContain("calculated from children");
  expect(first.level).toBe(1);
});

test("a row is selected and its parent says whether it is open", async () => {
  const app = await openProbe();
  const first = selectedRow(app);
  expect(first?.name.startsWith("APP-100 ")).toBe(true);
  expect(first?.expanded).toBe(true);
  expect(app.count("id:row-10020")).toBeGreaterThan(0);
  await app.keyboard.press("left");
  const closed = rowNodes(app)[0];
  expect(closed.name.startsWith("APP-100 ")).toBe(true);
  expect(closed.expanded).toBe(false);
  // The first child (issue 10020) leaves the tree; the next root, OPS-100, comes after APP-100.
  expect(app.count("id:row-10020")).toBe(0);
  expect(rowNodes(app)[1]?.name.startsWith("OPS-100 ")).toBe(true);
});

test("every row's name says its dates or its display type", async () => {
  const app = await openProbe();
  const names = rowNames(app);
  // Every row says one of the display types, or its dates.
  for (const name of names) {
    expect(/, (start|due|no dates|calculated from children|start after due)/.test(name)).toBe(true);
  }
});

test("both approaches give the same accessible names", async () => {
  const app = await openProbe();
  const views = namesInView(app);
  expect(views.length).toBeGreaterThan(5);
  await app.keyboard.press("v");
  expect(namesInView(app)).toEqual(views);
  await app.keyboard.press("v");
  expect(namesInView(app)).toEqual(views);
});

test("the list is a tree with a name", async () => {
  const app = await openProbe();
  const tree = app.accessibility("id:list");
  expect(tree).toMatchObject({ role: "tree", name: "Timeline rows" });
});
