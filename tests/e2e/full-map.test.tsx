// The relation map (stories 10.1 and 10.3) on the full local Jira (fixture jira-full.json, made-up data), with the real
// Rust core and the real App.tsx. APP-46 (in progress) blocks APP-47, which blocks APP-48 (both to do); none of the three
// has a parent or another link, so the connected group of APP-47 is exactly these three issues and two blocker links,
// all in the "No epic" lane.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";
import { filterByLabel } from "./full-common";

test("the map of APP-47: its chain of blockers from saved data, in words, with the rank strip; s shows the project in lanes, Space folds one and Shift+P changes the hierarchy", async () => {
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
  // The blockers run left to right: APP-46 can start now, APP-47 is next.
  expect(app.accessibility("id:node:20046")?.label).toContain("Start now");
  expect(app.accessibility("id:node:20047")?.label).toContain("Next");
  // The whole project is in epic lanes: only the lane of the selected issue starts open.
  await app.keyboard.press("s");
  await app.waitUntil(() => !showsText(app, "Connected to APP-47"), { timeout: 60000 });
  await app.waitFor("id:lane:none", { timeout: 60000 });
  expect(app.accessibility("id:lane:none")?.label).toContain("Open.");
  const lanes = app.accessibility("id:map-lanes")?.children ?? [];
  expect(lanes.length).toBeGreaterThan(1);
  expect(lanes.filter((lane) => lane.label?.endsWith("Open.") === true)).toHaveLength(1);
  expect(app.shows("id:node:20047")).toBe(true);
  // Space folds the selected issue's lane: its cards go.
  await app.keyboard.press("space");
  await app.waitUntil(() => app.accessibility("id:lane:none")?.label?.endsWith("Folded.") === true, { timeout: 60000 });
  expect(app.shows("id:node:20048")).toBe(false);
  // Blocker order only has no lanes.
  await app.keyboard.press("shift+p");
  await app.keyboard.press("shift+p");
  await app.waitUntil(() => app.accessibility("id:map-hierarchy")?.label?.endsWith(": Blockers only") === true, { timeout: 60000 });
  await app.waitUntil(() => !app.shows("id:map-lanes"), { timeout: 60000 });
  expectNoToken(app);
});
