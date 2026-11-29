import { expect, test } from "nsh/test";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// scripts/e2e/scenarios/sync-board, step 4. The mock now has newer data (8004 left sprint 42) and
// fails page 2 of the backlog. The board read must fail and keep the old data and its age, and the
// failure belongs to the board: the issue sync shows none.
test("a board read that fails on a later page keeps the old data and says why", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  await app.waitUntil(() => line(app, "Board 11:")?.startsWith("Board 11: ready wanted=true") ?? false, {
    timeout: 60000,
  });
  const before = line(app, "Board 11:")!;
  const lists = line(app, "Board 11 lists:")!;
  expect(lists).toContain("42=[8002,8004]");
  const lastSuccess = line(app, "Last success:");
  const synced = /synced=(\S+)/.exec(before)![1];

  await app.press("id:refresh-board");
  await app.waitUntil(() => line(app, "Board 11:")?.includes("problem=status") ?? false, { timeout: 120000 });
  expect(line(app, "Board 11:")).toContain(`synced=${synced}`);
  expect(line(app, "Board 11:")).toMatch(/^Board 11: ready wanted=true/);
  expect(line(app, "Board 11 lists:")).toBe(lists);
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expect(line(app, "Last success:")).toBe(lastSuccess);
  expect(app.texts()).toContain("Needs sync: false");
  expect(app.texts()).toContain("Rows: 7 Links: 0");
  expectNoToken(app);
});
