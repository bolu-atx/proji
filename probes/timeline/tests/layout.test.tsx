// The two sides stay level: the names stay in place while the dates move sideways, a row's name and
// its bar are on the same line before and after a row above opens or closes, and both approaches
// show the same rows.

import { expect, test } from "nsh/test";

import { drawing, namesInView, openProbe, press } from "./driver";

test("the names stay in place while the dates scroll sideways", async () => {
  const app = await openProbe();
  const before = app.layout("text:APP-100");
  expect(before).not.toBeNull();
  await press(app, "shift+right", 3);
  const after = app.layout("text:APP-100");
  expect(after).not.toBeNull();
  // The name column did not move; only the lane's offset changed, and the status line says so.
  expect(after?.x).toBe(before?.x);
  expect(after?.y).toBe(before?.y);
  await press(app, "shift+left", 3);
  const back = app.layout("text:APP-100");
  expect(back?.x).toBe(before?.x);
});

test("a row's name and its bar stay on the same line when rows close and open", async () => {
  const app = await openProbe();
  // The first row is APP-100 with 500 children. Closing it, and then OPS-100 (every parent starts open), removes
  // their children: OPS-100 and WEB-100 (issues 10001 and 10002) move to the top, and their names and bars must be level.
  await app.keyboard.press("left");
  await app.keyboard.press("j");
  await app.keyboard.press("left");
  for (const id of ["10001", "10002"]) {
    const name = app.layout(`id:row-${id}`);
    const bar = app.layout(`id:bar-${id}`);
    expect(name).not.toBeNull();
    expect(bar).not.toBeNull();
    expect(bar?.y).toBe(name?.y);
  }
  // Opening APP-100 again brings its first child (issue 10020) back at row 1: one row lower.
  await app.keyboard.press("k");
  await app.keyboard.press("right");
  const name = app.layout("id:row-10020");
  const bar = app.layout("id:bar-10020");
  expect(name).not.toBeNull();
  expect(bar).not.toBeNull();
  expect(bar?.y).toBe(name?.y);
  expect((name?.y ?? 0) - (app.layout("id:row-10000")?.y ?? 0)).toBe(36);
});

test("the shared layers follow the list between whole rows", async () => {
  const app = await openProbe();
  await app.keyboard.press("j"); // row 1: issue 10020
  await app.scroll("id:list", 10); // less than one row
  const name = app.layout("id:row-10020");
  const band = app.layout("id:lane-selected");
  expect(name).not.toBeNull();
  expect(band).not.toBeNull();
  expect(band?.y).toBe(name?.y);
});

test("both approaches show the same rows, at the top and after scrolling", async () => {
  const app = await openProbe();
  expect(drawing(app)).toBe("views drawing");
  const views = namesInView(app);
  expect(views.length).toBeGreaterThan(5);
  await app.keyboard.press("v");
  expect(drawing(app)).toBe("canvas drawing");
  expect(namesInView(app)).toEqual(views);
  // The same rows after a vertical scroll: the canvas reads the same first row the list reports.
  await app.scroll("id:list", 720);
  const scrolledViews = namesInView(app);
  expect(scrolledViews.length).toBeGreaterThan(5);
  expect(scrolledViews).not.toEqual(views);
  await app.keyboard.press("v");
  expect(drawing(app)).toBe("views drawing");
  expect(namesInView(app)).toEqual(scrolledViews);
});
