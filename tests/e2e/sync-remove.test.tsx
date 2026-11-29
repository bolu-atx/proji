import { expect, test } from "nsh/test";
import { ROWS, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// In Jira, issue 90020 is gone (bulk fetch does not find it), and the search no longer shows issue
// 90012, which Jira still has and which is in scope (a search that is out of date). A full sync looks
// both up by ID: the first goes, the second stays.
test("a removal that bulk fetch confirms goes, and an out-of-date search removes nothing", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  await app.waitUntil(() => line(app, "Rows:") !== "Rows: 0 Links: 0", { timeout: 60000 });
  expect(line(app, "Issue 90020 ")).toBeDefined();
  expect(line(app, "Issue 90012 ")).toBeDefined();

  await app.press("id:sync");
  await app.waitUntil(() => line(app, "Issue 90020 ") === undefined, { timeout: 240000 });
  expect(app.texts()).toContain(`Rows: ${ROWS - 1} Links: 1`);
  expect(line(app, "Issue 90012 ")).toBeDefined();
  // The parent of 90020 is still the parent of 90024, so it stays as a context issue.
  expect(line(app, "Issue 90021 ")).toContain("ctx=true");
  const summary = app.texts().find((t) => t.includes("no longer in scope"));
  expect(summary).toContain("1 issue is no longer in scope.");
  expect(app.texts().join(" ").toLowerCase()).not.toContain("delet");
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectNoToken(app);
});
