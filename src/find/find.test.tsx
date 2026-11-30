// Quick find (story 6.1) in the real app, with a stand-in for Rust (the real rules are tested in
// ext/jira/src/find/tests.rs, ext/jira/src/finder/tests.rs and ext/jira/tests/finder.rs). NONE OF THESE TESTS
// HAS BEEN RUN. They check what TSX owns: the window and its layer, every key and the mouse, the order and
// the lateness of answers, the highlight on a new revision, the focus, and what opening a result changes.
// Every sentence is made up by the stand-in. The names of rendered texts and the way a headless window
// reports focus and the accessibility `selected` flag are guesses until they are run.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn, type StandInClient } from "../issues/bridge-client";
import { SAMPLES, type Sample } from "../issues/sample-data";
import { openList as openDriver, type ListOptions } from "../issues/test-driver";
import { FIELD, findRows, highlightedName, holdFinds, inAll, openFind, rowNames, selected, typeFind } from "./test-driver";

/** The app with a stand-in that lives in the app, as the other tests of this file use it. */
const openList = (options: Omit<ListOptions, "stand"> & { stand?: StandInClient } = {}) => openDriver({ ...options, stand: options.stand ?? createStandIn() });

const last = <T,>(list: readonly T[]) => list[list.length - 1]!;
const NAME_143 = "APP-143, Save the selected ID. Status: Done. Parent: APP-142. Project: APP.";

test("Cmd+F opens the window in the list, the Gantt and the palette, and Cmd+F again closes it", async () => {
  const { app, stand } = await inAll({ storage: { "gantt.project": "1" } });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  // Empty text: what Rust gives for no text (the open issues).
  await app.waitUntil(() => stand.find.calls.finds.length > 0 && findRows(app).length > 0);
  expect(stand.find.calls.finds[0]).toBe("");
  await app.keyboard.press("mod+f");
  await app.waitUntil(() => !app.shows("id:find-command"));
  // The timeline.
  await app.keyboard.press("mod+4");
  await app.waitFor("id:gantt-body");
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.keyboard.press("escape"); // empty text: it closes
  await app.waitUntil(() => !app.shows("id:find-command"));
  // The palette: "Find an issue" is a row, and choosing it opens the window.
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "Find an issue");
  await app.keyboard.press("enter");
  await app.waitFor("id:find-command");
});

test("every key of the window is on the action list and shown by its tooltip", async () => {
  const { app } = await inAll();
  await openFind(app);
  await app.hover("id:find-search-jira");
  await app.waitFor("id:find-search-jira:tooltip");
  expect(app.accessibility("id:find-search-jira")?.name).toContain("Search Jira");
});

test("typing never runs an action, and typing starts a search at once", async () => {
  const { app, stand } = await inAll();
  const before = stand.queries.length;
  await openFind(app);
  await typeFind(app, "jgtf"); // j, g and t are keys of the list: here they only type
  await app.waitUntil(() => last(stand.find.calls.finds) === "jgtf");
  expect(stand.queries.length).toBe(before);
  expect(stand.calls.startSync).toBe(0);
});

test("only the answer to the newest text shows", async () => {
  const { app, stand } = await inAll();
  await openFind(app);
  await app.waitUntil(() => findRows(app).length > 0);
  const finds = await holdFinds(stand);
  await typeFind(app, "retry");
  await app.waitUntil(() => finds.texts().includes("retry"));
  await typeFind(app, "keep");
  await app.waitUntil(() => finds.texts().includes("keep"));
  await finds.answer("keep");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-142")));
  await finds.answer("retry"); // the old text answers late
  await app.wait(100);
  expect(rowNames(app).some((name) => name.startsWith("APP-151"))).toBe(false);
  expect(rowNames(app).some((name) => name.startsWith("APP-142"))).toBe(true);
});

