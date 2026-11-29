// The verdict of a measurement run. A partial time can prove a failure and never a pass.

import { expect, test } from "nsh/test";

import { median, overall, summarize, verdict } from "../src/perf/stats";

test("fast samples are `not proven`, never a pass", () => {
  expect(verdict([1, 2, 3, 0.1], 50)).toBe("not proven");
  expect(verdict([49.999], 50)).toBe("not proven");
  expect(verdict([], 50)).toBe("not proven");
});

test("one sample at or over the target is `over target`", () => {
  expect(verdict([1, 2, 80, 3], 50)).toBe("over target");
  expect(verdict([50], 50)).toBe("over target");
});

test("the overall verdict is `over target` if one scenario is, else `not proven`", () => {
  expect(overall(["not proven", "not proven"])).toBe("not proven");
  expect(overall(["not proven", "over target"])).toBe("over target");
  expect(overall([])).toBe("not proven");
});

test("the verdict has only these two values, and the module has no pass", () => {
  const values = new Set([verdict([1], 50), verdict([99], 50)]);
  expect([...values].sort()).toEqual(["not proven", "over target"]);
});

test("the median of an even number of samples is the mean of the two in the middle", () => {
  expect(median([4, 1, 3, 2])).toBe(2.5);
  expect(median([5, 1, 3])).toBe(3);
  expect(summarize([10, 20, 30, 40])).toMatchObject({ n: 4, medianMs: 25, slowestMs: 40, fastestMs: 10 });
});
