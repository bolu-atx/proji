// Board sync on the full local Jira (fixture jira-full.json, made-up data), with the real Rust core and the test app
// Sync.tsx (it reads board 11 of the project APP). Board 11 "APP Scrum" has 2 active sprints (23 and 24), 2 future
// ones (25, and 26 which has no dates and no issues), 4 closed ones (22, 21, 27, 28: the app keeps the newest 5),
// a backlog of 16 and every estimate state (a number, zero and a decimal, null, not in the reply). APP-26 is in two
// sprints (22 and 23) and APP-17 in two (21 and 23). WEB-6 (another project) and APP-12 (closed 150 days ago) are on
// the board but not in the sync: they are saved for the board only. Board 12 is the other board of APP (it counts
// issues). Board 13 is the Kanban board of OPS: it is not listed for APP. Every line is worked out by hand from the
// fixture: sprints in Jira's order (active and future by position, closed by completion, newest first), lists in
// rank order (a sprint without issues has no list). NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { FULL_ISSUES, FULL_LINKS, FULL_PROJECTS, FULL_ROWS } from "./full-common";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

test("board 11 of the full fixture is saved with its sprints, its order, its estimates and its board issues", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  await app.waitUntil(() => app.texts().includes(`Rows: ${FULL_ROWS} Links: ${FULL_LINKS}`), { timeout: 240000 });
  expect(line(app, "Last success:")).toMatch(new RegExp(`issues=${FULL_ISSUES} context=2 projects=${FULL_PROJECTS}$`));
  // The boards of APP: both are Scrum boards. Board 13 (Kanban, OPS) is not in this list.
  await app.waitUntil(
    () => line(app, "Board list:") === "Board list: listed 11:scrum:unknown,12:scrum:unknown",
    { timeout: 60000 },
  );
  expect(line(app, "Board 11:")).toMatch(/^Board 11: unknown wanted=false synced=- problem=-$/);

  await app.press("id:want-board");
  await app.waitUntil(() => app.texts().includes("Board request: want set"), { timeout: 30000 });
  await app.press("id:refresh-board");
  await app.waitUntil(() => line(app, "Board 11:")?.startsWith("Board 11: ready wanted=true") ?? false, { timeout: 120000 });
  expect(line(app, "Board 11:")).toMatch(/problem=-$/);
  expect(app.texts()).toContain("Board request: refresh started");
  // Open sprints in Jira's order, then the closed ones, newest first. Four closed sprints: none is left out.
  expect(line(app, "Board 11 sprints:")).toBe(
    "Board 11 sprints: 23:active 24:active 25:future 26:future 22:closed 21:closed 27:closed 28:closed more=false",
  );
  // The members of each list in rank order. Sprint 26 has no issues, so it has no list. WEB-6 is 40006.
  expect(line(app, "Board 11 lists:")).toBe(
    "Board 11 lists: 23=[20016,20018,20022,20028,20037,20026,20038,20023,20029,20017,20025,20060,20052,20040,40006] 24=[20061] 25=[20030,20039,20024] 22=[20026,20025,20044,20073] 21=[20013,20017,20027] 27=[20072] 28=[20012] backlog=[20042,20045,20041,20009,20008,20067,20068,20069,20070,20071,20075,20031,20033,20034,20035,20036]",
  );
  // Estimates: 5, 2.5, 0 (APP-24), 0.5 (APP-70) are numbers; null (APP-27, APP-42) is "none"; a field that is not in
  // the reply (APP-25, APP-73, APP-67 and others) is "unknown". An issue in two lists shows twice (APP-26, APP-17).
  expect(line(app, "Board 11 estimates:")).toBe(
    "Board 11 estimates: 20016:value:5 20018:value:2 20022:value:3 20028:value:5 20037:value:5 20026:value:3 20038:value:2 20023:value:2.5 20029:value:2 20017:value:1 20025:unknown:- 20060:value:1 20052:value:5 20040:value:3 40006:value:2 20061:value:2 20030:value:3 20039:value:8 20024:value:0 20026:value:3 20025:unknown:- 20044:value:1 20073:unknown:- 20013:value:8 20017:value:1 20027:none:- 20072:unknown:- 20012:unknown:- 20042:none:- 20045:value:1 20041:value:2 20009:value:1 20008:value:3 20067:unknown:- 20068:unknown:- 20069:unknown:- 20070:value:0.5 20071:unknown:- 20075:value:3 20031:value:1 20033:unknown:- 20034:unknown:- 20035:unknown:- 20036:unknown:-",
  );
  // The board issues of this board, by ID: the list members, and their parents up the chain
  // (`issues_and_links` walks parents). APP-1 to APP-5 are synced parents of listed issues, WEB-1
  // (40001) is their context parent, and 49999 is the unavailable parent stub of APP-9. WEB-6
  // (40006) and APP-12 (20012, closed long ago) are for the board only.
  expect(line(app, "Board 11 issues:")).toBe(
    "Board 11 issues: 20001:synced 20002:synced 20003:synced 20004:synced 20005:synced 20008:synced 20009:synced 20012:board 20013:synced 20016:synced 20017:synced 20018:synced 20022:synced 20023:synced 20024:synced 20025:synced 20026:synced 20027:synced 20028:synced 20029:synced 20030:synced 20031:synced 20033:synced 20034:synced 20035:synced 20036:synced 20037:synced 20038:synced 20039:synced 20040:synced 20041:synced 20042:synced 20044:synced 20045:synced 20052:synced 20060:synced 20061:synced 20067:synced 20068:synced 20069:synced 20070:synced 20071:synced 20072:synced 20073:synced 20075:synced 40001:context 40006:board 49999:board",
  );
  // The board issues are in no other view: a reload still has the 375 rows of the sync.
  await app.press("id:reload");
  await app.waitUntil(() => app.texts().includes(`Rows: ${FULL_ROWS} Links: ${FULL_LINKS}`), { timeout: 60000 });
  expect(line(app, "Issue 40006 ")).toBeUndefined();
  expect(line(app, "Issue 20012 ")).toBeUndefined();
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expectNoToken(app);
});
