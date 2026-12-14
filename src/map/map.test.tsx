// The relation map in the real app, with a stand-in for Rust (`sample-map.ts`; the real rules are tested in
// ext/jira/tests/map_view.rs and ext/jira/src/map/*_tests.rs). These tests check what TSX owns: the view and its keys,
// mouse and palette, the scope switch, the hierarchy, the lanes that open and fold, the saved choices, the filters, the
// rank strip, and the words that a screen reader gets. The drawing has its own tests (`map-draw.test.ts`).

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";

/** Opens the app on all issues, selects `id` in the list, and goes to the map with `Cmd+5`. */
async function openMap(options: { id?: string; storage?: Record<string, string> } = {}) {
  const stand = createStandIn();
  const opened = await openList({ stand, storage: { "issues.view": "all", "issues.layout.all": "tree", ...options.storage } });
  await opened.app.press(`id:row:${options.id ?? "100"}`);
  await opened.app.keyboard.press("mod+5");
  await opened.app.waitFor("id:map-strip");
  return opened;
}

const selectedNode = (app: Awaited<ReturnType<typeof openMap>>["app"], id: string) => app.accessibility(`id:node:${id}`)?.selected === true;

async function viaPalette(app: Awaited<ReturnType<typeof openMap>>["app"], label: string) {
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", label);
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:palette-command"));
}

const hierarchyIs = (app: Awaited<ReturnType<typeof openMap>>["app"], words: string) => app.accessibility("id:map-hierarchy")?.label?.endsWith(`: ${words}`) === true;
const laneOpen = (app: Awaited<ReturnType<typeof openMap>>["app"], id: string) => app.accessibility(`id:lane:${id}`)?.label?.endsWith("Open.") === true;

test("relation map: Cmd+5 opens the connected group of the selected issue, and s switches to the project and back", async () => {
  const { app } = await openMap({ id: "142" });
  expect(app.accessibility("id:rail:map")?.selected).toBe(true);
  await app.waitFor("text:Connected to APP-142");
  expect(selectedNode(app, "142")).toBe(true);
  expect(app.shows("id:node:160")).toBe(false);
  await app.keyboard.press("s");
  await app.waitFor("text:Project Apps");
  // In the project, only the selected issue's lane starts open: "No epic" is folded, so APP-160 is not drawn.
  await app.waitFor("id:lane:none");
  expect(laneOpen(app, "epic:100")).toBe(true);
  expect(laneOpen(app, "none")).toBe(false);
  expect(app.shows("id:node:160")).toBe(false);
  await app.press("id:lane:none");
  await app.waitFor("id:node:160");
  expect(JSON.parse(app.storage()["map.view"] ?? "{}").scope).toBe("project");
  await app.press("id:map-scope");
  await app.waitUntil(() => !app.shows("id:node:160"));
  await app.waitFor("text:Connected to APP-142");
});

test("relation map: g m and the rail open the map, and the last view is saved", async () => {
  const { app } = await openMap();
  await app.keyboard.press("mod+1");
  await app.waitFor("id:list");
  expect(app.shows("id:map-strip")).toBe(false);
  await app.keyboard.press("g");
  await app.keyboard.press("m");
  await app.waitFor("id:map-strip");
  await app.press("id:rail:issues");
  await app.waitFor("id:list");
  await app.press("id:rail:map");
  await app.waitFor("id:map-strip");
  expect(app.storage()["app.view"]).toBe("map");
});

test("relation map: keys step through the issues and their links, and the card and the link say it in words", async () => {
  const { app } = await openMap({ id: "151" });
  await app.waitFor("id:map-card");
  expect(app.accessibility("id:map-card")?.label).toContain("APP-151");
  await app.keyboard.press(".");
  await app.waitUntil(() => selectedNode(app, "160") || !selectedNode(app, "151"));
  await app.keyboard.press(",");
  await app.waitUntil(() => selectedNode(app, "151"));
  await app.keyboard.press("]");
  await app.waitFor("id:map-edge");
  expect(app.texts()).toContain("APP-100 is the parent of APP-151");
  await app.keyboard.press("]");
  await app.waitFor("text:APP-144 blocks APP-151");
  await app.keyboard.press("[");
  await app.waitFor("text:APP-100 is the parent of APP-151");
});

test("relation map: the arrows, h j k l, zoom and fit run without leaving the map; Enter opens the details pane", async () => {
  const { app } = await openMap({ id: "142" });
  for (const key of ["left", "right", "up", "down", "h", "j", "k", "l", "plus", "minus", "0"]) await app.keyboard.press(key);
  expect(app.shows("id:map-canvas")).toBe(true);
  await app.press("id:map-zoom-in");
  await app.press("id:map-fit");
  await app.keyboard.press("enter");
  await app.waitFor("text:Keep the selected issue");
});

test("relation map: a click selects the card under the pointer, a click on a lane header folds and opens it, and a drag moves the map", async () => {
  const { app } = await openMap({ id: "142" });
  await app.waitFor("id:map-drawing");
  // The stand-in's fit: the map at the top left, right of the 200-point lane headers and below the 32-point column headers.
  const size = app.layout("id:map-canvas")!;
  const zoom = Math.min(1, (size.width - 248) / 824, (size.height - 80) / 276);
  await app.press("id:map-canvas", { position: { x: 108 * zoom + 224, y: 52 * zoom + 56 } });
  await app.waitUntil(() => selectedNode(app, "144"));
  // The header of the lane: its epic is selected and the lane folds; its cards go.
  await app.press("id:map-canvas", { position: { x: 100, y: 70 } });
  await app.waitUntil(() => !laneOpen(app, "epic:100"));
  expect(selectedNode(app, "100")).toBe(true);
  expect(app.shows("id:node:144")).toBe(false);
  // A note shows above the canvas now, so it is shorter: the top left of the map stays where it was.
  await app.press("id:map-canvas", { position: { x: 100, y: 66 } });
  await app.waitFor("id:node:144");
  expect(laneOpen(app, "epic:100")).toBe(true);
  // A drag only moves the map: the selection stays.
  await app.drag("id:map-canvas", { x: -80, y: -40 });
  expect(selectedNode(app, "100")).toBe(true);
  expect(laneOpen(app, "epic:100")).toBe(true);
});

