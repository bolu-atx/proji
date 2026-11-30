// The tree and status layouts on the full local Jira (fixture jira-full.json, made-up data), with the real Rust
// core: which issues show under which parent, the levels, the blocked, blocking and below markers, the counts and
// the status groups. The list has 355 issues, so each test narrows it with a label that the fixture gives to a few
// issues (lj-tree-a and so on, see "note" in the fixture). Parents of a match stay, dimmed. The numbers are worked
// out by hand. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";
import { FULL_ISSUES, expectRows, filterByLabel, ids } from "./full-common";

const level = (app: Awaited<ReturnType<typeof openAllIssues>>, key: string) => app.accessibility(`id:row:${ids([key])[0]}`)?.level;

test("the sidebar counts the saved issues, not the context issues, and the issues of the signed-in user", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  // 355 issues (WEB-1 and APP-10 are context issues). The account owns APP-3, 28, 29, 52, 60, OPS-1003 and OPS-1013.
  expect(app.accessibility("id:sidebar:all")?.name).toBe(`All Issues, ${FULL_ISSUES} issues`);
  expect(app.accessibility("id:sidebar:mine")?.name).toBe("My Issues, 7 issues");
  expectNoToken(app);
});

test("lj-tree-a: a closed parent, a parent in another project, a parent that is not available, a chain and a cycle", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-tree-a", 10);
  const all = ids(["APP-1", "APP-5", "APP-40", "APP-9", "WEB-1", "APP-8", "OPS-1020", "APP-46", "APP-47", "APP-48", "APP-49", "APP-50"]);
  // The 10 matches and the parents they need: APP-1 (above the closed epic APP-5) and WEB-1 (a context issue). Other
  // issues do not show (APP-2, APP-10, APP-41). Top-level rows follow `created`, oldest first: APP-1, APP-9, WEB-1,
  // then the chain and the cycle. Children follow their parent, oldest first (APP-8 before OPS-1020).
  expectRows(app, [...all, ...ids(["APP-2", "APP-10", "APP-41"])], ids(["APP-1", "APP-5", "APP-40", "APP-9", "WEB-1", "APP-8", "OPS-1020", "APP-46", "APP-47", "APP-48", "APP-49", "APP-50"]));
  expect(app.texts()).toContain(`10 of ${FULL_ISSUES} issues`);
  const levels = { "APP-1": 1, "APP-5": 2, "APP-40": 3, "APP-9": 1, "WEB-1": 1, "APP-8": 2, "OPS-1020": 2, "APP-46": 1, "APP-47": 1, "APP-48": 1, "APP-49": 1, "APP-50": 1 };
  for (const [key, expected] of Object.entries(levels)) expect(level(app, key)).toBe(expected);
  // A parent that Jira says is not available: its child is a top-level row and says so.
  expect(app.accessibility("id:row:20009")?.label).toContain("Parent not available");
  // Blocked: APP-40 (by APP-41), APP-47 (by 46), APP-48 (by 47), APP-49 and APP-50 (by each other). Blocking: APP-46,
  // 47, 49 and 50. APP-48 blocks nothing.
  for (const key of ["APP-40", "APP-47", "APP-48", "APP-49", "APP-50"]) expect(app.shows(`id:blocked:${ids([key])[0]}`)).toBe(true);
  for (const key of ["APP-46", "APP-47", "APP-49", "APP-50"]) expect(app.shows(`id:blocking:${ids([key])[0]}`)).toBe(true);
  expect(app.shows("id:blocked:20046")).toBe(false);
  expect(app.shows("id:blocking:20048")).toBe(false);
  expect(app.shows("id:blocking:20040")).toBe(false);
  // The closed epic APP-5 says that one issue below it is blocked once it is closed: an open parent
  // says nothing (list-blockers.test.tsx). The open parents (APP-1, WEB-1) never say so.
  await app.press("id:arrow:20005");
  await app.waitUntil(() => !app.shows("id:row:20040"), { timeout: 30000 });
  expect(app.shows("id:below:20005")).toBe(true);
  expect(app.shows("id:below:20001")).toBe(false);
  expect(app.shows("id:below:40001")).toBe(false);
  await app.press("id:arrow:20005");
  await app.waitFor("id:row:20040", { timeout: 30000 });
  // Counts are the saved children that are in the view: APP-1 has APP-5 (done), APP-5 has APP-40, WEB-1 has two.
  for (const count of ["1/1", "0/1", "0/2"]) expect(app.texts()).toContain(count);
  expectNoToken(app);
});

