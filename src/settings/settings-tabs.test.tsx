// The tabs of Settings, with the stand-in of `sample-settings.ts`: one kind of setting shows at a time, what is typed stays, and a yes
// is only ever for what shows.

import { expect, open, test } from "nsh/test";

async function launch(params: Record<string, unknown> = {}) {
  const app = await open("./test-app.tsx", { platform: "macos", width: 1000, height: 900, colorScheme: "light", clock: {}, host: { params } });
  await app.waitFor("id:settings-tabs");
  return app;
}
type App = Awaited<ReturnType<typeof launch>>;

const selected = (app: App, id: string) => app.accessibility(`id:settings-tab-${id}`)?.selected === true;
async function tab(app: App, id: string) {
  await app.press(`id:settings-tab-${id}`);
  await app.waitUntil(() => selected(app, id));
}

test("Settings opens on Account, and each tab shows only its own settings", async () => {
  const app = await launch();
  const parts = { account: ["settings-connection", "settings-token-section", "settings-disconnect-section"], sync: ["settings-scope"], changes: ["settings-real"], files: ["settings-files"] };
  expect(selected(app, "account")).toBe(true);
  for (const id of ["sync", "changes", "files", "account"] as const) {
    await tab(app, id);
    for (const [other, ids] of Object.entries(parts)) for (const part of ids) expect(app.shows(`id:${part}`)).toBe(other === id);
  }
  expect(app.accessibility("id:settings-tab-account")?.role).toBe("tab");
});

test("the arrow keys move between the tabs, and the focus stays on them", async () => {
  const app = await launch({ place: "closed" });
  await app.waitFor("id:settings-days"); // the period has its own tab
  expect(selected(app, "sync")).toBe(true);
  await tab(app, "account");
  for (let i = 0; i < 20 && !selected(app, "sync"); i++) {
    await app.keyboard.press("tab");
    await app.keyboard.press("right"); // it moves to Sync only when the focus is on the tabs
    await app.wait(30);
  }
  expect(selected(app, "sync")).toBe(true);
  await app.keyboard.press("right"); // not taken by the period field, which had the focus when Settings opened
  await app.waitUntil(() => selected(app, "changes"));
  await app.keyboard.press("end");
  await app.waitUntil(() => selected(app, "files"));
});

test("what is typed stays when another tab shows, and leaving still asks", async () => {
  const app = await launch();
  await app.type("id:settings-token", "FAKE-tab-token");
  await tab(app, "sync");
  await app.type("id:settings-add-project", "WEB");
  await app.press("id:settings-days-30");
  await tab(app, "files");
  await tab(app, "sync");
  expect(app.value("id:settings-days")).toBe("30");
  expect(app.value("id:settings-add-project")).toBe("WEB");
  await tab(app, "account");
  expect(app.enabled("id:settings-token-check")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:settings-discard-panel");
});

test("a check from another tab shows its result, and Cmd+S saves only where the review shows", async () => {
  const app = await launch();
  await tab(app, "sync");
  await app.press("id:settings-days-30");
  await tab(app, "files");
  await app.keyboard.press("mod+enter");
  await app.waitFor("id:settings-review");
  expect(selected(app, "sync")).toBe(true);
  await tab(app, "files");
  await app.keyboard.press("mod+s");
  await app.wait(200);
  expect(app.accessibility("id:record")?.name ?? "").not.toContain("saveSettings");
  await tab(app, "sync");
  await app.keyboard.press("mod+s");
  await app.waitUntil(() => (app.accessibility("id:record")?.name ?? "").includes("saveSettings"));
});

test("another tab closes the Disconnect panel", async () => {
  const app = await launch();
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-panel");
  await tab(app, "files");
  await tab(app, "account");
  expect(app.shows("id:settings-disconnect-panel")).toBe(false);
  expect(app.accessibility("id:record")?.name ?? "").not.toContain("disconnect fp-");
});

test("no other tab can show while Disconnect runs", async () => {
  const app = await launch({ disconnect: "slow", ms: 400 });
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-confirm");
  await app.press("id:settings-disconnect-confirm");
  expect(app.enabled("id:settings-tab-files")).toBe(false);
  expect(app.shows("id:settings-disconnect-panel")).toBe(true);
  await app.waitUntil(() => app.texts().includes("disconnected"));
});
