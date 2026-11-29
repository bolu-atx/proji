import { expect, open, test } from "nsh/test";

// Story 2.2 replaced the "Core 0.1.0" text of the foundation app with the layout and an empty state.
// `Core::version` has a Rust unit test, and the probes cover calls from TSX to Rust. The app does not
// show the version now.
test("shows the layout and one empty-state sentence, and no data", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 800 });
  await app.waitFor("id:empty-state");
  expect(app.texts()).toContain("Nothing to show yet.");
  // No fake issues, no sync status, no view names, no text about later stories.
  for (const text of app.texts()) {
    expect(text).not.toMatch(/[A-Z]+-\d+/);
    expect(text).not.toMatch(/sync|issues|planning|sprint|gantt|jira|soon|later|story|todo/i);
  }
  // The rail has no views, and the real app shows the three panes at their default sizes.
  expect(app.layout("id:rail")?.width).toBe(64);
  expect(app.layout("id:pane:sidebar")?.width).toBe(224);
  expect(app.layout("id:pane:details")?.width).toBe(320);
  expect(app.layout("id:pane:main")?.width).toBe(1280 - 64 - 224 - 320);
});

test("the real app fits the smallest window", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1000, height: 640 });
  await app.waitFor("id:empty-state");
  expect(app.layout("id:pane:main")?.width).toBe(1000 - 64 - 224 - 320);
  const bar = app.layout("id:hint-bar");
  expect((bar?.y ?? 0) + (bar?.height ?? 0)).toBe(640);
});

// NSH only warns when it ignores a theme file with the wrong structure.
test("applies theme.json in light and dark", async () => {
  for (const [colorScheme, background] of [["light", "#ffffffff"], ["dark", "#101113ff"]] as const) {
    const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 800, colorScheme });
    expect(app.viewStyle("id:root")?.backgroundColor).toBe(background);
  }
});

async function openApp(options: { storage?: Record<string, string> } = {}) {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 800, ...options });
  await app.waitFor("id:empty-state");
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