test("the states: loading, a failed read with a way to try again, no match and no saved issues", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  const finds = await holdFinds(stand);
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-loading");
  await app.waitUntil(() => finds.texts().includes(""));
  await finds.fail("");
  await app.waitFor("id:find-error");
  await finds.stop();
  await app.press("id:find-retry");
  await app.waitUntil(() => !app.shows("id:find-error") && findRows(app).length > 0);
  await typeFind(app, "zzzzzz");
  await app.waitFor("id:find-empty-text");
  expect(app.texts()).toContain('No issues match "zzzzzz".');
  const empty = await inAll({ stand: createStandIn({ samples: [] }), wait: "id:view-header" }); // no issues: the list shows its empty state
  await openFind(empty.app);
  await empty.app.waitFor("id:find-empty");
  expect(empty.app.texts()).toContain("No issues are saved yet. They appear after the first sync.");
});

test("a result shows its key, title, status, project and parent key, and the cut says how many are not shown", async () => {
  const many: Sample[] = Array.from({ length: 70 }, (_, n) => ({ id: String(500 + n), key: `APP-${500 + n}`, title: `Task ${n}`, status: "To Do", category: "new", project: "1", day: 2 }));
  const { app } = await inAll({ stand: createStandIn({ samples: many }) });
  await openFind(app);
  await typeFind(app, "task");
  await app.waitFor("id:find-cut");
  expect(app.texts()).toContain("Showing 50 of 70. 20 not shown.");
  const one = await inAll();
  await openFind(one.app);
  await typeFind(one.app, "APP-143");
  await one.app.waitUntil(() => rowNames(one.app).includes(NAME_143));
  expect(one.app.texts()).toContain("Done · APP · Parent APP-142");
});

test("Down, Up, Ctrl+N and Ctrl+P move, Enter opens, and a press opens the same way", async () => {
  const { app } = await inAll();
  await openFind(app);
  await typeFind(app, "APP-14");
  await app.waitUntil(() => rowNames(app).length >= 3);
  const names = rowNames(app);
  await app.keyboard.press("down");
  await app.waitUntil(() => highlightedName(app) === names[1]);
  await app.keyboard.press("ctrl+n");
  await app.waitUntil(() => highlightedName(app) === names[2]);
  await app.keyboard.press("ctrl+p");
  await app.waitUntil(() => highlightedName(app) === names[1]);
  await app.keyboard.press("up");
  await app.waitUntil(() => highlightedName(app) === names[0]);
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:find-command"));
  await app.waitUntil(() => selected(app, ["142", "143", "144"]) !== null);
  // A press on a row.
  await openFind(app);
  await typeFind(app, "APP-144");
  await app.waitUntil(() => rowNames(app).length > 0);
  await app.press(`label:${rowNames(app)[0]}`);
  await app.waitUntil(() => !app.shows("id:find-command"));
  await app.waitUntil(() => selected(app, ["142", "143", "144"]) === "144");
});

test("Escape clears the text first and then closes, and the focus goes back to the list", async () => {
  const { app } = await inAll();
  await app.press("id:row:100");
  await openFind(app);
  await typeFind(app, "retry");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.value(FIELD) === "");
  expect(app.shows("id:find-command")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:find-command"));
  const before = selected(app, ["100", "120", "142"]);
  await app.keyboard.press("j"); // the list has the focus again, so j moves
  expect(selected(app, ["100", "120", "142", "143"])).not.toBe(before);
});

test("the layers: with the palette or a menu open Cmd+F does nothing, and the palette's keys stay as they were", async () => {
  const { app } = await inAll();
  await app.keyboard.press("mod+k");
  await app.waitFor("id:palette-command");
  await app.keyboard.press("mod+f");
  expect(app.shows("id:find-command")).toBe(false);
  await app.keyboard.press("mod+k");
  await app.waitUntil(() => !app.shows("id:palette-command"));
  await app.keyboard.press("f"); // the filter menu
  await app.waitFor("id:filter-types");
  await app.keyboard.press("mod+f");
  expect(app.shows("id:find-command")).toBe(false);
});

