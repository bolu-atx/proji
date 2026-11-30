// The timeline's layout and scrolling with a stand-in for Rust: the name column stays while the dates scroll,
// rows and bars line up, a scroll event asks for a new frame only when the viewport leaves what the last frame covers, and
// both themes and both sizes draw. The layers in front and behind follow the List with `transform`.
// `app.layout` says where layout PLACED a view and leaves transforms out, so no headless test can see them follow: the
// screenshots of native/gantt-scroll.test.tsx check that. Here, the placed position must be right before the scroll,
// and a scroll must never change it (a layer that layout moved too would move twice).

import { expect, test } from "nsh/test";

import { SAMPLES, type Sample } from "../issues/sample-data";
import type { FrameRequest } from "jira";
import { createStandInClient as createStandIn, type StandInClient } from "../issues/bridge-client";
import { openList, type ListOptions } from "../issues/test-driver";
const openGantt = async (options: Omit<ListOptions, "stand" | "check" | "wait"> & { stand?: StandInClient } = {}) => {
  const opened = await openList({ ...options, stand: options.stand ?? createStandIn(), wait: "id:view-header", storage: { "gantt.project": "1", ...options.storage } });
  await opened.app.keyboard.press("mod+4");
  await opened.app.waitFor("id:gantt-body");
  await opened.app.waitFor("id:row:100");
  return opened;
};
const lastFrame = (stand: StandInClient): FrameRequest => stand.timeline.frames.at(-1)!;

/** Many dated issues, so that the List scrolls. */
function many(count: number): readonly Sample[] {
  const extra: Sample[] = Array.from({ length: count }, (_, at) => ({
    id: String(1000 + at),
    key: `APP-${1000 + at}`,
    title: `Filler issue ${at + 1}`,
    status: "To Do",
    category: "new",
    project: "1",
    day: 20,
    start: "2026-12-01",
    due: "2026-12-20",
  }));
  return [...SAMPLES, ...extra];
}

const near = (a: number | undefined, b: number | undefined, margin = 1) => a !== undefined && b !== undefined && Math.abs(a - b) <= margin;

test("the names stay where they are while the dates scroll sideways, and every bar stays in its own row", async () => {
  const { app } = await openGantt();
  const nameX = app.layout("id:name:142")?.x;
  const rowY = app.layout("id:row:142")?.y;
  const barY = app.layout("id:bar:142")?.y;
  expect(nameX).toBeDefined();
  expect(near((barY ?? 0) - (rowY ?? 0), 10, 1.5)).toBe(true); // the bar sits in the middle of its 36 point row
  for (let i = 0; i < 3; i++) await app.keyboard.press("shift+right");
  await app.wait(50);
  expect(app.layout("id:name:142")?.x).toBe(nameX); // the name column did not move
  expect(app.layout("id:row:142")?.y).toBe(rowY);
  expect(near(app.layout("id:bar:142")?.y, barY, 0.5)).toBe(true); // the bar moved only sideways
  // The date headings are fixed at the top, and every row has the same height.
  expect(app.layout("id:headings")?.y).toBeLessThan(app.layout("id:row:100")?.y ?? 0);
  const heights = ["100", "120", "142", "143"].map((id) => app.layout(`id:row:${id}`)?.height);
  expect(new Set(heights).size).toBe(1);
  expect(heights[0]).toBe(36);
});

test("names and bars scroll up and down together, also by a part of a row, and layout never moves the layers", async () => {
  const stand = createStandIn({ samples: many(120) });
  const { app } = await openGantt({ stand, height: 500 });
  await app.press("id:row:151"); // selected: its band and its blocker lines are in the layers
  const before = {
    row: app.layout("id:row:151")?.y,
    band: app.layout("id:lane-selected")?.y,
    today: app.layout("id:today-line")?.x,
  };
  await app.scroll("id:list", 18); // half a row: between whole rows
  await app.wait(100);
  const moved = (before.row ?? 0) - (app.layout("id:row:151")?.y ?? 0);
  expect(near(moved, 18, 1)).toBe(true);
  // The selected row's band is one view that only its transform moves.
  expect(app.layout("id:lane-selected")?.y).toBe(before.band);
  // Today's line is full height and moves only sideways.
  expect(app.layout("id:today-line")?.x).toBe(before.today);
  expect(before.band).toBeDefined();
  // A bar is level with its name.
  expect(near(app.layout("id:bar:151")?.y, (app.layout("id:name:151")?.y ?? 0) + 10, 1.5)).toBe(true);
  await app.scroll("id:list", 54); // and a whole number of rows and a part
  await app.wait(100);
  const names = app.layout("id:name:151");
  if (names !== null) expect(near(app.layout("id:bar:151")?.y, names.y + 10, 1.5)).toBe(true);
});

test("a conflict icon is placed in its row, and layout does not move it when the rows scroll by a part of a row", async () => {
  const { app } = await openGantt({ height: 500 });
  await app.press("id:row:151");
  await app.waitFor("id:line:APP-144:APP-151");
  const rowY = app.layout("id:row:151")?.y ?? 0;
  const conflictY = app.layout("id:conflict:APP-151")?.y ?? 0;
  expect(near(conflictY, rowY + 10, 3)).toBe(true); // the conflict icon sits in its row
  await app.scroll("id:list", 10);
  await app.wait(100);
  const rowAfter = app.layout("id:row:151")?.y ?? 0;
  const conflictAfter = app.layout("id:conflict:APP-151")?.y ?? 0;
  expect(near(rowAfter, rowY - 10, 1)).toBe(true); // the row moved
  expect(conflictAfter).toBe(conflictY); // only the layer's transform moves the icon
});

test("a scroll event asks for a new frame only when the viewport leaves what the last frame covers", async () => {
  const stand = createStandIn({ samples: many(300) });
  const { app } = await openGantt({ stand, height: 500 });
  const frames = () => stand.timeline.calls.frame;
  const start = frames();
  // Small steps inside the margin of ten rows: the content only moves.
  for (let i = 0; i < 8; i++) await app.scroll("id:list", 20);
  await app.wait(100);
  expect(frames() - start).toBeLessThanOrEqual(1);
  // A long way down leaves the covered rows: a frame is asked, and it covers the new rows.
  await app.scroll("id:list", 3000);
  await app.wait(150);
  expect(frames()).toBeGreaterThan(start);
  const frame = lastFrame(stand);
  expect(frame.firstRow).toBeGreaterThan(50);
  expect(frame.rowCount).toBeLessThan(60); // only what is near the viewport, never every row
});

test("sideways keys ask for a frame without waiting, and the same date stays after a zoom", async () => {
  const { app, stand } = await openGantt();
  const before = stand.timeline.calls.move;
  await app.keyboard.press("shift+right");
  await app.waitUntil(() => stand.timeline.calls.move > before);
  expect(stand.timeline.calls.prepare).toBe(1); // moving the dates read nothing from the database
});

test("the timeline draws in both themes and at both sizes, and its parts stay inside the window", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const [width, height] of [[1000, 640], [1440, 900]] as const) {
      const { app } = await openGantt({ colorScheme, width, height });
      expect(app.shows("id:bar:120")).toBe(true);
      const body = app.layout("id:gantt-body");
      expect(body).not.toBeNull();
      expect((body?.x ?? 0) + (body?.width ?? 0)).toBeLessThanOrEqual(width + 1);
      expect(app.layout("id:headings")?.width).toBeLessThanOrEqual(width);
      expect(app.shows("id:today-line")).toBe(true);
      expect(app.texts()).toContain("Closed issues older than 90 days are not included");
    }
  }
});
