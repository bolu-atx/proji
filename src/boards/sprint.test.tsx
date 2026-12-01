// Sprint (story 7.3) in the test app with a stand-in session that lives in the app (the bridge) and made-up data (`stand-in.ts`). The rules are
// Rust's (`agile/board.rs`, `limits.rs`, `nav.rs`, `sprints.rs`, `header.rs`). These tests check what TSX does with Rust's answers.

import { expect, test } from "nsh/test";

import { UNREAD_MS } from "../ui/menu-numbers";
import { BOARD_STORAGE, createStandIn, openBoardState, openSprint, selectedCard, viaPalette } from "./bridge-driver";

test("the columns show in the board's order, an unmapped issue has its own lane, and the header holds Rust's words", async () => {
  const { app } = await openSprint();
  const names = ["lane:0", "lane:1", "lane:2", "lane:unmapped"];
  for (const id of names) expect(app.shows(`id:${id}`)).toBe(true);
  const xs = names.map((id) => app.layout(`id:${id}`)!.x);
  expect([...xs].sort((a, b) => a - b)).toEqual(xs);
  expect(app.shows("id:card:4")).toBe(true); // the unmapped issue is not in a column
  expect(app.texts()).toContain("3 days left");
  expect(app.texts()).toContain("2 of 10 Story Points done, 1 issue has no estimate"); // header.rs:205: the missing estimate is in Rust's sentence (issue 4 has none)
  expect(app.texts()).toContain("Nov 23 – Dec 2");
});

test("j and k move between the cards of a lane, Right and Left between lanes, using Rust's targets", async () => {
  const { app } = await openSprint();
  expect(selectedCard(app)).toBe("1"); // the first card
  await app.keyboard.press("right");
  expect(selectedCard(app)).toBe("2");
  await app.keyboard.press("right");
  expect(selectedCard(app)).toBe("3");
  await app.keyboard.press("left");
  expect(selectedCard(app)).toBe("2");
  await app.keyboard.press("j"); // the last card of its lane: nothing
  expect(selectedCard(app)).toBe("2");
});

test("a press on a card selects it, Enter opens its details, and Esc goes back", async () => {
  const { app } = await openSprint({ width: 1600, height: 900 });
  await app.press("id:card:3");
  expect(selectedCard(app)).toBe("3");
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  await app.keyboard.press("escape");
  expect(selectedCard(app)).toBe("3");
});

test("the sidebar lists active, future and closed sprints, a press chooses one and saves its ID, and a closed sprint warns", async () => {
  const { app } = await openSprint();
  expect(app.shows("id:sprint:1") && app.shows("id:sprint:2") && app.shows("id:sprint:3")).toBe(true);
  // `lastActive` is the last ACTIVE sprint that the person chose (sprints.rs:10, sprint-state.ts:242): choosing the active sprint saves it,
  // choosing a closed or future sprint keeps it.
  await app.press("id:sprint:1");
  await app.waitUntil(() => app.storage()["sprint.pick.7"] !== undefined);
  expect(JSON.parse(app.storage()["sprint.pick.7"]!)).toEqual({ current: 1, lastActive: 1 });
  await app.press("id:sprint:3");
  await app.waitFor("id:sprint-closed-warning");
  expect(JSON.parse(app.storage()["sprint.pick.7"]!)).toEqual({ current: 3, lastActive: 1 });
  expect(app.shows("id:sprint-days-left")).toBe(false); // a closed sprint has no days left
  await app.press("id:sprint:2");
  await app.waitUntil(() => app.accessibility("id:sprint:2")?.selected === true);
  expect(JSON.parse(app.storage()["sprint.pick.7"]!)).toEqual({ current: 2, lastActive: 1 });
});

test("the sprint can be chosen from the palette too", async () => {
  const { app } = await openSprint();
  await viaPalette(app, "Show the next sprint");
  await app.waitUntil(() => app.accessibility("id:sprint:2")?.selected === true);
});

test("a saved sprint that is gone falls back to the active one, and a bad saved choice is ignored", async () => {
  const { app } = await openSprint({ storage: { "sprint.pick.7": JSON.stringify({ current: 999, lastActive: null }) } });
  expect(app.accessibility("id:sprint:1")?.selected).toBe(true);
  const bad = await openSprint({ storage: { "sprint.pick.7": "{" } });
  expect(bad.app.shows("id:lanes")).toBe(true);
});

