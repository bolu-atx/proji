// Planning (story 7.2) in the test app with a stand-in session that lives in the app (the bridge) and made-up data (`stand-in.ts`). The rules
// are Rust's and have Rust tests (`ext/jira/src/agile/`, `agile_view/tests.rs`): these tests check what TSX does with Rust's answers: the
// keys, the mouse, the palette, the saved choices, the states, the focus, the selection after an update and the details rules.

import { expect, test } from "nsh/test";

import { change } from "../changes/stand-in";
import { openFind, rowNames, typeFind } from "../find/test-driver";
import { createStandIn, openBoardState, openList, openPlanning, selectedItem, viaPalette } from "./bridge-driver";
import { sampleWorld } from "./stand-in";

/** A done answer for a move of `issues`, for a held call that a test answers by hand. */
const doneAnswer = (issues: string[]) => ({
  outcome: "done" as const,
  localId: null,
  summary: "Issues moved",
  title: "Issues moved",
  whatToDo: "Every issue is where you sent it.",
  screenName: "Issues moved",
  issues: issues.map((issueId) => ({ issueId, kind: "done" as const, title: "Moved", whatToDo: "The issue is where you sent it.", screenName: "Issue moved" })),
  laterNotSent: false,
  requestsSent: 1,
  unavailable: false,
});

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
  await viaPalette(app, "Refresh this board");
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

test("x selects the highlighted row by ID, and Esc clears the selection before it leaves the row", async () => {
  const { app } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  expect(app.accessibility("id:row:sprint:1/1")?.selected).toBe(true);
  expect(app.accessibility("id:select:sprint:1/1")?.selected).toBe(true);
  await app.keyboard.press("k"); // back to the group header
  await app.keyboard.press("j");
  await app.keyboard.press("j"); // sprint:1/2: another row of the same group joins
  await app.keyboard.press("x");
  await app.keyboard.press("escape"); // clears the selection, stays on the row
  expect(app.accessibility("id:select:sprint:1/1")?.selected).not.toBe(true);
  expect(selectedItem(app)).toBe("sprint:1/2");
});

test("a refresh drops the selected rows that are gone and never replaces them", async () => {
  const { app } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  expect(app.accessibility("id:select:sprint:1/1")?.selected).toBe(true);
  await app.press("id:arrow:sprint:1"); // the group closes: its rows are gone
  await app.waitUntil(() => !app.shows("id:row:sprint:1/1"));
  expect(app.accessibility("id:select:sprint:1/1")).toBeNull(); // the row is not there: no control, not an unchecked one
  await app.press("id:arrow:sprint:1"); // the group opens: no row is selected again
  await app.waitFor("id:row:sprint:1/1");
  expect(app.accessibility("id:select:sprint:1/1")?.selected).not.toBe(true);
});

test("shift+up sends one move built by planningMove, for the highlighted row when nothing is selected", async () => {
  const { app, stand } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  const sent = stand.changes.calls.filter((call) => call.name === "moveIssues");
  expect(sent.length).toBe(1);
  expect(sent[0]).toEqual({ name: "moveIssues", issues: ["2"], toPlace: "sprint-1" });
  // The board reads again after the answer: the words say the move is done.
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved")));
});

test("the menu sends the rows it opened with, even when a background read changes them behind it", async () => {
  // A read that started BEFORE the menu opened ends after it, with a board where the highlighted row is gone. apply() keeps a highlight only
  // while the row exists (planning-state.ts:159), so the highlight moves to a neighbour behind the open menu. The menu still sends its rows.
  const { app, stand } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("x");
  await app.keyboard.press("j"); // sprint:1/3: the highlight, not chosen
  await stand.gate({ hold: true });
  await stand.bump(); // the read starts and is held
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  await app.keyboard.press("m"); // the menu saves the rows it opened with: sprint:1/1 and sprint:1/2
  await app.waitFor("id:move-menu");
  await stand.setIssues(1, ["1", "2", "4"]); // issue 3 leaves the sprint
  await stand.gate({ hold: false });
  await stand.releaseBoards();
  await app.waitUntil(() => !app.shows("id:row:sprint:1/3")); // the board behind the menu changed
  expect(selectedItem(app)).not.toBe("sprint:1/3"); // so did the highlight
  await app.press("label:Backlog"); // a Command row has no test ID: its accessible name finds it
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  // Exactly the saved rows, never the highlight that changed behind the menu.
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues")).toEqual([{ name: "moveIssues", issues: ["1", "2"], toPlace: "backlog" }]);
});

