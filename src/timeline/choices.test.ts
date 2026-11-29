// What the timeline saves in Storage for each project: the parsers check every value, and a bad or old one
// gives the default. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { DEFAULT_VIEW, NAME_MAX, NAME_MIN, NAME_W, parseNames, parsePosition, parseProject, parseView, parseZoom, viewText } from "./choices";

test("a project ID that is saved is short plain text. Anything else is no project", () => {
  expect(parseProject("10001")).toBe("10001");
  expect(parseProject("a-b_c")).toBe("a-b_c");
  for (const bad of [null, undefined, 3, "", "project:1", "../x", "a b", "x".repeat(41)]) expect(parseProject(bad)).toBeNull();
});

test("a zoom is week, month or quarter. Anything else is month", () => {
  expect(["week", "month", "quarter"].map(parseZoom)).toEqual(["week", "month", "quarter"]);
  for (const bad of ["Week", "year", 3, null, undefined, ""]) expect(parseZoom(bad)).toBe("month");
});

test("the width of the name column stays between its limits. A bad value is the default width", () => {
  expect(parseNames(320)).toBe(320);
  expect(parseNames(1)).toBe(NAME_MIN);
  expect(parseNames(99999)).toBe(NAME_MAX);
  for (const bad of ["300", NaN, Infinity, null, undefined]) expect(parseNames(bad)).toBe(NAME_W);
});

test("a saved position is a day number that a calendar can show. Anything else is none, so that today shows", () => {
  expect(parsePosition(20_600.25)).toBe(20_600.25);
  for (const bad of [NaN, Infinity, -1e9, 1e9, "20600", null, undefined]) expect(parsePosition(bad)).toBeNull();
});

test("the choices of one project are read from plain JSON, with each field checked on its own", () => {
  const good = { zoom: "week" as const, position: 20_580.5, names: 400, blockers: true, noDates: true };
  expect(parseView(viewText(good))).toEqual(good);
  expect(parseView(viewText(DEFAULT_VIEW))).toEqual(DEFAULT_VIEW);
  for (const bad of [null, undefined, 3, "", "not json", "[]", "null", "x".repeat(501), "{".repeat(1000)]) expect(parseView(bad)).toEqual(DEFAULT_VIEW);
  // A bad field gives that field's default and leaves the others.
  expect(parseView('{"zoom":"decade","position":"soon","names":10,"blockers":"yes","noDates":true}')).toEqual({ zoom: "month", position: null, names: NAME_MIN, blockers: false, noDates: true });
});

test("the saved text holds choices and no issue text", () => {
  const text = viewText({ ...DEFAULT_VIEW, position: 20_590 });
  expect(Object.keys(JSON.parse(text)).sort()).toEqual(["blockers", "names", "noDates", "position", "zoom"]);
});
