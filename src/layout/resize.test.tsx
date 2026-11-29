// Resizing the panes by keyboard and by mouse, and its limits. NONE OF THESE TESTS HAVE BEEN RUN.
// A drag of the divider is a real gesture in the headless driver; whether it reaches the divider's
// band there is the thing to watch when the tests first run.

import { expect, test } from "nsh/test";

import { frame, near, ready, SMALL, where, type TestApp } from "./test-driver";

const width = (app: TestApp, pane: string) => frame(app, `pane:${pane}`).width;

/** Moves the focus to the sidebar (Shift+F6 from the main area) or to the details pane (F6). */
async function focusPane(app: TestApp, pane: "sidebar" | "details") {
  await app.keyboard.press(pane === "sidebar" ? "shift+f6" : "f6");
  expect(where(app)).toBe(pane);
}

test("the keyboard widens and narrows the sidebar by 16, up to its limits", async () => {
  const app = await ready();
  await focusPane(app, "sidebar");
  await app.keyboard.press("mod+alt+right");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 240) <= 1);
  await app.keyboard.press("mod+alt+left");
  await app.keyboard.press("mod+alt+left");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 208) <= 1);
  // The smallest sidebar is 180: the steps stop there.
  for (let i = 0; i < 6; i++) await app.keyboard.press("mod+alt+left");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 180) <= 1);
  await app.keyboard.press("mod+alt+left");
  near(width(app, "sidebar"), 180);
  // The largest is 360.
  for (let i = 0; i < 14; i++) await app.keyboard.press("mod+alt+right");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 360) <= 1);
  await app.keyboard.press("mod+alt+right");
  near(width(app, "sidebar"), 360);
  // The main area took the rest. The details pane did not change.
  near(width(app, "details"), 320);
  near(width(app, "main"), 1280 - 64 - 360 - 320);
});

test("the keyboard resizes the details pane, and the main area gives the room", async () => {
  const app = await ready();
  await focusPane(app, "details");
  await app.keyboard.press("mod+alt+right");
  await app.waitUntil(() => Math.abs(width(app, "details") - 336) <= 1);
  near(width(app, "sidebar"), 224);
  near(width(app, "main"), 1280 - 64 - 224 - 336);
  for (let i = 0; i < 20; i++) await app.keyboard.press("mod+alt+left");
  await app.waitUntil(() => Math.abs(width(app, "details") - 280) <= 1);
  for (let i = 0; i < 20; i++) await app.keyboard.press("mod+alt+right");
  await app.waitUntil(() => Math.abs(width(app, "details") - 480) <= 1);
});

test("the main area never gets narrower than 320, at 1000x640", async () => {
  const app = await ready({ size: SMALL });
  await focusPane(app, "sidebar");
  for (let i = 0; i < 12; i++) await app.keyboard.press("mod+alt+right");
  // 1000 - 64 (rail) - 320 (details) - 320 (main minimum) = 296 is the most the sidebar can take.
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 296) <= 1);
  expect(width(app, "main")).toBeGreaterThanOrEqual(319);
  near(width(app, "details"), 320);
  // A step back moves the sidebar at once: the app asks for what the window can give.
  await app.keyboard.press("mod+alt+left");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 280) <= 1);
});

test("wider and narrower do nothing in the main area, and their hints show only in a resizable pane", async () => {
  const app = await ready();
  expect(app.shows("id:hint:pane.wider")).toBe(false);
  await app.keyboard.press("mod+alt+right");
  near(width(app, "sidebar"), 224);
  near(width(app, "details"), 320);
  await focusPane(app, "sidebar");
  expect(app.shows("id:hint:pane.wider")).toBe(true);
});

test("a drag of the divider resizes the sidebar and stops at the limits", async () => {
  const app = await ready();
  const divider = "label:Resize panes >> nth=0";
  await app.drag(divider, { x: 40 });
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 264) <= 2);
  near(width(app, "main"), 1280 - 64 - width(app, "sidebar") - 320);
  await app.drag(divider, { x: 400 });
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 360) <= 2);
  expect(width(app, "main")).toBeGreaterThanOrEqual(319);
  await app.drag(divider, { x: -400 });
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 180) <= 2);
});

test("a drag of the second divider resizes the details pane", async () => {
  const app = await ready();
  const divider = "label:Resize panes >> nth=1";
  await app.drag(divider, { x: -40 });
  await app.waitUntil(() => Math.abs(width(app, "details") - 360) <= 2);
  await app.drag(divider, { x: -500 });
  await app.waitUntil(() => Math.abs(width(app, "details") - 480) <= 2);
  await app.drag(divider, { x: 500 });
  await app.waitUntil(() => Math.abs(width(app, "details") - 280) <= 2);
});

test("after a drag, the keyboard steps start from the dragged width", async () => {
  const app = await ready();
  await app.drag("label:Resize panes >> nth=0", { x: 40 });
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - 264) <= 2);
  const dragged = width(app, "sidebar");
  await focusPane(app, "sidebar");
  await app.keyboard.press("mod+alt+right");
  await app.waitUntil(() => Math.abs(width(app, "sidebar") - (dragged + 16)) <= 2);
});

test("the dividers are named for screen readers", async () => {
  const app = await ready();
  expect(app.count("label:Resize panes")).toBe(2);
  const hidden = await ready();
  await hidden.keyboard.press("mod+\\");
  await hidden.waitUntil(() => hidden.count("label:Resize panes") === 1);
});
