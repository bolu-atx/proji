// Dragging the edge between the names and the bars (story 7.5): the width is the `names` choice, with its limits,
// saved for the project, put back by a double click or the palette. Hovering a title shows all of it.

import { expect, test } from "nsh/test";

import { NAME_MIN, NAME_W } from "./choices";
import { openGantt, viaPalette } from "./test-driver";

type App = Awaited<ReturnType<typeof openGantt>>["app"];
const width = (app: App) => app.layout("id:name:100")?.width ?? 0;
const saved = (app: App) => JSON.parse(app.storage()["gantt.view.1"] ?? "{}").names as number | undefined;

test("a drag of the edge sets the name width, inside the limits, and the edge has a name", async () => {
  const { app } = await openGantt({ width: 1280 });
  expect(app.accessibility("id:names-edge")?.label).toBe("Resize the name column");
  expect(width(app)).toBe(NAME_W);
  await app.drag("id:names-edge", { x: 80, y: 0 });
  await app.waitUntil(() => Math.abs(width(app) - (NAME_W + 80)) <= 2);
  await app.waitUntil(() => saved(app) !== undefined && Math.abs(saved(app)! - (NAME_W + 80)) <= 2);
  await app.drag("id:names-edge", { x: -900, y: 0 });
  await app.waitUntil(() => width(app) === NAME_MIN);
  // The most is what leaves the date lane its 240 points: the body is 992 wide, so 752 (the other limit is 800).
  await app.drag("id:names-edge", { x: 900, y: 0 });
  await app.waitUntil(() => Math.abs(width(app) - 752) <= 2);
});

test("the saved width comes back after a restart, and a double click or the palette puts back the first width", async () => {
  const { app } = await openGantt({ width: 1280, storage: { "gantt.view.1": JSON.stringify({ zoom: "month", position: null, names: 480, blockers: false, noDates: false }) } });
  expect(width(app)).toBe(480);
  await app.press("id:names-edge");
  await app.press("id:names-edge"); // a second press at once is a double click
  await app.waitUntil(() => width(app) === NAME_W);
  await app.drag("id:names-edge", { x: 100, y: 0 });
  await app.waitUntil(() => width(app) > NAME_W + 50);
  await viaPalette(app, "Reset the name column width");
  await app.waitUntil(() => width(app) === NAME_W);
  await app.waitUntil(() => saved(app) === NAME_W);
});

test("hovering a name shows the key and the whole title", async () => {
  const { app } = await openGantt({ width: 1280 });
  await app.hover("text:Faster sync");
  await app.waitFor("id:title-tip:100");
  expect(app.accessibility("id:title-tip:100")?.name).toMatch(/^APP-100 \S/);
});