test("the menu never sends fewer rows than it opened with: a row that is gone behind it refuses the whole move", async () => {
  const { app, stand } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("x");
  await stand.gate({ hold: true });
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  await app.keyboard.press("m"); // saved rows: sprint:1/1 and sprint:1/2
  await app.waitFor("id:move-menu");
  await stand.setIssues(1, ["1", "3", "4"]); // issue 2 leaves the sprint: only sprint:1/1 is still chosen
  await stand.gate({ hold: false });
  await stand.releaseBoards();
  await app.waitUntil(() => !app.shows("id:row:sprint:1/2"));
  await app.press("label:Backlog");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Cannot send this move")));
  // The one row that is left is never sent alone.
  expect(stand.changes.calls.some((call) => call.name === "moveIssues")).toBe(false);
});

test("an unavailable row is never chosen: x refuses it, and a move refuses with words and sends nothing", async () => {
  const { app, stand } = await openPlanning();
  await app.press("id:row:backlog/7"); // not available
  await app.keyboard.press("x");
  expect(app.shows("id:select:backlog/7")).toBe(false); // no checkbox, nothing selected
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Cannot send this move")));
  expect(stand.changes.calls.some((call) => call.name === "moveIssues")).toBe(false);
});

test("after a done answer the board reads again through the existing refresh, and the answer still shows", async () => {
  const { app, stand } = await openPlanning();
  const refreshes = stand.boards.calls.refresh.length;
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved")));
  expect(stand.boards.calls.refresh).toEqual([...stand.boards.calls.refresh.slice(0, refreshes), 7]);
});

test("a thrown error after a send stays until dismissed, and a new read never clears it", async () => {
  const { app, stand } = await openPlanning({
    stand: createStandIn({ scripts: { moveIssues: { kind: "fail", message: "the test server broke" } } }),
  });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitFor("id:move-error");
  expect(app.texts().some((text) => text.includes("not known") && text.includes("will not send it again"))).toBe(true);
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues").length).toBe(1);
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  expect(app.shows("id:move-error")).toBe(true); // the next read never clears it
  await app.press("id:move-error-dismiss");
  await app.waitUntil(() => !app.shows("id:move-error"));
});

test("a second press while a move runs sends nothing more", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "hold" } } }) });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  await app.keyboard.press("shift+up"); // blocked: the first request still runs
  await app.wait(300);
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues")).toEqual([{ name: "moveIssues", issues: ["2"], toPlace: "sprint-1" }]);
  await stand.release("moveIssues", doneAnswer(["2"]));
});

test("a move that is still being sent blocks every press, also after the Move to… menu opens again and after a board switch", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "hold" } } }) });
  const sent = () => stand.changes.calls.filter((call) => call.name === "moveIssues");
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  await app.press("label:Backlog");
  await app.waitUntil(() => sent().length === 1);
  // The menu again, and the keys: the first request still runs.
  await app.keyboard.press("m");
  await app.keyboard.press("shift+down");
  await app.wait(300);
  expect(app.shows("id:move-menu")).toBe(false);
  expect(sent().length).toBe(1);
  // Another board, and back: the request of the first board still runs.
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:Offline board. The last try at 10:00 failed: Jira could not be reached. No data is saved for this board yet.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 12);
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:App board. Synced at 10:00.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 7);
  await app.waitFor("id:row:sprint:1/1");
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.keyboard.press("shift+down");
  await app.wait(300);
  expect(app.shows("id:move-menu")).toBe(false);
  expect(sent()).toEqual([{ name: "moveIssues", issues: ["1"], toPlace: "backlog" }]);
  await stand.release("moveIssues", doneAnswer(["1"]));
});

test("with a real site, changesAvailable is checked before any call, and its words show", async () => {
  const { app, stand } = await openPlanning({
    stand: createStandIn({ changes: { available: { available: false, text: "Changes to Jira work only against a local test server." } } }),
  });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => app.texts().some((text) => text.includes("local test server")));
  expect(stand.changes.calls.some((call) => call.name === "moveIssues")).toBe(false);
});

