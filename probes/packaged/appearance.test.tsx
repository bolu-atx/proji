// Theme and title bar, headless. How the hidden title bar, the window buttons,
// dragging and full screen look in a real window is a manual check.

import { expect, test } from "nsh/test";
import { openFake } from "./open-probe";

// The probe reads ../../theme.json. A wrong path only makes NSH warn and use
// its own colors, so check the root's real background in both themes.
test("applies the root theme.json in light and dark", async () => {
  for (const [colorScheme, background] of [["light", "#ffffffff"], ["dark", "#101113ff"]] as const) {
    const { app } = await openFake({ colorScheme });
    expect(app.viewStyle("id:root")?.backgroundColor).toBe(background);
  }
});

test("the title bar is the top row, full width, with the app's own text", async () => {
  const { app } = await openFake();
  const bar = app.layout("id:title-bar")!;
  expect(bar.y).toBe(0);
  expect(bar.width).toBe(1280);
  expect(bar.height).toBeGreaterThanOrEqual(17);
  expect(app.texts()[0]).toBe("proji probe: packaged app");
  const body = app.layout("id:body")!;
  expect(body.y).toBeGreaterThanOrEqual(bar.y + bar.height);
});

test("the body scrolls inside the window", async () => {
  const { app } = await openFake();
  await app.setViewport(1000, 400);
  const before = app.layout("id:last-action")!.y;
  await app.scroll("id:body", 200);
  expect(app.layout("id:last-action")!.y).toBeLessThan(before);
});

test("the build markers are shown", async () => {
  const { app } = await openFake();
  expect(app.texts()).toContain("tsx-build-1");
  expect(app.texts()).toContain("rust-build-1");
});
