// The keyboard, in the three views: j/k and the arrows, the ends, fast repeats, → ←, Space, t and
// the `g` sequence. Tests press real keys. NSH's test driver cannot send the repeats of a held key
// (nsh-testing's keyboard.rs says it never makes them), so a hold is tested in the macOS window.

import { expect, open, test } from "nsh/test";

import { TINY, VARIANTS, WINDOW, expectInView, openProbe, pressTimes, rowCount, rowNumber, selected, selectedKey, withIssues, rowSelector, arrowSelector } from "./driver";

for (const variant of VARIANTS) {
  test(`${variant}: j and k, down and up move the selection one row`, async () => {
    const app = await openProbe(variant);
    const first = selected(app);
    const at = rowNumber(app);
    await app.keyboard.press("j");
    expect(rowNumber(app)).toBe(at + 1);
    await app.keyboard.press("down");
    expect(rowNumber(app)).toBe(at + 2);
    await app.keyboard.press("k");
    expect(rowNumber(app)).toBe(at + 1);
    await app.keyboard.press("up");
    expect(rowNumber(app)).toBe(at);
    expect(selected(app)).toBe(first);
  });

  test(`${variant}: the selection stops at the first and the last row, with no wrap`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    const total = rowCount(app);
    await pressTimes(app, "up", 2);
    expect(rowNumber(app)).toBe(1);
    await pressTimes(app, "down", total + 3);
    expect(rowNumber(app)).toBe(total);
    await app.keyboard.press("j");
    expect(rowNumber(app)).toBe(total);
    await pressTimes(app, "k", total + 3);
    expect(rowNumber(app)).toBe(1);
  });

  test(`${variant}: 150 fast presses move 150 rows, and the selected row stays in view`, async () => {
    const app = await openProbe(variant);
    const at = rowNumber(app);
    for (let i = 0; i < 150; i++) await app.keyboard.press("j");
    expect(rowNumber(app)).toBe(at + 150);
    expectInView(app, selected(app));
    for (let i = 0; i < 150; i++) await app.keyboard.press("up");
    expect(rowNumber(app)).toBe(at);
    expectInView(app, selected(app));
  });
}

for (const variant of ["flat-list", "nsh-tree", "rust-list"] as const) {
  test(`${variant}: ← closes an open row, ← on a closed row goes to its parent, → opens, → goes to the first child`, async () => {
    const app = await openProbe(variant);
    const total = rowCount(app);
    // The first row is APP-100, the largest parent: an open parent with 500 children.
    expect(app.texts().some((t) => /^\d+\/500$/.test(t))).toBe(true);
    await app.keyboard.press("left");
    expect(rowCount(app)).toBeLessThan(total);
    expect(selectedKey(app)).toBe("APP-100");
    await app.keyboard.press("left");
    expect(selectedKey(app)).toBe("APP-100");
    await app.keyboard.press("right");
    expect(rowCount(app)).toBe(total);
    expect(selectedKey(app)).toBe("APP-100");
    await app.keyboard.press("right");
    expect(selectedKey(app)).toBe("APP-104");
    // → on a leaf has nothing to open and does not move the selection.
    await app.keyboard.press("j");
    await app.keyboard.press("j");
    const leaf = selected(app);
    const rows = rowCount(app);
    await app.keyboard.press("right");
    expect(selected(app)).toBe(leaf);
    expect(rowCount(app)).toBe(rows);
  });

  test(`${variant}: ← on a closed child goes to the parent`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    // The rows are APP-1, APP-2, APP-4, APP-3 and OPS-1.
    await pressTimes(app, "j", 2);
    expect(selectedKey(app)).toBe("APP-4");
    await app.keyboard.press("left");
    expect(selectedKey(app)).toBe("APP-2");
    await app.keyboard.press("left");
    expect(selectedKey(app)).toBe("APP-2");
    expect(rowCount(app)).toBe(4);
    await app.keyboard.press("left");
    expect(selectedKey(app)).toBe("APP-1");
  });

  test(`${variant}: Space opens and closes the selected parent, and does nothing on a leaf`, async () => {
    const app = await openProbe(variant, withIssues(TINY));
    expect(rowCount(app)).toBe(5);
    await app.keyboard.press("space");
    expect(rowCount(app)).toBe(2);
    await app.keyboard.press("space");
    expect(rowCount(app)).toBe(5);
    await pressTimes(app, "j", 3);
    expect(selectedKey(app)).toBe("APP-3");
    await app.keyboard.press("space");
    expect(rowCount(app)).toBe(5);
    expect(selectedKey(app)).toBe("APP-3");
  });
}

