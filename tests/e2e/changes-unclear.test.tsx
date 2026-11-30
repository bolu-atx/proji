// Step 7 of the changes scenario: the mock applies an assignee change and drops the connection with no answer (a rule that the client set), so the result
// is UNCLEAR. The screen says so in Rust's words and shows the change in the details with "Check again" and "Close without checking". Nothing is sent
// again by itself.
import { expect, test } from "nsh/test";
import { openChangesApp, selectIssue, showsText } from "./changes-common";

test("a lost answer is unclear, is shown with its buttons, and is not sent again", async () => {
  const app = await openChangesApp();
  await selectIssue(app, "9002"); // APP-2
  await app.keyboard.press("a");
  await app.waitFor("label:Sam Reporter", { timeout: 20000 });
  await app.press("label:Sam Reporter");
  await app.waitUntil(() => showsText(app, "Unclear") || showsText(app, "Not known"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:assignee-menu"), { timeout: 20000 });
  // The pane of THIS issue: the row of the label change from step 4 says "Unclear" too, so wait for the button.
  await app.waitUntil(() => showsText(app, "Check again"), { timeout: 30000 });
  expect(showsText(app, "Unclear: not known whether Jira made this change")).toBe(true);
  expect(showsText(app, "Close without checking")).toBe(true);
  expect(app.texts().some((text) => /retry/i.test(text))).toBe(false);
});