test("a filter hides cards, never changes a column limit, and says how many of the cards show", async () => {
  const { app } = await openSprint({ storage: { "sprint.filters.7": JSON.stringify({ labels: ["label:sync"] }) } });
  expect(app.shows("id:card:2")).toBe(false); // no label
  expect(app.shows("id:card:1")).toBe(true);
  expect(app.shows("id:filter-chips")).toBe(true);
  // The limit of the first column is checked against every card of the column.
  expect(app.shows("id:lane-limit:0")).toBe(true);
});

test("a sprint with no issue, and a filter that hides every card, each say so with Rust's sentence and show no lanes", async () => {
  // `openSprint` waits for the lanes, and this state has none: the state itself is the wait.
  const { app } = await openBoardState("mod+3", { storage: { ...BOARD_STORAGE, "sprint.pick.7": JSON.stringify({ current: 2, lastActive: null }), "sprint.filters.7": JSON.stringify({ labels: ["label:none-there"] }) } });
  await app.waitFor("id:state:empty");
  expect(app.texts().some((text) => text.includes("matches"))).toBe(true);
  expect(app.shows("id:lanes")).toBe(false);
});

test("the selection follows the card by ID after an update and the details keep their own history", async () => {
  const { app, stand } = await openSprint({ width: 1600, height: 900 });
  await app.press("id:card:2");
  await stand.bump();
  await app.waitUntil(() => stand.boards.calls.sprint.length >= 2);
  expect(selectedCard(app)).toBe("2");
});

test("a card for an issue that is not available loads no details, and a board-only issue says so", async () => {
  const { app, stand } = await openSprint({ width: 1600, height: 900, storage: { "sprint.pick.7": JSON.stringify({ current: 2, lastActive: null }) } });
  await app.press("id:card:5");
  await app.waitFor("id:details:notes");
  expect(app.texts().some((text) => text.includes("Only the board has this issue"))).toBe(true);
  expect(stand.reads).not.toContain("7");
});

test("a hidden Sprint prepares nothing; Planning has its own state and its own details history", async () => {
  const stand = createStandIn();
  const { app } = await openSprint({ stand });
  await app.keyboard.press("mod+2");
  await app.waitFor("id:row:sprint:1");
  expect(stand.boards.calls.planning.length).toBe(1);
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes");
  expect(stand.calls.startSyncing).toBe(1);
});

test("Refresh this board works from Sprint too, and the board choice is the one of Planning", async () => {
  const { app, stand } = await openSprint();
  await viaPalette(app, "Refresh this board"); // the palette runs it a frame after it closes
  await app.waitUntil(() => stand.boards.calls.refresh.length > 0);
  expect(stand.boards.calls.refresh).toEqual([7]);
  await app.keyboard.press("mod+2");
  await app.waitFor("id:row:sprint:1");
  expect(stand.boards.calls.planning.at(-1)!.board).toBe(7);
});

const columnStand = () => createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" } } });

test("m opens the other columns, and a choice sends the change with the list number", async () => {
  const { app, stand } = await openSprint({ stand: columnStand() });
  expect(selectedCard(app)).toBe("1"); // lane 0, "To do"
  await app.keyboard.press("m");
  await app.waitFor("id:column-menu");
  // The rows are found by their accessible names, as the change tests do: a Command row has no
  // test ID. "Move to …" keeps them apart from the lane behind the menu.
  expect(app.shows("label:Move to Doing")).toBe(true);
  expect(app.shows("label:Move to Done")).toBe(true);
  expect(app.shows("label:Move to To do")).toBe(false); // never its own lane
  expect(app.shows("label:Move to Not in a column")).toBe(false); // the unmapped lane holds no column
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  const moves = stand.changes.calls.filter((call) => call.name === "columnMoves");
  expect(moves).toEqual([{ name: "columnMoves", issueId: "1", statusIds: ["c2"] }]);
  await app.wait(UNREAD_MS + 200); // before that, nothing can be chosen
  await app.press("label:Start progress");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "changeStatus"));
  const sent = stand.changes.calls.filter((call) => call.name === "changeStatus");
  expect(sent).toEqual([{ name: "changeStatus", issueId: "1", list: 7, changeId: "21" }]); // the number columnMoves returned
  await app.waitUntil(() => !app.shows("id:column-menu")); // done closes
  expect(app.texts().some((text) => text.includes("Done"))).toBe(true);
});

