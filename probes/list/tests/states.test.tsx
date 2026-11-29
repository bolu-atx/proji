// The probe's states. Its data comes from Rust in one synchronous call, so there is no loading state.
// An empty answer and a failure have a message and an action, and no key breaks the app.

import { expect, open, test } from "nsh/test";

import { WINDOW, pressTimes, rowCount, selected, withIssues } from "./driver";

test("empty: no issues shows one sentence and an action, and the keys do nothing", async () => {
  const app = await open("../App.tsx", { ...WINDOW, modules: withIssues([]) });
  expect(app.texts()).toContain("No issues to show.");
  expect(app.shows("id:empty-action")).toBe(true);
  expect(app.texts()).toContain("Load fake issues");
  expect(rowCount(app)).toBe(0);
  expect(selected(app)).toBe("none");
  for (const key of ["j", "k", "down", "up", "left", "right", "space", "t", "alt+r"]) await app.keyboard.press(key);
  await pressTimes(app, "t", 2);
  expect(app.texts()).toContain("No issues to show.");
  await app.press("id:empty-action");
  expect(app.texts()).toContain("No issues to show.");
});

test("error: an unusable answer from Rust shows the problem and an action", async () => {
  const app = await open("../App.tsx", { ...WINDOW, modules: withIssues("not a list") });
  expect(app.texts().some((t) => t.startsWith("Could not load the issues: "))).toBe(true);
  expect(app.texts()).toContain("Try again");
  expect(app.count("id:list")).toBe(0);
  for (const key of ["j", "left", "space", "t"]) await app.keyboard.press(key);
  await app.press("id:error-action");
  expect(app.texts().some((t) => t.startsWith("Could not load the issues: "))).toBe(true);
});

test("the layout switch buttons work when there is nothing to show", async () => {
  const app = await open("../App.tsx", { ...WINDOW, modules: withIssues([]) });
  await app.press("id:layout-status");
  expect(app.texts()).toContain("No issues to show.");
  await app.press("id:impl-tree");
  expect(app.texts()).toContain("No issues to show.");
});
