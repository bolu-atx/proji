// Step 3 of the find scenario: the mock server is gone. The app starts again and quick find still finds the saved
// issues, with no network. The "Search Jira" row is shown, and is not pressed. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";

test("after a restart with no server quick find works offline", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command", { timeout: 20000 });
  await app.type("label:Find an issue", "OPS-2");
  await app.waitUntil(() => showsText(app, "Rotate keys"), { timeout: 20000 });
  expect(app.shows("id:find-error")).toBe(false);
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.accessibility("id:row:202")?.selected === true, { timeout: 20000 });
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