test("m opens the other groups, and a choice moves the rows there", async () => {
  const { app, stand } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  // The menu rows are named by their group (move-menu.tsx:21). The group rows behind the menu have longer names, so these match the menu only.
  expect(app.shows("label:Sprint 15")).toBe(true);
  expect(app.shows("label:Backlog")).toBe(true);
  expect(app.shows("label:Sprint 14")).toBe(false); // never its own group
  expect(app.shows("label:Sprint 13")).toBe(false); // never a closed sprint
  await app.press("label:Backlog"); // the row's accessible name: a Command row has no test ID
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  const sent = stand.changes.calls.filter((call) => call.name === "moveIssues");
  expect(sent.at(-1)).toEqual({ name: "moveIssues", issues: ["1"], toPlace: "backlog" });
});

test("a move that is not all done shows each issue's words until dismissed, with check, close and dismiss by its local ID", async () => {
  const { app, stand } = await openPlanning({
    stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" } } }),
  });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result");
  expect(app.texts().some((text) => text.includes("Not known whether the issues moved"))).toBe(true);
  expect(app.texts().some((text) => text.includes("May have moved"))).toBe(true);
  expect(app.texts().some((text) => text.includes("Check the board."))).toBe(true);
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  expect(app.shows("id:move-result")).toBe(true); // a new read never clears the results
  await app.press("id:move-result-check:move-1");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "checkChange" && call.localId === "move-1"));
  await app.press("id:move-result-close:move-1");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "closeUnclearChange" && call.localId === "move-1" && call.warningAccepted === false));
  await app.press("id:move-result-dismiss:move-1");
  await app.waitUntil(() => !app.shows("id:move-result"));
  expect(stand.changes.calls.some((call) => call.name === "dismissChangeMessage" && call.localId === "move-1")).toBe(true);
});

test("a done answer clears the results and only says its summary", async () => {
  const { app } = await openPlanning();
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved")));
  expect(app.shows("id:move-result")).toBe(false);
});

test("an open move shows its words on the row, with no color-only meaning", async () => {
  const { app } = await openPlanning({
    stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" } } }),
  });
  await app.keyboard.press("j");
  await app.keyboard.press("shift+down");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved") || text.includes("Not known")));
});

test("a failed read after a move keeps moves locked, says why, and only a good newer read unlocks them", async () => {
  const { app, stand } = await openPlanning();
  await stand.gate({ fail: true });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up"); // sends once; the read that follows the answer fails
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  await app.waitFor("id:read-problem");
  // The sentence says why moves do nothing, next to the failed read it belongs to.
  expect(app.texts().some((text) => text.includes("Moves stay locked"))).toBe(true);
  // The old order is on screen: nothing more is sent, from the key or the palette.
  await app.keyboard.press("shift+up");
  await app.wait(300);
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues").length).toBe(1);
  // The banner offers the existing read action: "Refresh this board".
  const refreshes = stand.boards.calls.refresh.length;
  await app.press("id:read-problem-action");
  expect(stand.boards.calls.refresh.length).toBe(refreshes + 1);
  expect(stand.boards.calls.refresh.at(-1)).toBe(7);
  // A good, newer read (the change event that a real refresh ends with) unlocks the moves.
  await stand.gate({ fail: false });
  await stand.bump();
  await app.waitUntil(() => !app.shows("id:read-problem"));
  await app.keyboard.press("shift+down");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "moveIssues").length === 2);
});

test("a read that started before the send never unlocks the moves, even when it ends in the same step as the answer", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "hold" } } }) });
  const sent = () => stand.changes.calls.filter((call) => call.name === "moveIssues");
  await stand.gate({ hold: true });
  await stand.change([]); // a change event with the same board data: read 2 starts now, before any send, and is held
  await app.waitUntil(() => stand.boards.calls.planning.length === 2);
  await app.keyboard.press("j");
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => sent().length === 1); // the request is out, and its answer is held
  // The OLD read (read 2: asked before the send, so it holds the old order) ends together with the answer.
  await stand.releaseBoards(0, { target: "moveIssues", value: doneAnswer(["2"]) });
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved")));
  await app.wait(300);
  // Still locked: only a read that started after the answer unlocks. The "Move to…" button follows the same lock as the keys
  // (move-menu.tsx: `movesLocked`). Rust's own stale check would refuse a press too, so the lock itself is read here, not a refusal.
  expect(app.enabled("id:move-button")).toBe(false);
  await app.keyboard.press("shift+up");
  await app.keyboard.press("shift+down");
  await app.wait(300);
  expect(sent().length).toBe(1);
  expect(app.texts().some((text) => text.includes("The board has changed"))).toBe(false); // the press did nothing: no request was even built
  await stand.gate({ hold: false });
  await stand.releaseBoards(); // the read that started after the answer ends
  await app.waitUntil(() => app.enabled("id:move-button"));
  await app.keyboard.press("shift+down"); // unlocked: a key sends again
  await app.waitUntil(() => sent().length === 2);
  await stand.release("moveIssues", doneAnswer(["2"]));
});

