// The rules of the details history (history.ts). Pure: no window. NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";

import { back, canBack, canForward, current, EMPTY, forward, MAX_STEPS, place, record, TOP } from "./history";

const ids = (h: { steps: readonly { id: string }[] }) => h.steps.map((s) => s.id);

test("recording steps, then back and forward walk the same steps", () => {
  let h = record(record(record(EMPTY, "1"), "2"), "3");
  expect(ids(h)).toEqual(["1", "2", "3"]);
  expect(current(h)?.id).toBe("3");
  expect(canBack(h)).toBe(true);
  expect(canForward(h)).toBe(false);
  h = back(h)!;
  expect(current(h)?.id).toBe("2");
  expect(canForward(h)).toBe(true);
  h = forward(h)!;
  expect(current(h)?.id).toBe("3");
  expect(forward(h)).toBeNull();
  expect(back(back(back(h)!)!)).toBeNull();
});

test("a new step after going back drops the forward history", () => {
  let h = record(record(record(EMPTY, "1"), "2"), "3");
  h = back(back(h)!)!;
  h = record(h, "9");
  expect(ids(h)).toEqual(["1", "9"]);
  expect(canForward(h)).toBe(false);
});

test("the same issue twice in a row is one step", () => {
  const h = record(record(EMPTY, "1"), "1");
  expect(ids(h)).toEqual(["1"]);
});

test("the history keeps at most 100 steps and drops the oldest", () => {
  let h = EMPTY;
  for (let n = 0; n < MAX_STEPS + 20; n++) h = record(h, String(n));
  expect(h.steps.length).toBe(MAX_STEPS);
  expect(h.steps[0]?.id).toBe("20");
  expect(current(h)?.id).toBe(String(MAX_STEPS + 19));
  expect(h.at).toBe(MAX_STEPS - 1);
});

test("the place of the current step is saved and comes back with it", () => {
  let h = record(EMPTY, "1");
  h = place(h, { active: "children:3", rowKey: "section:children", offset: 12 });
  h = record(h, "2");
  h = back(h)!;
  expect(current(h)?.place).toEqual({ active: "children:3", rowKey: "section:children", offset: 12 });
  expect(place(EMPTY, TOP)).toBe(EMPTY);
});
