// Step 3 of the details scenario: the mock server is gone. The app starts again and the saved details of
// APP-2 show with no network. A refresh (Cmd+R) cannot reach Jira: Rust's sentence shows ABOVE the saved
// details and never hides them. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";

test("after a restart with no server the saved details show, and a refresh says Jira cannot be reached", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.press("id:row:102");
  // Saved details: read from the database, with no network.
  await app.waitFor("id:details:updated", { timeout: 60000 });
  expect(showsText(app, "Keep every issue under its own ID")).toBe(true);
  expect(showsText(app, "High")).toBe(true);
  await app.scroll("id:details:list", 4000);
  await app.waitFor("id:details:comment:5003", { timeout: 20000 });
  expect(showsText(app, "Third comment on the story")).toBe(true);
  await app.scroll("id:details:list", -4000);
  // An explicit refresh (the same key as "Sync now") tries the server and fails.
  await app.keyboard.press("mod+r");
  await app.waitFor("id:details:notice", { timeout: 120000 });
  expect(showsText(app, "Jira cannot be reached")).toBe(true);
  expect(showsText(app, "Keep every issue under its own ID")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
