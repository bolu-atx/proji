// Step 1 of the changes scenario (stories 8.1 to 8.3 and 8.5): the real App.tsx and the real Rust core change a status, assign an issue, post a comment and
// add and remove a label on
// the mock Jira (fixture jira-writes.json: a local test server, so the write layers allow it). The scenario's client then asks the mock's
// /__e2e/writes record that each write arrived exactly once. The test-only app is not needed: the real one does it all, and its keys work in the
// real window. It checks screens: that the status shows, the menus close, the editor clears.
import { expect, test } from "nsh/test";
import { allSent, openChangesApp, selectIssue, showsText } from "./changes-common";

test("s changes the status, a assigns, c posts a comment, l changes two labels: each one goes out once", async () => {
  const app = await openChangesApp();
  await selectIssue(app, "9001"); // APP-1, To Do
  // Status: "Start progress" (a made-up transition of the mock).
  await app.keyboard.press("s");
  await app.waitFor("id:status-list", { timeout: 20000 });
  expect(showsText(app, "Change the status of APP-1")).toBe(true);
  await app.press("label:Start progress");
  await app.waitUntil(() => !app.shows("id:status-menu"), { timeout: 30000 });
  // The row of the issue and the details say what is pending or done, in Rust's words.
  await app.waitUntil(() => showsText(app, "In Progress"), { timeout: 30000 });
  // Assignee: Sam Reporter is the one active person with a name of his own.
  await app.keyboard.press("a");
  await app.waitFor("id:assignee-list", { timeout: 20000 });
  await app.waitFor("label:Sam Reporter", { timeout: 20000 });
  await app.press("label:Sam Reporter");
  await app.waitUntil(() => !app.shows("id:assignee-menu"), { timeout: 30000 });
  // Comment: type, then Cmd+Enter. A queued post closes the editor (story 8.10); `allSent` waits for it to go out.
  await app.keyboard.press("c");
  await app.waitFor("id:comment-text", { timeout: 20000 });
  await app.type("id:comment-text", "Checked on the mock server.");
  // The key posts only while posting is allowed: wait until the Post button is enabled, then press it.
  await app.waitUntil(() => app.enabled("id:comment-post"), { timeout: 30000 });
  await app.keyboard.press("mod+enter");
  await app.waitUntil(() => !app.shows("id:comment-editor"), { timeout: 30000 });
  // Labels: add a new one, then remove the saved one. Each choice sends that one label.
  await app.keyboard.press("l");
  await app.waitFor("label:Remove the label frontend", { timeout: 20000 });
  await app.type("label:Search or type a new label", "e2e-label");
  await app.waitFor("label:Add the new label e2e-label", { timeout: 20000 });
  await app.press("label:Add the new label e2e-label");
  await app.waitUntil(() => !app.shows("id:labels-menu"), { timeout: 30000 });
  await app.waitUntil(() => showsText(app, "e2e-label"), { timeout: 30000 });
  await allSent(app); // one open label change for each issue
  await app.keyboard.press("l");
  await app.waitFor("label:Remove the label frontend", { timeout: 20000 });
  await app.press("label:Remove the label frontend");
  await app.waitUntil(() => !app.shows("id:labels-menu"), { timeout: 30000 });
  await allSent(app);
});
