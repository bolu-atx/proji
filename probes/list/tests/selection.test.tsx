// The selection stays on the same issue ID, and in view, when rows close, reorder or change layout.

import { expect, test } from "nsh/test";

import { TINY, expectInView, openProbe, pressTimes, rowCount, rowNumber, selected, selectedKey, withIssues, rowSelector, arrowSelector } from "./driver";

const TREES = ["flat-list", "nsh-tree", "rust-list"] as const;

// The rows of TINY, in the tree layout: APP-1 (id 1), APP-2 (2), APP-4 (4), APP-3 (3), OPS-1 (5).
for (const variant of TREES) {
  test(`${variant}: closing the parent of the selected row selects the parent`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await pressTimes(app, "j", 2);
    expect(selected(app)).toBe("4");
    await app.press(arrowSelector(app, "2"));
    expect(selected(app)).toBe("2");
    expect(rowCount(app)).toBe(4);
  });

  test(`${variant}: closing a grandparent selects the grandparent, and opening it keeps the selection there`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await pressTimes(app, "j", 2);
    expect(selected(app)).toBe("4");
    await app.press(arrowSelector(app, "1"));
    expect(selected(app)).toBe("1");
    expect(rowCount(app)).toBe(2);
    await app.press(arrowSelector(app, "1"));
    expect(selected(app)).toBe("1");
    expect(rowCount(app)).toBe(5);
  });

  test(`${variant}: closing a parent that does not hold the selection leaves the selection alone`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await pressTimes(app, "j", 3);
    expect(selected(app)).toBe("3");
    await app.press(arrowSelector(app, "2"));
    expect(selected(app)).toBe("3");
    expect(rowCount(app)).toBe(4);
  });

  test(`${variant}: after closing the parent of a selected row far down the list, the parent is in view`, async () => {
    const app = await openProbe(variant);
    await pressTimes(app, "j", 90);
    const deep = selected(app);
    for (let i = 0; i < 4; i++) {
      await app.keyboard.press("left");
      expectInView(app, selected(app));
    }
    expect(selected(app)).not.toBe(deep);
  });

  test(`${variant}: the selected issue stays selected and in view when the order changes`, async () => {
    const app = await openProbe(variant);
    await pressTimes(app, "j", 40);
    const id = selected(app);
    const before = rowNumber(app);
    for (const _ of ["reverse", "shuffle", "key"]) {
      await app.keyboard.press("alt+r");
      expect(selected(app)).toBe(id);
      expectInView(app, id);
    }
    expect(rowNumber(app)).toBe(before);
    // In the middle of the cycle the issue was somewhere else.
    await app.keyboard.press("alt+r");
    expect(rowNumber(app)).not.toBe(before);
    expect(selected(app)).toBe(id);
  });

  test(`${variant}: a reorder keeps the children under their parent`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await app.keyboard.press("alt+r");
    // Reversed siblings: OPS-1 first, then APP-1 with its children reversed: APP-3, APP-2, APP-4.
    const keys = app.texts().filter((t) => /^(APP|OPS)-\d+$/.test(t));
    expect(keys).toEqual(["OPS-1", "APP-1", "APP-3", "APP-2", "APP-4"]);
  });
}

for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: the selected issue stays selected and in view when the order changes`, async () => {
  const app = await openProbe(variant);
  await pressTimes(app, "j", 40);
  const id = selected(app);
  for (let i = 0; i < 3; i++) {
    await app.keyboard.press("alt+r");
    expect(selected(app)).toBe(id);
    expectInView(app, id);
  }
});
}


for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: closing the group of the selected issue selects the group's header`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  // The rows are: To Do (APP-1, APP-4), In Progress (APP-2), Done (APP-3, OPS-1). The selection
  // stays on APP-1 when the layout changes.
  expect(selected(app)).toBe("1");
  await app.keyboard.press("j");
  expect(selected(app)).toBe("4");
  await app.press(arrowSelector(app, "status:To Do"));
  expect(selected(app)).toBe("status:To Do");
  await app.press(arrowSelector(app, "status:To Do"));
  expect(selected(app)).toBe("status:To Do");
});
}


test("the selection survives a layout switch and a tree component switch, by issue ID", async () => {
  const app = await openProbe("flat-list");
  await pressTimes(app, "j", 25);
  const id = selected(app);
  await app.press("id:impl-tree");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  await app.press("id:layout-status");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  await app.press("id:layout-tree");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  await app.press("id:impl-list");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  expect(selectedKey(app)).not.toBe("");
});
