import { expect, open, test } from "nsh/test";

const TODAY = Date.UTC(2026, 10, 29) / 86_400_000;

test("today is centered, a one-day bar draws, and filtering keeps the date and overdue marker", async () => {
  const app = await open("./test-app.tsx", { platform: "macos", width: 1000, height: 640, host: { params: { scenario: "full-timeline" } }, storage: { "gantt.project": "1" } });
  await app.waitFor("id:list");
  await app.keyboard.press("mod+4");
  await app.waitFor("id:row:20034");
  await app.waitUntil(() => app.storage()["gantt.view.1"] !== undefined);
  const view = JSON.parse(app.storage()["gantt.view.1"]!) as { position: number; names: number };
  const body = app.layout("id:gantt-body")!;
  const lane = body.width - view.names;
  // Saved positions are dates at the lane's left edge. Month zoom is 8 points per day.
  // app.layout/shows leave transforms aside (nsh-testing 0.7.2 screen.rs:505), so they cannot
  // locate the painted today line or a translated bar at the right of the content range.
  expect(Math.abs((TODAY + 0.5 - view.position) * 8 - lane / 2)).toBeLessThan(0.01);
  expect(view.position + lane / 8 - TODAY).toBeGreaterThan(30);
  expect(app.accessibility("id:row:20034")?.name).toContain("start Dec 3, due Dec 3");
  // Quarter zoom brings the bar's untransformed box inside the driver's clip too.
  await app.keyboard.press("minus");
  await app.waitFor("id:bar:20034");
  expect(app.layout("id:bar:20034")?.width).toBe(3);
  await app.keyboard.press("plus");
  await app.waitUntil(() => app.layout("id:diamond:20026")?.x === 910);
  // A zoom out stops at the start of the range, so the round trip can end at another date. The view is saved 400 ms
  // after a change.
  await app.wait(500);
  const zoomed = JSON.parse(app.storage()["gantt.view.1"]!) as { position: number };
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.press("label:lj-time, 2 issues");
  await app.waitUntil(() => !app.shows("id:row:20025"));
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.waitUntil(() => JSON.parse(app.storage()["gantt.view.1"]!).zoom === "month");
  expect(JSON.parse(app.storage()["gantt.view.1"]!).position).toBe(zoomed.position);
  expect(app.shows("id:overdue:20026")).toBe(true);
  expect(app.layout("id:overdue:20026")?.width).toBeGreaterThan(0);
});