for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: ← goes from an issue to its group header, ← closes the group, → opens it and → goes to its first issue`, async () => {
  const app = await openProbe(variant);
  const issue = selected(app);
  expect(issue).toMatch(/^\d+$/);
  await app.keyboard.press("left");
  const header = selected(app);
  expect(header).toMatch(/^status:/);
  const total = rowCount(app);
  await app.keyboard.press("left");
  expect(rowCount(app)).toBeLessThan(total);
  expect(selected(app)).toBe(header);
  await app.keyboard.press("right");
  expect(rowCount(app)).toBe(total);
  expect(selected(app)).toBe(header);
  await app.keyboard.press("right");
  expect(selected(app)).toMatch(/^\d+$/);
});
}


for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: Space opens and closes a group`, async () => {
  const app = await openProbe(variant);
  await app.keyboard.press("left");
  const header = selected(app);
  const total = rowCount(app);
  await app.keyboard.press("space");
  expect(rowCount(app)).toBeLessThan(total);
  expect(selected(app)).toBe(header);
  await app.keyboard.press("space");
  expect(rowCount(app)).toBe(total);
});
}


test("t switches between the layouts and keeps the selected issue", async () => {
  const app = await openProbe("flat-list");
  await pressTimes(app, "j", 4);
  const id = selected(app);
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5005);
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5000);
  expect(selected(app)).toBe(id);
  expectInView(app, id);
});

test("t works while the Tree component has the focus", async () => {
  const app = await openProbe("nsh-tree");
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5005);
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5000);
});

for (const variant of ["flat-list", "rust-list"] as const) {
test(`${variant}: t reveals a selected issue that a closed parent hides, in both directions`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  // The rows are APP-1, APP-2, APP-4, APP-3 and OPS-1.
  await pressTimes(app, "j", 2);
  expect(selectedKey(app)).toBe("APP-4");
  // APP-2 is closed, which hides APP-4 in the tree. The status layout shows it, and t back to the
  // tree opens APP-2 again.
  await app.press(arrowSelector(app, "2"));
  expect(selectedKey(app)).toBe("APP-2");
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(8);
  await app.press(rowSelector(app, "4"));
  expect(selectedKey(app)).toBe("APP-4");
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5);
  expect(selectedKey(app)).toBe("APP-4");
  // From a header of a closed group, t takes the group's first issue.
  await app.keyboard.press("t");
  await app.press(arrowSelector(app, "status:To Do"));
  expect(selected(app)).toBe("status:To Do");
  await app.keyboard.press("t");
  expect(selectedKey(app)).toBe("APP-1");
});
}


for (const variant of ["flat-list", "rust-list"] as const) {
test(`${variant}: a g sequence: g then i runs the action, and the keys do not move the selection`, async () => {
  const app = await openProbe(variant);
  await app.keyboard.press("j");
  const id = selected(app);
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(app.texts()).toContain("go: My issues");
  expect(selected(app)).toBe(id);
});
}


for (const variant of ["flat-list", "rust-list"] as const) {
test(`${variant}: a g sequence: a wrong key cancels it and does nothing else, then j works again`, async () => {
  const app = await openProbe(variant);
  const id = selected(app);
  await app.keyboard.press("g");
  await app.keyboard.press("j");
  expect(selected(app)).toBe(id);
  expect(app.texts()).toContain("go: none");
  await app.keyboard.press("j");
  expect(rowNumber(app)).toBe(2);
  // The sequence is over: `i` alone does nothing.
  await app.keyboard.press("i");
  expect(app.texts()).toContain("go: none");
});
}


for (const variant of ["flat-list", "rust-list"] as const) {
test(`${variant}: a g sequence: Escape cancels it, and so does a 1.5 second wait`, async () => {
  const app = await open("../App.tsx", { ...WINDOW, clock: {} });
  if (variant === "rust-list") await app.press("id:impl-rust");
  await app.keyboard.press("g");
  await app.keyboard.press("escape");
  await app.keyboard.press("i");
  expect(app.texts()).toContain("go: none");
  await app.keyboard.press("g");
  await app.wait(1600);
  await app.keyboard.press("i");
  expect(app.texts()).toContain("go: none");
  await app.keyboard.press("g");
  await app.wait(500);
  await app.keyboard.press("a");
  expect(app.texts()).toContain("go: All issues");
});
}

test("only j, k, up and down repeat while held", async () => {
  const app = await open("./model/Repeat.tsx", WINDOW);
  expect(app.texts()).toContain("repeat: j down k up");
});
