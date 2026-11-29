// The status layout: groups, the parent key, and sticky headers.

import { expect, test } from "nsh/test";

import { LIST_TOP, TINY, expectInView, openProbe, pressTimes, selected, withIssues, rowSelector, arrowSelector } from "./driver";

const HEADERS = ["To Do", "In Progress", "In Review", "Blocked", "Done"];

for (const variant of ["status", "rust-status"] as const) {
test(`${variant}: groups are in status order, each header has its count, and each issue shows its parent's key`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  const texts = app.texts();
  const order = ["To Do", "In Progress", "Done"].map((s) => texts.indexOf(s));
  expect(order.every((i) => i >= 0)).toBe(true);
  expect([...order].sort((a, b) => a - b)).toEqual(order);
  expect(texts).not.toContain("Blocked");
  // APP-4 has parent APP-2, APP-2 and APP-3 have APP-1, and the epic and OPS-1 have none.
  const parents = texts.filter((t) => /^(APP|OPS)-\d+$/.test(t));
  expect(parents).toEqual(["APP-1", "APP-4", "APP-2", "APP-2", "APP-1", "APP-3", "APP-1", "OPS-1"]);
});

test(`${variant}: all five groups exist, each is reached by the keyboard, and the counts add up to 5,000`, async () => {
  // The list is virtualized, so a header far away has no view. Go to each one with the keyboard
  // (← from an issue goes to its header, k goes to the last issue of the group above) and read it
  // when it is on screen.
  const app = await openProbe(variant);
  const seen: string[] = [];
  let total = 0;
  for (let step = 0; step < 12; step++) {
    await app.keyboard.press("left");
    const id = selected(app);
    expect(id).toMatch(/^status:/);
    seen.unshift(id.slice("status:".length));
    expectInView(app, id);
    expect(app.shows(rowSelector(app, id))).toBe(true);
    const row = (app.accessibility("id:list")?.children ?? []).find((n) => n.name.startsWith(`${id.slice(7)}, `));
    expect(row).toBeDefined();
    total += Number(/, (\d+) issues$/.exec(row?.name ?? "")?.[1]);
    if (id === "status:To Do") break;
    await app.keyboard.press("k");
  }
  expect(seen).toEqual(HEADERS);
  expect(total).toBe(5000);
});

test(`${variant}: a header stays on screen as a cell while its group scrolls, and the selected row clears it`, async () => {
  // `app.layout()` gives a header's place in the scrolled content, not where the list pins it, so
  // headless cannot show the pinned header's pixels. It can show that the list keeps the header's
  // cell, although the header is thousands of points above the top of the list. Where the header
  // is pinned on screen is a check for the macOS window.
  const app = await openProbe(variant);
  await pressTimes(app, "j", 100);
  const kept = HEADERS.filter((h) => (app.layout(rowSelector(app, `status:${h}`))?.y ?? 0) < LIST_TOP - 100);
  expect(kept.length).toBeGreaterThanOrEqual(1);
  const id = selected(app);
  expectInView(app, id);
  expect(app.layout(rowSelector(app, id))?.y ?? 0).toBeGreaterThanOrEqual(LIST_TOP + 32);
  await pressTimes(app, "up", 100);
  expectInView(app, selected(app));
});

test(`${variant}: closing a group keeps the header and its count`, async () => {
  const app = await openProbe(variant, withIssues(TINY));
  await app.press(arrowSelector(app, "status:To Do"));
  expect(app.texts()).toContain("To Do");
  expect(app.texts()).toContain("2");
  expect(app.texts()).not.toContain("Task under two");
});

}
