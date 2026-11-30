// Step 1 of the timeline scenario (fixture jira-filter.json, also used by the list-filter scenario): the first sync
// (real Rust, mock Jira) saves the issues, the parents, the dates and the blocker link of APP-2 and APP-4. The test opens the
// project timeline of APP, checks the rows and the dates, filters by the epic APP-1 (found by its type level),
// so that the next step (a restart with no server) finds the project and the filter saved. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("sync a project with dates, epics and blockers, open the timeline and filter by an epic", async () => {
  const app = await openReal();
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+4");
  // The projects arrive with the first sync: wait for the button, not just the choose state.
  await app.waitFor("id:choose:project:10001", { timeout: 120000 });
  await app.press("id:choose:project:10001"); // App Platform
  await app.waitFor("id:row:103", { timeout: 60000 });
  // The tree of the list: APP-1 > APP-2 > APP-3, then APP-4 under OPS-1 (a saved parent, dimmed), and APP-5.
  for (const id of ["101", "102", "103", "104", "105"]) expect(app.shows(`id:row:${id}`)).toBe(true);
  expect(app.shows("id:bar:102")).toBe(true); // start and due: a bar
  expect(app.shows("id:diamond:103")).toBe(true); // due only: a diamond
  expect(app.shows("id:nodates:105")).toBe(true);
  expect(showsText(app, "Closed issues older than 90 days are not included")).toBe(true);
  // The blocker link APP-2 > APP-4: APP-4 has no dates, so the line has no end and a marker says so.
  await app.press("id:row:102");
  await app.keyboard.press("b");
  await app.waitUntil(() => app.shows("id:marker:1:APP-4") || showsText(app, "APP-4"), { timeout: 30000 });
  await app.keyboard.press("b");
  // Filter by the epic APP-1: it and everything below it, at any depth.
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Epic");
  await app.waitFor("id:filter-choices");
  // The choices arrive from Rust after the menu settles: wait for the row before pressing it.
  await app.waitFor("label:APP-1 Faster sync, 3 issues", { timeout: 30000 });
  await app.press("label:APP-1 Faster sync, 3 issues");
  await app.waitUntil(() => !app.shows("id:row:105"), { timeout: 30000 });
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.shows("id:row:104")).toBe(false);
  expect(showsText(app, "Epic: APP-1 Faster sync")).toBe(true);
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  expectNoToken(app);
});
