// The parent menu (story 8.12) in the real app with a stand-in session: the key, the button and the palette, and what a press chooses.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import type { ChangesCall } from "./stand-in";

const openIssues = () => openList({ stand: createStandIn(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
const call = (stand: { changes: { calls: readonly ChangesCall[] } }, name: string) => stand.changes.calls.filter((c) => c.name === name);

test("parent menu: p, the button and the palette open the parent menu for the selected issue", async () => {
  const { app } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("p");
  await app.waitFor("id:parent-menu");
  expect(app.texts()).toContain("Set the parent of APP-143");
  await app.waitFor("label:Set the parent to APP-51");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:parent-menu"));
  await app.press("id:details:parent");
  await app.waitFor("id:parent-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:parent-menu"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "Set parent");
  await app.keyboard.press("enter");
  await app.waitFor("id:parent-menu"); // the palette runs it a frame after it closes
});

test("parent menu: a press on an epic sets it as the parent of that one issue", async () => {
  const { app, stand } = await openIssues();
  await app.press("id:row:143");
  await app.keyboard.press("p");
  await app.waitFor("label:Set the parent to APP-51");
  await app.press("label:Set the parent to APP-51");
  await app.waitUntil(() => call(stand, "changeParent").length > 0);
  expect(call(stand, "changeParent")).toEqual([{ name: "changeParent", issueId: "143", parentId: "5001" }]);
  await app.waitUntil(() => !app.shows("id:parent-menu"));
});
