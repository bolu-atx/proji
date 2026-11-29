import { expect, open, test } from "nsh/test";

test("shows the version from the Rust core", async () => {
  // Without these options, NSH tests run as a 390x844 iPhone.
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 800 });
  expect(app.texts()).toContain("Core 0.1.0");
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
  await app.waitFor("id:core-version");
  return app;
}

test("the hint bar shows the app's one action, with its key from the list", async () => {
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
