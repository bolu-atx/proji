// A proof that does not use proji code: in a headless NSH 0.7.2 app, a tooltip shows when Tab brings the keyboard focus
// to its button, and never again after a `Dialog` has opened and closed. This is why "changing a key in the list..."
// (palette.test.tsx) fails. The second test is expected to FAIL until NSH changes. Nothing in proji's code is involved.

import { expect, open, test } from "nsh/test";

test("a tooltip shows on keyboard focus in a fresh app", async () => {
  const app = await open("./dialog-tooltip-app.tsx", { platform: "macos", width: 600, height: 400 });
  await app.keyboard.press("tab");
  expect(app.shows("id:b1:tip")).toBe(true);
});

test("a tooltip shows on keyboard focus after a Dialog opened and closed", async () => {
  const app = await open("./dialog-tooltip-app.tsx", { platform: "macos", width: 600, height: 400 });
  await app.keyboard.press("mod+k");
  await app.waitFor("id:dlg");
  await app.keyboard.press("mod+k");
  await app.waitUntil(() => !app.shows("id:inner"));
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  expect(app.shows("id:b1:tip") || app.shows("id:b2:tip")).toBe(true);
});