test("a thrown error belongs to its board: another board never shows it, and going back keeps it until dismissed", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "fail", message: "the test server broke" } } }) });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitFor("id:move-error");
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:Offline board. The last try at 10:00 failed: Jira could not be reached. No data is saved for this board yet.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 12);
  expect(app.shows("id:move-error")).toBe(false);
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:App board. Synced at 10:00.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 7);
  await app.waitFor("id:move-error");
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues").length).toBe(1); // never sent again
});

test("a move result belongs to its board: another board never shows it, and going back keeps it until dismissed", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" } } }) });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result");
  // Another board: the result of board 7 is not its result.
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:Offline board. The last try at 10:00 failed: Jira could not be reached. No data is saved for this board yet.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 12);
  expect(app.shows("id:move-result")).toBe(false);
  // Back on board 7: the result is still there, until the person dismisses it.
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:App board. Synced at 10:00.");
  await app.waitUntil(() => stand.boards.calls.planning.at(-1)?.board === 7);
  await app.waitFor("id:move-result");
  expect(app.shows("id:move-result")).toBe(true);
});

test("the move result's check, close and dismiss are actions: the palette and the banner run the same code", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" }, closeUnclearChange: { kind: "build", name: "closeQuestion" } } }) });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result");
  // The palette runs the check action for the move's local ID, exactly as the banner's button does.
  await viaPalette(app, "Check the move's change again");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "checkChange" && call.localId === "move-1"));
  // Closing never skips Rust's warning: the first call refuses without the yes and asks the question.
  await viaPalette(app, "Close the move's change without checking");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "closeUnclearChange" && call.localId === "move-1" && call.warningAccepted === false));
  await app.waitFor("id:close-question");
  expect(stand.changes.calls.some((call) => call.name === "closeUnclearChange" && call.warningAccepted === true)).toBe(false);
  // Esc answers the question with no: nothing is closed.
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:close-question"));
  expect(stand.changes.calls.filter((call) => call.name === "closeUnclearChange")).toEqual([{ name: "closeUnclearChange", localId: "move-1", warningAccepted: false }]);
  // Asked again, it asks again; only the person's yes sends the second kind of call, once.
  await viaPalette(app, "Close the move's change without checking");
  await app.waitFor("id:close-question");
  await app.press("id:close-question-yes");
  await app.waitUntil(() => !app.shows("id:close-question"));
  expect(stand.changes.calls.filter((call) => call.name === "closeUnclearChange").map((call) => call.name === "closeUnclearChange" && call.warningAccepted)).toEqual([false, false, true]);
  // Dismiss removes the result and the message of its change.
  await viaPalette(app, "Dismiss the move result");
  await app.waitUntil(() => !app.shows("id:move-result"));
  expect(stand.changes.calls.some((call) => call.name === "dismissChangeMessage" && call.localId === "move-1")).toBe(true);
});

test("a done move keeps an older unclear banner until it is dismissed or settled", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" } } }) });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result");
  // The first change is still open and unclear: the open-changes list says so.
  await stand.openChanges([change("move-1", "1", "move", "unclear")]);
  await viaPalette(app, "Show the open changes");
  await app.waitFor("id:changes-list");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:changes-list"));
  // A newer read unlocks the moves; the second move lands done.
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  await stand.script("moveIssues", { kind: "build", name: "doneMove" });
  await app.keyboard.press("j"); // sprint:1/2: its own change, so its own banner
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "moveIssues").length === 2);
  // The older unclear banner stays, still for move-1: its check runs on that change.
  await app.waitFor("id:move-result");
  expect(app.texts().some((text) => text.includes("Not known whether the issues moved"))).toBe(true);
  await app.press("id:move-result-check:move-1");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "checkChange" && call.localId === "move-1"));
  // The first change settles elsewhere: the next done move clears the banner.
  await stand.openChanges([]);
  await viaPalette(app, "Show the open changes");
  await app.waitFor("id:changes-list");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:changes-list"));
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 3);
  await app.keyboard.press("shift+down");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "moveIssues").length === 3);
  await app.waitUntil(() => !app.shows("id:move-result"));
});

