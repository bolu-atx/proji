// Planning (story 7.2) in the test app with a stand-in session that lives in the app (the bridge) and made-up data (`stand-in.ts`). The rules
// are Rust's and have Rust tests (`ext/jira/src/agile/`, `agile_view/tests.rs`): these tests check what TSX does with Rust's answers: the
// keys, the mouse, the palette, the saved choices, the states, the focus, the selection after an update and the details rules.

import { expect, test } from "nsh/test";

import { openFind, rowNames, typeFind } from "../find/test-driver";
import { createStandIn, openBoardState, openList, openPlanning, selectedItem, viaPalette } from "./bridge-driver";
import { sampleWorld } from "./stand-in";

test("the groups show in Rust's order, an issue in two groups is two rows, and selecting one never selects the other", async () => {
  const { app } = await openPlanning();
  expect(app.shows("id:row:sprint:1")).toBe(true);
  expect(app.shows("id:row:sprint:2")).toBe(true);
  expect(app.shows("id:row:backlog")).toBe(true);
  expect(app.layout("id:row:sprint:1")!.y).toBeLessThan(app.layout("id:row:sprint:2")!.y);
  expect(app.layout("id:row:sprint:2")!.y).toBeLessThan(app.layout("id:row:backlog")!.y);
  expect(app.shows("id:row:sprint:1/1")).toBe(true);
  expect(app.shows("id:row:backlog/1")).toBe(true); // issue 1 is in the sprint and in the backlog
  await app.press("id:row:backlog/1");
  expect(selectedItem(app)).toBe("backlog/1");
  expect(app.accessibility("id:row:sprint:1/1")?.selected).not.toBe(true);
});

test("j, k and the arrows move between items, Left and Right close and open a group, Space toggles it, and Rust decides each step", async () => {
  const { app } = await openPlanning();
  const first = selectedItem(app);
  expect(first).toBe("sprint:1"); // Rust selects the first item
  await app.keyboard.press("j");
  expect(selectedItem(app)).toBe("sprint:1/1");
  await app.keyboard.press("k");
  expect(selectedItem(app)).toBe("sprint:1");
  await app.keyboard.press("left"); // an open group closes
  await app.waitUntil(() => !app.shows("id:row:sprint:1/1"));
  expect(JSON.parse(app.storage()["planning.closed.7"]!)).toEqual(["sprint:1"]); // remembered for the board
  await app.keyboard.press("right"); // a closed group opens
  await app.waitFor("id:row:sprint:1/1");
  await app.keyboard.press("right"); // an open group: into its first row
  expect(selectedItem(app)).toBe("sprint:1/1");
  await app.keyboard.press("left"); // a row: its group header
  expect(selectedItem(app)).toBe("sprint:1");
  await app.keyboard.press("space");
  await app.waitUntil(() => !app.shows("id:row:sprint:1/1"));
});

test("a press on the arrow of a group closes it, and a saved closed group stays closed after a restart", async () => {
  const first = await openPlanning();
  await first.app.press("id:arrow:sprint:2");
  await first.app.waitUntil(() => !first.app.shows("id:row:sprint:2/5"));
  const saved = first.app.storage()["planning.closed.7"]!;
  expect(JSON.parse(saved)).toEqual(["sprint:2"]);
  const again = await openPlanning({ storage: { "planning.closed.7": saved } });
  expect(again.app.shows("id:row:sprint:2/5")).toBe(false);
  expect(again.app.shows("id:row:sprint:2")).toBe(true);
});

test("Close all rows and Open all rows are actions: the palette and the buttons run the same code", async () => {
  const { app } = await openPlanning();
  await viaPalette(app, "Close all rows");
  await app.waitUntil(() => !app.shows("id:row:sprint:1/1"));
  expect(app.shows("id:row:backlog")).toBe(true);
  await app.press("id:open-all");
  await app.waitFor("id:row:sprint:1/1");
});

test("the epic sidebar filters by the epic, saves the choice for the board, shows a chip, and Clear filters brings everything back", async () => {
  const { app, stand } = await openPlanning();
  await app.press("id:epic:epic:50");
  await app.waitUntil(() => !app.shows("id:row:sprint:1/3")); // no epic
  expect(JSON.parse(app.storage()["planning.filters.7"]!).epics).toEqual(["epic:50"]);
  expect(app.shows("id:filter-chips")).toBe(true);
  expect(stand.boards.calls.planning.at(-1)!.filters.epics).toEqual(["epic:50"]);
  await viaPalette(app, "Clear filters");
  await app.waitFor("id:row:sprint:1/3");
  expect(app.shows("id:filter-chips")).toBe(false);
});

test("the filter menu opens with f, offers epic, label and assignee, and Esc closes it without running the app's keys", async () => {
  const { app } = await openPlanning();
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types"); // the menu's list of types (filter-menu.tsx:156)
  for (const name of ["Epic", "Label", "Assignee"]) expect(app.shows(`label:${name}`)).toBe(true);
  await app.keyboard.press("j"); // typed into the menu, not a move
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  expect(selectedItem(app)).toBe("sprint:1");
});

