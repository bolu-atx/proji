// Filters on the full local Jira (fixture jira-full.json, made-up data), with the real Rust core: two versions
// with the same name in two projects, two statuses with the same name in two categories, and the Blocked
// choices with their counts. The counts are worked out by hand from the fixture ("note" in it). NONE OF THIS HAS
// BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";
import { FULL_ISSUES, expectRows, ids } from "./full-common";

async function openFilter(app: Awaited<ReturnType<typeof openAllIssues>>, type: string) {
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press(`label:${type}`);
  await app.waitFor("id:filter-choices");
}

async function closeFilter(app: Awaited<ReturnType<typeof openAllIssues>>) {
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
}

test("a version with the same name in two projects is two choices, and each shows its own issues", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await openFilter(app, "Version");
  // APP's 1.0 is on APP-2, 13, 16, 22 and 52. OPS's 1.0 is on OPS-1001, 1002, 1003, 1010 and 1020.
  for (const name of ["1.0 (APP), 5 issues", "1.0 (OPS), 5 issues", "1.1 (APP), 3 issues", "2.0 (APP), 2 issues", "2026.12 (OPS), 1 issue"]) {
    expect(app.shows(`label:${name}`)).toBe(true);
  }
  await app.press("label:1.0 (OPS), 5 issues");
  await app.waitUntil(() => app.texts().includes(`5 of ${FULL_ISSUES} issues`), { timeout: 30000 });
  await closeFilter(app);
  expect(app.texts()).toContain("Version: 1.0 (OPS)");
  // The five matches and the parents they need: WEB-1 (a context issue, above OPS-1020), OPS-1001 (above 1002 and
  // 1003). The top-level rows follow `created`: WEB-1 (and OPS-1020 below it), OPS-1001 (with 1002 and 1003), OPS-1010.
  const shown = ["WEB-1", "OPS-1020", "OPS-1001", "OPS-1002", "OPS-1003", "OPS-1010"];
  expectRows(app, [...ids(shown), ...ids(["APP-16", "APP-2", "OPS-1004"])], ids(shown));
  await app.press("id:filter-clear");
  // Wait for the cleared count, not a row: row 20016 is below the fold in a small window (the list
  // only builds the rows near the viewport). The match must be exact: "5 of 373 issues" contains
  // "373 issues" too.
  await app.waitUntil(() => app.texts().some((text) => text === "373 issues"), { timeout: 30000 });
  expectNoToken(app);
});

test("two statuses named Blocked in two categories are two choices", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await openFilter(app, "Status");
  await app.type("id:filter-choices", "Blocked");
  // APP-41 is Blocked in the "in progress" category. OPS-1005 is Blocked in the "to do" category.
  expect(app.shows("label:Blocked (In progress), 1 issue")).toBe(true);
  expect(app.shows("label:Blocked (To do), 1 issue")).toBe(true);
  await app.press("label:Blocked (To do), 1 issue");
  await app.waitUntil(() => app.texts().includes(`1 of ${FULL_ISSUES} issues`), { timeout: 30000 });
  await closeFilter(app);
  expectRows(app, ids(["OPS-1005", "APP-41"]), ids(["OPS-1005"]));
  expectNoToken(app);
});

test("the Blocked choices count what the rows mark, and a chosen state shows only those rows", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await openFilter(app, "Blocked");
  // 16 issues have an open blocker (a done issue with an open blocker, APP-44, is not one of them), 17 block
  // unfinished work, and APP-51 and APP-77 have only blockers of unknown state (a status without a known category, and a stub that has no status).
  expect(app.shows("label:Blocked (Has an open blocker), 16 issues")).toBe(true);
  expect(app.shows("label:Blocking (Blocks unfinished work), 17 issues")).toBe(true);
  expect(app.shows("label:Unknown (Blocked state is not known), 2 issues")).toBe(true);
  await app.press("label:Unknown (Blocked state is not known), 2 issues");
  await app.waitUntil(() => app.texts().includes(`2 of ${FULL_ISSUES} issues`), { timeout: 30000 });
  await closeFilter(app);
  expect(app.texts()).toContain("Blocked: Unknown");
  expectRows(app, ids(["APP-51", "APP-77", "APP-52", "APP-44"]), ids(["APP-51", "APP-77"]));
  expect(app.shows("id:unknown:20051") && app.shows("id:unknown:20077")).toBe(true);
  expect(app.shows("id:blocked:20051")).toBe(false);
  expectNoToken(app);
});
