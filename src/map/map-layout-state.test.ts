// The layout dialog's state (story 10.2) with stand-ins for Rust: the saved text that a new session's map gets is the
// latest one, not the one read at start.

import { expect, test } from "nsh/test";

import { createMapLayout, type TuningMapLike } from "./map-layout-state";
import { createTuningStandIn } from "./sample-tuning";

test("map layout: a new session's map gets the values saved by the last change, not the ones read at start", () => {
  const first = createTuningStandIn();
  const second = createTuningStandIn();
  let map: TuningMapLike = first;
  let requests = 0;
  const layout = createMapLayout({ relationMap: () => map, request: () => requests++, focusMain: () => {} });
  layout.setSaved(JSON.stringify({ repulsion: 100 }));
  layout.attach(first);
  layout.controls.step("repulsion", 1);
  expect(requests).toBe(1);
  map = second;
  layout.attach(second);
  expect(JSON.parse(second.loaded[0] ?? "{}").repulsion).toBe(110);
  layout.controls.openLayout();
  expect(layout.tuning()?.rows[0]?.value).toBe("110");
});
