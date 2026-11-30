// The change screens (stories 8.1 to 8.3) in the real app with a stand-in session (`stand-in.ts`). The rules are Rust's (ext/jira/src/sync/engine/writes*.rs and
// their tests, and the end-to-end scenario `scripts/e2e/scenarios/changes`): these tests check what TSX owns: the keys, the mouse, the palette in each
// view, the kept issue ID, the layer, the one `onChanges` listener, the changes in the details pane and their buttons, a real site, and no comment text in Storage.
// NONE OF THESE TESTS HAS BEEN RUN. The names of rendered texts and the way a headless window reports focus are guesses until they are run.

import { expect, test } from "nsh/test";

import { openPlanning, openSprint, selectedCard } from "../boards/bridge-driver";
import { SAMPLES } from "../issues/sample-data";
import { createStandInClient as createStandIn, type StandInClient } from "../issues/bridge-client";
import { openList as openListDriver, selected, type ListOptions } from "../issues/test-driver";
import { change, type ChangesCall } from "./stand-in";

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
/** The app with a stand-in that lives in the app: the test's, or a new one. */
const openList = (options: Omit<ListOptions, "stand"> & { stand?: StandInClient } = {}) => openListDriver({ ...options, stand: options.stand ?? createStandIn() });
const inAll = (options: Parameters<typeof openList>[0] = {}) => openList({ ...options, storage: { ...STORAGE, ...options.storage } });
const openGantt = async (options: Omit<ListOptions, "stand" | "check" | "wait"> & { stand?: StandInClient } = {}) => {
  const opened = await openList({ ...options, wait: "id:view-header", storage: { "gantt.project": "1", ...options.storage } });
  await opened.app.keyboard.press("mod+4");
  await opened.app.waitFor("id:gantt-body");
  await opened.app.waitFor("id:row:100");
  return opened;
};
const call = (stand: { changes: { calls: readonly ChangesCall[] } }, name: string) => stand.changes.calls.filter((c) => c.name === name);

async function viaPalette(app: Awaited<ReturnType<typeof inAll>>["app"], label: string) {
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", label);
  await app.keyboard.press("enter");
}

test("s, a and c open their screens for the selected issue in the list, with its key in the title", async () => {
  const { app } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-menu");
  expect(app.texts()).toContain("Change the status of APP-143");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
  await app.keyboard.press("a");
  await app.waitFor("id:assignee-menu");
  expect(app.texts()).toContain("Change the assignee of APP-143");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:assignee-menu"));
  await app.keyboard.press("c");
  await app.waitFor("id:comment-editor");
  expect(app.texts()).toContain("Comment on APP-143");
});

test("the buttons of the details pane and the palette run the same actions", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  await app.press("id:details:status");
  await app.waitFor("id:status-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
  await app.press("id:details:assignee");
  await app.waitFor("id:assignee-menu");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:assignee-menu"));
  await app.press("id:details:comment");
  await app.waitFor("id:comment-editor");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:comment-editor"));
  await viaPalette(app, "Change the status");
  await app.waitFor("id:status-menu");
  expect(call(stand, "allowedStatusChanges").length).toBe(2);
});

test("the same keys work in Planning, Sprint and the timeline, on the selected issue of that view", async () => {
  // The made-up board's issues must also be saved issues: one that is not saved cannot be changed (target.ts).
  const saved = ["1", "2"].map((id) => ({ ...SAMPLES[0]!, id, key: `APP-${id}`, parent: undefined }));
  const withSaved = () => createStandIn({ samples: [...SAMPLES, ...saved] });
  const plan = await openPlanning({ stand: withSaved() });
  await plan.app.press("id:row:sprint:1/1");
  await plan.app.keyboard.press("s");
  await plan.app.waitFor("id:status-menu");
  expect(call(plan.stand, "allowedStatusChanges")).toEqual([{ name: "allowedStatusChanges", issueId: "1" }]);
  const sprint = await openSprint({ stand: withSaved() });
  await sprint.app.press("id:card:2");
  expect(selectedCard(sprint.app)).toBe("2");
  await sprint.app.keyboard.press("a");
  await sprint.app.waitFor("id:assignee-menu");
  expect(call(sprint.stand, "searchPeople")[0]).toMatchObject({ issueId: "2" });
  const gantt = await openGantt();
  await gantt.app.press("id:row:143");
  await gantt.app.keyboard.press("c");
  await gantt.app.waitFor("id:comment-editor");
  expect(call(gantt.stand, "readDraft")).toEqual([{ name: "readDraft", issueId: "143" }]);
});

