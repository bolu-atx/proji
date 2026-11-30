// NOT IN THE GATE (`scripts/verify.sh` skips `native/`): a headless window has no window buttons. Run it alone:
//
//   scripts/safe-env.sh nsh test --target macos native/title-bar.test.tsx
//
// NSH's `TitleBar` makes room for the macOS window buttons with its own left padding. A padding class on it replaces
// that room, and then the sidebar button covers the close, minimize and zoom buttons.

import { expect, open, test } from "nsh/test";

// The three window buttons end at about 60 points or more from the left edge.
const WINDOW_BUTTONS_END = 60;

for (const [width, height] of [[1280, 800], [1000, 640]] as const) {
  test(`the sidebar button is to the right of the window buttons, ${width}x${height}`, async () => {
    const window = await open("../src/layout/test-app.tsx");
    await window.setViewport(width, height);
    await window.waitFor("id:sidebar-toggle");
    await window.waitUntil(() => window.layout("id:sidebar-toggle")!.x >= WINDOW_BUTTONS_END, { timeout: 5000 });
    expect(window.layout("id:sidebar-toggle")!.x).toBeLessThan(120); // still at the left
    await window.screenshot(`.nsh/shots/title-bar-${width}x${height}.png`);
  });
}
