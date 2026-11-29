import { expect, test } from "nsh/test";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// scripts/e2e/scenarios/sync-board, step 6. The mock server is gone. The saved board comes back as
// the failed read left it: the old data, its age, and the reason.
test("after a restart with no server the board shows its old data, its age and why", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  await app.waitUntil(() => line(app, "Board 11:")?.startsWith("Board 11: ready wanted=true") ?? false, {
    timeout: 60000,
  });
  expect(line(app, "Board 11:")).toMatch(/synced=\S+ problem=status$/);
  expect(line(app, "Board 11 lists:")).toBe(
    "Board 11 lists: 42=[8002,8004] 41=[8003] 44=[8005] 46=[8008,8009] backlog=[8006,8007,8001]",
  );
  expect(line(app, "Board list:")).toBe(
    "Board list: listed 11:scrum:ready,12:scrum:unknown,14:simple:unsupported",
  );
  expect(app.texts()).toContain("Rows: 7 Links: 0");
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectNoToken(app);
});
