import { expect, test } from "nsh/test";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// scripts/e2e/scenarios/sync-board, step 1. The first full sync reads the board list of APP. The
// test then wants board 11 and asks for it. Board 11 has 4 open sprints, 6 closed ones (the newest 5
// are kept), a backlog of 3 issues (two pages) and two issues of projects that are not synced
// (8008 and 8009, in a closed sprint): they are saved for the board and are in no list.
test("a wanted board is saved with its order, estimates and board issues", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: started");
  await app.waitUntil(() => app.texts().includes("Rows: 7 Links: 0"), { timeout: 240000 });
  expect(line(app, "Last success:")).toMatch(/issues=7 context=0 projects=1$/);
  // The list: three boards of APP. Kanban boards are not synced. A simple board (team-managed) can be.
  await app.waitUntil(
    () => line(app, "Board list:") === "Board list: listed 11:scrum:unknown,12:scrum:unknown,14:simple:unknown",
    { timeout: 60000 },
  );
  expect(line(app, "Board 11:")).toMatch(/^Board 11: unknown wanted=false synced=- problem=-$/);

  await app.press("id:want-board");
  await app.waitUntil(() => app.texts().includes("Board request: want set"), { timeout: 30000 });
  await app.press("id:refresh-board");
  await app.waitUntil(() => line(app, "Board 11:")?.startsWith("Board 11: ready wanted=true") ?? false, {
    timeout: 120000,
  });
  expect(line(app, "Board 11:")).toMatch(/problem=-$/);
  expect(app.texts()).toContain("Board request: refresh started");
  expect(line(app, "Board 11 lists:")).toBe(
    "Board 11 lists: 42=[8002,8004] 41=[8003] 44=[8005] 46=[8008,8009] backlog=[8006,8007,8001]",
  );
  // Every estimate state, on this board: a number (zero too), null, and not in the reply.
  expect(line(app, "Board 11 estimates:")).toBe(
    "Board 11 estimates: 8002:value:3 8004:value:2.5 8003:value:0 8005:none:- 8008:value:5 8009:value:8 8006:unknown:- 8007:value:1 8001:unknown:-",
  );
  // Open sprints in Jira's order, then the newest closed ones; the sixth closed one is left out.
  expect(line(app, "Board 11 sprints:")).toBe(
    "Board 11 sprints: 42:active 41:active 44:future 43:future 46:closed 48:closed 45:closed 47:closed 49:closed more=true",
  );
  // The board issues of other projects are saved for the board only.
  expect(line(app, "Board 11 issues:")).toBe(
    "Board 11 issues: 8001:synced 8002:synced 8003:synced 8004:synced 8005:synced 8006:synced 8007:synced 8008:board 8009:board",
  );
  await app.press("id:reload");
  await app.waitUntil(() => app.texts().includes("Rows: 7 Links: 0"), { timeout: 60000 });
  expect(line(app, "Issue 8008 ")).toBeUndefined();
  expect(line(app, "Issue 8009 ")).toBeUndefined();
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expect(line(app, "Last success:")).toMatch(/issues=7 context=0 projects=1$/);
  expectNoToken(app);
});
