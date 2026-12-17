// Sort and filter in the issue list, with a stand-in for Rust (the real rules are tested in
// ext/jira/tests/views_sort_filter.rs). NONE OF THESE TESTS HAS BEEN RUN. They check what TSX owns: the
// choices that are remembered for each view, the actions by keyboard and by mouse, the menus, the chips, the
// shortcut layer, the order of the reads, and the scroll. Every sentence is made up by the stand-in.

import { expect, test } from "nsh/test";
import type { ViewQuery } from "jira";

import { listQuery, SAMPLES, sampleRead } from "./sample-data";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, selected, shownIds, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const ALL = listQuery("all", "tree");
const order = (query: ViewQuery) => sampleRead(query).rows.map((row) => row.id);
const last = <T,>(list: readonly T[]) => list[list.length - 1]!;
const inAll = (extra: Record<string, string> = {}, options: Parameters<typeof openList>[0] = {}) => openList({ ...options, storage: { ...STORAGE, ...extra } });
const V7 = { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) };

test("sort by updated, created, priority and key, and reverse, each by the menu and by the action: the choice is saved for the view", async () => {
  const { app, stand } = await inAll();
  await app.press("id:sort-button");
  await app.waitFor("id:sort-menu");
  await app.press("label:Sort by priority");
  await app.waitUntil(() => last(stand.queries).sort === "priority");
  await app.waitUntil(() => !app.shows("id:sort-menu")); // a choice closes the menu
  expect(JSON.parse(app.storage()["issues.sort.all"]!)).toEqual({ key: "priority", reverse: false });
  await app.press("id:sort-button");
  await app.press("label:Reverse the sort order");
  await app.waitUntil(() => last(stand.queries).reverse);
  expect(last(stand.queries).sort).toBe("priority"); // the key stays
  expect(JSON.parse(app.storage()["issues.sort.all"]!)).toEqual({ key: "priority", reverse: true });
  expect(shownIds(app, order(listQuery("all", "tree", { sort: "priority", reverse: true }))).length).toBeGreaterThan(0);
  // Restore the ascending direction before checking its words with the other sort keys.
  await app.press("id:sort-button");
  await app.press("label:Reverse the sort order");
  await app.waitUntil(() => !last(stand.queries).reverse);
  // The other two sorts.
  for (const [label, key] of [["Sort by updated", "updated"], ["Sort by key", "key"], ["Sort by created", "created"]] as const) {
    await app.press("id:sort-button");
    await app.press(`label:${label}`);
    await app.waitUntil(() => last(stand.queries).sort === key);
  }
  // Both layouts of the view share the sort.
  await app.keyboard.press("t");
  await app.waitUntil(() => last(stand.queries).layout === "status");
  expect(last(stand.queries).sort).toBe("created");
  // In the grouped list the same menu also groups (story 7.5), and the button says by what.
  expect(app.accessibility("id:sort-button")?.name).toBe("Sort. Now: Created, oldest first. Grouped by status");
});

test("each view remembers its own sort and filters, and both layouts share them", async () => {
  const { app, stand } = await inAll({ "issues.sort.project:2": JSON.stringify({ key: "key", reverse: true }), "issues.filters.project:2": JSON.stringify({ labels: ["label:ops"] }) });
  expect(last(stand.queries).sort).toBe("created");
  expect(last(stand.queries).filters.labels).toEqual([]);
  await app.press("id:sidebar:project:2");
  await app.waitUntil(() => last(stand.queries).view === "project:2");
  expect(last(stand.queries).sort).toBe("key");
  expect(last(stand.queries).reverse).toBe(true);
  expect(last(stand.queries).filters.labels).toEqual(["label:ops"]);
  await app.keyboard.press("t");
  await app.waitUntil(() => last(stand.queries).layout === "status");
  expect(last(stand.queries).filters.labels).toEqual(["label:ops"]);
});

test("bad or old saved sorts and filters are ignored", async () => {
  const { app, stand } = await inAll({ "issues.sort.all": "{not json", "issues.filters.all": '{"labels":[1,2],"versions":"7"}' });
  expect(last(stand.queries).sort).toBe("created");
  expect(last(stand.queries).filters).toEqual({ statuses: [], assignees: [], labels: [], versions: [], blocked: [], epics: [], progress: [], levels: [] });
  expect(app.shows("id:filter-chips")).toBe(false);
});

