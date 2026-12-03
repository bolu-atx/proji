// Dragging a Sprint lane's edge (story 7.5): every lane takes the width, inside its limits, saved for the board, put back by a double
// click or the palette. A title that may be cut off shows whole in a tooltip, in Planning and in Sprint.

import { expect, test } from "nsh/test";

import { openPlanning, openSprint, viaPalette, type ListApp } from "./bridge-driver";
import { LANE_MAX, LANE_MIN, LANE_W } from "./sizes";

const IDS = ["0", "1", "2", "unmapped"];
const lane = (app: ListApp, id: string) => app.layout(`id:lane:${id}`)?.width ?? 0;
const all = (app: ListApp, width: number) => IDS.every((id) => Math.abs(lane(app, id) - width) <= 2);
const edge = "label:Resize the lanes, edge of To do";

test("a drag of a lane edge gives every lane one width, inside the limits, saved for the board", async () => {
  const { app } = await openSprint();
  expect(all(app, LANE_W)).toBe(true);
  expect(app.accessibility(edge)?.label).toBe("Resize the lanes, edge of To do");
  await app.drag(edge, { x: 60, y: 0 });
  await app.waitUntil(() => all(app, LANE_W + 60));
  await app.waitUntil(() => app.storage()["sprint.lane.7"] === String(LANE_W + 60));
  await app.drag(edge, { x: -900, y: 0 });
  await app.waitUntil(() => all(app, LANE_MIN));
  await app.drag(edge, { x: 900, y: 0 });
  await app.waitUntil(() => all(app, LANE_MAX));
});

test("the saved width comes back after a restart, a bad one gives the default, and a double click or the palette resets it", async () => {
  const { app } = await openSprint({ storage: { "sprint.lane.7": "400" } });
  expect(all(app, 400)).toBe(true);
  await app.press(edge);
  await app.press(edge); // a second press at once is a double click
  await app.waitUntil(() => all(app, LANE_W));
  await app.drag(edge, { x: 80, y: 0 });
  await app.waitUntil(() => lane(app, "0") > LANE_W + 50);
  await viaPalette(app, "Reset the lane width");
  await app.waitUntil(() => all(app, LANE_W));
  await app.waitUntil(() => app.storage()["sprint.lane.7"] === String(LANE_W));
  const bad = await openSprint({ storage: { "sprint.lane.7": "wide" } });
  expect(all(bad.app, LANE_W)).toBe(true);
  const huge = await openSprint({ storage: { "sprint.lane.7": "99999" } });
  expect(all(huge.app, LANE_MAX)).toBe(true);
});

test("a card can still be dragged to the next lane at another width", async () => {
  const { app } = await openSprint({ storage: { "sprint.lane.7": "240" } });
  await app.drag("id:card:1", { x: 240 + 12, y: 0 });
  await app.waitFor("id:column-list");
});

test("hovering a card title in Sprint, or a row title in Planning, shows the whole title", async () => {
  const sprint = await openSprint();
  await sprint.app.hover("id:card:1 >> text:Keep the selected issue");
  await sprint.app.waitFor("id:title-tip:1");
  expect(sprint.app.accessibility("id:title-tip:1")?.name).toBe("Keep the selected issue");
  const plan = await openPlanning();
  await plan.app.hover("id:title:sprint:1/1");
  await plan.app.waitFor("id:title-tip:sprint:1/1");
  expect(plan.app.accessibility("id:title-tip:sprint:1/1")?.name).toBe("Keep the selected issue");
});
