// Step 12 of the changes scenario: the app starts again. The unclear changes are still there, in Rust's words, and the scenario's client then checks that
// the mock got no new write.
import { expect, test } from "nsh/test";
import { openChangesApp, selectIssue, showsText } from "./changes-common";

test("after a restart the unclear change shows again and nothing is sent", async () => {
  const app = await openChangesApp();
  await selectIssue(app, "9002");
  // The button is in the pane of the selected issue. A row of the list says "Unclear" before the pane has read.
  await app.waitUntil(() => showsText(app, "Check again"), { timeout: 60000 });
  expect(showsText(app, "Unclear: not known whether Jira made this change")).toBe(true);
  await selectIssue(app, "9004"); // the label change whose answer was lost
  await app.waitUntil(() => showsText(app, "Add lost-label"), { timeout: 30000 });
  expect(showsText(app, "Unclear: not known whether Jira made this change")).toBe(true);
  await selectIssue(app, "9007"); // the parent change whose answer was lost (story 8.12)
  await app.waitUntil(() => showsText(app, "Parent APP-102"), { timeout: 30000 });
  expect(showsText(app, "Unclear: not known whether Jira made this change")).toBe(true);
});
