// Moving, opening and closing rows, the layouts and the views: by keyboard and by mouse, with a
// stand-in for Rust's read (the real rules are tested in ext/jira/tests/views.rs and by the end-to-end
// tests). NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";
import type { ViewQuery, ViewRead } from "jira";

import { SAMPLES, sampleRead } from "./sample-data";
import { createStandIn } from "./stand-in";
import { hold, openList, selected, shownIds } from "./test-driver";

const ALL_TREE: ViewQuery = { view: "all", layout: "tree", closed: [] };
const ids = (query: ViewQuery) => sampleRead(query).rows.map((row) => row.id);
const last = <T,>(list: readonly T[]) => list[list.length - 1]!;

/** The app in All Issues with the tree, the way a person left it. */
const inAll = (extra: Parameters<typeof openList>[0] = {}) =>
  openList({ storage: { "issues.view": "all", "issues.layout.all": "tree" }, ...extra });

test("j and k, and the down and up arrows, move the selection and never wait for Rust", async () => {
  // After the first read, every read hangs: a key that waited for Rust would do nothing.
  const gate = hold<ViewRead>();
  let reads = 0;
  const stand = createStandIn({ read: (query) => (reads++ === 0 ? sampleRead(query) : gate.promise) });
  const { app } = await inAll({ stand });
  const order = ids(ALL_TREE);
  expect(order[0]).toBe("100");
  expect(selected(app, order)).toBe("100"); // nothing was selected: the first row that is not a dimmed parent
  await app.keyboard.press("j");
  expect(selected(app, order)).toBe(order[1]);
  await app.keyboard.press("down");
  expect(selected(app, order)).toBe(order[2]);
  await app.keyboard.press("k");
  expect(selected(app, order)).toBe(order[1]);
  await app.keyboard.press("up");
  await app.keyboard.press("up"); // the first row: it stays
  expect(selected(app, order)).toBe(order[0]);
  expect(stand.queries.length).toBe(1); // no read for any key
});

test("a press on a row selects it, and the details show it", async () => {
  const { app } = await inAll();
  await app.press("id:row:143");
  expect(selected(app, ids(ALL_TREE))).toBe("143");
  expect(app.texts()).toContain("Save the selected ID");
  expect(app.shows("id:details:title")).toBe(true);
});

test("Space closes and opens the selected parent, and the closed IDs go to the next read", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:142");
  await app.keyboard.press("space");
  await app.waitUntil(() => !app.shows("id:row:143"));
  expect(last(stand.queries).closed).toEqual(["142"]);
  expect(app.accessibility("id:row:142")?.expanded).toBe(false);
  expect(selected(app, ids(ALL_TREE))).toBe("142"); // the closed row stays selected
  await app.keyboard.press("space");
  await app.waitFor("id:row:143");
  expect(last(stand.queries).closed).toEqual([]);
  expect(app.accessibility("id:row:142")?.expanded).toBe(true);
});

test("Space on a row that cannot open does nothing, and its hint is not offered", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  const before = stand.queries.length;
  await app.keyboard.press("space");
  expect(stand.queries.length).toBe(before);
  expect(app.shows("id:hint:list.toggle")).toBe(false);
});

test("right opens a closed row, then goes to its first child. Left closes an open row, then goes to its parent", async () => {
  const { app } = await inAll({ storage: { "issues.view": "all", "issues.layout.all": "tree", "issues.closed.all": JSON.stringify(["142"]) } });
  await app.press("id:row:142");
  expect(app.shows("id:row:143")).toBe(false);
  await app.keyboard.press("right"); // opens it
  await app.waitFor("id:row:143");
  expect(selected(app, ids(ALL_TREE))).toBe("142");
  await app.keyboard.press("right"); // goes to its first child
  expect(selected(app, ids(ALL_TREE))).toBe("143");
  await app.keyboard.press("right"); // a row with no children: nothing
  expect(selected(app, ids(ALL_TREE))).toBe("143");
  await app.keyboard.press("left"); // goes to its parent
  expect(selected(app, ids(ALL_TREE))).toBe("142");
  await app.keyboard.press("left"); // closes it
  await app.waitUntil(() => !app.shows("id:row:143"));
  await app.keyboard.press("left"); // goes to the epic
  expect(selected(app, ids(ALL_TREE))).toBe("100");
});

test("a click on the arrow opens or closes the row, and a click on the rest only selects", async () => {
  const { app, stand } = await inAll();
  await app.press("id:arrow:142");
  await app.waitUntil(() => !app.shows("id:row:143"));
  expect(last(stand.queries).closed).toEqual(["142"]);
  expect(selected(app, ids(ALL_TREE))).toBe("142");
  await app.press("id:row:144").catch(() => undefined); // hidden now: nothing to press
  await app.press("id:row:151");
  expect(selected(app, ids(ALL_TREE))).toBe("151");
  expect(last(stand.queries).closed).toEqual(["142"]);
  await app.press("id:arrow:142");
  await app.waitFor("id:row:143");
});

test("close all and open all work from the buttons, and the closed list comes from Rust's closeable IDs", async () => {
  const { app, stand } = await inAll();
  await app.press("id:close-all");
  await app.waitUntil(() => app.shows("id:row:100") && !app.shows("id:row:120"));
  expect(last(stand.queries).closed.slice().sort()).toEqual(sampleRead(ALL_TREE).closeable.slice().sort());
  await app.press("id:open-all");
  await app.waitFor("id:row:120");
  expect(last(stand.queries).closed).toEqual([]);
});

