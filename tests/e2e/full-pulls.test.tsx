// The pull request markers (story 6.11) on the full local Jira (fixture jira-full.json, made-up data), with the real Rust
// core and the real App.tsx. The mock lists the Development field (schema `:devsummarycf`) and sends its value as the
// string form a real site sent (mock_pulls.py). APP-1's summary is out of date on purpose (1 merged; its details hold 2,
// one open): opening it reads the details, and the marker follows. APP-2 open, APP-3 declined, APP-4 three (merged, one
// open), APP-5 an empty value (no marker), APP-8 an unreadable value. Every other issue has none.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";
import { filterByLabel } from "./full-common";

const tip = (app: Awaited<ReturnType<typeof openAllIssues>>, id: string) => app.accessibility(`id:pulls:${id}`)?.label;

test("the rows show each issue's pull requests from the sync search, and opening an issue fixes a stale marker", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:pulls:20001", { timeout: 120000 });
  expect(tip(app, "20001")).toBe("1 pull request, merged");
  expect(app.accessibility("id:row:20001")?.label).toContain("1 pull request, merged");
  expect(app.shows("id:pulls:20006")).toBe(false); // none

  // Open APP-1: its children show, and its details read the dev-status summary.
  await app.press("id:row:20001");
  if (!app.shows("id:row:20002")) await app.keyboard.press("right");
  await app.waitFor("id:pulls:20002", { timeout: 30000 });
  expect(tip(app, "20002")).toBe("1 pull request, open");
  expect(tip(app, "20003")).toBe("1 pull request, declined");
  expect(tip(app, "20004")).toBe("3 pull requests, merged, one or more open");
  expect(app.shows("id:row:20005") && !app.shows("id:pulls:20005")).toBe(true); // an empty value is none
  await app.waitUntil(() => tip(app, "20001") === "2 pull requests, open", { timeout: 60000 });

  // An unreadable value is "not known", never an error.
  await filterByLabel(app, "lj-tree-a", 10);
  await app.waitFor("id:pulls:20008", { timeout: 30000 });
  expect(tip(app, "20008")).toBe("Pull requests not known");
  expectNoToken(app);
});