test("relation map: when the canvas changes size, the top left of the map stays where it was", async () => {
  const { app } = await openMap({ id: "142" });
  await app.waitFor("id:map-drawing");
  const before = app.layout("id:map-canvas")!;
  const zoom = Math.min(1, (before.width - 248) / 824, (before.height - 80) / 276);
  // The details pane opens or closes: the canvas gets wider or narrower.
  await app.keyboard.press("mod+shift+\\");
  await app.waitUntil(() => app.layout("id:map-canvas")!.width !== before.width);
  await app.press("id:map-canvas", { position: { x: 108 * zoom + 224, y: 52 * zoom + 56 } });
  await app.waitUntil(() => selectedNode(app, "144"));
});

test("relation map: the values of the old layout dialog are deleted from storage", async () => {
  const { app } = await openMap({ storage: { "map.layout": JSON.stringify({ repulsion: 300 }) } });
  await app.waitUntil(() => app.storage()["map.layout"] === undefined);
});

test("relation map: Space, the palette and a sidebar row open and fold the chosen lane", async () => {
  const { app } = await openMap({ id: "142" });
  await app.waitFor("id:lane:epic:100");
  expect(laneOpen(app, "epic:100")).toBe(true);
  await app.keyboard.press("space");
  await app.waitUntil(() => !laneOpen(app, "epic:100"));
  expect(app.shows("id:node:142")).toBe(false);
  await app.keyboard.press("space");
  await app.waitUntil(() => laneOpen(app, "epic:100"));
  await viaPalette(app, "Open or fold the lane");
  await app.waitUntil(() => !laneOpen(app, "epic:100"));
  await app.press("id:lane:epic:100");
  await app.waitUntil(() => laneOpen(app, "epic:100"));
  await app.waitFor("id:node:142");
});

test("relation map: Shift+P, the header button and the palette go through the three hierarchies, and the choice is saved", async () => {
  const { app } = await openMap({ id: "142" });
  await app.waitUntil(() => hierarchyIs(app, "Full tree"));
  await app.keyboard.press("shift+p");
  await app.waitUntil(() => hierarchyIs(app, "No subtasks"));
  expect(JSON.parse(app.storage()["map.view"] ?? "{}").hierarchy).toBe("stories");
  await app.press("id:map-hierarchy");
  await app.waitUntil(() => hierarchyIs(app, "Blockers only"));
  // Blocker order has no lanes.
  await app.waitUntil(() => !app.shows("id:map-lanes"));
  await viaPalette(app, "Change the map's hierarchy");
  await app.waitUntil(() => hierarchyIs(app, "Full tree"));
  await app.waitFor("id:map-lanes");
  expect(JSON.parse(app.storage()["map.view"] ?? "{}").hierarchy).toBe("full");
});

test("relation map: the saved hierarchy applies when the map opens", async () => {
  const { app } = await openMap({ storage: { "map.view": JSON.stringify({ scope: "group", hierarchy: "blockers" }) } });
  await app.waitUntil(() => hierarchyIs(app, "Blockers only"));
  expect(app.shows("id:map-lanes")).toBe(false);
});

test("relation map: the link switches go to Rust from the header and the palette, and are saved", async () => {
  const { app } = await openMap();
  await app.waitFor("text:6 issues, 5 links");
  await app.press("id:map-blocks");
  await app.waitFor("text:6 issues, 3 links"); // the two blocker links are off
  await viaPalette(app, "Show or hide other links");
  await app.waitFor("text:6 issues, 2 links");
  await viaPalette(app, "Show or hide closed issues");
  await app.waitUntil(() => JSON.parse(app.storage()["map.view"] ?? "{}").closed === true);
  expect(JSON.parse(app.storage()["map.view"] ?? "{}")).toMatchObject({ blocks: false, others: false, closed: true, parents: true });
});

test("relation map: saved filters apply, show as chips, and the empty map clears them", async () => {
  const { app } = await openMap({ storage: { "map.filters": JSON.stringify({ labels: ["ui"], epics: [] }) } });
  await app.waitFor("text:Label: ui");
  await app.waitFor("id:state:empty");
  await app.press("id:state:action");
  await app.waitFor("id:map-canvas");
  expect(JSON.parse(app.storage()["map.filters"] ?? "{}").labels).toEqual([]);
});

test("relation map: the rank strip lists ready work, bottlenecks and chains; n steps through it and a row selects its issue", async () => {
  const { app } = await openMap({ id: "100" });
  await app.waitFor("id:strip:ready:144");
  expect(app.shows("id:strip:bottleneck:144")).toBe(true);
  await app.keyboard.press("n");
  await app.waitUntil(() => selectedNode(app, "144"));
  await app.press("id:node:133");
  await app.waitUntil(() => selectedNode(app, "133"));
  await app.press("id:strip:chain:APP-100 Faster sync");
  await app.waitUntil(() => selectedNode(app, "144"));
});

test("relation map: an issue with no links says so", async () => {
  const { app } = await openMap({ id: "110" });
  await app.waitFor("id:map-notes");
  expect(app.texts().some((text) => text.startsWith("APP-110 has no parent"))).toBe(true);
});
