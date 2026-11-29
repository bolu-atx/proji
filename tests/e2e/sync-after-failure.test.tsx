import { expect, test } from "nsh/test";
import { expectFirstSyncData, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// The first sync was good. The mock now fails a later page, a later project or a lookup, and has
// new data. A second sync must fail and change nothing: not the issues, the revision or the time.
test("a failed second sync changes nothing and the failure is shown apart", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  await app.waitUntil(() => line(app, "Rows:") !== "Rows: 0 Links: 0", { timeout: 60000 });
  expectFirstSyncData(app);
  const lastSuccess = line(app, "Last success:");
  const revision = line(app, "Revision:");

  await app.press("id:sync");
  await app.waitUntil(
    () => line(app, "Last failure:") !== "Last failure: none" && app.texts().includes("State: idle"),
    { timeout: 240000 },
  );
  expect(line(app, "Last failure:")).toMatch(/unexpectedReply|syncLookupFailed/);
  expect(line(app, "Last success:")).toBe(lastSuccess);
  expect(line(app, "Revision:")).toBe(revision);
  expect(app.texts()).toContain("Change events: 0");

  await app.press("id:reload");
  await app.waitUntil(() => app.texts().includes("Rows: 656 Links: 1"), { timeout: 60000 });
  expectFirstSyncData(app);
  expect(line(app, "Issue 90100 ")).toBeUndefined();
  expectNoToken(app);
});
