// Moving Planning rows (story 8.4), with the same test app and stand-in as `planning.test.tsx`. They are two files because one file
// with all of them used more memory than NSH gives one test run (256 MB of JS). The rules are Rust's
// (`agile_view/planning_move.rs`, `sync/engine/moves*.rs`).

import { expect, test } from "nsh/test";

import { change } from "../changes/stand-in";
import { createStandIn, openPlanning, selectedItem, viaPalette } from "./bridge-driver";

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
  // The moves unlock when the new read ends, which can be after the banner goes (slow CI runners).
  await app.waitUntil(() => app.enabled("id:move-button"));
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