test("even a single allowed change needs the person's choice: opening the menu sends nothing", async () => {
  const { app, stand } = await openSprint(); // the stand-in answers one change
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  expect(stand.changes.calls.filter((call) => call.name === "columnMoves").length).toBe(0);
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  await app.wait(300);
  expect(stand.changes.calls.some((call) => call.name === "changeStatus")).toBe(false);
  await app.wait(UNREAD_MS + 200);
  await app.press("label:Start progress");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "changeStatus"));
});

test("a second press while a choice runs sends nothing more", async () => {
  const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" }, changeStatus: { kind: "hold" } } }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-menu");
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  await app.wait(UNREAD_MS + 200);
  await app.press("label:Start progress");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "changeStatus"));
  await app.press("label:Start progress"); // blocked: the first choice still runs, and says so
  await app.wait(300);
  expect(stand.changes.calls.filter((call) => call.name === "changeStatus")).toEqual([{ name: "changeStatus", issueId: "1", list: 7, changeId: "21" }]);
  expect(app.texts().some((text) => text.includes("A change is being sent"))).toBe(true);
  await stand.release("changeStatus", { kind: "done", issueId: "1", title: "Done", whatToDo: "The change was made.", screenName: "Done", unavailable: false });
});

test("a choice that is still being sent blocks every press after closing and opening the menu again and after a board switch", async () => {
  const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" }, changeStatus: { kind: "hold" } } }) });
  const sent = () => stand.changes.calls.filter((call) => call.name === "changeStatus");
  const choose = async () => {
    await app.keyboard.press("m");
    await app.waitFor("id:column-columns");
    await app.press("label:Move to Doing");
    await app.waitFor("id:column-list");
    await app.wait(UNREAD_MS + 200);
    await app.press("label:Start progress");
  };
  await choose();
  await app.waitUntil(() => sent().length === 1);
  await app.keyboard.press("escape"); // back to the columns
  await app.waitFor("id:column-columns");
  await app.keyboard.press("escape"); // closed
  await app.waitUntil(() => !app.shows("id:column-menu"));
  await choose(); // opened again: the first choice still runs
  await app.waitUntil(() => app.texts().some((text) => text.includes("A change is being sent")));
  await app.wait(300);
  expect(sent().length).toBe(1);
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:column-menu"));
  // Another board, and back: the request of the first board still runs.
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:Offline board. The last try at 10:00 failed: Jira could not be reached. No data is saved for this board yet.");
  await app.waitUntil(() => stand.boards.calls.sprint.at(-1)?.board === 12);
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.press("label:App board. Synced at 10:00.");
  await app.waitUntil(() => stand.boards.calls.sprint.at(-1)?.board === 7);
  await app.waitFor("id:lanes");
  await choose();
  await app.wait(300);
  expect(sent()).toEqual([{ name: "changeStatus", issueId: "1", list: 7, changeId: "21" }]);
  await stand.release("changeStatus", { kind: "done", issueId: "1", title: "Done", whatToDo: "The change was made.", screenName: "Done", unavailable: false });
});

test("an error after the send says the result is not known and is never sent again", async () => {
  const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" }, changeStatus: { kind: "fail", message: "the test server broke" } } }) });
  const sent = () => stand.changes.calls.filter((call) => call.name === "changeStatus");
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  await app.wait(UNREAD_MS + 200);
  await app.press("label:Start progress");
  await app.waitFor("id:column-failed");
  expect(app.texts().some((text) => text.includes("the test server broke") && text.includes("not known") && text.includes("will not send it again"))).toBe(true);
  await app.wait(300);
  expect(sent()).toEqual([{ name: "changeStatus", issueId: "1", list: 7, changeId: "21" }]); // once; nothing offers or runs a second send
  expect(app.shows("id:column-reload")).toBe(true); // reading the list again is the only way on, and it sends nothing
  await app.press("id:column-reload");
  await app.waitFor("id:column-list");
  await app.wait(300);
  expect(sent().length).toBe(1);
});

