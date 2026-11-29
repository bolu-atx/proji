import { expect, test } from "nsh/test";
import { line, openSync, waitForStart } from "./syncCommon";

// MUST FAIL. It expects what a sync that saves partial data would leave: the 100 issues of page 1.
// The real code saves nothing, so this test fails. If the code ever saved partial data, the real
// scenario (sync-first-failure) would fail and this one would pass.
test("a sync that fails on page 2 saved the first page (wrong on purpose)", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  await app.waitUntil(
    () => line(app, "Last failure:") !== "Last failure: none" && app.texts().includes("State: idle"),
    { timeout: 240000 },
  );
  expect(app.texts()).toContain("Rows: 100 Links: 0");
});
