import { expect, test } from "nsh/test";
import { ROWS, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// Issue 90002 changed in Jira a moment ago (a new label). The app starts again, and "Start syncing"
// runs the launch sync. A full sync was saved minutes ago, so the launch sync is a delta: the mock
// accepts only the exact delta JQL, so a wrong query would fail the scenario.
test("the launch sync after a recent full sync is a delta that picks up an edit", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  await app.waitUntil(() => line(app, "Rows:") !== "Rows: 0 Links: 0", { timeout: 60000 });
  expect(line(app, "Issue 90002 ")).toContain("labels=backend,api");
  expect(app.texts()).toContain("Revision: 1");

  await app.press("id:schedule");
  await app.waitUntil(() => line(app, "Issue 90002 ")?.includes("labels=edited") === true, { timeout: 120000 });
  expect(app.texts()).toContain("Schedule: started");
  expect(app.texts()).toContain("Revision: 2");
  expect(app.texts()).toContain("Change events: 1");
  expect(app.texts()).toContain(`Rows: ${ROWS} Links: 1`);
  // The sidebar sentence is local time that people can read, never raw UTC.
  await app.waitUntil(() => /^Sidebar: Synced at \d\d:\d\d\.$/.test(line(app, "Sidebar:") ?? ""), { timeout: 60000 });
  expect(line(app, "Sidebar:")).not.toContain("T");
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectNoToken(app);
});
