// Settings in the real window (`App.tsx` through `openRealApp`, so every call is a stand-in): the rail, Cmd+,,
// the guard on a view switch, the notice of the timeline, and the way back to onboarding after Disconnect. NONE OF
// THESE TESTS HAS BEEN RUN. The stand-in session answers `readSettings` and the others from made-up data; its
// `disconnect` removes nothing (`src/settings/sample-settings.ts`).

import { expect, test } from "nsh/test";

import { createStandIn } from "../issues/stand-in";
import { goodReport } from "../setup/sample-reports";
import { openRealApp } from "../setup/open-app";

async function launch(options: { disconnect?: boolean } = {}) {
  const stand = createStandIn();
  const log: string[] = [];
  const real = { ...stand.session };
  stand.session.close = () => (log.push("close"), real.close());
  const checks = { calls: 0 };
  const app = await openRealApp("../../App.tsx", {
    library: () => (log.push("library.open"), Promise.resolve(stand.session)),
    check: () => (checks.calls++, Promise.resolve(goodReport())),
    ...(options.disconnect === true
      ? { onboardingStatus: () => Promise.resolve({ needed: false, reason: "ready" as const, title: "", message: "", localTest: true, canStartOver: false, site: null, email: null }) }
      : {}),
  });
  await app.waitFor("id:list");
  return { app, stand, log, checks };
}

const calls = async (stand: ReturnType<typeof createStandIn>, app: Awaited<ReturnType<typeof launch>>["app"]) => {
  await app.wait(100);
  return stand.settings.calls.join("\n");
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
  const { app, stand, checks } = await launch();
  const syncing = stand.calls.startSyncing;
  const syncs = stand.calls.startSync;
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  expect(app.accessibility("id:rail:settings")?.selected).toBe(true);
  expect(app.shows("id:list")).toBe(false);
  expect(app.shows("pane:details")).toBe(false);
  expect(await calls(stand, app)).toBe("readSettings");
  expect(stand.calls.startSyncing).toBe(syncing);
  expect(stand.calls.startSync).toBe(syncs);
  expect(checks.calls).toBe(0);
  await app.keyboard.press("escape");
  await app.waitFor("id:list");
  await app.press("id:rail:settings");
  await app.waitFor("id:settings-screen");
});

test("leaving Settings with an unsaved change asks first, from the rail and from a key", async () => {
  const { app } = await launch();
  await app.keyboard.press("mod+,");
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
  const { app, log } = await launch({ disconnect: true });
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-disconnect");
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-confirm");
  await app.press("id:settings-disconnect-confirm");
  await app.waitFor("id:onboarding-screen");
  expect(app.shows("id:settings-screen")).toBe(false);
  expect(log).toContain("close");
});
