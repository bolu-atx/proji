// The menus that have no search field take the keyboard focus, so Down and Return choose in them. NSH focuses a list by itself only when it has a
// search field (`ui/choice-list.tsx`). In the real app with a stand-in session.

import { expect, test } from "nsh/test";

import { UNREAD_MS } from "../ui/menu-numbers";
import { createStandIn, openList, openPlanning, openSprint, viaPalette } from "./bridge-driver";

const sent = (stand: { changes: { calls: readonly { name: string }[] } }, name: string) => stand.changes.calls.filter((call) => call.name === name);

test("the status menu: Down and Return choose the second change", async () => {
  const { app, stand } = await openList({ stand: createStandIn(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("label:Start progress");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  await app.waitUntil(() => sent(stand, "changeStatus").length > 0);
  expect(sent(stand, "changeStatus").length).toBe(1);
  expect(sent(stand, "changeStatus")[0]).toMatchObject({ changeId: "31" });
});

test("the column menu of Sprint: Return chooses a column, then a change", async () => {
  const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" } } }) });
  await app.press("id:card:1");
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await app.keyboard.press("enter");
  await app.waitFor("id:column-list");
  await app.wait(UNREAD_MS + 200);
  await app.keyboard.press("enter");
  await app.waitUntil(() => sent(stand, "changeStatus").length > 0);
  expect(sent(stand, "changeStatus").length).toBe(1);
});

test("the move menu of Planning: Down and Return choose a place", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn() });
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  await app.keyboard.press("down"); // the second place: the places come first
  await app.keyboard.press("enter");
  await app.waitUntil(() => sent(stand, "moveIssues").length > 0);
  expect(sent(stand, "moveIssues").length).toBe(1);
  expect(sent(stand, "moveIssues")[0]).not.toMatchObject({ toPlace: "sprint-1" }); // an order stays in the row's own sprint
});

test("the board menu and the project menu: Return chooses", async () => {
  const { app } = await openSprint({ stand: createStandIn() });
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:board-menu"));
  await viaPalette(app, "Choose a project for the boards");
  await app.waitFor("id:project-menu");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:project-menu"));
  // The focus is back on the view, not on the button that opened the menu: a second Return does not open it again.
  await app.keyboard.press("enter");
  await app.keyboard.press("tab"); // one more round trip, so the app has handled the Return
  expect(app.shows("id:project-menu")).toBe(false);
});