test("lj-tree-b: a deep tree, a parent closed long ago, and a loop of parents that is cut in one place", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-tree-b", 9);
  const shown = ["APP-1", "APP-2", "APP-16", "APP-18", "APP-19", "APP-20", "APP-21", "APP-10", "APP-11", "APP-14", "APP-15"];
  // APP-17 (child of APP-16) and APP-22 have no label, so they do not show. Top-level rows: APP-1, then APP-10 (a
  // context issue: closed 200 days ago), then APP-14. The loop (APP-14 and APP-15 are each other's parent) is cut at
  // the issue that is oldest by `created`: APP-14 becomes a top-level row and APP-15 stays below it.
  expectRows(app, [...ids(shown), ...ids(["APP-17", "APP-22", "APP-3"])], ids(shown));
  expect(app.texts()).toContain(`9 of ${FULL_ISSUES} issues`);
  // The deep chain has seven levels. Jira allows fewer: this is for the indent rule (docs/relationships.md).
  const levels = { "APP-1": 1, "APP-2": 2, "APP-16": 3, "APP-18": 4, "APP-19": 5, "APP-20": 6, "APP-21": 7, "APP-10": 1, "APP-11": 2, "APP-14": 1, "APP-15": 2 };
  for (const [key, expected] of Object.entries(levels)) expect(level(app, key)).toBe(expected);
  expect(app.accessibility("id:row:20014")?.label).toContain("Parent loop");
  // Each parent here has one match below it: APP-1, 2, 16, 18, 19, 20, APP-10 and APP-14 (8 rows) say "0/1".
  // Count the rows, not the texts: the details pane shows its own "0/1" for the shown issue.
  const counted = shown.filter((key) => app.accessibility(`id:row:${ids([key])[0]}`)?.name?.includes("0/1 done") === true);
  expect(counted.sort()).toEqual(["APP-1", "APP-10", "APP-14", "APP-16", "APP-18", "APP-19", "APP-2", "APP-20"]);
  expectNoToken(app);
});

test("lj-status: the status layout has one group for each name and category, and a group for a category that is not known", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-status", 6);
  await app.keyboard.press("t"); // the status layout
  await app.waitFor("id:row:status:new:Blocked", { timeout: 30000 });
  // The six issues: APP-41 (Blocked, in progress), OPS-1005 (Blocked, to do), OPS-1009 (Parked, category undefined),
  // APP-45 (Waiting), APP-13 (Done) and APP-72 (Won't Do). Groups go to do, in progress, done, unknown, then by name.
  const groups = ["status:new:Blocked", "status:indeterminate:Blocked", "status:indeterminate:Waiting", "status:done:Done", "status:done:Won't Do", "status:undefined:Parked"];
  expectRows(app, groups, groups);
  for (const group of groups) {
    const name = group.split(":").slice(2).join(":");
    expect(app.accessibility(`id:row:${group}`)?.label).toBe(`${name}, 1 issue, expanded`);
  }
  expectRows(app, ids(["APP-41", "OPS-1005", "OPS-1009", "APP-45", "APP-13", "APP-72"]), ids(["OPS-1005", "APP-41", "APP-45", "APP-13", "APP-72", "OPS-1009"]));
  // The status layout shows no context issue and no parent.
  expect(app.shows("id:row:20002")).toBe(false);
  expectNoToken(app);
});
