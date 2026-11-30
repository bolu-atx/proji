// Step 4 of the changes scenario (story 8.5): the mock refuses one label change and drops the connection of another (rules that the client set).
// The refused one shows the reason and keeps the old labels. The dropped one is UNCLEAR. Nothing is sent again by itself.
import { expect, test } from "nsh/test";
import { openChangesApp, selectIssue, showsText } from "./changes-common";

test("a refused label change keeps the old labels with the reason, and a lost answer is unclear", async () => {
  const app = await openChangesApp();
  await selectIssue(app, "9003"); // APP-3, label "settings"
  await app.keyboard.press("l");
  await app.waitFor("label:Remove the label settings", { timeout: 20000 });
  await app.press("label:Remove the label settings");
  await app.waitUntil(() => showsText(app, "The label change was rejected"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:labels-menu"), { timeout: 20000 });
  // The old label is still on the issue.
  await app.keyboard.press("l");
  await app.waitFor("label:Remove the label settings", { timeout: 20000 });
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:labels-menu"), { timeout: 20000 });
  await selectIssue(app, "9004"); // APP-4
  await app.keyboard.press("l");
  await app.waitFor("id:labels-list", { timeout: 20000 });
  await app.type("label:Search or type a new label", "lost-label");
  await app.waitFor("label:Add the new label lost-label", { timeout: 20000 });
  await app.press("label:Add the new label lost-label");
  await app.waitUntil(() => showsText(app, "Not known"), { timeout: 30000 });
  // With text in the search field, the first Esc clears it and the second closes the menu.
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.value("label:Search or type a new label") === "", { timeout: 20000 });
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:labels-menu"), { timeout: 20000 });
  await app.waitUntil(() => showsText(app, "Unclear: not known whether Jira made this change"), { timeout: 30000 });
  expect(showsText(app, "Check again")).toBe(true);
  expect(app.texts().some((text) => /retry/i.test(text))).toBe(false);
});
