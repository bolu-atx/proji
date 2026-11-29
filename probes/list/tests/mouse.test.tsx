// The mouse, in the three views: a press on a row selects it, a press on the arrow opens or closes
// the row and leaves the selection, and the toolbar buttons do what the keys do.

import { expect, test } from "nsh/test";

import { TINY, VARIANTS, openProbe, rowCount, selected, selectedKey, withIssues, rowSelector, arrowSelector } from "./driver";

// TINY in the tree layout: APP-1 (1), APP-2 (2), APP-4 (4), APP-3 (3), OPS-1 (5).
for (const variant of ["flat-list", "nsh-tree", "rust-list"] as const) {
  test(`${variant}: a press on a row selects it, and a press on a parent's row does not open or close it`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await app.press(rowSelector(app, "3"));
    expect(selected(app)).toBe("3");
    await app.press(rowSelector(app, "1"));
    expect(selected(app)).toBe("1");
    expect(rowCount(app)).toBe(5);
    await app.press(rowSelector(app, "1"));
    expect(rowCount(app)).toBe(5);
  });

  test(`${variant}: a press on the arrow opens or closes the row exactly once and leaves the selection`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await app.press(rowSelector(app, "5"));
    await app.press(arrowSelector(app, "1"));
    expect(rowCount(app)).toBe(2);
    expect(selected(app)).toBe("5");
    await app.press(arrowSelector(app, "1"));
    expect(rowCount(app)).toBe(5);
    expect(selected(app)).toBe("5");
  });

  test(`${variant}: the keys still work after a press`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    await app.press(rowSelector(app, "3"));
    await app.keyboard.press("j");
    expect(selectedKey(app)).toBe("OPS-1");
    await app.keyboard.press("k");
    await app.keyboard.press("k");
    expect(selectedKey(app)).toBe("APP-4");
  });
}

for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: a press on a row or a header selects it, and the header's arrow closes the group`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  await app.press(rowSelector(app, "3"));
  expect(selected(app)).toBe("3");
  await app.press(rowSelector(app, "status:In Progress"));
  expect(selected(app)).toBe("status:In Progress");
  expect(rowCount(app)).toBe(8);
  await app.press(arrowSelector(app, "status:Done"));
  expect(rowCount(app)).toBe(6);
  expect(selected(app)).toBe("status:In Progress");
  await app.press(arrowSelector(app, "status:Done"));
  expect(rowCount(app)).toBe(8);
});
}


test("the toolbar buttons switch the layout, the tree component and the order like the keys do", async () => {
  const app = await openProbe("flat-list", withIssues(TINY));
  await app.press("id:layout-status");
  expect(rowCount(app)).toBe(8);
  await app.press("id:layout-tree");
  expect(rowCount(app)).toBe(5);
  await app.press("id:impl-tree");
  expect(app.count("id:tree")).toBe(1);
  expect(app.count("id:list")).toBe(0);
  await app.press("id:impl-list");
  expect(app.count("id:list")).toBe(1);
  expect(app.count("id:tree")).toBe(0);
  await app.press("id:reorder");
  expect(app.texts()).toContain("Order: reverse");
  expect(selected(app)).toBe("1");
});

test("each view shows the shortcut of the actions that have one", async () => {
  for (const variant of VARIANTS) {
    const app = await openProbe(variant, withIssues(TINY));
    expect(app.texts()).toContain("T");
    expect(app.texts()).toContain("⌥R");
    expect(app.texts()).toContain("⌥I");
    expect(app.texts().some((t) => t.includes("T: layout"))).toBe(true);
  }
});
