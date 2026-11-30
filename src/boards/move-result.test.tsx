import { expect, test } from "nsh/test";

import { change } from "../changes/stand-in";
import { canClearMoveResult } from "./move-result";

test("a later done move keeps an older unclear result, and a settled change allows clearing", async () => {
  const unclear = change("old", "1", "move", "unclear");
  expect(await canClearMoveResult("old", async () => ({ issueId: null, changes: [unclear], problem: null }))).toBe(false);
  expect(await canClearMoveResult("old", async () => ({ issueId: null, changes: [change("other", "2", "move", "unclear")], problem: null }))).toBe(true);
  expect(await canClearMoveResult("old", async () => ({ issueId: null, changes: [change("old", "1", "move", "done")], problem: null }))).toBe(true);
});

test("an unreadable change list cannot clear an unclear result", async () => {
  expect(await canClearMoveResult("old", async () => { throw new Error("read failed"); })).toBe(false);
  expect(await canClearMoveResult("old", async () => ({ issueId: null, changes: [], problem: "Not available" }))).toBe(false);
});
