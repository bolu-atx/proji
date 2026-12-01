// Settings in the real window (the same `StartApp` as App.tsx, `src/start/test-start-app.tsx`, so every call is a stand-in): the rail, Cmd+,,
// the guard on a view switch, the notice of the timeline, and the way back to onboarding after Disconnect. The stand-in session answers `readSettings` and the others from made-up data; its
// `disconnect` removes nothing (`src/settings/sample-settings.ts`).

import { expect, test } from "nsh/test";

import { openStart, StartClient } from "../start/start-bridge-client";

async function launch() {
  const client = new StartClient({ stands: [{}] });
  const app = await openStart(client, { wait: "id:list" });
  return { app, client, log: client.log, checks: client.checks };
}

const calls = async (client: StartClient, app: Awaited<ReturnType<typeof launch>>["app"]) => {
  await app.wait(100);
  return client.stand(0).settings.calls.join("\n");
};

test("Settings is at the bottom of the rail, below the other views", async () => {
  const { app } = await launch();
  const frame = (id: string) => {
    const layout = app.layout(`id:${id}`);
    if (layout === null) throw new Error(`no view ${id}`);
    return layout;
  };
  expect(app.shows("id:rail:settings")).toBe(true);
  expect(frame("rail:settings").y).toBeGreaterThan(frame("rail:gantt").y);
  expect(app.accessibility("id:rail:settings")?.name).toBe("Settings");
});

test("Cmd+, and a click open Settings, which starts no sync and no check, and the rail marks it", async () => {
  const { app, client, checks } = await launch();
  const syncing = client.stand(0).calls.startSyncing;
  const syncs = client.stand(0).calls.startSync;
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  expect(app.accessibility("id:rail:settings")?.selected).toBe(true);
  expect(app.shows("id:list")).toBe(false);
  expect(app.shows("id:pane:details")).toBe(false);
  // Both read files only: the settings, and what is allowed on this site (story 8.6).
  expect(await calls(client, app)).toBe("readSettings\nrealChanges view -  -");
  expect(client.stand(0).calls.startSyncing).toBe(syncing);
  expect(client.stand(0).calls.startSync).toBe(syncs);
  expect(checks.calls).toBe(0);
  await app.keyboard.press("escape");
  await app.waitFor("id:list");
  await app.press("id:rail:settings");
  await app.waitFor("id:settings-screen");
});

test("leaving Settings with an unsaved change asks first, from the rail and from a key", async () => {
  const { app } = await launch();
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-tab-sync");
  await app.press("id:settings-tab-sync");
  await app.waitFor("id:settings-days");
  await app.press("id:settings-days-30");
  await app.press("id:rail:issues");
  await app.waitFor("id:settings-discard-panel");
  expect(app.shows("id:list")).toBe(false);
  await app.press("id:settings-discard");
  await app.waitFor("id:list");
  expect(app.shows("id:settings-screen")).toBe(false);
  // The change is gone: Settings opens again with what is saved.
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-tab-sync");
  await app.press("id:settings-tab-sync");
  await app.waitFor("id:settings-days");
  expect(app.value("id:settings-days")).toBe("90");
});

test("the notice about closed issues in the timeline opens the period setting", async () => {
  const { app } = await launch();
  await app.press("id:rail:gantt");
  await app.waitFor("id:closed-notice");
  await app.press("id:closed-notice-change");
  await app.waitFor("id:settings-days");
  expect(app.value("id:settings-days")).toBe("90");
  // Esc goes back to the timeline that was open.
  await app.keyboard.press("escape");
  await app.waitFor("id:closed-notice");
});

test("Disconnect closes the session and shows onboarding in the same window", async () => {
  const { app, log } = await launch();
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-disconnect");
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-confirm");
  await app.press("id:settings-disconnect-confirm");
  await app.waitFor("id:onboarding-screen");
  expect(app.shows("id:settings-screen")).toBe(false);
  expect(log).toContain("close#0");
});
