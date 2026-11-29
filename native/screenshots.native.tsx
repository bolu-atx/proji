// NOT IN THE GATE, and not run by the author. It takes screenshots of the real app and of the test
// app (four views in the rail) at 1280x800 and 1000x640, in light and dark, for the visual check
// of story 2.2. Its name has no `.test.`, so `scripts/verify.sh` does not find it. Run it from the
// repository root in a real macOS window, then look at every image:
//
//   nsh test --target macos native/screenshots.native.tsx
//
// The images go to `.nsh/shots/` (ignored by git). Look for the checks listed in docs/design.md,
// "Review", and for these: the Inter font (not the system font), crisp icons that follow the text
// color, the window buttons clear of the title bar's sidebar button, a visible divider, and the
// rail's current view marked by more than color.

import { expect, open, test } from "nsh/test";

const SIZES = [
  ["1280x800", 1280, 800],
  ["1000x640", 1000, 640],
] as const;

for (const [app, path] of [["real", "../App.tsx"], ["rail", "../src/layout/test-app.tsx"]] as const) {
  for (const [name, width, height] of SIZES) {
    for (const colorScheme of ["light", "dark"] as const) {
      test(`screenshot: ${app} app, ${name}, ${colorScheme}`, async () => {
        const window = await open(path);
        // `setViewport` is required: without it a macOS test window is phone-sized (docs/verification.md).
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitFor("id:hint-bar");
        if (app === "rail") {
          await window.keyboard.press("mod+1");
          await window.waitFor("id:rail:issues:current");
        }
        const png = await window.screenshot(`.nsh/shots/${app}-${name}-${colorScheme}.png`);
        expect(png.length).toBeGreaterThan(1000);
      });
    }
  }
}
