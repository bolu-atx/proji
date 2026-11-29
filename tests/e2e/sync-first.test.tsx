import { expect, test } from "nsh/test";
import { ROWS, expectFirstSyncData, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

test("the first sync saves every project, parents, links and follows the 90-day rule", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: started");
  await app.waitUntil(() => app.texts().includes(`Rows: ${ROWS} Links: 1`), { timeout: 240000 });
  expect(app.texts()).toContain("Change events: 1");
  expect(app.texts()).toContain("Revision: 1");
  expect(app.texts()).toContain("Needs sync: false");
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectFirstSyncData(app);
  expectNoToken(app);
});
