// The keys: zoom out and in, today, Shift+Left/Right, b, v, j/k, and -> and <-. Each one runs the
// same action as its toolbar button.

import { expect, test } from "nsh/test";

import { drawing, offsetPoints, openProbe, press, rowCount, rowNames, selectedKey, zoomName } from "./driver";

test("the zoom keys step through week, month and quarter", async () => {
  const app = await openProbe();
  expect(zoomName(app)).toBe("month");
  await app.keyboard.press("minus");
  expect(zoomName(app)).toBe("quarter");
  await app.keyboard.press("minus");
  expect(zoomName(app)).toBe("quarter");
  await app.keyboard.press("plus");
  expect(zoomName(app)).toBe("month");
  await app.keyboard.press("plus");
  expect(zoomName(app)).toBe("week");
  await app.keyboard.press("plus");
  expect(zoomName(app)).toBe("week");
});

test("Shift+Right and Shift+Left move the dates, and . goes back to today", async () => {
  const app = await openProbe();
  const start = offsetPoints(app);
  await app.keyboard.press("shift+right");
  const later = offsetPoints(app);
  expect(later).toBeGreaterThan(start);
  await app.keyboard.press("shift+left");
  expect(offsetPoints(app)).toBe(start);
  // Far enough that today is no longer the anchor, then back to it.
  await press(app, "shift+right", 4);
  const panned = offsetPoints(app);
  expect(panned).toBeGreaterThan(start);
  await app.keyboard.press(".");
  const today = offsetPoints(app);
  expect(today).not.toBe(panned);
  await app.keyboard.press(".");
  expect(offsetPoints(app)).toBe(today);
});

test("b shows and hides every visible row's blocker lines", async () => {
  const app = await openProbe();
  expect(app.accessibility("id:blockers")?.selected ?? false).toBe(false);
  await app.keyboard.press("b");
  expect(app.accessibility("id:blockers")?.selected).toBe(true);
  await app.keyboard.press("b");
  expect(app.accessibility("id:blockers")?.selected ?? false).toBe(false);
});

test("v switches the drawing approach, as its buttons do", async () => {
  const app = await openProbe();
  expect(drawing(app)).toBe("views drawing");
  await app.keyboard.press("v");
  expect(drawing(app)).toBe("canvas drawing");
  await app.press("id:view-views");
  expect(drawing(app)).toBe("views drawing");
  await app.press("id:view-canvas");
  expect(drawing(app)).toBe("canvas drawing");
});

test("j and k move the selection, and the toolbar buttons run their keys", async () => {
  const app = await openProbe();
  const first = selectedKey(app);
  await app.keyboard.press("j");
  const second = selectedKey(app);
  expect(second).not.toBe(first);
  await app.keyboard.press("k");
  expect(selectedKey(app)).toBe(first);
  await app.press("id:zoom-in");
  expect(zoomName(app)).toBe("week");
  await app.press("id:zoom-out");
  expect(zoomName(app)).toBe("month");
});

test("left closes a row and right opens it, and the rows count follows", async () => {
  const app = await openProbe();
  const all = rowCount(app);
  const shown = rowNames(app);
  expect(shown[0]?.startsWith("APP-100 ")).toBe(true);
  expect(shown[1]?.startsWith("APP-104 ")).toBe(true);
  await app.keyboard.press("left");
  expect(rowCount(app)).toBeLessThan(all);
  expect(selectedKey(app)).toBe("APP-100");
  await app.keyboard.press("right");
  expect(rowCount(app)).toBe(all);
  // Space toggles the selected row too.
  await app.keyboard.press("space");
  expect(rowCount(app)).toBeLessThan(all);
});
