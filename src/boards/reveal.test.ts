// The arithmetic that keeps a card in view when headings are lower than cards (story 7.7). The scrolling itself is the List's.

import { expect, test } from "nsh/test";

import { even, target, withHeadings } from "./reveal";

// Items: heading 0, cards 1 and 2, heading 3, cards 4 to 6. Their tops: 0, 32, 154, 276, 308, 430 and 552. The end is 674.
const lane = withHeadings(122, 32, [0, 3]);
const top = { index: 0, offset: 0 };

test("the place and the height of each item count the headings above it", () => {
  expect([0, 1, 2, 3, 4, 5, 6, 7].map((at) => lane.top(at))).toEqual([0, 32, 154, 276, 308, 430, 552, 674]);
  expect([0, 1, 3, 4].map((at) => lane.height(at))).toEqual([32, 122, 32, 122]);
  expect(even(36).top(5)).toBe(180);
});

test("a card that shows in full needs no scroll, and one point less does", () => {
  expect(target(lane, top, 430, 4, 3)).toBeNull(); // it ends at exactly 430
  expect(target(lane, top, 429, 4, 3)).toEqual({ index: 4, viewPosition: 1 });
});

test("going up to the first card of a person also shows the heading, even when the card already shows", () => {
  expect(target(lane, { index: 4, offset: 0 }, 300, 4, 3)).toEqual({ index: 3, viewPosition: 0 });
  expect(target(lane, { index: 3, offset: 0 }, 300, 4, 3)).toBeNull();
  expect(target(lane, { index: 2, offset: 10 }, 300, 1, 0)).toEqual({ index: 0, viewPosition: 0 });
  expect(target(lane, { index: 6, offset: 5 }, 300, 5, 5)).toEqual({ index: 5, viewPosition: 0 }); // not a first card
});

test("when the heading and the card do not both fit, the card shows", () => {
  expect(target(lane, { index: 4, offset: 0 }, 130, 4, 3)).toBeNull();
  expect(target(lane, { index: 5, offset: 0 }, 130, 4, 3)).toEqual({ index: 4, viewPosition: 0 });
});
