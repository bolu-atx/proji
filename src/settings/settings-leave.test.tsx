// The ways out of Settings in the real window (`App.tsx` through `openList`, so every call is a stand-in): Cmd+2 and Cmd+3
// (Planning and Sprint), a result of the find window, "My issues" with `g i`, and a saved last view that is read late. With
// a change that is not saved each one asks first, and "Keep editing" stays. NONE OF THESE TESTS HAS BEEN RUN. The names of
// rendered things are the ones of `settings-app.test.tsx`, `boards/planning.test.tsx` and `find/find.test.tsx`.

import { expect, test } from "nsh/test";

import { BOARD_STORAGE } from "../boards/boards-driver";
import { openFind, rowNames, selected, typeFind, type ListApp } from "../find/test-driver";
import { createStandInClient, type StandInClient } from "../issues/bridge-client";
import { openList as openListDriver, type ListOptions } from "../issues/test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandInClient() });
const inAll = () => openList({ storage: { "issues.view": "all", "issues.layout.all": "tree" } });

/** Opens Settings and changes the period, so that leaving would lose something. */
async function unsaved(app: ListApp) {
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-tab-sync");
  await app.press("id:settings-tab-sync");
  await app.waitFor("id:settings-days");
  await app.press("id:settings-days-30");
}

test("Cmd+2 from Settings with an unsaved change asks first; Keep editing stays; Discard opens Planning", async () => {
  const { app } = await openList({ storage: BOARD_STORAGE });
  await unsaved(app);
  await app.keyboard.press("mod+2");
  await app.waitFor("id:settings-discard-panel");
  expect(app.shows("id:row:sprint:1")).toBe(false);
  await app.press("id:settings-keep");
  await app.waitUntil(() => !app.shows("id:settings-discard-panel"));
  expect(app.shows("id:settings-screen")).toBe(true);
  expect(app.shows("id:row:sprint:1")).toBe(false);
  await app.keyboard.press("mod+2");
  await app.waitFor("id:settings-discard-panel");
  await app.press("id:settings-discard");
  await app.waitFor("id:row:sprint:1");
  expect(app.shows("id:settings-screen")).toBe(false);
});

test("Cmd+3 from Settings with an unsaved change asks first, and Discard opens Sprint", async () => {
  const { app } = await openList({ storage: BOARD_STORAGE });
  await unsaved(app);
  await app.keyboard.press("mod+3");
  await app.waitFor("id:settings-discard-panel");
  expect(app.shows("id:lanes")).toBe(false);
  await app.press("id:settings-discard");
  await app.waitFor("id:lanes");
  expect(app.shows("id:settings-screen")).toBe(false);
});

test("Cmd+2 and Cmd+3 from Settings with nothing unsaved leave it without a question", async () => {
  const { app } = await openList({ storage: BOARD_STORAGE });
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  await app.keyboard.press("mod+2");
  await app.waitFor("id:row:sprint:1");
  expect(app.shows("id:settings-screen")).toBe(false);
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes");
  expect(app.shows("id:settings-screen")).toBe(false);
});

test("a result of the find window leaves Settings (it asks about an unsaved change first) and then opens", async () => {
  const { app } = await inAll();
  await unsaved(app);
  await openFind(app);
  await typeFind(app, "APP-144");
  await app.waitUntil(() => rowNames(app).length > 0);
  await app.keyboard.press("enter");
  await app.waitFor("id:settings-discard-panel");
  expect(app.shows("id:settings-screen")).toBe(true);
  await app.press("id:settings-discard");
  await app.waitFor("id:list");
  expect(app.shows("id:settings-screen")).toBe(false);
  await app.waitUntil(() => selected(app, ["142", "143", "144"]) === "144");
});

test("a result of the find window with nothing unsaved leaves Settings and opens at once", async () => {
  const { app } = await inAll();
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  await openFind(app);
  await typeFind(app, "APP-144");
  await app.waitUntil(() => rowNames(app).length > 0);
  await app.keyboard.press("enter");
  await app.waitFor("id:list");
  expect(app.shows("id:settings-screen")).toBe(false);
  await app.waitUntil(() => selected(app, ["142", "143", "144"]) === "144");
});

test("g i from Settings leaves it first, and does not change the list behind it while a question is open", async () => {
  const { app } = await inAll();
  await unsaved(app);
  const before = JSON.stringify(app.storage());
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  await app.waitFor("id:settings-discard-panel");
  expect(JSON.stringify(app.storage())).toBe(before);
  await app.press("id:settings-keep");
  expect(JSON.stringify(app.storage())).toBe(before);
  expect(app.shows("id:settings-screen")).toBe(true);
});

test("a saved last view that is read when Settings is already open does not open over it", async () => {
  const { app } = await openList({ storage: { ...BOARD_STORAGE, "app.view": "sprint" }, wait: "none" });
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  await app.wait(300);
  expect(app.shows("id:settings-screen")).toBe(true);
  expect(app.shows("id:settings-discard-panel")).toBe(false);
});
