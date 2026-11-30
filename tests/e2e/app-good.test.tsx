// The real App.tsx and the real Rust core, against the mock Jira (scripts/e2e/run.sh only).
// The first sync fills the store. The list shows an epic, a story and a subtask in the tree, then in
// the status layout, from several projects. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, shownRows } from "./common";

const ALL = ["101", "102", "103", "104", "105", "201", "202"]; // jira-multi.json

test("the first sync shows the epic, the story and the subtask as a tree, then in the status layout", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  // Tree: the epic APP-1, its story APP-2, the subtask APP-3, each one level deeper.
  expect(app.accessibility("id:row:101")?.level).toBe(1);
  expect(app.accessibility("id:row:102")?.level).toBe(2);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  const order = shownRows(app, ALL);
  expect(order.indexOf("101")).toBeLessThan(order.indexOf("102"));
  expect(order.indexOf("102")).toBeLessThan(order.indexOf("103"));
  // Both projects are in the sidebar, and the count text is Rust's.
  expect(app.texts()).toContain("App Platform");
  expect(app.texts()).toContain("Operations");
  expect(app.texts().some((text) => /^\d+ issues$/.test(text))).toBe(true);
  // The status layout: groups, the subtask under To Do, with its parent's key.
  await app.keyboard.press("t");
  await app.waitFor("id:row:status:new:To Do", { timeout: 60000 });
  expect(app.accessibility("id:row:status:new:To Do")?.name).toContain("To Do");
  expect(app.accessibility("id:row:103")?.level).toBe(1);
  expect(app.accessibility("id:row:103")?.name).toContain("Parent: APP-2"); // the subtask shows its parent's key
  // The layout and the open rows are remembered by ID only, never by text.
  expect(app.storage()["issues.layout.all"]).toBe("status");
  expect(JSON.stringify(app.storage())).not.toContain("Faster sync");
  expectNoToken(app);
});

test("the real Rust builds the address of an issue from the site in the settings", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:101", { timeout: 60000 });
  await app.press("id:row:101");
  // The pane's own button is enabled exactly when the shown issue has a key: the keyboard action
  // below acts on the same issue.
  expect(app.enabled("id:details:open")).toBe(true);
  // Every address fails to open, so that no browser can open even if the test window did open one. The
  // test window records the address.
  await app.failOpenUrls("*");
  await app.keyboard.press("o");
  await app.waitUntil(() => app.openedUrls().length > 0, { timeout: 10000 });
  expect(app.openedUrls()).toEqual(["https://mock.example.test/browse/APP-1"]);
  await app.waitUntil(() => app.texts().includes("Could not open APP-1 in Jira."), { timeout: 10000 });
});
