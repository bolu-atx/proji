// The saved choices of the list: every value that is read is checked. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { MAX_CLOSED, closedText, parseClosed, parseLayout, parseView } from "./choices";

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
  expect(parseClosed(JSON.stringify(["x".repeat(301)]))).toEqual([]);
  expect(parseClosed("[".repeat(100000))).toEqual([]);
  const many = Array.from({ length: MAX_CLOSED + 50 }, (_, n) => String(n));
  const kept = parseClosed(JSON.stringify(many));
  expect(kept.length).toBe(MAX_CLOSED);
  expect(kept[kept.length - 1]).toBe(String(MAX_CLOSED + 49)); // the newest stay
  expect(JSON.parse(closedText(many)).length).toBe(MAX_CLOSED);
});

// ---- story 4.3: the sort and the filters ---------------------------------------------------------

import { DEFAULT_SORT, filtersText, forList, forMap, forTimeline, hasFilters, MAX_FILTER_IDS, NO_FILTERS, parseFilters, parseSort, sortText } from "./choices";

test("a saved sort is a key and a direction. Anything else is created, oldest first", () => {
  for (const key of ["created", "updated", "priority", "key"] as const) {
    expect(parseSort(sortText({ key, reverse: true }))).toEqual({ key, reverse: true });
    expect(parseSort(sortText({ key, reverse: false }))).toEqual({ key, reverse: false });
  }
  for (const bad of [null, undefined, 3, "", "not json", "[]", "null", '{"key":"name"}', '{"key":"Updated"}', "x".repeat(200)]) expect(parseSort(bad)).toEqual(DEFAULT_SORT);
  expect(parseSort('{"key":"key","reverse":"yes"}')).toEqual({ key: "key", reverse: false }); // only true reverses
});

test("saved filters are eight short lists of IDs. Bad, old or huge values give no filter, and bad entries go", () => {
  const good = { statuses: ["status:new:To Do"], assignees: ["user:abc", "none"], labels: ["label:api"], versions: ["version:7"], blocked: ["blocked:blocked", "blocked:unknown"], epics: ["epic:10"], progress: ["progress:open"], levels: ["level:1", "level:0"] };
  expect(parseFilters(filtersText(good))).toEqual(good);
  expect(hasFilters(good)).toBe(true);
  expect(hasFilters(NO_FILTERS)).toBe(false);
  for (const bad of [null, undefined, 3, "", "not json", "[]", "null", '"x"', "{".repeat(100000)]) expect(parseFilters(bad)).toEqual(NO_FILTERS);
  // A field that is missing or of the wrong type is empty. An entry that is not short text is dropped. Each ID is kept once.
  expect(parseFilters('{"labels":["a",1,null,"","a","b"],"versions":"7","statuses":{}}')).toEqual({ ...NO_FILTERS, labels: ["a", "b"] });
  expect(parseFilters(JSON.stringify({ labels: ["x".repeat(201)] }))).toEqual(NO_FILTERS);
  // Filters saved before story 4.5 have no `blocked` list: they still load, with it empty.
  expect(parseFilters('{"statuses":["status:new:To Do"],"assignees":[],"labels":[],"versions":["version:7"]}')).toEqual({ ...NO_FILTERS, statuses: ["status:new:To Do"], versions: ["version:7"] });
  // The blocked list is checked like the others: wrong type, bad entries, duplicates and the limits.
  expect(parseFilters('{"blocked":"blocked:blocked"}')).toEqual(NO_FILTERS);
  expect(parseFilters('{"blocked":["blocked:unknown",7,null,"","blocked:unknown"]}')).toEqual({ ...NO_FILTERS, blocked: ["blocked:unknown"] });
  expect(parseFilters(JSON.stringify({ blocked: ["x".repeat(201)] }))).toEqual(NO_FILTERS);
  expect(parseFilters(JSON.stringify({ blocked: Array.from({ length: MAX_FILTER_IDS + 5 }, (_, n) => `blocked:${n}`) })).blocked.length).toBe(MAX_FILTER_IDS);
  expect(hasFilters({ ...NO_FILTERS, blocked: ["blocked:blocking"] })).toBe(true);
  const many = Array.from({ length: MAX_FILTER_IDS + 20 }, (_, n) => `label:${n}`);
  expect(parseFilters(JSON.stringify({ labels: many })).labels.length).toBe(MAX_FILTER_IDS);
  expect(JSON.parse(filtersText({ ...NO_FILTERS, labels: many })).labels.length).toBe(MAX_FILTER_IDS);
});

test("a saved filter holds IDs and never a name or text of an issue", () => {
  const saved = filtersText({ ...NO_FILTERS, statuses: ["status:done:Done"], assignees: ["user:acc-1"], labels: ["label:api"], versions: ["version:7"], blocked: ["blocked:blocked"] });
  expect(saved).not.toContain("Ada");
  expect(Object.keys(JSON.parse(saved)).sort()).toEqual(["assignees", "blocked", "epics", "labels", "levels", "progress", "statuses", "versions"]);
});

test("a type that a view does not offer never filters there: the list drops epics, progress and levels, the timeline keeps labels, epics, progress and levels, the map labels and epics", () => {
  const all = { statuses: ["status:new:To Do"], assignees: ["user:abc"], labels: ["label:api"], versions: ["version:7"], blocked: ["blocked:blocked"], epics: ["epic:10"], progress: ["progress:open"], levels: ["level:1"] };
  expect(forList(all)).toEqual({ ...all, epics: [], progress: [], levels: [] });
  expect(forTimeline(all)).toEqual({ ...NO_FILTERS, labels: ["label:api"], epics: ["epic:10"], progress: ["progress:open"], levels: ["level:1"] });
  expect(forMap(all)).toEqual({ ...NO_FILTERS, labels: ["label:api"], epics: ["epic:10"] });
  expect(hasFilters(forList({ ...NO_FILTERS, epics: ["epic:10"] }))).toBe(false);
  expect(hasFilters(forTimeline({ ...NO_FILTERS, statuses: ["status:done:Done"], blocked: ["blocked:blocked"] }))).toBe(false);
});

test("a closed group of a label as long as Jira allows is remembered", () => {
  const id = `group:label:name:${"x".repeat(255)}`;
  expect(parseClosed(closedText([id]))).toEqual([id]);
});