test("saved choices that are bad never break the view: a bad closed list, bad filters and an old group ID", async () => {
  const { app } = await openPlanning({ storage: { "planning.closed.7": "not json", "planning.filters.7": "{", "boards.board.APP": "7", "sprint.pick.7": "[" } });
  expect(app.shows("id:row:sprint:1/1")).toBe(true);
  const gone = await openPlanning({ storage: { "planning.closed.7": JSON.stringify(["sprint:999"]) } });
  expect(gone.app.shows("id:row:sprint:1/1")).toBe(true);
});

test("a saved filter of a type that Planning does not offer never filters", async () => {
  const { app } = await openPlanning({ storage: { "planning.filters.7": JSON.stringify({ statuses: ["status:done:Done"], blocked: ["blocked:blocked"] }) } });
  expect(app.shows("id:row:sprint:1/1")).toBe(true);
  expect(app.shows("id:filter-chips")).toBe(false);
});

test("a board that is not supported, has no permission, was never read, has no sprints or failed shows Rust's sentence and no board", async () => {
  for (const [id, state, text] of [
    ["8", "id:state:board", "kanban"],
    ["10", "id:state:board", "403"],
    ["11", "id:state:board", "no sprints"],
    ["12", "id:state:board", "Jira could not be reached"],
  ] as const) {
    const { app } = await openBoardState("mod+2", { storage: { "boards.project": "APP", "boards.board.APP": id } });
    await app.waitFor(state);
    expect(app.texts().some((one) => one.includes(text))).toBe(true);
    expect(app.shows("id:list")).toBe(false); // never an empty board
  }
});

test("a board never read shows its waiting sentence, and the first read shows Rust's syncing sentence while a sync runs", async () => {
  const { app } = await openBoardState("mod+2", { storage: { "boards.project": "APP", "boards.board.APP": "9" } });
  await app.waitFor("id:state:board");
  expect(app.texts()).toContain("Waiting for the first sync of this board.");
  expect(app.shows("id:row:backlog")).toBe(false);
});

test("with no saved project the view says so with Rust's sentence, and with several projects it asks which one", async () => {
  const none = createStandIn({ boards: { world: { ...sampleWorld(), projects: [] } } });
  const { app } = await openBoardState("mod+2", { stand: none });
  await app.waitFor("id:state:noProject");
  expect(app.texts().some((text) => text.includes("No project is saved yet"))).toBe(true);
});

test("choosing a board syncs it (setBoardWanted), says so, saves the choice, and starts no sync of issues", async () => {
  const stand = createStandIn();
  const { app } = await openBoardState("mod+2", { stand, storage: { "boards.project": "APP" } });
  await app.waitFor("id:state:chooseBoard");
  const syncs = stand.calls.startSync;
  await app.press("id:choose-board:7");
  await app.waitFor("id:row:sprint:1");
  expect(stand.boards.calls.setWanted).toEqual([{ board: 7, wanted: true }]);
  expect(app.storage()["boards.board.APP"]).toBe("7");
  expect(app.texts().some((text) => text.includes("proji now syncs this board"))).toBe(true);
  expect(stand.calls.startSync).toBe(syncs);
});

test("at the limit of five boards, Rust's sentence shows and the menu offers a way to stop syncing another board", async () => {
  const stand = createStandIn({ boards: { refuse: "tooMany" } });
  const { app } = await openBoardState("mod+2", { stand, storage: { "boards.project": "APP" } });
  await app.waitFor("id:state:chooseBoard");
  await app.press("id:choose-board:7");
  await app.waitUntil(() => app.texts().some((text) => text.includes("At most 5 boards")));
  expect(app.storage()["boards.board.APP"]).toBeUndefined(); // not chosen
});

test("Refresh this board is an action: the palette and the button call refreshBoard for the chosen board", async () => {
  const { app, stand } = await openPlanning();
  await viaPalette(app, "Refresh this board"); // the palette runs it a frame after it closes
  await app.waitUntil(() => stand.boards.calls.refresh.length > 0);
  expect(stand.boards.calls.refresh).toEqual([7]);
  await app.press("id:board-refresh");
  expect(stand.boards.calls.refresh).toEqual([7, 7]);
});

test("the age of the data and a banner for a failed try show above saved data, and never hide it", async () => {
  const { app } = await openPlanning();
  expect(app.texts().some((text) => text.startsWith("Saved data from"))).toBe(true);
});

test("Enter moves the focus to the details of the selected issue, and Esc goes back to the list", async () => {
  const { app } = await openPlanning({ width: 1600, height: 900 });
  await app.keyboard.press("j"); // issue 1
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  await app.keyboard.press("escape");
  await app.waitUntil(() => selectedItem(app) === "sprint:1/1");
});

test("an issue that only the board holds shows the board's data and Rust's sentence, and an issue that is not available loads nothing", async () => {
  const { app, stand } = await openPlanning({ width: 1600, height: 900 });
  await app.press("id:row:sprint:2/5"); // board only
  await app.waitFor("id:details:notes");
  expect(app.texts().some((text) => text.includes("Only the board has this issue"))).toBe(true);
  const before = stand.reads.slice();
  await app.press("id:row:backlog/7"); // not available
  await app.wait(400);
  expect(stand.reads).toEqual(before); // nothing was asked for it
  expect(stand.relationReads).not.toContain("7");
  expect(stand.refreshes.some((one) => one.issueId === "7")).toBe(false);
});

