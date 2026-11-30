// Shared by the sync end-to-end tests. Every test opens the real Rust code: nothing replaces
// `jira`. scripts/e2e/run.sh sets PROJI_CONFIG_DIR, PROJI_DATA_DIR, JIRA_API_BASE and
// JIRA_API_TOKEN. These tests are not meant to be run by hand.

import { expect, open } from "nsh/test";

/** The fake token of scripts/e2e/fixtures/jira-sync.json. It protects nothing. */
export const FAKE_TOKEN = "FAKE-proji-e2e-token-4c1d9b=?>";

export type SyncApp = Awaited<ReturnType<typeof open>>;

/** What scripts/e2e/fixtures/jira-sync.json holds, counted by hand from its rules (see
 * scripts/e2e/mock_jira.py `generate`; not run yet). APP makes 450 issues, of which 64 are closed
 * long ago and left out, so 386 stay. OPS makes 300 and 42 are left out, so 258 stay. 6 more issues
 * of the fixture match in APP and 2 in OPS, so a sync returns 652 issues. 4 parents (WEB-1,
 * WEB-21, WEB-22, WEB-23) are context issues, so there are 656 rows. */
export const SYNCED = 652;
export const CONTEXT = 4;
export const ROWS = 656;

/** Opens the test app and waits until it shows the store. */
export async function openSync(): Promise<SyncApp> {
  // `app.texts()` holds only what is inside the window, so the window is tall enough for a row for every saved issue.
  const app = await open("./Sync.tsx", { platform: "macos", width: 900, height: 40000 });
  await app.waitUntil(() => app.texts().includes("Ready"), { timeout: 60000 });
  return app;
}

/** True if some text on screen starts with `start`. */
export function line(app: SyncApp, start: string): string | undefined {
  return app.texts().find((text) => text.startsWith(start));
}

/** Waits until no sync runs and the start request `n` has returned. */
export async function waitForStart(app: SyncApp, n: number) {
  await app.waitUntil(
    () => app.texts().some((t) => t.startsWith(`Start #${n}:`)) && app.texts().includes("State: idle"),
    { timeout: 240000 },
  );
}

/** The fake token must not be anywhere the UI or NSH Storage can show it. */
export function expectNoToken(app: SyncApp) {
  const everything = `${app.texts().join("\n")}\n${JSON.stringify(app.storage())}`;
  expect(everything).not.toContain("FAKE-proji");
  expect(everything).not.toContain(encodeURIComponent(FAKE_TOKEN));
  expect(everything).not.toContain(btoa(`e2e@example.test:${FAKE_TOKEN}`));
}

/** Checks what a full first sync of the sync fixture must have saved. */
export function expectFirstSyncData(app: SyncApp) {
  expect(app.texts()).toContain(`Rows: ${ROWS} Links: 1`);
  expect(app.texts()).toContain("Account: acc-e2e-0001");
  expect(line(app, "Last success:")).toMatch(new RegExp(`issues=${SYNCED} context=${CONTEXT} projects=2$`));
  expect(app.texts()).toContain("Store problem: none");
  // Parents in another project are saved as context issues, level by level.
  for (const id of ["90001", "90021", "90022", "90023"]) {
    expect(line(app, `Issue ${id} `)).toContain("ctx=true");
  }
  expect(line(app, "Issue 90020 ")).toContain("parent=90021");
  expect(line(app, "Issue 90024 ")).toContain("parent=90021");
  // A parent that Jira does not find: the child keeps the ID and is marked.
  expect(line(app, "Issue 90004 ")).toContain("parent=99999!");
  // Dates, labels and the account ID.
  const story = line(app, "Issue 90002 ")!;
  expect(story).toContain("APP-9001 p=APP parent=90001 ctx=false");
  expect(story).toContain("due=2030-03-01 start=2030-02-01@customfield_10015");
  expect(story).toContain("labels=backend,api who=acc-ada-0002");
  // The link is saved once. The target is a saved issue, so its data is used.
  expect(app.texts()).toContain("Link 30001 Blocks APP-9001 > OPS-9001 saved/saved");
  // The 90-day rule: closed 89 days ago is in, 91 days ago is out, 10 days ago is in.
  expect(line(app, "Issue 90010 ")).toBeDefined();
  expect(line(app, "Issue 90011 ")).toBeUndefined();
  expect(line(app, "Issue 90012 ")).toBeDefined();
}
