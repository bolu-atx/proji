// Step 1 of the find scenario: the real App.tsx and the real Rust core find saved issues after the first sync
// filled the database from the mock Jira (fixture jira-multi.json). Cmd+F opens the window, typing finds APP-2
// by its key and by a word of its title, and Enter shows it in the tree. The test never presses the "Search Jira" row: the mock
// accepts no text search. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";

test("Cmd+F finds a saved issue by key and by title, and Enter shows it in the tree", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command", { timeout: 20000 });
  await app.type("label:Find an issue", "APP-2");
  await app.waitFor('label:Search Jira for "APP-2"', { timeout: 20000 });
  expect(showsText(app, "Store issues by ID")).toBe(true);
  await app.clear("label:Find an issue");
  await app.type("label:Find an issue", "reordered"); // a word of APP-3's title
  // "Test with reordered rows" is already in the unfiltered list, so waiting for it proves
  // nothing arrived: the row that only the filtered answer has does.
  await app.waitFor('label:Search Jira for "reordered"', { timeout: 20000 });
  // The Jira row is there, and nothing asked Jira.
  expect(showsText(app, 'Search Jira for "reordered"')).toBe(true);
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:find-command"), { timeout: 20000 });
  await app.waitUntil(() => app.accessibility("id:row:103")?.selected === true, { timeout: 20000 });
  expectNoToken(app);
});
