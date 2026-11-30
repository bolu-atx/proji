// Step 1 of the details scenario: the real App.tsx and the real Rust core read the details of one issue
// from the mock Jira: the properties, the description and THREE comments on TWO pages (the fixture sets
// `comment_page` to 2). The pane shows the row at once, then Rust's saved or fresh details. The next
// steps stop the server and start the app again. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";

test("the details of APP-2 show with both pages of comments, in Rust's words, and no email", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.press("id:row:102");
  // The row summary shows at once.
  await app.waitFor("id:details:title", { timeout: 10000 });
  expect(showsText(app, "Store issues by ID")).toBe(true);
  // Rust waits 300 ms, checks the account, reads the issue and both pages, and saves them in one transaction.
  // The row summary already draws `id:details:updated` with the saved values, so wait for fresh
  // content (the saved priority is Unknown) instead of the element.
  await app.waitUntil(() => showsText(app, "High"), { timeout: 60000 });
  expect(showsText(app, "Updated at")).toBe(true);
  expect(app.shows("id:details:prop:priority")).toBe(true);
  expect(showsText(app, "High")).toBe(true);
  expect(showsText(app, "Sam Reporter")).toBe(true);
  // The description is below the fold: the list builds only the rows near the viewport. Scroll it
  // into view before reading it, then scroll on for the comments.
  await app.scroll("id:details:list", 600);
  await app.waitFor("id:details:description", { timeout: 20000 });
  expect(showsText(app, "Keep every issue under its own ID")).toBe(true);
  await app.scroll("id:details:list", 4000);
  await app.waitFor("id:details:comment:5003", { timeout: 20000 });
  expect(app.texts()).toContain("3 comments");
  expect(showsText(app, "Third comment on the story")).toBe(true);
  // Only the display name of a person is kept: no email shows.
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
