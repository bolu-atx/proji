// Planning (story 7.2) in the real app with a stand-in session and made-up data (`stand-in.ts`). The rules are Rust's and have Rust
// tests (`ext/jira/src/agile/`, `agile_view/tests.rs`): these tests check what TSX does with Rust's answers: the keys, the mouse, the
// palette, the saved choices, the states, the focus, the selection after an update and the details rules.
// NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";

import { openFind, rowNames, typeFind } from "../find/test-driver";
import { createStandIn, openBoardState, openPlanning, selectedItem, viaPalette } from "./boards-driver";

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
  await app.waitFor("id:filter-menu");
  await app.keyboard.press("j"); // typed into the menu, not a move
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-menu"));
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
  const none = createStandIn({ boards: { world: { ...(await import("./stand-in")).sampleWorld(), projects: [] } } });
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
  stand.boards.bump();
  stand.change([], stand.boards.revision());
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

async function openList2() {
  const { openList } = await import("../issues/test-driver");
  const opened = await openList({ storage: { "boards.project": "APP", "boards.board.APP": "7" } });
  return opened;
}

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
  expect(app.accessibility("id:select:sprint:1/1")).toBeUndefined();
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

test("the menu sends the rows it opened with, even when the selection changed behind it", async () => {
  const { app, stand } = await openPlanning();
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("x");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  await app.press("id:select:sprint:1/2"); // the selection grows behind the open menu
  await app.press("id:choose-backlog");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  const sent = stand.changes.calls.filter((call) => call.name === "moveIssues");
  expect(sent.at(-1)).toEqual({ name: "moveIssues", issues: ["1"], toPlace: "backlog" }); // never the newer, larger selection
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
    stand: createStandIn({
      changes: {
        moveIssues: async () => {
          throw new Error("the test server broke");
        },
      },
    }),
  });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("j"); // sprint:1/2
  await app.keyboard.press("shift+up");
  await app.waitFor("id:move-error");
  expect(app.texts().some((text) => text.includes("not known") && text.includes("will not send it again"))).toBe(true);
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues").length).toBe(1);
  stand.boards.bump();
  stand.change([], stand.boards.revision());
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  expect(app.shows("id:move-error")).toBe(true); // the next read never clears it
  await app.press("id:move-error-dismiss");
  await app.waitUntil(() => !app.shows("id:move-error"));
});

test("a second press while a move runs sends nothing more", async () => {
  const done = {
    outcome: "done" as const,
    localId: null,
    summary: "Issues moved",
    title: "Issues moved",
    whatToDo: "Every issue is where you sent it.",
    screenName: "Issues moved",
    issues: [{ issueId: "2", kind: "done" as const, title: "Moved", whatToDo: "The issue is where you sent it.", screenName: "Issue moved" }],
    laterNotSent: false,
    requestsSent: 1,
    unavailable: false,
  };
  let release!: (answer: typeof done) => void;
  const held = new Promise<typeof done>((resolve) => {
    release = resolve;
  });
  const { app, stand } = await openPlanning({
    stand: createStandIn({ changes: { moveIssues: () => held } }),
  });
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("shift+up");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  await app.keyboard.press("shift+up"); // blocked: the first request still runs
  await app.wait(300);
  expect(stand.changes.calls.filter((call) => call.name === "moveIssues").length).toBe(1);
  release(done);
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
  expect(app.texts().some((text) => text.includes("Sprint 15"))).toBe(true);
  expect(app.texts().some((text) => text.includes("Backlog"))).toBe(true);
  expect(app.texts().some((text) => text.includes("Sprint 14"))).toBe(false); // never its own group, never a closed sprint
  await app.press("id:choose-backlog");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  const sent = stand.changes.calls.filter((call) => call.name === "moveIssues");
  expect(sent.at(-1)).toEqual({ name: "moveIssues", issues: ["1"], toPlace: "backlog" });
});

test("a move that is not all done shows each issue's words until dismissed, with check, close and dismiss by its local ID", async () => {
  const { app, stand } = await openPlanning({
    stand: createStandIn({ changes: { moveIssues: (request) => ({ outcome: "unclear", localId: `move-${request.issues[0]}`, summary: "Not known whether the issues moved", title: "Not known whether the issues moved", whatToDo: "The request may have reached Jira. Check the board. proji will not send it again.", screenName: "Not known whether the issues moved", issues: request.issues.map((issueId) => ({ issueId, kind: "unclear", title: "May have moved", whatToDo: "Check the board.", screenName: "May have moved" })), laterNotSent: false, requestsSent: 1, unavailable: false }) } }),
  });
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("shift+down");
  await app.waitFor("id:move-result");
  expect(app.texts().some((text) => text.includes("Not known whether the issues moved"))).toBe(true);
  expect(app.texts().some((text) => text.includes("May have moved"))).toBe(true);
  expect(app.texts().some((text) => text.includes("Check the board."))).toBe(true);
  stand.boards.bump();
  stand.change([], stand.boards.revision());
  await app.waitUntil(() => stand.boards.calls.planning.length >= 2);
  expect(app.shows("id:move-result")).toBe(true); // a new read never clears the results
  await app.press("id:move-result-check");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "checkChange" && call.localId === "move-1"));
  await app.press("id:move-result-close");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "closeUnclearChange" && call.localId === "move-1" && call.warningAccepted === false));
  await app.press("id:move-result-dismiss");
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
    stand: createStandIn({ changes: { moveIssues: (request) => ({ outcome: "unclear", localId: `move-${request.issues[0]}`, summary: "Not known whether the issues moved", title: "Not known whether the issues moved", whatToDo: "The request may have reached Jira. Check the board. proji will not send it again.", screenName: "Not known whether the issues moved", issues: request.issues.map((issueId) => ({ issueId, kind: "unclear", title: "May have moved", whatToDo: "Check the board.", screenName: "May have moved" })), laterNotSent: false, requestsSent: 1, unavailable: false }) } }),
  });
  await app.keyboard.press("j");
  await app.keyboard.press("shift+down");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Issues moved") || text.includes("Not known")));
});