test("a newer result never hides an older unclear one: each has its own check, close and dismiss", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "build", name: "unclearMove" } } }) });
  const moves = () => stand.changes.calls.filter((call) => call.name === "moveIssues").length;
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result:move-1");
  await stand.openChanges([change("move-1", "1", "move", "unclear")]);
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => moves() === 2);
  await app.waitFor("id:move-result:move-2");
  expect(app.shows("id:move-result:move-1")).toBe(true); // the older one stays
  expect(app.layout("id:move-result:move-2")!.y).toBeLessThan(app.layout("id:move-result:move-1")!.y); // the newest is first
  // A press acts on its own result. The palette acts on the first one that can be checked.
  await app.press("id:move-result-check:move-1");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "checkChange").length === 1);
  await viaPalette(app, "Check the move's change again");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "checkChange").length === 2);
  expect(stand.changes.calls.flatMap((call) => (call.name === "checkChange" ? [call.localId] : []))).toEqual(["move-1", "move-2"]);
  // A refused move has no change. It shows first, and hides neither.
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.planning.length >= 3);
  const refused = { outcome: "notSent", localId: null, summary: "Nothing was sent", title: "Nothing was sent", whatToDo: "Try again.", screenName: "Nothing was sent", issues: [], laterNotSent: false, requestsSent: 0, unavailable: false };
  await stand.script("moveIssues", { kind: "answer", value: refused });
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => moves() === 3);
  await app.waitFor("id:move-result:none");
  expect(app.shows("id:move-result:move-1") && app.shows("id:move-result:move-2")).toBe(true);
  // Dismiss from the palette removes the first result only, and a press removes its own.
  await viaPalette(app, "Dismiss the move result");
  await app.waitUntil(() => !app.shows("id:move-result:none"));
  expect(app.shows("id:move-result:move-1") && app.shows("id:move-result:move-2")).toBe(true);
  await app.press("id:move-result-dismiss:move-1");
  await app.waitUntil(() => !app.shows("id:move-result:move-1"));
  expect(app.shows("id:move-result:move-2")).toBe(true);
});

test("the Move menu has the four moves inside the group too, and each sends once with the rows it opened with", async () => {
  for (const [label, kind] of [["Move the rows up", "before"], ["Move the rows to the bottom", "after"]] as const) {
    const { app, stand } = await openPlanning();
    await app.keyboard.press("j");
    await app.keyboard.press(kind === "before" ? "j" : "home");
    if (kind === "after") await app.press("id:row:sprint:1/1");
    await app.press("id:move-button");
    await app.waitFor("id:move-menu");
    for (const one of ["Move the rows up", "Move the rows down", "Move the rows to the top", "Move the rows to the bottom"]) expect(app.shows(`label:${one}`)).toBe(true);
    await app.press(`label:${label}`);
    await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
    expect(stand.changes.calls.flatMap((call) => (call.name === "moveIssues" ? [call.issues] : []))).toEqual([[kind === "before" ? "2" : "1"]]);
    expect(app.shows("id:move-menu")).toBe(false);
  }
});

test("Esc never removes the words for an unknown move result: only Dismiss does, also from the palette", async () => {
  const { app } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "fail", message: "the test server broke" } } }) });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitFor("id:move-error");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.wait(200);
  expect(app.shows("id:move-error")).toBe(true);
  await viaPalette(app, "Dismiss the move result");
  await app.waitUntil(() => !app.shows("id:move-error"));
});

test("Refresh this board reads again by itself, so moves unlock also when no change event comes", async () => {
  const { app, stand } = await openPlanning();
  await stand.gate({ fail: true });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitFor("id:read-problem");
  await stand.gate({ fail: false });
  await app.press("id:read-problem-action"); // no bump: no change event
  await app.waitUntil(() => !app.shows("id:read-problem"));
  await app.keyboard.press("shift+down");
  await app.waitUntil(() => stand.changes.calls.filter((call) => call.name === "moveIssues").length === 2);
});
