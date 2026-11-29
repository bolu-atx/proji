import { expect, test } from "nsh/test";

import { openRealApp } from "./src/setup/open-app";
import { ACCOUNT_ID, goodReport } from "./src/setup/sample-reports";

/** Opens the real app with `Setup.check` replaced, and waits until the layout is ready: the sidebar
 * shows once its saved choice is read, and the setup screen shows the stand-in's result. */
async function ready(options: Parameters<typeof openRealApp>[1] = {}) {
  const app = await openRealApp("./App.tsx", options);
  await app.waitFor("id:setup-summary");
  await app.waitUntil(() => (app.layout("id:pane:sidebar")?.width ?? 0) > 0);
  return app;
}

// Story 2.5 shows the Issues view. The default stand-in of `openRealApp` is a store that fails to start (no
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

// NSH only warns when it ignores a theme file with the wrong structure.
test("applies theme.json in light and dark", async () => {
  for (const [colorScheme, background] of [["light", "#ffffffff"], ["dark", "#101113ff"]] as const) {
    const app = await openRealApp("./App.tsx", { colorScheme });
    expect(app.viewStyle("id:root")?.backgroundColor).toBe(background);
  }
});

async function openApp(options: { storage?: Record<string, string> } = {}) {
  const app = await openRealApp("./App.tsx", options);
  await app.waitFor("id:setup-summary");
  return app;
}

test("the hint bar shows the hint bar action, with its key from the list", async () => {
  const app = await openApp();
  await app.waitFor("id:hint-bar");
  expect(app.texts()).toContain("Show or hide the hint bar");
  expect(app.texts()).toContain("⌘/");
  expect(app.texts()).not.toContain("?"); // no help screen yet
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

test("a click on the hint hides the bar, and only Cmd+/ brings it back", async () => {
  const app = await openApp();
  await app.waitFor("id:hint-bar");
  await app.press("id:hint:hintBar.toggle");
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
