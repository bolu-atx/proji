// The pure rules of the layout: the width limits and the order of F6. No window.

import { expect, test } from "nsh/test";

import { cyclePane } from "./panes";
import { DETAILS, limitWidth, MAIN_MIN, SIDEBAR } from "./sizes";

test("a width stays inside its range", () => {
  expect(limitWidth(SIDEBAR, 100, 1216, 320)).toBe(SIDEBAR.min);
  expect(limitWidth(SIDEBAR, 224, 1216, 320)).toBe(224);
  // No fixed maximum: only the room the main area leaves. 1216 - 320 - 320 = 576.
  expect(limitWidth(SIDEBAR, 999, 1216, 320)).toBe(1216 - MAIN_MIN - 320);
  expect(SIDEBAR.max).toBe(Number.POSITIVE_INFINITY);
  expect(DETAILS.max).toBe(Number.POSITIVE_INFINITY);
});

test("a width leaves the main area its minimum", () => {
  // 936 wide at the smallest window, with the details pane at 320: 936 - 320 - 320 = 296 is left.
  expect(limitWidth(SIDEBAR, 360, 936, 320)).toBe(936 - MAIN_MIN - 320);
  expect(limitWidth(DETAILS, 480, 936, 224)).toBe(936 - MAIN_MIN - 224);
  // With the sidebar hidden, the details pane may take the room: 480 fits, and more takes all of it.
  expect(limitWidth(DETAILS, 480, 936, 0)).toBe(480);
  expect(limitWidth(DETAILS, 999, 936, 0)).toBe(936 - MAIN_MIN);
});

test("the range wins when the window is too narrow, and no room is checked before layout", () => {
  expect(limitWidth(SIDEBAR, 300, 500, 320)).toBe(SIDEBAR.min);
  expect(limitWidth(SIDEBAR, 300, 0, 320)).toBe(300);
});

test("F6 cycles through the panes that show and wraps", () => {
  const all = ["sidebar", "main", "details"] as const;
  expect(cyclePane(all, "sidebar", 1)).toBe("main");
  expect(cyclePane(all, "main", 1)).toBe("details");
  expect(cyclePane(all, "details", 1)).toBe("sidebar");
  expect(cyclePane(all, "sidebar", -1)).toBe("details");
  expect(cyclePane(all, "main", -1)).toBe("sidebar");
});

test("F6 skips a hidden pane", () => {
  const hidden = ["main", "details"] as const;
  expect(cyclePane(hidden, "main", 1)).toBe("details");
  expect(cyclePane(hidden, "details", 1)).toBe("main");
  expect(cyclePane(hidden, "main", -1)).toBe("details");
  // The focus is on the hidden sidebar (it should have moved): start at the ends.
  expect(cyclePane(hidden, "sidebar", 1)).toBe("main");
  expect(cyclePane(hidden, "sidebar", -1)).toBe("details");
});

test("from the rail or the title bar, next is the first pane and previous the last", () => {
  const all = ["sidebar", "main", "details"] as const;
  expect(cyclePane(all, "other", 1)).toBe("sidebar");
  expect(cyclePane(all, "other", -1)).toBe("details");
});