test("t switches the layout, and the buttons choose one. The choice is saved for the view only", async () => {
  const { app, stand } = await inAll();
  await app.keyboard.press("t");
  await app.waitFor("id:row:status:new:To Do");
  expect(last(stand.queries).layout).toBe("status");
  expect(app.storage()["issues.layout.all"]).toBe("status");
  expect(app.accessibility("id:layout:status")?.selected).toBe(true);
  expect(app.accessibility("id:layout:tree")?.selected).toBe(false);
  await app.press("id:layout:tree");
  await app.waitFor("id:arrow:142");
  expect(app.storage()["issues.layout.all"]).toBe("tree");
  await app.keyboard.press("g");
  await app.keyboard.press("i"); // My Issues keeps its own layout: the tree
  await app.waitUntil(() => last(stand.queries).view === "mine");
  expect(last(stand.queries).layout).toBe("tree");
  expect(app.storage()["issues.layout.mine"]).toBeUndefined();
});

test("the status layout groups issues, and Space closes a group", async () => {
  const { app } = await inAll({ storage: { "issues.view": "all", "issues.layout.all": "status" } });
  const order = ids({ ...ALL_TREE, layout: "status" });
  expect(app.shows("id:row:status:new:To Do")).toBe(true);
  expect(app.shows("id:arrow:status:new:To Do")).toBe(true);
  await app.press("id:row:status:new:To Do");
  await app.keyboard.press("space");
  await app.waitUntil(() => !app.shows("id:row:144"));
  expect(app.accessibility("id:row:status:new:To Do")?.expanded).toBe(false);
  expect(selected(app, order)).toBe("status:new:To Do");
});

test("g i, g a, the sidebar and Cmd+1 change the view, and the last view is saved", async () => {
  const { app, stand } = await inAll();
  expect(app.accessibility("id:sidebar:all")?.selected).toBe(true);
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  await app.waitUntil(() => last(stand.queries).view === "mine");
  expect(app.storage()["issues.view"]).toBe("mine");
  expect(app.accessibility("id:sidebar:mine")?.selected).toBe(true);
  await app.press("id:sidebar:project:2");
  await app.waitUntil(() => last(stand.queries).view === "project:2");
  expect(app.accessibility("id:sidebar:project:2")?.selected).toBe(true);
  expect(app.storage()["issues.view"]).toBe("project:2");
  expect(app.texts()).toContain("Operations");
  await app.keyboard.press("g");
  await app.keyboard.press("a");
  await app.waitUntil(() => last(stand.queries).view === "all");
  // Cmd+1 is the Issues view in the rail: the view stays and the list gets the focus.
  const count = stand.queries.length;
  await app.keyboard.press("mod+1");
  expect(app.accessibility("id:rail:issues")?.selected).toBe(true);
  expect(stand.queries.length).toBe(count);
});

test("the selection follows the issue into another view or layout, and the rail item and sidebar show their counts", async () => {
  const { app } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("t");
  await app.waitFor("id:row:status:done:Done");
  expect(selected(app, ids({ ...ALL_TREE, layout: "status" }))).toBe("143");
  expect(app.accessibility("id:sidebar:all")?.name).toBe("All Issues, 25 issues");
});

test("the keys work after the list gets the focus with F6 and with a click on a sidebar item", async () => {
  const { app } = await inAll();
  const before = selected(app, ids(ALL_TREE));
  await app.keyboard.press("f6"); // main -> details
  await app.keyboard.press("f6"); // details -> sidebar
  await app.keyboard.press("f6"); // sidebar -> main
  await app.keyboard.press("j");
  expect(selected(app, ids(ALL_TREE))).not.toBe(before);
  expect(shownIds(app, ids(ALL_TREE)).length).toBeGreaterThan(0);
  await app.press("id:sidebar:project:1");
  await app.waitFor("id:row:100");
  await app.keyboard.press("j"); // the press moved the focus back to the list
  expect(selected(app, ids({ ...ALL_TREE, view: "project:1" }))).not.toBeNull();
});

test("a failed or late read changes nothing on screen, and only the newest answer shows", async () => {
  const gates = [hold<ViewRead>(), hold<ViewRead>()];
  let reads = 0;
  const stand = createStandIn({
    read: (query) => {
      const n = reads++;
      return n === 0 ? sampleRead(query) : gates[n - 1]!.promise;
    },
  });
  const { app } = await inAll({ stand });
  // Two changes in a row: the second read must win, the first is dropped when it answers late.
  await app.keyboard.press("t"); // read 2 (status layout)
  await app.waitUntil(() => stand.queries.length === 2);
  expect(app.shows("id:arrow:142")).toBe(true); // the old rows stay while it waits
  await app.press("id:sidebar:project:2"); // read 3 asked while read 2 runs
  gates[0]!.resolve(sampleRead({ ...ALL_TREE, layout: "status" })); // late: dropped
  await app.waitUntil(() => stand.queries.length === 3);
  expect(app.shows("id:row:status:new:To Do")).toBe(false);
  gates[1]!.resolve(sampleRead({ view: "project:2", layout: "tree", closed: [] }));
  await app.waitFor("id:row:30");
  expect(app.texts()).toContain("Operations");
  expect(app.shows("id:row:status:new:To Do")).toBe(false);
});

test("a failed read keeps the old rows and shows Rust's error with a way to read again", async () => {
  let fail = false;
  const stand = createStandIn({ read: (query) => (fail ? Promise.reject(new Error("the saved issues cannot be read")) : sampleRead(query)) });
  const { app } = await inAll({ stand });
  fail = true;
  stand.change(SAMPLES);
  await app.waitFor("id:read-error");
  expect(app.texts()).toContain("the saved issues cannot be read");
  expect(app.shows("id:row:100")).toBe(true);
  fail = false;
  await app.press("id:read-error:action");
  await app.waitUntil(() => !app.shows("id:read-error"));
  expect(app.shows("id:row:100")).toBe(true);
});
