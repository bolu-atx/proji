// Dragging a Sprint card to another lane (#34): it opens "Move to column…" with that column chosen, and
// sends nothing. In the real app with a stand-in session.

import { expect, test } from "nsh/test";

import { UNREAD_MS } from "../ui/menu-numbers";
import { createStandIn, openSprint, selectedCard } from "./bridge-driver";
import { LANE_GAP, LANE_W } from "./sizes";

const columnStand = () => createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" } } });
const calls = (stand: { changes: { calls: readonly { name: string }[] } }, name: string) => stand.changes.calls.filter((call) => call.name === name);

test("a card dropped on the next lane opens the list of that column, and only a choice sends", async () => {
  const { app, stand } = await openSprint({ stand: columnStand() });
  expect(selectedCard(app)).toBe("1"); // lane 0, "To do"
  await app.drag("id:card:1", { x: LANE_W + LANE_GAP, y: 0 });
  await app.waitFor("id:column-list");
  expect(calls(stand, "columnMoves")).toEqual([{ name: "columnMoves", issueId: "1", statusIds: ["c2"] }]);
  expect(calls(stand, "changeStatus").length).toBe(0);
  expect(app.shows("id:drag-ghost")).toBe(false);
  await app.wait(UNREAD_MS + 200);
  await app.press("label:Start progress");
  await app.waitUntil(() => calls(stand, "changeStatus").length === 1);
});

test("while dragged, a ghost follows; a drop on its own lane opens nothing", async () => {
  const { app, stand } = await openSprint({ stand: columnStand() });
  await app.dragAndHold("id:card:1", { x: 20, y: 20 });
  expect(app.shows("id:drag-ghost")).toBe(true);
  await app.drop();
  await app.wait(300);
  expect(app.shows("id:drag-ghost")).toBe(false);
  expect(app.shows("id:column-menu")).toBe(false);
  expect(calls(stand, "columnMoves").length).toBe(0);
});

test("a drop while the palette is open opens nothing, and the palette stays", async () => {
  const { app, stand } = await openSprint({ stand: columnStand() });
  await app.keyboard.press("m"); // the column menu has the focus now
  await app.waitFor("id:column-columns");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:column-menu"));
  await app.keyboard.press("mod+k"); // the palette has the focus
  await app.waitFor("id:palette");
  await app.dragAndHold("id:card:1", { x: LANE_W + LANE_GAP, y: 0 });
  await app.drop();
  await app.wait(300);
  expect(app.shows("id:palette")).toBe(true);
  expect(app.shows("id:column-list")).toBe(false);
  expect(calls(stand, "columnMoves").length).toBe(0);
});