test("f opens the filter menu from the list, Escape closes it and the focus is back on the list", async () => {
  const { app } = await inAll();
  const rows = order(ALL);
  const before = selected(app, rows);
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  expect(app.accessibility("id:filter-button")?.name).toBe("Filter issues");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.keyboard.press("j"); // the list has the focus again, so j moves
  expect(selected(app, rows)).not.toBe(before);
});

test("the filter button opens the same menu by mouse", async () => {
  const { app } = await inAll();
  await app.press("id:filter-button");
  await app.waitFor("id:filter-types");
  expect(app.accessibility("label:Status")).not.toBeNull();
  expect(app.accessibility("label:Version")).not.toBeNull();
});

test("typing j, g and f in the search field types text and runs nothing", async () => {
  const { app, stand } = await inAll();
  await app.keyboard.press("f");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  const reads = stand.queries.length;
  const before = selected(app, order(ALL));
  await app.type("id:filter-choices", "jgf");
  await app.waitUntil(() => last(stand.choiceQueries).text === "jgf");
  expect(stand.queries.length).toBe(reads); // no view change, no layout change
  expect(app.texts()).toContain("All Issues");
  expect(app.shows("id:filter-choices")).toBe(true); // the menu stayed open and no second menu started
  expect(selected(app, order(ALL))).toBe(before);
  // While a menu is open the app's keys are off, Cmd+R included.
  const syncs = stand.calls.startSync;
  await app.keyboard.press("mod+r");
  await app.wait(100);
  expect(stand.calls.startSync).toBe(syncs);
});

test("a value is chosen with a press, listed with its count, shown as checked and saved as an ID", async () => {
  const { app, stand } = await inAll();
  await app.keyboard.press("f");
  await app.press("label:Version");
  await app.waitFor("id:filter-choices");
  // Each row has Rust's name: the text, the project of a version, and the count. The same name in two projects is two rows.
  for (const name of ["1.0 (APP), 2 issues", "1.0 (OPS), 1 issue", "1.1 (APP), 1 issue"]) expect(app.accessibility(`label:${name}`)).not.toBeNull();
  expect(app.accessibility("label:1.0 (APP), 2 issues")?.checked).not.toBe("true");
  await app.press("label:1.0 (APP), 2 issues");
  await app.waitUntil(() => last(stand.queries).filters.versions.length === 1);
  expect(last(stand.queries).filters.versions).toEqual(["version:7"]);
  await app.waitUntil(() => app.accessibility("label:1.0 (APP), 2 issues")?.checked === "true");
  expect(app.shows("id:filter-choices")).toBe(true); // the menu stays open: several values can be chosen
  // Only the ID is saved, never the name.
  const saved = app.storage()["issues.filters.all"]!;
  expect(JSON.parse(saved).versions).toEqual(["version:7"]);
  expect(saved).not.toContain("1.0");
  // Pressing it again removes it.
  await app.press("label:1.0 (APP), 2 issues");
  await app.waitUntil(() => last(stand.queries).filters.versions.length === 0);
});

test("the chips show each filter with a button that removes it, and Clear filters removes all", async () => {
  const { app, stand } = await inAll({ "issues.filters.all": JSON.stringify({ versions: ["version:7"], labels: ["label:sync"] }) });
  await app.waitFor("id:filter-chips");
  expect(app.texts()).toContain("Version: 1.0 (APP)");
  expect(app.texts()).toContain("Label: sync");
  expect(app.texts()).toContain("1 of 25 issues");
  expect(app.accessibility("label:Remove filter Version: 1.0 (APP)")).not.toBeNull();
  expect(app.accessibility("id:filter-button")?.selected).toBe(true);
  await app.press("label:Remove filter Label: sync");
  await app.waitUntil(() => last(stand.queries).filters.labels.length === 0);
  expect(last(stand.queries).filters.versions).toEqual(["version:7"]);
  await app.press("id:filter-clear");
  await app.waitUntil(() => !app.shows("id:filter-chips"));
  expect(last(stand.queries).filters).toEqual({ statuses: [], assignees: [], labels: [], versions: [], blocked: [], epics: [], progress: [], levels: [] });
  expect(JSON.parse(app.storage()["issues.filters.all"]!).versions).toEqual([]);
  expect(app.shows("id:filter-clear")).toBe(false); // the chips row is gone
});

