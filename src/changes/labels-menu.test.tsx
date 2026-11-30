// The label menu (story 8.5) in the real app with a stand-in session: the key, the button and the palette, the rows, and what Return chooses.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import type { ChangesCall } from "./stand-in";

const openIssues = () => openList({ stand: createStandIn(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
const call = (stand: { changes: { calls: readonly ChangesCall[] } }, name: string) => stand.changes.calls.filter((c) => c.name === name);

test("l, the button and the palette open the label menu for the selected issue", async () => {
  const { app } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("l");
  await app.waitFor("id:labels-menu");
  expect(app.texts()).toContain("Change the labels of APP-143");
  await app.waitFor("label:Remove the label frontend");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:labels-menu"));
  await app.press("id:details:labels");
  await app.waitFor("id:labels-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:labels-menu"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "Change the labels");
  await app.keyboard.press("enter");
  await app.waitFor("id:labels-menu"); // the palette runs it a frame after it closes
});

test("after typing text that a label of the issue matches, Return adds the first match and removes nothing", async () => {
  const { app, stand } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("l");
  // The first row, which Return would choose now, removes `backend`. That label also matches "a", so it stays in the list, below the rows to add.
  await app.waitFor("label:Remove the label backend");
  await app.type("label:Search or type a new label", "a");
  await app.waitFor("label:Add the label front-page");
  expect(app.shows("label:Remove the label backend")).toBe(true);
  await app.keyboard.press("enter");
  await app.waitUntil(() => call(stand, "changeLabel").length > 0);
  expect(call(stand, "changeLabel")).toEqual([{ name: "changeLabel", issueId: "143", label: "front-page", add: true }]);
  await app.waitUntil(() => !app.shows("id:labels-menu"));
});

test("a press on a label of the issue removes that one label", async () => {
  const { app, stand } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("l");
  await app.waitFor("label:Remove the label frontend");
  await app.press("label:Remove the label frontend");
  await app.waitUntil(() => call(stand, "changeLabel").length > 0);
  expect(call(stand, "changeLabel")).toEqual([{ name: "changeLabel", issueId: "143", label: "frontend", add: false }]);
});
