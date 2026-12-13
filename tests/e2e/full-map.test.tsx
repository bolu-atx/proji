// The relation map (story 10.1) on the full local Jira (fixture jira-full.json, made-up data), with the real Rust core
// and the real App.tsx. APP-46 (in progress) blocks APP-47, which blocks APP-48 (both to do); none of the three has a
// parent or another link, so the connected group of APP-47 is exactly these three issues and two blocker links.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";
import { filterByLabel } from "./full-common";

test("the map of APP-47: its chain of blockers from saved data, in words, with the rank strip, and s shows the project", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  // The label lj-tree-a is on 10 issues, among them the chain APP-46, APP-47 and APP-48.
  await filterByLabel(app, "lj-tree-a", 10);
  await app.press("id:row:20047");
  await app.keyboard.press("mod+5");
  await app.waitFor("id:node:20046", { timeout: 60000 });
  expect(app.shows("id:node:20047") && app.shows("id:node:20048")).toBe(true);
  expect(showsText(app, "Connected to APP-47")).toBe(true);
  expect(showsText(app, "3 issues, 2 links")).toBe(true);
  // The states are the list's: APP-47 and APP-48 wait on an open blocker, APP-46 can start.
  expect(app.accessibility("id:node:20047")?.label).toContain("Blocked");
  expect(app.accessibility("id:node:20046")?.label).toContain("Ready");
  expect(app.shows("id:strip:ready:20046")).toBe(true);
  // The card of the selected issue and its links in words.
  await app.waitFor("id:map-card");
  expect(app.accessibility("id:map-card")?.label).toContain("APP-46 blocks APP-47");
  await app.keyboard.press("]");
  await app.waitFor("id:map-edge");
  expect(showsText(app, "APP-46 blocks APP-47") && showsText(app, "APP-47 blocks APP-48")).toBe(true);
  // The whole project has more than these three.
  await app.keyboard.press("s");
  await app.waitUntil(() => !showsText(app, "Connected to APP-47"), { timeout: 60000 });
  expect(app.shows("id:node:20001")).toBe(true);
  expectNoToken(app);
});
