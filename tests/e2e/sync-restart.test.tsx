import { expect, test } from "nsh/test";
import { expectFirstSyncData, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// The app starts again and the mock server is gone. The saved file and the settings are all that
// is left, and the same issues come back. A new sync is not needed, so none starts.
test("after a restart with no server the same issues are read", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  expect(app.texts()).toContain("Needs sync: false");
  expect(app.texts()).toContain("Change events: 0");
  expect(app.texts()).toContain("Revision: 1");
  await app.waitUntil(() => line(app, "Rows:") !== "Rows: 0 Links: 0", { timeout: 60000 });
  expectFirstSyncData(app);
  expectNoToken(app);
});
