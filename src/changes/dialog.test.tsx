// The change screens close with ONE Esc, one step at a time, and the keys work again afterwards (docs/shortcuts.md, "Which action runs", rule 4).
// The dialogs do not hear Esc by themselves: a text field takes it, and a component that kept the focus under the dialog takes it first
// (a palette that was open before: its `Command` keeps an Escape binding). So the change layer has the key (`changes.escape`, `layerOnly`) and
// the dialog takes the focus when it opens.

import { expect, test } from "nsh/test";

import { openList, createStandIn, viaPalette } from "../boards/bridge-driver";
import { change } from "./stand-in";

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const openIssues = (options: Parameters<typeof openList>[0] = {}) => openList({ ...options, storage: STORAGE });

/** The keys work again: Cmd+K opens the palette, and Esc closes it. */
async function keysWork(app: Awaited<ReturnType<typeof openIssues>>["app"]) {
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:palette-command"));
  await app.keyboard.press("j"); // the list's own keys run again
}

test("the status menu closes with one Esc, and the keys work after it", async () => {
  const { app } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
  await keysWork(app);
});

test("the assignee menu closes with one Esc, and the keys work after it", async () => {
  const { app } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("a");
  await app.waitFor("id:assignee-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:assignee-menu"));
  await keysWork(app);
});

test("the comment editor closes with one Esc when there is nothing to save, and the keys work after it", async () => {
  const { app } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("c");
  await app.waitFor("id:comment-text");
  await app.wait(800);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:comment-editor"));
  await keysWork(app);
});

test("the list of open changes, opened from the palette, closes with one Esc, and the keys work after it", async () => {
  const { app } = await openIssues();
  await viaPalette(app, "Show the open changes"); // the palette was open before: its Command keeps an Escape binding
  await app.waitFor("id:changes-list");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:changes-list"));
  await keysWork(app);
});

test("the close question: Esc means no, only the question closes, the list under it stays, and Enter never says yes", async () => {
  const stand = createStandIn({ scripts: { closeUnclearChange: { kind: "build", name: "closeQuestion" } } });
  const { app } = await openIssues({ stand });
  await stand.openChanges([change("l1", "143", "status", "unclear")]);
  await viaPalette(app, "Show the open changes");
  await app.waitFor("id:change:l1:close");
  await app.press("id:change:l1:close");
  await app.waitFor("id:close-question");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:close-question"));
  expect(app.shows("id:changes-list")).toBe(true); // the screen under it stays
  expect(stand.changes.calls.filter((call) => call.name === "closeUnclearChange")).toEqual([{ name: "closeUnclearChange", localId: "l1", warningAccepted: false }]);
  await app.press("id:change:l1:close");
  await app.waitFor("id:close-question");
  await app.keyboard.press("enter"); // the focus is on Cancel
  await app.waitUntil(() => !app.shows("id:close-question"));
  expect(stand.changes.calls.filter((call) => call.name === "closeUnclearChange").every((call) => call.name === "closeUnclearChange" && call.warningAccepted === false)).toBe(true);
  await app.keyboard.press("escape"); // then the list
  await app.waitUntil(() => !app.shows("id:changes-list"));
  await keysWork(app);
});
