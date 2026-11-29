// What screen readers get from each view, read from `app.accessibility()` with real rows on
// screen. An empty result would prove nothing (docs/verification.md), so every test first checks
// that the rows are there. Each row must tell its level, whether it is open or closed, and
// whether it is selected.

import { expect, test, type App } from "nsh/test";

import { TINY, openProbe, withIssues, arrowSelector } from "./driver";

type Node = NonNullable<ReturnType<App["accessibility"]>>;

/** The accessibility nodes of the rows, by name. A name can have more than one node. */
function rows(app: App, container: string): Node[] {
  const tree = app.accessibility(container);
  expect(tree).not.toBeNull();
  expect(tree?.role).toBe("tree");
  const found: Node[] = [];
  const walk = (node: Node) => {
    if (node.role === "treeitem") found.push(node);
    node.children.forEach(walk);
  };
  walk(tree as Node);
  return found;
}

function named(list: Node[], name: string): Node {
  const node = list.find((n) => n.name === name);
  expect(node).toBeDefined();
  return node as Node;
}

for (const [variant, container] of [["flat-list", "id:list"], ["nsh-tree", "id:tree"], ["rust-list", "id:list"]] as const) {
  test(`${variant}: each row has its level, and a parent says whether it is open`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    const list = rows(app, container);
    expect(list.length).toBeGreaterThanOrEqual(5);
    expect(named(list, "APP-1 Epic one")).toMatchObject({ level: 1, expanded: true, selected: true });
    expect(named(list, "APP-2 Story under one")).toMatchObject({ level: 2, expanded: true, selected: false });
    expect(named(list, "APP-4 Task under two").level).toBe(3);
    expect(named(list, "APP-3 Another story under one").level).toBe(2);
    expect(named(list, "OPS-1 A story with no parent").level).toBe(1);
  });

  test(`${variant}: a leaf has no open or closed state`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    const list = rows(app, container);
    for (const name of ["APP-4 Task under two", "APP-3 Another story under one", "OPS-1 A story with no parent"]) {
      expect(named(list, name).expanded ?? null).toBeNull();
    }
  });

  test(`${variant}: closing a row changes its state, and moving changes which row is selected`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await app.keyboard.press("j");
    await app.keyboard.press("left");
    const list = rows(app, container);
    expect(named(list, "APP-2 Story under one")).toMatchObject({ expanded: false, selected: true });
    expect(named(list, "APP-1 Epic one")).toMatchObject({ expanded: true, selected: false });
    expect(list.filter((n) => n.selected).length).toBeGreaterThanOrEqual(1);
    expect(list.every((n) => n.name !== "APP-4 Task under two")).toBe(true);
  });

  test(`${variant}: the container is a tree with a name`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    const tree = app.accessibility(container);
    expect(tree).toMatchObject({ role: "tree", name: "Issues" });
  });
}

for (const variant of ["flat-list", "rust-list"] as const) {
test(`${variant}: a row's arrow is a button that says what it does, and a leaf has none`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  const tree = app.accessibility("id:list") as Node;
  const epic = tree.children.find((n) => n.name === "APP-1 Epic one") as Node;
  expect(epic.children.map((c) => `${c.role}:${c.name}`)).toEqual(["button:Close"]);
  const leaf = tree.children.find((n) => n.name === "OPS-1 A story with no parent") as Node;
  expect(leaf.children).toEqual([]);
});

}

test("nsh-tree: a row's own content adds no second tree item", async () => {
  const app = await openProbe("nsh-tree", withIssues(TINY));
  const items = rows(app, "id:tree");
  expect(items.filter((n) => n.name === "APP-1 Epic one").length).toBe(1);
});

for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: group headers and issues are tree items with level, open state and selection`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  const list = rows(app, "id:list");
  expect(list.length).toBe(8);
  expect(named(list, "To Do, 2 issues")).toMatchObject({ level: 1, expanded: true, selected: false });
  expect(named(list, "APP-1 Epic one")).toMatchObject({ level: 1, selected: true });
  expect(named(list, "APP-1 Epic one").expanded ?? null).toBeNull();
  await app.press(arrowSelector(app, "status:To Do"));
  const closed = rows(app, "id:list");
  expect(named(closed, "To Do, 2 issues")).toMatchObject({ expanded: false, selected: true });
});

}
