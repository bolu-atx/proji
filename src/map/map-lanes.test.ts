// One toggle of a lane on the relation map (story 10.3): the person's pending choice wins over the last read.

import { expect, test } from "nsh/test";

import { toggleLaneChoice } from "./map-lanes";

const NONE = { opened: [], folded: [] };

test("map lanes: a toggle folds an open lane and opens a folded one", () => {
  expect(toggleLaneChoice("epic:1", true, NONE)).toEqual({ opened: [], folded: ["epic:1"] });
  expect(toggleLaneChoice("epic:1", false, NONE)).toEqual({ opened: ["epic:1"], folded: [] });
});

test("map lanes: a second toggle before the map is laid out again undoes the first", () => {
  // The last read still shows the lane open: the first toggle's prepare has not returned.
  const once = toggleLaneChoice("epic:1", true, NONE);
  expect(toggleLaneChoice("epic:1", true, once)).toEqual({ opened: ["epic:1"], folded: [] });
  // The same for a lane that the read shows folded.
  const opened = toggleLaneChoice("none", false, NONE);
  expect(toggleLaneChoice("none", false, opened)).toEqual({ opened: [], folded: ["none"] });
});

test("map lanes: other lanes' choices stay", () => {
  expect(toggleLaneChoice("epic:2", true, { opened: ["epic:1"], folded: ["none"] })).toEqual({ opened: ["epic:1"], folded: ["none", "epic:2"] });
});
