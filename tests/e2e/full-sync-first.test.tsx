// The first sync of the full local Jira (fixture jira-full.json, made-up data): both synced projects, parents,
// context issues, the 90-day rule, dates, assignees and every link, read from the store that Rust filled. The
// numbers are worked out by hand from the fixture ("note" in it lists each case). NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { day, FULL_CONTEXT, FULL_ISSUES, FULL_LINKS, FULL_PROJECTS, FULL_ROWS } from "./full-common";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

test("the first sync of the full fixture saves both projects, the context issues and every link", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  await app.waitUntil(() => app.texts().includes(`Rows: ${FULL_ROWS} Links: ${FULL_LINKS}`), { timeout: 240000 });
  expect(app.texts()).toContain("Account: acc-e2e-0001");
  expect(line(app, "Last success:")).toMatch(new RegExp(`issues=${FULL_ISSUES} context=${FULL_CONTEXT} projects=${FULL_PROJECTS}$`));
  expect(line(app, "Last failure:")).toBe("Last failure: none");
  expect(app.texts()).toContain("Store problem: none");

  // Context issues: a parent in a project that is not synced (WEB-1, shared by APP-8 and OPS-1020) and a parent
  // that was closed long ago (APP-10). A parent that Jira does not find (49999) stays an ID with a mark.
  expect(line(app, "Issue 40001 ")).toContain("WEB-1 p=WEB parent=- ctx=true");
  expect(line(app, "Issue 20010 ")).toContain("APP-10 p=APP parent=- ctx=true");
  expect(line(app, "Issue 20008 ")).toContain("APP-8 p=APP parent=40001 ctx=false");
  expect(line(app, "Issue 30020 ")).toContain("OPS-1020 p=OPS parent=40001 ctx=false");
  expect(line(app, "Issue 20011 ")).toContain("parent=20010 ctx=false");
  expect(line(app, "Issue 20009 ")).toContain("parent=49999! ctx=false");
  // A loop of parents is saved as it is. Other levels of the deep chain: APP-21 under APP-20.
  expect(line(app, "Issue 20014 ")).toContain("parent=20015 ");
  expect(line(app, "Issue 20015 ")).toContain("parent=20014 ");
  expect(line(app, "Issue 20021 ")).toContain("parent=20020 ");
  // The renamed epic type and the type named Epic have no parents of their own here; WEB-2 etc. are not saved.
  expect(line(app, "Issue 30001 ")).toContain("OPS-1001 p=OPS parent=- ctx=false");
  expect(line(app, "Issue 40002 ")).toBeUndefined();
  expect(line(app, "Issue 40003 ")).toBeUndefined();

  // The 90-day rule. Closed 89 days ago stays, 91 days ago goes. APP-12 (150 days), APP-74 (91), OPS-1017 (100)
  // are not saved. APP-73 (89), APP-13 (20) and OPS-1018 (45) are.
  for (const saved of ["20073", "20013", "30018", "30019"]) expect(line(app, `Issue ${saved} `)).toBeDefined();
  for (const gone of ["20012", "20074", "30017"]) expect(line(app, `Issue ${gone} `)).toBeUndefined();
  // The generated OPS issues: OPS-1 is open, OPS-5 closed recently (i = 4), OPS-7 closed long ago (i = 6).
  expect(line(app, "Issue 50000 ")).toContain("OPS-1 p=OPS");
  expect(line(app, "Issue 50004 ")).toContain("OPS-5 p=OPS");
  expect(line(app, "Issue 50006 ")).toBeUndefined();

  // Dates: the fixture writes them as `@date+N`, N days from today (mock_times.py, this Mac's local day), so the
  // saved day moves with today. People and labels are as before.
  expect(line(app, "Issue 20002 ")).toContain(
    `due=${day(19)} start=${day(-27)}@customfield_10015 labels=backend,sync,lj-tree-b who=acc-ada-0002`,
  );
  expect(line(app, "Issue 20033 ")).toContain(`due=${day(3)} start=${day(11)}@customfield_10015`); // start after due
  expect(line(app, "Issue 20035 ")).toContain(`due=- start=${day(6)}@customfield_10015`); // only a start
  expect(line(app, "Issue 20036 ")).toContain(`due=${day(13)} `); // only a due date
  expect(line(app, "Issue 20026 ")).toContain("who=acc-alex-0004"); // two people named Alex Kim
  expect(line(app, "Issue 30005 ")).toContain("who=acc-alex-0005");
  expect(line(app, "Issue 20006 ")).toContain("who=-"); // unassigned
  expect(line(app, "Issue 30016 ")).toContain("labels=i18n,🚀");

  // TEAM and LAB (team-managed projects, IDs 70001 and 80001): epic > story > subtask, no assignees, no versions.
  expect(line(app, "Issue 70003 ")).toContain("TEAM-3 p=TEAM parent=70001 ctx=false");
  expect(line(app, "Issue 70006 ")).toContain("TEAM-6 p=TEAM parent=70003 ctx=false");
  expect(line(app, "Issue 70014 ")).toContain("TEAM-14 p=TEAM parent=- ctx=false"); // a subtask with no parent
  expect(line(app, "Issue 70001 ")).toContain(`due=${day(15)} start=`);
  expect(line(app, "Issue 70004 ")).toContain("who=-");
  expect(line(app, "Issue 80001 ")).toContain("LAB-1 p=LAB parent=- ctx=false");

  // Links: each is saved once. An end that is not saved shows as unsaved with the key that the link gave.
  const links = [
    "Link 60001 Blocks APP-23 > APP-22 saved/saved",
    "Link 60003 Blocks WEB-3 > APP-38 unsaved/saved",
    "Link 60010 Blocks APP-49 > APP-50 saved/saved",
    "Link 60011 Blocks APP-50 > APP-49 saved/saved",
    "Link 60012 Blocks WEB-4 > APP-51 unsaved/saved",
    "Link 60013 Blocks WEB-5 > APP-51 unsaved/saved",
    "Link 60018 BLOCKS OPS-1021 > OPS-1002 saved/saved",
    "Link 60019 Blocker APP-62 > APP-63 saved/saved",
    "Link 60022 Relates APP-52 > OPS-1010 saved/saved",
    "Link 60024 Duplicate APP-52 > APP-57 saved/saved",
    "Link 60026 Cloners APP-52 > APP-59 saved/saved",
    "Link 60027 Documents APP-52 > WEB-2 saved/unsaved",
    "Link 60029 Blocks WEB-7 > OPS-1003 unsaved/saved",
    // A blocker that Jira does not show: the link has only its ID (49998) and its key, no status.
    "Link 60032 Blocks HID-7 > APP-77 unsaved/saved",
    "Link 60033 Blocks TEAM-11 > TEAM-12 saved/saved",
    "Link 60035 Cloners TEAM-14 > TEAM-10 saved/saved",
    "Link 60036 Duplicate TEAM-10 > TEAM-12 saved/saved",
    "Link 60037 Relates TEAM-1 > TEAM-2 saved/saved",
  ];
  for (const text of links) expect(app.texts()).toContain(text);
  expectNoToken(app);
});