test("Clear filters is an action: off with no filter, on with one, and it runs from the menu", async () => {
  const { app, stand } = await inAll(V7);
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Clear filters");
  await app.waitUntil(() => last(stand.queries).filters.versions.length === 0);
  await app.waitUntil(() => !app.shows("id:filter-types")); // it closes the menu
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  expect(app.accessibility("label:Clear filters")?.disabled).toBe(true);
});

test("a filter that matches nothing shows the empty state with the action to clear it", async () => {
  const { app, stand } = await inAll({ "issues.filters.all": JSON.stringify({ labels: ["label:nothing"] }) }, { wait: "none" });
  await app.waitFor("id:state:empty");
  expect(app.texts()).toContain("No issues match these filters");
  expect(app.accessibility("id:state:action")?.name).toBe("Clear filters");
  await app.press("id:state:action");
  await app.waitFor("id:list");
  expect(last(stand.queries).filters.labels).toEqual([]);
});

test("Escape does one thing at a time: the search text, then the step, then the menu. The focus goes back", async () => {
  const { app, stand } = await inAll();
  await app.keyboard.press("f");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.type("id:filter-choices", "sy");
  await app.waitUntil(() => last(stand.choiceQueries).text === "sy");
  await app.keyboard.press("escape"); // the text
  await app.waitUntil(() => last(stand.choiceQueries).text === "");
  expect(app.shows("id:filter-choices")).toBe(true);
  await app.keyboard.press("escape"); // the step
  await app.waitFor("id:filter-types");
  expect(app.shows("id:filter-choices")).toBe(false);
  await app.keyboard.press("escape"); // the menu
  await app.waitUntil(() => !app.shows("id:filter-types"));
  const before = selected(app, order(ALL));
  await app.keyboard.press("j");
  expect(selected(app, order(ALL))).not.toBe(before);
  // The back button does the same as the second Escape, by mouse.
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Label");
  await app.press("id:filter-back");
  await app.waitFor("id:filter-types");
});

test("a chosen value that no issue has any more is listed as no longer available and can be removed", async () => {
  const { app, stand } = await inAll({ "issues.filters.all": JSON.stringify({ labels: ["label:gone"] }) }, { wait: "id:state:empty" });
  await app.waitFor("id:filter-chips");
  expect(app.texts()).toContain("Label: gone (no longer available)");
  await app.keyboard.press("f");
  await app.press("label:Label, 1 chosen");
  await app.waitFor("label:gone, no longer available");
  expect(app.accessibility("label:gone, no longer available")?.checked).toBe("true");
  await app.press("label:gone, no longer available");
  await app.waitUntil(() => last(stand.queries).filters.labels.length === 0);
  await app.waitUntil(() => !app.shows("label:gone, no longer available"));
});

test("a long list says that it was cut and the search narrows it", async () => {
  const choices = (text: string) => ({
    revision: 1,
    kind: "label",
    title: "Label",
    placeholder: "Search labels",
    choices: Array.from({ length: text === "" ? 300 : 2 }, (_, n) => ({ id: `label:l${n}`, text: `l${n}`, detail: null, count: 1, countText: "1 issue", none: false, selected: false, missing: false, name: `l${n}, 1 issue` })),
    total: text === "" ? 450 : 2,
    cutText: text === "" ? "Showing 300 of 450. Type to narrow the list." : null,
    emptyText: "No value matches the search.",
  });
  const stand = createStandIn();
  const { app } = await inAll({}, { stand });
  await stand.script("readChoices", { kind: "answer", value: choices("") });
  await app.keyboard.press("f");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices:note");
  expect(app.texts()).toContain("Showing 300 of 450. Type to narrow the list.");
  await stand.script("readChoices", { kind: "answer", value: choices("l1") });
  await app.type("id:filter-choices", "l1");
  await app.waitUntil(() => !app.shows("id:filter-choices:note"));
});

