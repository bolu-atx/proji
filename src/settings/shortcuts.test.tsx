// Story 6.6: the Shortcuts tab of Settings lists every action with its key, records one key press for a row and saves it in
// `Storage` (`shortcuts.overrides`). A new key works at once and the old one does nothing; a key in use names its action and can be
// taken from it; macOS's own keys are refused; Reset puts the defaults back; and a saved key works after a restart.
import { expect, test } from "nsh/test";

import { openStart, StartClient } from "../start/start-bridge-client";

const SIDEBAR = "sidebar.toggle";
const saved = (app: { storage(): Record<string, string> }) => JSON.parse(app.storage()["shortcuts.overrides"] ?? "{}");

async function inShortcuts(storage: Record<string, string> = {}) {
  const client = new StartClient({ stands: [{}] });
  const app = await openStart(client, { wait: "id:list", storage });
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-tab-shortcuts");
  await app.press("id:settings-tab-shortcuts");
  await app.waitFor(`id:shortcut:${SIDEBAR}`);
  return app;
}

type App = Awaited<ReturnType<typeof inShortcuts>>;

async function record(app: App, id: string, key: string) {
  await app.press(`id:shortcut-record:${id}`);
  await app.waitFor(`id:shortcut-recorder:${id}`);
  await app.wait(50); // the recorder takes the focus a frame later
  await app.keyboard.press(key);
}

async function leave(app: App) {
  await app.press("id:rail:issues");
  await app.waitFor("id:list");
}

const sidebarShown = (app: App) => app.accessibility("id:sidebar-toggle")?.selected === true;

test("the tab lists an action with its default key, and a recorded key works at once while the old one does nothing", async () => {
  const app = await inShortcuts();
  expect(app.texts()).toContain("Show or hide the sidebar");
  await record(app, SIDEBAR, "mod+shift+y");
  await app.waitUntil(() => !app.shows(`id:shortcut-recorder:${SIDEBAR}`));
  expect(saved(app)).toEqual({ [SIDEBAR]: ["mod+shift+y"] });
  expect(app.texts().some((text) => text.includes("Default:"))).toBe(true);
  await leave(app);
  const before = sidebarShown(app);
  await app.keyboard.press("mod+\\");
  await app.wait(100);
  expect(sidebarShown(app)).toBe(before);
  await app.keyboard.press("mod+shift+y");
  await app.waitUntil(() => sidebarShown(app) !== before);
});

test("while a row records, no app key runs, and Escape cancels without a change", async () => {
  const app = await inShortcuts();
  await record(app, SIDEBAR, "escape");
  await app.waitUntil(() => !app.shows(`id:shortcut-recorder:${SIDEBAR}`));
  expect(app.shows("id:settings-screen")).toBe(true); // Escape did not leave Settings
  expect(saved(app)).toEqual({});
});

test("a key that macOS keeps never reaches the row: nothing is saved, and the row keeps recording", async () => {
  const app = await inShortcuts();
  await record(app, SIDEBAR, "mod+alt+h");
  await app.wait(100);
  expect(app.shows(`id:shortcut-recorder:${SIDEBAR}`)).toBe(true);
  expect(saved(app)).toEqual({});
});

test("a key in use names its action, Cancel changes nothing, and Use it here takes the key from it", async () => {
  const app = await inShortcuts();
  await record(app, SIDEBAR, "mod+k");
  await app.waitFor("id:shortcuts-conflict");
  expect(app.texts().some((text) => text.includes("Open the command palette") || text.includes("is used by"))).toBe(true);
  await app.press("id:shortcuts-cancel");
  await app.waitUntil(() => !app.shows("id:shortcuts-conflict"));
  expect(saved(app)).toEqual({});
  await record(app, SIDEBAR, "mod+k");
  await app.waitFor("id:shortcuts-conflict");
  await app.press("id:shortcuts-replace");
  await app.waitUntil(() => saved(app)[SIDEBAR] !== undefined);
  expect(saved(app)).toEqual({ [SIDEBAR]: ["mod+k"], "palette.open": [] });
});

test("Reset puts back one default, and Reset all puts back every default", async () => {
  const app = await inShortcuts({ "shortcuts.overrides": JSON.stringify({ [SIDEBAR]: ["mod+shift+y"], "palette.open": [] }) });
  await app.waitUntil(() => app.enabled(`id:shortcut-reset:${SIDEBAR}`));
  await app.press(`id:shortcut-reset:${SIDEBAR}`);
  await app.waitUntil(() => saved(app)[SIDEBAR] === undefined);
  expect(saved(app)).toEqual({ "palette.open": [] });
  await app.press("id:shortcuts-reset-all");
  await app.waitUntil(() => Object.keys(saved(app)).length === 0);
});

test("a saved key works after a restart, and the old one does nothing", async () => {
  const client = new StartClient({ stands: [{}] });
  const app = await openStart(client, { wait: "id:list", storage: { "shortcuts.overrides": JSON.stringify({ [SIDEBAR]: ["mod+shift+y"] }) } });
  await app.wait(100);
  const before = sidebarShown(app);
  await app.keyboard.press("mod+\\");
  await app.wait(100);
  expect(sidebarShown(app)).toBe(before);
  await app.keyboard.press("mod+shift+y");
  await app.waitUntil(() => sidebarShown(app) !== before);
});
