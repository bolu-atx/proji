// What Planning and Sprint save in Storage: the parsers check every value, and a bad or old one gives the default. Only IDs are saved.
// NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { NO_FILTERS } from "../issues/choices";
import { forBoard, NO_PICK, parseBoardId, parsePick, parseProject, pickText } from "./choices";

test("a project key and a board ID that are saved are short plain text. Anything else is none", () => {
  expect(parseProject("APP")).toBe("APP");
  for (const bad of [null, undefined, 3, "", "a b", "../x", "x".repeat(41)]) expect(parseProject(bad)).toBeNull();
  expect(parseBoardId("7")).toBe(7);
  for (const bad of [null, 7, "", "0", "-1", "7.5", "abc", "1234567890"]) expect(parseBoardId(bad)).toBeNull();
});

test("the sprint choice is read from plain JSON, with each field checked on its own", () => {
  expect(parsePick(pickText({ current: 14, lastActive: 12 }))).toEqual({ current: 14, lastActive: 12 });
  expect(parsePick(JSON.stringify({ current: 14, lastActive: "x" }))).toEqual({ current: 14, lastActive: null });
  expect(parsePick(JSON.stringify({ current: -3, lastActive: 1.5 }))).toEqual(NO_PICK);
  for (const bad of [null, undefined, 3, "", "{", "[]", "null", "x".repeat(200)]) expect(parsePick(bad)).toEqual(NO_PICK);
});

test("a saved filter of a type that Planning and Sprint do not offer never filters", () => {
  const filters = forBoard({ statuses: ["status:new:To Do"], assignees: ["user:u1"], labels: ["label:a"], versions: ["version:1"], blocked: ["blocked:blocked"], epics: ["epic:50"], progress: ["progress:open"], levels: ["level:1"] });
  expect(filters).toEqual({ ...NO_FILTERS, assignees: ["user:u1"], labels: ["label:a"], epics: ["epic:50"] });
});