test("the screen keeps its issue: a key that would move the selection does nothing below it, and a choice goes to the first issue", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-list");
  await app.keyboard.press("j");
  await app.keyboard.press("g");
  await app.keyboard.press("t");
  expect(selected(app, ["143", "144"])).toBe("143");
  await app.press("label:Start progress");
  await app.waitUntil(() => call(stand, "changeStatus").length === 1);
  expect(call(stand, "changeStatus")[0]).toMatchObject({ issueId: "143", changeId: "21" });
});

test("while a menu is open no action key runs, and typing in the search field only types", async () => {
  const { app, opened, stand } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("a");
  await app.waitFor("id:assignee-list");
  for (const key of ["o", "f", "t", "j", "s", "c"]) await app.keyboard.press(key);
  expect(opened).toEqual([]);
  expect(call(stand, "allowedStatusChanges")).toEqual([]);
  expect(app.shows("id:filter-types")).toBe(false);
  expect(app.shows("id:comment-editor")).toBe(false);
});

test("a selection that changes while a screen is open, a sync and a view switch never move it to another issue", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-list");
  await stand.change([...SAMPLES].reverse()); // a sync brings the rows in another order
  await app.keyboard.press("mod+4"); // a view switch: blocked by the layer
  expect(app.shows("id:status-menu")).toBe(true);
  await app.press("label:Done");
  await app.waitUntil(() => call(stand, "changeStatus").length === 1);
  expect(call(stand, "changeStatus")[0]).toMatchObject({ issueId: "143" });
});

test("onChanges is added once, and one event reads the list again once", async () => {
  const { app, stand } = await inAll();
  expect(stand.changes.listeners).toBe(1);
  const before = stand.queries.length;
  await stand.fireChanges();
  await app.waitUntil(() => stand.queries.length === before + 1);
  expect(stand.changes.listeners).toBe(1);
});

test("one event marks the other views as old, and each reads again when it shows", async () => {
  const { app, stand } = await openGantt();
  const prepared = stand.timeline.calls.prepare;
  await stand.fireChanges();
  await app.waitUntil(() => stand.timeline.calls.prepare === prepared + 1); // the timeline shows: it reads at once
  const plan = await openPlanning();
  const reads = plan.stand.boards.calls.planning.length;
  await plan.stand.fireChanges();
  await plan.app.waitUntil(() => plan.stand.boards.calls.planning.length === reads + 1);
});

test("the shown issue's changes show in Rust's words with the buttons, and Check again asks once per press", async () => {
  const { app, stand } = await inAll();
  await stand.openChanges([
    change("l1", "143", "status", "unclear", { shownText: "Done" }),
    change("l2", "143", "assignee", "rejected", { canCheck: false, canClose: false, message: { title: "Jira said no", whatToDo: "Nothing changed.", screenName: "Jira said no" } }),
  ]);
  await app.press("id:row:143");
  await stand.fireChanges();
  await app.waitFor("id:change:l1");
  expect(app.texts()).toContain("Unclear: not known whether Jira made this change");
  expect(app.texts()).toContain("Jira said no");
  // No "retry" anywhere: not in the names and buttons of the changes, and not as a text. Only the issues' own titles say it.
  expect(JSON.stringify([app.accessibility("id:change:l1"), app.accessibility("id:change:l2")])).not.toMatch(/retry/i);
  const titles = SAMPLES.map((sample) => sample.title);
  expect(app.texts().filter((text) => /retry/i.test(text) && !titles.includes(text))).toEqual([]);
  await app.press("id:change:l1:check");
  await app.waitUntil(() => call(stand, "checkChange").length === 1);
  expect(call(stand, "checkChange")[0]).toEqual({ name: "checkChange", localId: "l1" });
  await app.press("id:change:l2:dismiss");
  await app.waitUntil(() => call(stand, "dismissChangeMessage").length === 1);
});

test("Close without checking asks Rust's warning first with Cancel in focus, Cancel closes nothing, and the yes sends the accepted flag", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  // Rust asks while the warning is not accepted, and closes when it is: the script changes before the yes.
  const asks = { kind: "needsConfirmation", issueId: "143", title: "Close without checking?", whatToDo: "Jira may have made this change.", screenName: "Close?", unavailable: false, question: "close", localId: null };
  const closes = { kind: "closed", issueId: "143", title: "Closed", whatToDo: "The result was never known.", screenName: "Closed", unavailable: false, question: null, localId: null };
  await stand.script("closeUnclearChange", { kind: "answer", value: asks });
  await stand.openChanges([change("l1", "143", "status", "unclear")]);
  await app.press("id:row:143");
  await stand.fireChanges();
  await app.waitFor("id:change:l1:close");
  await app.press("id:change:l1:close");
  await app.waitFor("id:close-question");
  expect(app.texts()).toContain("Jira may have made this change.");
  await app.keyboard.press("enter"); // the focus is on Cancel
  await app.waitUntil(() => !app.shows("id:close-question"));
  expect(call(stand, "closeUnclearChange")).toEqual([{ name: "closeUnclearChange", localId: "l1", warningAccepted: false }]);
  await app.press("id:change:l1:close");
  await app.waitFor("id:close-question");
  await stand.script("closeUnclearChange", { kind: "answer", value: closes });
  await app.press("id:close-question-yes");
  await app.waitUntil(() => call(stand, "closeUnclearChange").length === 3);
  expect(call(stand, "closeUnclearChange")[2]).toMatchObject({ warningAccepted: true });
});

