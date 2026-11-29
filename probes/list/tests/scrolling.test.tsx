// Evidence for the `select-scrolling-down` measurement: in each view, once the selection is past the
// first screen, every move down makes the list scroll, because the next row was off screen. The
// proof: a row that was selected at the start of the series moves up by the height of one row at each
// move, and the selected row stays at the bottom edge.

import { expect, test } from "nsh/test";

import { LIST_BOTTOM, VARIANTS, expectInView, openProbe, pressTimes, rowNumber, selected, rowSelector } from "./driver";

for (const variant of VARIANTS) {
  test(`${variant}: each measured move down scrolls the list by one row`, async () => {
    const app = await openProbe(variant);
    const first = rowNumber(app);
    await pressTimes(app, "j", 45);
    expect(rowNumber(app)).toBe(first + 45);
    const reference = selected(app);
    let before = app.layout(rowSelector(app, reference));
    expect(before).not.toBeNull();
    for (let move = 1; move <= 8; move++) {
      const at = rowNumber(app);
      await app.keyboard.press("j");
      expect(rowNumber(app)).toBe(at + 1);
      // The selected row is at the bottom edge: the next row was not on screen, so the list scrolled.
      const now = selected(app);
      expectInView(app, now);
      const box = app.layout(rowSelector(app, now));
      expect((box?.y ?? 0) + (box?.height ?? 0)).toBe(LIST_BOTTOM);
      // The reference row went up by the height of the row that came in at the bottom: a first visible
      // row that changed. A status header is 32 tall, an issue row 36.
      const after = app.layout(rowSelector(app, reference));
      expect(after).not.toBeNull();
      const moved = (before?.y ?? 0) - (after?.y ?? 0);
      expect(moved === 36 || moved === 32).toBe(true);
      before = after;
    }
  });
}
