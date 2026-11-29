// The saved choices of the list: every value that is read is checked. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { closedText, MAX_CLOSED, parseClosed, parseLayout, parseView } from "./choices";

test("a saved view must be mine, all or a project with a short plain ID. Anything else is the default", () => {
  for (const view of ["mine", "all", "project:10001", "project:ab-C_9"]) expect(parseView(view)).toBe(view);
  for (const bad of [null, undefined, 3, "", "MINE", "project:", "project:a b", `project:${"1".repeat(41)}`, "../x", {}]) expect(parseView(bad)).toBe("mine");
});

test("a saved layout is tree or status, and the tree is the default", () => {
  expect(parseLayout("status")).toBe("status");
  expect(parseLayout("tree")).toBe("tree");
  for (const bad of [null, "", "Tree", "list", 1]) expect(parseLayout(bad)).toBe("tree");
});

test("saved closed IDs are a short list of text. Bad, old or huge values give none", () => {
  expect(parseClosed('["1","status:new:To Do"]')).toEqual(["1", "status:new:To Do"]);
  for (const bad of [null, "", "not json", "{}", "42", '"x"', "[1,2]"]) expect(parseClosed(bad)).toEqual([]);
  expect(parseClosed('["a",1,null,"","b"]')).toEqual(["a", "b"]); // only usable IDs stay
  expect(parseClosed(JSON.stringify(["x".repeat(201)]))).toEqual([]);
  expect(parseClosed("[".repeat(100000))).toEqual([]);
  const many = Array.from({ length: MAX_CLOSED + 50 }, (_, n) => String(n));
  const kept = parseClosed(JSON.stringify(many));
  expect(kept.length).toBe(MAX_CLOSED);
  expect(kept[kept.length - 1]).toBe(String(MAX_CLOSED + 49)); // the newest stay
  expect(JSON.parse(closedText(many)).length).toBe(MAX_CLOSED);
});
