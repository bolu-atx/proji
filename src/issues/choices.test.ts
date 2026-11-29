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

// ---- story 4.3: the sort and the filters ---------------------------------------------------------

import { DEFAULT_SORT, filtersText, hasFilters, MAX_FILTER_IDS, NO_FILTERS, parseFilters, parseSort, sortText } from "./choices";

test("a saved sort is a key and a direction. Anything else is created, oldest first", () => {
  for (const key of ["created", "updated", "priority", "key"] as const) {
    expect(parseSort(sortText({ key, reverse: true }))).toEqual({ key, reverse: true });
    expect(parseSort(sortText({ key, reverse: false }))).toEqual({ key, reverse: false });
  }
  for (const bad of [null, undefined, 3, "", "not json", "[]", "null", '{"key":"name"}', '{"key":"Updated"}', "x".repeat(200)]) expect(parseSort(bad)).toEqual(DEFAULT_SORT);
  expect(parseSort('{"key":"key","reverse":"yes"}')).toEqual({ key: "key", reverse: false }); // only true reverses
});

test("saved filters are four short lists of IDs. Bad, old or huge values give no filter, and bad entries go", () => {
  const good = { statuses: ["status:new:To Do"], assignees: ["user:abc", "none"], labels: ["label:api"], versions: ["version:7"], epics: ["epic:10"] };
  expect(parseFilters(filtersText(good))).toEqual(good);
  expect(hasFilters(good)).toBe(true);
  expect(hasFilters(NO_FILTERS)).toBe(false);
  for (const bad of [null, undefined, 3, "", "not json", "[]", "null", '"x"', "{".repeat(100000)]) expect(parseFilters(bad)).toEqual(NO_FILTERS);
  // A field that is missing or of the wrong type is empty. An entry that is not short text is dropped. Each ID is kept once.
  expect(parseFilters('{"labels":["a",1,null,"","a","b"],"versions":"7","statuses":{}}')).toEqual({ ...NO_FILTERS, labels: ["a", "b"] });
  expect(parseFilters(JSON.stringify({ labels: ["x".repeat(201)] }))).toEqual(NO_FILTERS);
  const many = Array.from({ length: MAX_FILTER_IDS + 20 }, (_, n) => `label:${n}`);
  expect(parseFilters(JSON.stringify({ labels: many })).labels.length).toBe(MAX_FILTER_IDS);
  expect(JSON.parse(filtersText({ ...NO_FILTERS, labels: many })).labels.length).toBe(MAX_FILTER_IDS);
});

test("a saved filter holds IDs and never a name or text of an issue", () => {
  const saved = filtersText({ statuses: ["status:done:Done"], assignees: ["user:acc-1"], labels: ["label:api"], versions: ["version:7"], epics: [] });
  expect(saved).not.toContain("Ada");
  expect(Object.keys(JSON.parse(saved)).sort()).toEqual(["assignees", "epics", "labels", "statuses", "versions"]);
});
