// Step 10 of the changes scenario (story 8.12): set, move and clear the parent of APP-5 on the mock; the mock refuses the parent of APP-6 (a rule
// that the client set, as Jira does for a wrong level) and drops the connection of the change of APP-7. The refused one keeps no parent and shows the
// reason. The dropped one is UNCLEAR. Nothing is sent again by itself.
import { expect, test } from "nsh/test";
import { allSent, openChangesApp, selectIssue, showsText } from "./changes-common";

test("a parent is set, moved and cleared, a refusal keeps the old parent with the reason, and a lost answer is unclear", async () => {
  const app = await openChangesApp();
  await selectIssue(app, "9005"); // APP-5, no parent
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-101", { timeout: 20000 });
  expect(app.shows("label:Remove the parent of APP-5")).toBe(false);
  await app.press("label:Set the parent to APP-101");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });
  await allSent(app);
  await app.keyboard.press("p");
  await app.waitFor("label:APP-101 is the parent now", { timeout: 20000 });
  await app.press("label:Set the parent to APP-102");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });
  await allSent(app);
  await app.keyboard.press("p");
  await app.waitFor("label:APP-102 is the parent now", { timeout: 20000 });
  await app.press("label:Remove the parent of APP-5");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });
  await allSent(app);
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-101", { timeout: 20000 });
  expect(app.shows("label:Remove the parent of APP-5")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });

  await selectIssue(app, "9006"); // APP-6: the mock refuses
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-101", { timeout: 20000 });
  await app.press("label:Set the parent to APP-101");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });
  await app.waitUntil(() => showsText(app, "Jira refused the new parent"), { timeout: 30000 });
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-101", { timeout: 20000 });
  expect(app.shows("label:APP-101 is the parent now")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });

  await selectIssue(app, "9007"); // APP-7: the answer is lost
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-102", { timeout: 20000 });
  await app.press("label:Set the parent to APP-102");
  await app.waitUntil(() => !app.shows("id:parent-menu"), { timeout: 20000 });
  await app.waitUntil(() => showsText(app, "Unclear: not known whether Jira made this change"), { timeout: 30000 });
  expect(showsText(app, "Check again")).toBe(true);
  expect(app.texts().some((text) => /retry/i.test(text))).toBe(false);
});
