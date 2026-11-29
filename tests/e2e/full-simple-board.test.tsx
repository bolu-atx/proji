// The team-managed (`simple`) boards of the full local Jira (fixture jira-full.json, made-up data), with the real
// Rust core and the test app Sync.tsx, which reads board 31 of TEAM and then board 32 of LAB (`host.params.boards`).
// Every value is worked out by hand from the fixture ("note" in it, BOARDS and TEAM):
// - Board 31 "Team Garden board" is `simple`, one column for each status, estimates in customfield_10040.
// - Its sprints in Jira's order: 41 (active, TEAM-4 and TEAM-7) and 42 (future, no issues, so no list).
// - Its backlog in rank order: TEAM-5, 8, 9, 10, 11, 12, 13, 14, 15. TEAM-3 and TEAM-6 are on the board and in no
//   list. TEAM-5, 9 and 14 have a null estimate; the rest have a number (TEAM-8 has 0).
// - An issue that the sync also saved says `synced`: all 11 listed issues and their 2 parents.
// - Board 32 "Lab Notes board" answers 400 to its sprint request (`sprints_status`): the app saves `no_sprints`.
// NONE OF THIS HAS BEEN RUN.
import { expect, open, test } from "nsh/test";
import { FULL_LINKS, FULL_ROWS } from "./full-common";
import { expectNoToken, line, waitForStart, type SyncApp } from "./syncCommon";

/** Opens Sync.tsx with these boards: 31 of TEAM first, then 32 of LAB. */
async function openBoards(): Promise<SyncApp> {
  const app = await open("./Sync.tsx", {
    platform: "macos",
    width: 900,
    height: 700,
    host: { params: { boards: [{ id: 31, project: "TEAM" }, { id: 32, project: "LAB" }] } },
  });
  await app.waitUntil(() => app.texts().includes("Ready"), { timeout: 60000 });
  return app;
}

test("board 31 of TEAM is saved with its sprints, lists and estimates, and board 32 of LAB has no sprints", async () => {
  const app = await openBoards();
  await waitForStart(app, 1);
  await app.waitUntil(() => app.texts().includes(`Rows: ${FULL_ROWS} Links: ${FULL_LINKS}`), { timeout: 240000 });
  // The boards of TEAM: 31, the `simple` (team-managed) board. Board 32 is in LAB, so it is not listed here.
  await app.waitUntil(
    () => line(app, "Board list:") === "Board list: listed 31:simple:unknown",
    { timeout: 60000 },
  );
  expect(line(app, "Board 31:")).toMatch(/^Board 31: unknown wanted=false synced=- problem=-$/);

  await app.press("id:want-board");
  await app.waitUntil(() => app.texts().includes("Board request: want set"), { timeout: 30000 });
  await app.press("id:refresh-board");
  await app.waitUntil(() => line(app, "Board 31:")?.startsWith("Board 31: ready wanted=true") ?? false, { timeout: 120000 });
  expect(line(app, "Board 31:")).toMatch(/problem=-$/);
  // The active sprint first, then the future one. No closed sprint is left out.
  expect(line(app, "Board 31 sprints:")).toBe("Board 31 sprints: 41:active 42:future more=false");
  // Rank order inside each list; sprint 42 has no issues, so it has no list. The backlog is the nine left.
  expect(line(app, "Board 31 lists:")).toBe(
    "Board 31 lists: 41=[70004,70007] backlog=[70005,70008,70009,70010,70011,70012,70013,70014,70015]",
  );
  // Estimates of the lists above, in that order: a number, null ("none"), and TEAM-8's zero.
  expect(line(app, "Board 31 estimates:")).toBe(
    "Board 31 estimates: 70004:value:2 70007:value:5 70005:none:- 70008:value:0 70009:none:- 70010:value:1 70011:value:3 70012:value:2 70013:value:8 70014:none:- 70015:value:1",
  );
  // The 11 issues of the lists and their parents, the epics TEAM-1 and TEAM-2. TEAM-3 and TEAM-6 are in no list and
  // are nobody's parent there, so they are not in the board's read. All of them are also in the sync.
  expect(line(app, "Board 31 issues:")).toBe(
    "Board 31 issues: 70001:synced 70002:synced 70004:synced 70005:synced 70007:synced 70008:synced 70009:synced 70010:synced 70011:synced 70012:synced 70013:synced 70014:synced 70015:synced",
  );

  // The second board: LAB's 32. Its sprint request answers 400, so the read saves the problem code `no_sprints`.
  await app.press("id:next-board");
  await app.waitUntil(
    () => line(app, "Board list:") === "Board list: listed 32:simple:unknown",
    { timeout: 60000 },
  );
  expect(line(app, "Board 32:")).toMatch(/^Board 32: unknown wanted=false /);
  await app.press("id:want-board");
  await app.waitUntil(() => app.texts().includes("Board request: want set"), { timeout: 30000 });
  await app.press("id:refresh-board");
  await app.waitUntil(() => /problem=no_sprints$/.test(line(app, "Board 32:") ?? ""), { timeout: 120000 });
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectNoToken(app);
});
