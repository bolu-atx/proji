// Move results in Planning (story 8.4) that belong to a board, their banners and the Move menu. Split from
// `planning-moves.test.tsx`, with the same test app and stand-in, because one file with all of them used more memory than
// NSH gives one test run (256 MB of JS).

import { expect, test } from "nsh/test";

import { change } from "../changes/stand-in";
import { createStandIn, openPlanning, selectedItem, viaPalette } from "./bridge-driver";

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

test("after a choice in the Move menu the keys work in the list again, however the menu was opened", async () => {
  for (const opener of ["key", "button"] as const) {
    for (const choice of ["Move the rows down", "Backlog"]) {
      const { app, stand } = await openPlanning({ stand: createStandIn({ scripts: { moveIssues: { kind: "hold" } } }) });
      await app.keyboard.press("j"); // sprint:1/1
      if (opener === "key") await app.keyboard.press("m");
      else await app.press("id:move-button");
      await app.waitFor("id:move-menu");
      await app.press(`label:${choice}`);
      await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
      expect(app.enabled("id:move-button")).toBe(false); // the move is being sent, so its button is off
      await app.wait(100);
      await app.keyboard.press("j");
      await app.waitUntil(() => selectedItem(app) === "sprint:1/2");
      await app.keyboard.press("f"); // a plain letter too
      await app.waitFor("id:filter-types");
    }
  }
});
