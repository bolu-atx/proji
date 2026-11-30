// The scenario find-jira (fixture jira-multi.json): the find window searches Jira for the word "Rotate",
// shows a page of two matches, loads the second page, and saves nothing. steps.json adds APP-6 and APP-7 as
// closed 150 days ago, so the sync leaves them out (the 90-day rule) while a live Jira search still finds
// them: they are "not saved here". Page 1 is OPS-2 (updated 3 hours ago, saved) and APP-7 (150 days ago); page
// 2 is APP-6, by `updated DESC, key DESC`. The mock's page size is the fixture's 2. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";

test("the find window searches Jira, loads a second page of an unsaved issue, and saves nothing", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  // The two added issues are closed 150 days ago, so the sync left them out.
  expect(app.shows("id:row:106")).toBe(false);
  expect(app.shows("id:row:107")).toBe(false);

  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command", { timeout: 20000 });
  await app.type("label:Find an issue", "Rotate");
  // Quick find: the one saved issue whose summary has the word, and the row that asks Jira. Wait
  // for the row itself: "Rotate keys" alone is already in the unfiltered list, so waiting for it
  // proves nothing arrived.
  await app.waitFor('label:Search Jira for "Rotate"', { timeout: 20000 });
  expect(app.texts().join("\n")).not.toContain("Rotate the archive");
  expect(showsText(app, 'Search Jira for "Rotate"')).toBe(true);

  await app.press("id:find-search-jira");
  await app.waitUntil(() => showsText(app, "2 loaded from Jira"), { timeout: 30000 });
  // The first page: OPS-2 first, then APP-7. APP-6 is on the next page.
  expect(showsText(app, "Rotate the archive")).toBe(true);
  expect(showsText(app, "Rotate an old key")).toBe(false);
  // A row from Jira that is not saved says so; nothing like it was in the saved issues.
  expect(showsText(app, "From Jira, not saved here.")).toBe(true);

  expect(showsText(app, "Load more from Jira")).toBe(true);
  await app.press("label:Load more from Jira");
  await app.waitUntil(() => showsText(app, "3 loaded from Jira"), { timeout: 30000 });
  expect(showsText(app, "Rotate an old key")).toBe(true);
  // The last page: no "more" row is left.
  expect(showsText(app, "Load more from Jira")).toBe(false);

  // Nothing was saved: after the window closes, quick find still knows only the saved OPS-2.
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:find-command"), { timeout: 20000 });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command", { timeout: 20000 });
  await app.type("label:Find an issue", "Rotate");
  await app.waitUntil(() => showsText(app, "Rotate keys"), { timeout: 20000 });
  const kept = app.texts().join("\n");
  expect(kept).not.toContain("Rotate the archive");
  expect(kept).not.toContain("Rotate an old key");
  expect(kept).not.toContain("loaded from Jira");
  expectNoToken(app);
});
