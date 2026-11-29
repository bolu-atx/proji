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