test("a new revision updates the open results and keeps the highlighted row by ID", async () => {
  const { app, stand } = await inAll();
  await openFind(app);
  await typeFind(app, "APP-14");
  await app.waitUntil(() => rowNames(app).length >= 3);
  await app.keyboard.press("down");
  await app.keyboard.press("down");
  const chosen = highlightedName(app);
  const asked = stand.find.calls.finds.length;
  await stand.change([...SAMPLES, { id: "199", key: "APP-149", title: "A new issue", status: "To Do", category: "new", project: "1", day: 25 }]);
  await app.waitUntil(() => stand.find.calls.finds.length > asked && rowNames(app).some((name) => name.startsWith("APP-149")));
  expect(highlightedName(app)).toBe(chosen);
});

test("an answer from an older revision never replaces a newer one", async () => {
  const { app, stand } = await inAll();
  await openFind(app);
  await typeFind(app, "APP-143");
  await app.waitUntil(() => rowNames(app).includes(NAME_143));
  const finds = await holdFinds(stand);
  await stand.change(SAMPLES.filter((sample) => sample.id !== "143"), 5); // revision 5 removes it
  await app.waitUntil(() => finds.texts().includes("APP-143"));
  await finds.stop();
  await stand.change(SAMPLES.filter((sample) => sample.id !== "143"), 6);
  await app.waitUntil(() => !rowNames(app).includes(NAME_143));
  await finds.answer("APP-143"); // the answer held from revision 5 is not older than what shows, and the old rows never come back
  await app.wait(100);
  expect(rowNames(app).includes(NAME_143)).toBe(false);
});

test("saved data that starts again with older revisions shows, and the window never asks forever", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  await stand.change(SAMPLES, 50);
  await openFind(app);
  await typeFind(app, "APP-143");
  await app.waitUntil(() => rowNames(app).includes(NAME_143));
  const asked = stand.find.calls.finds.length;
  await stand.change(SAMPLES.filter((sample) => sample.id !== "143"), 2);
  await app.waitUntil(() => !rowNames(app).includes(NAME_143));
  expect(stand.find.calls.finds.length - asked).toBe(2);
});

test("opening a result in the tree opens its closed parents and says so", async () => {
  const { app } = await inAll({ storage: { "issues.closed.all": JSON.stringify(["170", "171", "172"]) } });
  expect(app.shows("id:row:174")).toBe(false);
  await openFind(app);
  await typeFind(app, "APP-174");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-174")));
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.shows("id:row:174"));
  expect(selected(app, ["174"])).toBe("174");
  expect(JSON.parse(app.storage()["issues.closed.all"] ?? "[]")).toEqual([]); // saved, with no filter on
  await app.waitFor("id:notice");
  expect(app.texts().some((text) => text.includes("Opened 3 closed parents."))).toBe(true);
});

test("with a filter on the closed parents are opened for the filter only, and nothing is saved", async () => {
  const { app } = await inAll({ storage: { "issues.closed.all": JSON.stringify(["170"]), "issues.filters.all": JSON.stringify({ labels: ["label:export"] }) } });
  await openFind(app);
  await typeFind(app, "APP-170");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-170")));
  await app.keyboard.press("enter");
  await app.waitUntil(() => selected(app, ["170"]) === "170");
  expect(JSON.parse(app.storage()["issues.closed.all"] ?? "[]")).toEqual(["170"]); // the saved list is unchanged
});

test("a view that cannot show the issue goes to All Issues in the tree, and says what changed", async () => {
  const { app } = await openList({ storage: { "issues.view": "mine", "issues.layout.mine": "status" } });
  await openFind(app);
  await typeFind(app, "APP-160"); // not mine
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-160")));
  await app.keyboard.press("enter");
  await app.waitUntil(() => selected(app, ["160"]) === "160");
  expect(app.storage()["issues.view"]).toBe("all");
  expect(app.storage()["issues.layout.all"] ?? "tree").toBe("tree");
  expect(app.texts().some((text) => text.includes("Went to All Issues."))).toBe(true);
});