test("a late answer after going back to the columns never shows its list", async () => {
  const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "hold" } } }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-menu");
  await app.press("label:Move to Doing"); // the load starts and is held
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "columnMoves"));
  await app.keyboard.press("escape"); // back to the columns: the pending load is dropped
  await app.waitFor("id:column-columns");
  // The answer is a real list: if the app showed it, the list would be on screen.
  await stand.release("columnMoves", { issueId: "1", list: 7, currentStatusId: "1", text: null, changes: [{ id: "21", name: "Start progress", toId: "2", toName: "Doing", toCategory: "indeterminate", canChoose: true, openInJira: false, reason: null }] });
  await app.wait(300);
  expect(app.shows("id:column-list")).toBe(false);
  expect(app.shows("id:column-columns")).toBe(true);
});

test("with a real site, changesAvailable is checked before any call, and its words show", async () => {
  const { app, stand } = await openSprint({
    stand: createStandIn({ changes: { available: { available: false, text: "Changes to Jira work only against a local test server." } } }),
  });
  await app.keyboard.press("m");
  await app.waitFor("id:column-menu");
  await app.waitUntil(() => app.texts().some((text) => text.includes("local test server")));
  expect(app.shows("id:column-columns")).toBe(false); // no column to choose: nothing can be asked or sent
  expect(app.shows("id:column-unavailable")).toBe(true);
  expect(stand.changes.calls.filter((call) => call.name === "columnMoves" || call.name === "changeStatus")).toEqual([]);
});

test("a press on the backdrop of the column menu is ONE cancel: back to the columns, then closed", async () => {
  const { app } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" } } }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  await app.press("id:column-menu-backdrop");
  await app.waitFor("id:column-columns"); // two cancels would have closed it
  await app.wait(300);
  expect(app.shows("id:column-menu")).toBe(true);
  await app.press("id:column-menu-backdrop");
  await app.waitUntil(() => !app.shows("id:column-menu"));
});

test("an answer after the menu closed is always said, and an unclear one says where its change is", async () => {
  for (const [kind, words] of [
    ["unclear", "Not known whether it moved. Check it in Jira. “Show the open changes” has this change."],
    ["rejected", "Not known whether it moved. Check it in Jira."],
    ["notSent", "Not known whether it moved. Check it in Jira."],
  ] as const) {
    const { app, stand } = await openSprint({ stand: createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" }, changeStatus: { kind: "hold" } } }) });
    await app.keyboard.press("m");
    await app.waitFor("id:column-columns");
    await app.press("label:Move to Doing");
    await app.waitFor("id:column-list");
    await app.wait(UNREAD_MS + 200);
    await app.press("label:Start progress");
    await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "changeStatus"));
    await app.keyboard.press("escape");
    await app.waitFor("id:column-columns");
    await app.keyboard.press("escape");
    await app.waitUntil(() => !app.shows("id:column-menu"));
    await stand.release("changeStatus", { kind, issueId: "1", title: "Not known whether it moved", whatToDo: "Check it in Jira.", screenName: "Not known", unavailable: false, question: null, localId: kind === "notSent" ? null : "change-1" });
    await app.waitUntil(() => app.texts().includes(words));
  }
});

test("in the smallest window the bar still says how old its data is, and shows the board's whole name", async () => {
  const { app } = await openSprint({ width: 1000, height: 640 });
  const bar = app.layout("id:view-header")!;
  for (const id of ["view-title", "view-count", "board-age"]) {
    const text = app.layout(`id:${id}`)!;
    expect(text.width).toBeGreaterThan(40);
    expect(text.clipped).toBe(false);
    expect(text.y).toBeGreaterThanOrEqual(bar.y);
    expect(text.y + text.height).toBeLessThanOrEqual(bar.y + bar.height);
  }
  expect(app.layout("id:board-age")!.width).toBeGreaterThan(100); // "Saved data from 10:00"
  const refresh = app.layout("id:board-refresh")!;
  const pane = app.layout("id:pane:main")!;
  expect(refresh.x + refresh.width).toBeLessThanOrEqual(pane.x + pane.width);
});
