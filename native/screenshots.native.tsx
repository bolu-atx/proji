// NOT IN THE GATE, and not run by the author. It takes screenshots of the rail test app and of the
// setup screen (every state) at 1280x800 and 1000x640, in light and dark, for the visual checks of
// stories 2.2 and 2.3. Its name has no `.test.`, so `scripts/verify.sh` does not find it. Run it from the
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

// Neither app calls `jira`. The real App.tsx is not opened here: it runs `Setup.check()` at start, and
// a macOS test window cannot replace that. The setup app shows scripted results (src/setup/test-app.tsx).
const STATES = ["good", "bad-project", "many-problems", "not-finished", "no-config"] as const;

for (const [name, width, height] of SIZES) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`screenshot: rail app, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/layout/test-app.tsx");
      // `setViewport` is required: without it a macOS test window is phone-sized (docs/verification.md).
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:hint-bar");
      await window.keyboard.press("mod+1");
      await window.waitFor("id:rail:issues:current");
      const png = await window.screenshot(`.nsh/shots/rail-${name}-${colorScheme}.png`);
      expect(png.length).toBeGreaterThan(1000);
    });

    test(`screenshot: setup screen, every state, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/setup/test-app.tsx");
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:setup-summary");
      for (const [index, state] of STATES.entries()) {
        if (index > 0) {
          await window.press("id:setup-check");
          await window.waitUntil(() => window.enabled("id:setup-check"));
        }
        const png = await window.screenshot(`.nsh/shots/setup-${state}-${name}-${colorScheme}.png`);
        expect(png.length).toBeGreaterThan(1000);
      }
      // The slow check: the old result stays while the next one runs.
      await window.press("id:setup-check");
      await window.waitFor("id:setup-rechecking");
      await window.screenshot(`.nsh/shots/setup-rechecking-${name}-${colorScheme}.png`);
    });
  }
}
