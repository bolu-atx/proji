// NOT IN THE GATE, and not run by the author. It checks in a real macOS window that `focus-visible:`
// outlines appear when the keyboard moves the focus, which a headless test cannot see. docs/design.md
// asks for this check ("Test `focus-visible:` when you build the first control"). Run it from the
// repository root, then look at the images in `.nsh/shots/`:
//
//   nsh test --target macos native/focus-visible.native.tsx
//
// It compares screenshots: it cannot tell which pixels changed, so look at the images too. The
// expected look: a 2 point ring-colored outline inside the edge of the focused pane, and around the
// focused button. A click on a button must not draw the outline (the pointer shows `focus:` only).

import { expect, open, test } from "nsh/test";

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, i) => byte === b[i]);

for (const colorScheme of ["light", "dark"] as const) {
  test(`F6 draws an outline in a pane, and Tab draws one on a button, ${colorScheme}`, async () => {
    const app = await open("../src/layout/test-app.tsx");
    await app.setViewport(1280, 800);
    await app.setColorScheme(colorScheme);
    await app.waitFor("id:hint-bar");
    const base = await app.screenshot(`.nsh/shots/focus-base-${colorScheme}.png`);

    await app.keyboard.press("shift+f6"); // the sidebar pane
    const pane = await app.screenshot(`.nsh/shots/focus-sidebar-pane-${colorScheme}.png`);
    expect(same(base, pane)).toBe(false);

    await app.keyboard.press("tab"); // the next stop, a button in the sidebar
    const button = await app.screenshot(`.nsh/shots/focus-button-${colorScheme}.png`);
    expect(same(pane, button)).toBe(false);
  });

  test(`a click on a button does not draw the keyboard outline, ${colorScheme}`, async () => {
    const app = await open("../src/layout/test-app.tsx");
    await app.setViewport(1280, 800);
    await app.setColorScheme(colorScheme);
    await app.waitFor("id:hint-bar");
    await app.press("id:button:ghost");
    // Look at `.nsh/shots/focus-clicked-${colorScheme}.png`: the ghost button has a hover fill and no outline.
    await app.screenshot(`.nsh/shots/focus-clicked-${colorScheme}.png`);
  });
}
