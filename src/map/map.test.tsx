// The relation map in the real app, with a stand-in for Rust (`sample-map.ts`; the real rules are tested in
// ext/jira/tests/map_view.rs and ext/jira/src/map/*_tests.rs). These tests check what TSX owns: the view and its keys,
// mouse and palette, the scope switch, the saved choices, the filters, the rank strip, drag to pin, and the words that a
// screen reader gets.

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

test("relation map: Cmd+5 opens the connected group of the selected issue, and s switches to the project and back", async () => {
  const { app } = await openMap({ id: "142" });
  expect(app.accessibility("id:rail:map")?.selected).toBe(true);
  await app.waitFor("text:Connected to APP-142");
  expect(selectedNode(app, "142")).toBe(true);
  expect(app.shows("id:node:160")).toBe(false);
  await app.keyboard.press("s");
  await app.waitFor("id:node:160");
  await app.waitFor("text:Project Apps");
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

test("relation map: a click selects the issue under the pointer, and a drag from it pins it there; x unpins it", async () => {
  const { app } = await openMap({ id: "100" });
  await app.waitFor("id:map-drawing");
  await app.press("id:map-canvas");
  await app.waitUntil(() => selectedNode(app, "142"));
  await app.drag("id:map-canvas", { x: 60, y: 40 });
  await app.waitUntil(() => app.accessibility("id:node:142")?.label?.includes("Pinned.") === true);
  expect(app.enabled("id:map-unpin")).toBe(true);
  await app.keyboard.press("x");
  await app.waitUntil(() => app.accessibility("id:node:142")?.label?.includes("Pinned.") === false);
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

test("map layout: Shift+P, the header button and the palette open the dialog; a step and a reset go to Rust and are saved; Esc closes", async () => {
  const { app } = await openMap({ id: "142" });
  await app.keyboard.press("shift+p");
  await app.waitFor("id:map-layout:repulsion");
  expect(app.texts()).toContain("0 to 300");
  expect(app.texts()).toContain("Off, Left, Up, Right or Down");
  expect(app.enabled("id:map-layout-reset")).toBe(false);
  await app.press("id:map-layout:repulsion:up");
  await app.waitFor("text:70");
  expect(JSON.parse(app.storage()["map.layout"] ?? "{}").repulsion).toBe(70);
  await app.press("id:map-layout:growth:up");
  await app.waitFor("text:Down");
  // The map's keys are off while the dialog is open.
  await app.keyboard.press("s");
  expect(app.shows("id:node:160")).toBe(false);
  await app.press("id:map-layout-reset");
  await app.waitFor("text:60");
  expect(JSON.parse(app.storage()["map.layout"] ?? "{}").repulsion).toBe(60);
  expect(app.enabled("id:map-layout-reset")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:map-layout:repulsion"));
  // The layer is gone and the focus is back on the map: its own keys work again.
  await app.keyboard.press("s");
  await app.waitFor("id:node:160");
  await app.press("id:map-layout-open");
  await app.waitFor("id:map-layout:repulsion");
  await app.press("id:map-layout-done");
  await app.waitUntil(() => !app.shows("id:map-layout:repulsion"));
  await viaPalette(app, "Tune the map's layout");
  await app.waitFor("id:map-layout:repulsion");
});

test("map layout: the saved values are given to Rust at start, and the dialog shows them", async () => {
  const { app } = await openMap({ storage: { "map.layout": JSON.stringify({ repulsion: 300, damping: 0.9 }) } });
  await app.keyboard.press("shift+p");
  await app.waitFor("id:map-layout:repulsion");
  expect(app.texts()).toContain("300");
  expect(app.texts()).toContain("0.90");
  expect(app.enabled("id:map-layout:repulsion:up")).toBe(false);
  expect(app.enabled("id:map-layout-reset")).toBe(true);
});
