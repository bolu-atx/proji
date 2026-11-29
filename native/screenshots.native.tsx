// NOT IN THE GATE, and not run by the author. It takes screenshots of the rail test app, of the
// setup screen (every state) and of the issue list (every main state, both layouts) at 1280x800 and
// 1000x640, in light and dark, for the visual checks of stories 2.2, 2.3, 2.5 and 2.6. Its name has no `.test.`, so `scripts/verify.sh` does not find it. Run it from the
// repository root in a real macOS window, then look at every image:
//
//   nsh test --target macos native/screenshots.native.tsx
//
// The images go to `.nsh/shots/` (ignored by git). Look for the checks listed in docs/design.md,
// "Review", and for these: the Inter font (not the system font), crisp icons that follow the text
// color, the window buttons clear of the title bar's sidebar button, a visible divider, and the
// rail's current view marked by more than color. For the list also look for: the tree indent (20 points
// a level, five levels, then the level number "L6" and up), arrows that line up with rows that have none,
// dimmed parents, the "Parent not available" and loop warnings, labels that hide in the narrow window,
// long titles cut with "…", the sticky group headers in the status layout, the selected row (a fill and
// a bar), the details pane, the banner above saved issues, and each empty or error state with its one
// button. The sample data is made up (src/issues/sample-data.ts). The script never presses "o" or
// Cmd+Shift+C: the test app has the real `Views.issueUrl` and a real clipboard.

import { expect, open, test } from "nsh/test";

const SIZES = [
  ["1280x800", 1280, 800],
  ["1000x640", 1000, 640],
] as const;

// Neither app calls `jira`. The real App.tsx is not opened here: it runs `Setup.check()` at start, and
// a macOS test window cannot replace that. The setup app shows scripted results (src/setup/test-app.tsx).
const STATES = ["good", "bad-project", "many-problems", "not-finished", "no-config"] as const;

// The issue list: the scenarios of src/issues/scenarios.ts. A scenario that shows a list is taken in both
// layouts. "mine" is the default view, "all" has the whole sample project (deep chain, long title).
const LIST_STATES = [
  ["loading", "mine"],
  ["syncing", "mine"],
  ["empty-store", "mine"],
  ["empty-view", "mine"],
  ["setup", "mine"],
  ["setup-banner", "all"],
  ["error-saved", "all"],
  ["error-none", "mine"],
  ["stale", "all"],
  ["sync-busy", "all"],
  ["sync-queued", "all"],
  ["sync-paused", "all"],
  ["sync-waiting", "all"],
  ["sync-failed", "all"],
] as const;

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

    for (const layout of ["tree", "status"] as const) {
      test(`screenshot: issue list, ${layout}, ${name}, ${colorScheme}`, async () => {
        for (const view of ["mine", "all"] as const) {
          const window = await open("../src/issues/test-app.tsx", {
            host: { params: { scenario: "list" } },
            storage: { "issues.view": view, [`issues.layout.${view}`]: layout },
          });
          await window.setViewport(width, height);
          await window.setColorScheme(colorScheme);
          await window.waitFor("id:list");
          await window.keyboard.press("j"); // a selected row below the first, with its details
          await window.keyboard.press("j");
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-${name}-${colorScheme}.png`);
          // A closed parent (tree) or group (status).
          await window.keyboard.press("space");
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-closed-${name}-${colorScheme}.png`);
          // The end of the list: the deep chain and the long title are in "all".
          await window.scroll("id:list", 4000);
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-scrolled-${name}-${colorScheme}.png`);
        }
      });
    }

    test(`screenshot: issue list, every other state, ${name}, ${colorScheme}`, async () => {
      for (const [scenario, view] of LIST_STATES) {
        const window = await open("../src/issues/test-app.tsx", {
          host: { params: { scenario } },
          storage: { "issues.view": view, [`issues.layout.${view}`]: "tree" },
        });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        // Every state shows one of these (the loading state never leaves "state:loading").
        await window.waitUntil(() => ["state:loading", "state:syncing", "state:empty", "state:error", "setup-summary", "banner", "list"].some((id) => window.shows(`id:${id}`)), { timeout: 10000 });
        await window.screenshot(`.nsh/shots/state-${scenario}-${name}-${colorScheme}.png`);
      }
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