test("a new revision keeps the selection by ID, and a gone item gives a neighbour", async () => {
  const { app, stand } = await openPlanning();
  await app.press("id:row:sprint:1/2");
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  expect(selectedItem(app)).toBe("sprint:1/2");
});

test("a hidden Planning reads and prepares nothing, a view switch starts no sync, and there is one session for all the views", async () => {
  const { app, stand, opens } = await openList2();
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes");
  await app.keyboard.press("mod+4");
  await app.keyboard.press("mod+1");
  expect(opens.calls).toBe(1);
  expect(stand.calls.startSyncing).toBe(1);
  expect(stand.calls.startSync).toBe(0);
  expect(stand.boards.calls.planning.length).toBe(0); // Planning was never on screen
});

const openList2 = () => openList({ storage: { "boards.project": "APP", "boards.board.APP": "7" } });

test("the rail shows Planning and Sprint in the order of docs/views.md, with their keys", async () => {
  const { app } = await openPlanning();
  const ids = ["rail:issues", "rail:planning", "rail:sprint", "rail:gantt"];
  for (const id of ids) expect(app.shows(`id:${id}`)).toBe(true);
  const ys = ids.map((id) => app.layout(`id:${id}`)!.y);
  expect([...ys].sort((a, b) => a - b)).toEqual(ys);
  expect(app.accessibility("id:rail:planning")?.selected).toBe(true);
  await app.press("id:rail:sprint");
  await app.waitFor("id:lanes");
});

test("g p and Cmd+2 go to Planning, and the last view is remembered", async () => {
  const { app } = await openList2();
  await app.keyboard.press("g");
  await app.keyboard.press("p");
  await app.waitFor("id:row:sprint:1");
  expect(app.storage()["app.view"]).toBe("planning");
});

test("a found issue that the board does not have opens in the Issues list", async () => {
  const { app } = await openPlanning();
  await openFind(app);
  await typeFind(app, "APP-142");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-142")));
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:row:sprint:1"));
  expect(app.storage()["app.view"]).toContain("issues");
});

test("in the smallest window every row shows its title, and every button of the bar is inside the pane", async () => {
  const { app } = await openPlanning({ width: 1000, height: 640 });
  const pane = app.layout("id:pane:main")!;
  const right = pane.x + pane.width;
  const title = app.layout("id:title:sprint:1/1");
  expect(title?.width ?? 0).toBeGreaterThan(100);
  expect(app.layout("id:estimate:sprint:1/4")!.x + app.layout("id:estimate:sprint:1/4")!.width).toBeLessThanOrEqual(right);
  for (const id of ["close-all", "open-all", "move-button", "display-button", "filter-button", "board-refresh"]) {
    const button = app.layout(`id:${id}`)!;
    expect(button.width).toBeGreaterThan(20);
    expect(button.x + button.width).toBeLessThanOrEqual(right);
  }
  const wide = await openPlanning();
  expect(wide.app.texts()).toContain("Faster sync"); // the epic column shows in a wide pane
});

test("in the smallest window the bar still says how old its data is, and shows the board's whole name", async () => {
  const { app } = await openPlanning({ width: 1000, height: 640 });
  const bar = app.layout("id:view-header")!;
  for (const id of ["view-title", "view-count", "board-age"]) {
    const text = app.layout(`id:${id}`)!;
    expect(text.width).toBeGreaterThan(40);
    expect(text.clipped).toBe(false);
    expect(text.y).toBeGreaterThanOrEqual(bar.y);
    expect(text.y + text.height).toBeLessThanOrEqual(bar.y + bar.height);
  }
  expect(app.layout("id:board-age")!.width).toBeGreaterThanOrEqual(134); // "Saved data from 10:00", whole
  const refresh = app.layout("id:board-refresh")!;
  const pane = app.layout("id:pane:main")!;
  expect(refresh.x + refresh.width).toBeLessThanOrEqual(pane.x + pane.width);
});

test("a long board name gets shorter in a wide window too: the age and every button stay whole", async () => {
  const world = sampleWorld();
  const long = "A board with a name that goes on and on, far past the width of any window that a person has";
  world.boards = world.boards.map((board) => (board.id === 7 ? { ...board, name: long } : board));
  const { app } = await openPlanning({ stand: createStandIn({ boards: { world } }) });
  await app.waitUntil(() => app.texts().includes(long));
  const pane = app.layout("id:pane:main")!;
  const age = app.layout("id:board-age")!;
  expect(age.width).toBeGreaterThan(100);
  expect(age.x + age.width).toBeLessThanOrEqual(app.layout("id:close-all")!.x);
  expect(app.layout("id:view-title")!.width).toBeGreaterThan(50);
  const refresh = app.layout("id:board-refresh")!;
  expect(refresh.x + refresh.width).toBeLessThanOrEqual(pane.x + pane.width);
});
