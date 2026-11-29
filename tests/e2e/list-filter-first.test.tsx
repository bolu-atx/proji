// Step 1 of the list-filter scenario (fixture jira-filter.json): the first sync (real Rust, mock Jira) saves the
// priorities, the fix versions and the site's priority order. The test sorts by priority, filters by one
// version, clears the filter and chooses it again, so that the next step (a restart with no server) finds it
// saved. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, shownRows } from "./common";

test("sort by the site's priority order, filter by a version, clear it, filter again", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  // Story 4.5: the fixture's "Blocks" links (30001: APP-2 blocks APP-4, 30002: OPS-2 blocks APP-2) give APP-2 and APP-4 the
  // blocked marker, and APP-2 and OPS-2 the blocking marker. The "Causes" link (30003) gives APP-5 and OPS-2 nothing.
  await app.waitFor("id:blocked:104", { timeout: 60000 });
  expect(app.shows("id:blocked:102") && app.shows("id:blocking:102") && app.shows("id:blocking:202")).toBe(true);
  expect(app.shows("id:blocked:105") || app.shows("id:blocking:105") || app.shows("id:blocked:101")).toBe(false);
  // The site's order is Urgent (30), Normal (10), Later (20): not the order of the IDs or of the names. Reversed, the
  // lowest priority comes first: OPS-1 (Later), APP-5 (Normal), APP-1 (Urgent).
  await app.press("id:sort-button");
  await app.press("label:Sort by priority");
  await app.press("id:sort-button");
  await app.press("label:Reverse the sort order");
  await app.waitUntil(() => shownRows(app, ["101", "105", "201"])[0] === "201", { timeout: 30000 });
  expect(shownRows(app, ["101", "105", "201"])).toEqual(["201", "105", "101"]);
  // Back to the default sort.
  await app.press("id:sort-button");
  await app.press("label:Sort by created");
  await app.press("id:sort-button");
  await app.press("label:Reverse the sort order");
  await app.waitUntil(() => shownRows(app, ["101", "105", "201"])[0] === "101", { timeout: 30000 });

  // Filter by version 1.0 of APP: APP-1 and APP-2 have it. APP-3 does not, and APP-2's parent stays (dimmed).
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Version");
  await app.waitFor("id:filter-choices");
  await app.press("label:1.0 (APP), 2 issues");
  await app.waitUntil(() => !app.shows("id:row:103"), { timeout: 30000 });
  expect(app.shows("id:row:101") && app.shows("id:row:102")).toBe(true);
  expect(app.shows("id:row:105")).toBe(false);
  expect(app.texts()).toContain("Version: 1.0 (APP)");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));

  // Clear it: everything is back.
  await app.press("id:filter-clear");
  await app.waitFor("id:row:103", { timeout: 30000 });
  expect(app.shows("id:filter-chips")).toBe(false);

  // Choose it again, so that it is saved for the restart.
  await app.keyboard.press("f");
  await app.press("label:Version");
  await app.press("label:1.0 (APP), 2 issues");
  await app.waitUntil(() => !app.shows("id:row:103"), { timeout: 30000 });
  expect(JSON.parse(app.storage()["issues.filters.all"]!).versions).toEqual(["version:500"]);

  // Add the Blocked filter: APP-2 has version 1.0 and an open blocker, so it stays (with its parent). Saved for the restart too.
  await app.press("id:filter-back");
  await app.press("label:Blocked");
  await app.waitFor("id:filter-choices");
  await app.press("label:Blocked (Has an open blocker), 2 issues");
  await app.waitUntil(() => app.texts().includes("Blocked: Blocked"), { timeout: 30000 });
  expect(app.shows("id:row:102")).toBe(true);
  expect(app.shows("id:row:104")).toBe(false); // blocked, but not in version 1.0
  expect(JSON.parse(app.storage()["issues.filters.all"]!).blocked).toEqual(["blocked:blocked"]);
  expectNoToken(app);
});