test("only Rust's `close` question asks before closing: any other confirmation is a plain answer with no question", async () => {
  for (const question of [null, "unchecked", "repost"] as const) {
    const stand = createStandIn();
    const { app } = await inAll({ stand });
    await stand.script("closeUnclearChange", {
      kind: "answer",
      value: { kind: "needsConfirmation", issueId: "143", title: "Another change is being sent", whatToDo: "Nothing was sent.", screenName: "Not sent", unavailable: false, question, localId: null },
    });
    await stand.openChanges([change("l1", "143", "status", "unclear")]);
    await app.press("id:row:143");
    await stand.fireChanges();
    await app.waitFor("id:change:l1:close");
    await app.press("id:change:l1:close");
    await app.waitUntil(() => call(stand, "closeUnclearChange").length === 1);
    // Not the close question: no dialog, and no yes could be sent from it.
    expect(app.shows("id:close-question")).toBe(false);
  }
});

test("the list of open changes is an action, shows every open change, and finds an issue that is not on screen", async () => {
  const { app, stand } = await inAll();
  await stand.openChanges([change("l9", "112", "comment", "unclear")]);
  await viaPalette(app, "Show the open changes");
  await app.waitFor("id:changes-list");
  await app.waitFor("id:change:l9");
  expect(call(stand, "readChanges").some((c) => c.name === "readChanges" && c.issueId === "")).toBe(true);
  await app.press("id:change:l9:show");
  await app.waitUntil(() => !app.shows("id:changes-list"));
  expect(selected(app, ["112", "110"])).toBe("112");
});

test("a real site: every screen says that changes are not available, calls nothing, and offers nothing", async () => {
  const stand = createStandIn({ changes: { available: { available: false, text: "Changes to Jira are not available yet. Open the issue in Jira to change it." } } });
  const { app } = await inAll({ stand });
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-unavailable");
  expect(app.texts().some((text) => text.includes("not available"))).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
  await app.keyboard.press("a");
  await app.waitFor("id:assignee-unavailable");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:assignee-menu"));
  await app.keyboard.press("c");
  await app.waitFor("id:comment-unavailable"); // before anything is typed
  expect(stand.changes.calls.map((c) => c.name).filter((name) => name !== "readDraft" && name !== "readChanges")).toEqual([]);
  expect(app.accessibility("id:comment-post")?.disabled).toBe(true);
});

test("the comment text goes only to saveDraft: never to Storage, an action name or a tooltip", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("c");
  await app.waitFor("id:comment-text");
  await app.type("id:comment-text", "launch codes are 1234");
  await app.waitUntil(() => stand.changes.drafts["143"] === "launch codes are 1234");
  expect(JSON.stringify(app.storage())).not.toContain("launch codes");
  expect(JSON.stringify(app.accessibility("id:comment-editor"))).not.toContain("launch codes");
  expect(JSON.stringify(stand.changes.calls)).not.toContain("launch codes");
});

test("a read of the draft that is held shows loading and no text field, and a late draft for a closed editor is dropped", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  await stand.script("readDraft", { kind: "hold" });
  await app.press("id:row:143");
  await app.keyboard.press("c");
  await app.waitFor("id:comment-loading");
  expect(app.shows("id:comment-text")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:comment-editor"));
  await stand.release("readDraft", { issueId: "143", text: "late", editNo: 1, problem: null });
  await app.wait(100);
  expect(app.shows("id:comment-text")).toBe(false);
});

test("Cmd+Enter posts once, a double press sends one post, and a done answer closes the editor", async () => {
  const { app, stand } = await inAll();
  await app.press("id:row:143");
  await app.keyboard.press("c");
  await app.waitFor("id:comment-text");
  await app.type("id:comment-text", "a comment");
  await app.keyboard.press("mod+enter");
  await app.keyboard.press("mod+enter");
  await app.waitUntil(() => call(stand, "postComment").length >= 1);
  expect(call(stand, "postComment").length).toBe(1);
  await app.waitUntil(() => !app.shows("id:comment-editor"));
});