test("changing the sort or a filter keeps the old rows until the new read arrives, and a late result is dropped", async () => {
  const stand = createStandIn();
  const { app } = await inAll({}, { stand });
  await stand.script("read", { kind: "hold" });
  expect(app.shows("id:row:143")).toBe(true);
  await app.press("id:sort-button");
  await app.press("label:Sort by priority"); // read 2, held
  await app.waitUntil(() => stand.queries.length === 2);
  expect(app.shows("id:row:143")).toBe(true); // the old rows stay while it waits
  await app.keyboard.press("f"); // a filter is chosen while read 2 runs
  await app.press("label:Version");
  await app.press("label:1.0 (APP), 2 issues"); // read 3 is asked
  await stand.release("read", sampleRead(listQuery("all", "tree", { sort: "priority" }))); // late: dropped
  await app.waitUntil(() => stand.queries.length === 3);
  expect(app.shows("id:row:160")).toBe(true); // still the old rows: the late answer did not show
  await stand.release("read", sampleRead(last(stand.queries)));
  await app.waitUntil(() => !app.shows("id:row:160"));
  expect(app.texts()).toContain("2 of 25 issues");
});

test("a change that the person asked for scrolls the selected issue into view once, later updates do not", async () => {
  const stand = createStandIn();
  const { app } = await inAll({}, { stand, width: 1000, height: 640 });
  await app.press("id:row:176"); // the end of the deep chain
  await app.press("id:sort-button");
  await app.press("label:Reverse the sort order");
  await app.waitUntil(() => last(stand.queries).reverse);
  await app.waitFor("id:row:176");
  expect(app.accessibility("id:row:176")?.selected).toBe(true);
  expect(shownIds(app, ["176"]).length).toBe(1); // in view after the change
  await app.scroll("id:list", 4000);
  await stand.change(SAMPLES); // a background update with the same rows
  await app.waitUntil(() => stand.queries.length >= 3);
  expect(app.layout("id:row:176")?.clipped ?? true).toBe(true); // out of view: it did not scroll back
});

test("a row closed while a filter is on is not saved, and clearing the filter brings back the saved closed rows", async () => {
  const { app, stand } = await inAll({ "issues.closed.all": JSON.stringify(["170"]), ...V7 });
  await app.press("id:row:142");
  await app.keyboard.press("space"); // closes 142 during the filter
  await app.waitUntil(() => last(stand.queries).filterClosed.includes("142"));
  expect(last(stand.queries).closed).toEqual(["170"]); // the saved list is untouched
  expect(JSON.parse(app.storage()["issues.closed.all"]!)).toEqual(["170"]);
  await app.press("id:filter-clear");
  await app.waitUntil(() => last(stand.queries).filters.versions.length === 0);
  expect(last(stand.queries).closed).toEqual(["170"]);
  expect(last(stand.queries).filterClosed).toEqual([]); // forgotten when the filter changed
  await app.waitFor("id:row:143");
  expect(app.accessibility("id:row:170")?.expanded).toBe(false);
});

test("the menus and the chips are drawn in the light and the dark theme", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    const { app } = await inAll(V7, { colorScheme });
    await app.waitFor("id:filter-chips");
    await app.keyboard.press("f");
    await app.waitFor("id:filter-types");
    expect(app.layout("id:filter-types")?.width ?? 0).toBeGreaterThan(100);
    await app.keyboard.press("escape");
    await app.press("id:sort-button");
    await app.waitFor("id:sort-menu");
    expect(app.accessibility("label:Sort by key")).not.toBeNull();
    app.dispose();
  }
});

test("a filter choice never cuts off its name or its count", async () => {
  const { app } = await inAll();
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Blocked");
  await app.waitFor("id:filter-choices");
  await app.waitUntil(() => app.texts().includes("Blocked state is not known"));
  const list = app.layout("id:filter-choices")!;
  const inMenu = (text: string) => app.layout(`id:filter-choices >> text:${text}`)!;
  for (const text of ["Unknown", "1 issue"]) {
    const box = inMenu(text);
    expect(box.clipped).toBe(false);
    expect(box.width).toBeGreaterThan(30);
    expect(box.x + box.width).toBeLessThanOrEqual(list.x + list.width);
  }
});

test("a very long filter choice is cut short itself, and its count stays in the menu", async () => {
  const long = "a-label-that-is-far-too-long-for-the-menu-and-keeps-going-and-going";
  const { app } = await inAll({}, { stand: createStandIn({ samples: [...SAMPLES, { ...SAMPLES[0]!, id: "999", key: "APP-999", parent: undefined, labels: [long] }] }) });
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.waitUntil(() => app.texts().includes(long));
  const list = app.layout("id:filter-choices")!;
  const name = app.layout(`id:filter-choices >> text:${long}`)!;
  expect(name.width).toBeGreaterThan(50);
  expect(name.x + name.width).toBeLessThan(list.x + list.width - 30); // room for the count after it
});