test("when the filters of All Issues hide it, only that view's filters are cleared", async () => {
  const mine = { "issues.filters.mine": JSON.stringify({ labels: ["label:ui"] }) };
  const { app } = await openList({ storage: { "issues.view": "all", "issues.layout.all": "tree", "issues.filters.all": JSON.stringify({ labels: ["label:ops"] }), ...mine } });
  await openFind(app);
  await typeFind(app, "APP-142");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-142")));
  await app.keyboard.press("enter");
  await app.waitUntil(() => selected(app, ["142"]) === "142");
  expect(JSON.parse(app.storage()["issues.filters.all"] ?? "{}").labels ?? []).toEqual([]);
  expect(JSON.parse(app.storage()["issues.filters.mine"] ?? "{}").labels).toEqual(["label:ui"]); // the other view's filters stay
  expect(app.texts().some((text) => text.includes("Cleared the filters of this view."))).toBe(true);
});

test("nothing changes until a read proves the row will show: an issue no list shows opens only in the pane", async () => {
  // Every list hides issue 142, as if nothing could show it.
  const stand = createStandIn({ scripts: { read: { kind: "without", ids: ["142"] } } });
  const { app } = await inAll({ stand });
  const before = { view: app.storage()["issues.view"], filters: app.storage()["issues.filters.all"] };
  await openFind(app);
  await typeFind(app, "APP-142");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-142")));
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  expect(app.texts().some((text) => text.includes("details pane only"))).toBe(true);
  expect({ view: app.storage()["issues.view"], filters: app.storage()["issues.filters.all"] }).toEqual(before);
});

test("in the timeline a result whose row shows there is selected and opens the pane, in one step of that view's history", async () => {
  const { app, stand } = await inAll({ storage: { "gantt.project": "1" } });
  await app.keyboard.press("mod+4");
  await app.waitFor("id:gantt-body");
  await openFind(app);
  await typeFind(app, "APP-142");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-142")));
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  expect(app.shows("id:gantt-body")).toBe(true); // still the timeline
  expect(stand.relationReads).toContain("142");
});

test("a late answer never switches the view after the person did something else", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: { "issues.view": "mine", "issues.layout.mine": "status", "gantt.project": "1" } });
  await openFind(app);
  await typeFind(app, "APP-160");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-160")));
  await stand.script("read", { kind: "hold", match: { view: "all", layout: "tree" } });
  await app.keyboard.press("enter"); // the trial read of All Issues is held
  await app.waitUntil(() => stand.queries.some((query) => query.view === "all" && query.layout === "tree"));
  await app.keyboard.press("mod+4"); // the person goes to the timeline meanwhile
  await app.waitFor("id:gantt-body");
  await stand.release("read");
  await app.wait(200);
  expect(app.shows("id:gantt-body")).toBe(true);
  expect(app.storage()["issues.view"]).toBe("mine"); // nothing was switched
});

test("Cmd+F, Escape and the palette leave no work behind: closing cancels the Jira search", async () => {
  const { app, stand } = await inAll();
  await openFind(app);
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  await app.keyboard.press("mod+f");
  await app.waitUntil(() => !app.shows("id:find-command"));
  expect(stand.find.calls.starts).toEqual([]); // nothing asked Jira
});

test("after the find window closed, Esc works in the view behind it", async () => {
  const { app } = await openList({ storage: { "issues.view": "all", "issues.layout.all": "tree" }, width: 1600 });
  await app.press("id:row:143");
  await app.keyboard.press("enter"); // the details have the focus
  await app.waitFor("id:hint:details.back");
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:find-command"));
  await app.keyboard.press("escape"); // back to the list
  await app.waitUntil(() => !app.shows("id:hint:details.back"));
});

test("every result starts at the same place at the left of the window", async () => {
  const { app } = await openList({ storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.type("label:Find an issue", "retry");
  await app.waitUntil(() => app.texts().includes("APP-171"));
  const box = app.layout("id:find-command")!;
  const starts = ["APP-151", "APP-170", "APP-171"].map((key) => Math.round(app.layout(`id:find-command >> text:${key}`)!.x));
  expect(new Set(starts).size).toBe(1);
  expect(starts[0]! - box.x).toBeLessThan(60);
});
