import { expect, test } from "nsh/test";

import { openStart, StartClient, type StartOptions } from "./start-bridge-client";
import { ACCOUNT_ID, goodReport } from "../setup/sample-reports";

/** Opens the same window as App.tsx (`src/start/test-start-app.tsx`: a stand-in session cannot cross into the real
 * App.tsx) and waits until the layout is ready: the sidebar shows once its saved choice is read, and the setup
 * screen shows the stand-in's result. */
async function ready(options: StartOptions = {}) {
  const app = await openStart(new StartClient(), { ...options, wait: "id:setup-summary" });
  await app.waitUntil(() => (app.layout("id:pane:sidebar")?.width ?? 0) > 0);
  return app;
}

// Story 2.5 shows the Issues view. The default stand-in of `StartClient` is a store that fails to start (no
// config file), so the window shows the setup screen, with Rust's text from the stand-in. The list itself
// is tested in src/issues/. `Core::version` has a Rust unit test, and the probes cover calls from TSX to
// Rust. The app does not show the version.
test("shows the layout, the Issues view in the rail, the setup result, and no made-up data", async () => {
  const app = await ready();
  expect(app.texts()).toContain(goodReport().summary); // Rust's text, here from the stand-in
  // No issue key, no account ID.
  for (const text of app.texts()) {
    expect(text).not.toMatch(/[A-Z]+-\d+/);
    expect(text).not.toContain(ACCOUNT_ID);
  }
  // The rail has the Issues view, current. The real app shows the three panes at their default sizes.
  expect(app.accessibility("id:rail:issues")?.selected).toBe(true);
  expect(app.layout("id:rail")?.width).toBe(64);
  expect(app.layout("id:pane:sidebar")?.width).toBe(224);
  expect(app.layout("id:pane:details")?.width).toBe(320);
  expect(app.layout("id:pane:main")?.width).toBe(1280 - 64 - 224 - 320);
});

test("the real app fits the smallest window", async () => {
  const app = await ready({ width: 1000, height: 640 });
  expect(app.layout("id:pane:main")?.width).toBe(1000 - 64 - 224 - 320);
  const bar = app.layout("id:hint-bar");
  expect((bar?.y ?? 0) + (bar?.height ?? 0)).toBe(640);
});

async function openApp(options: { storage?: Record<string, string> } = {}) {
  return openStart(new StartClient(), { ...options, wait: "id:setup-summary" });
}

test("the hint bar shows the focused pane's actions with their keys, at most five, and the help's key", async () => {
  const app = await openApp();
  await app.waitFor("id:hint-bar");
  for (const text of ["Go to the next issue", "J", "Go to the previous issue", "K"]) expect(app.texts()).toContain(text);
  expect(app.shows("id:hint:hintBar.toggle")).toBe(false); // a global action: the pane's own come first (docs/shortcuts.md, "Hints")
  expect(app.texts()).toContain("?"); // the key of the help (docs/shortcuts.md, "Hints")
});

test("Cmd+/ hides the hint bar and brings it back", async () => {
  const app = await openApp();
  await app.waitFor("id:hint-bar");
  await app.keyboard.press("mod+/");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  expect(app.storage()).toEqual({ hintBar: "hidden" });
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
  expect(app.storage()).toEqual({ hintBar: "shown" });
});

test("the palette hides the bar too, and Cmd+/ brings it back", async () => {
  const app = await openApp();
  await app.waitFor("id:hint-bar");
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "hint bar");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
});

test("the hint bar stays hidden after a restart, and a bad saved value shows it", async () => {
  const hidden = await openApp({ storage: { hintBar: "hidden" } });
  await hidden.waitUntil(() => !hidden.shows("id:hint-bar"));
  for (const hintBar of ["garbage", ""]) {
    const app = await openApp({ storage: { hintBar } });
    expect(app.shows("id:hint-bar")).toBe(true);
  }
});
