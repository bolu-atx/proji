// Quick find while its rows are OLDER than the text: after typing, the old rows stay until Rust answers the newest text. A choice
// made in that time must never open an old row (found by tests/e2e/find-restart.test.tsx, which presses Enter at once). Rules:
// the header of find-state.ts. The `find` answer is held by a script on the app's side of the bridge.

import { expect, test } from "nsh/test";

import { createStandInClient } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import { findRows, openFind, rowNames, selected, typeFind } from "./test-driver";

const TREE = ["100", "120", "142", "143", "144", "151", "170", "171", "172"];

/** Answers every held `find` since `from` calls, oldest first (typing asks once for each letter; only the newest answer shows). */
async function releaseAll(stand: Awaited<ReturnType<typeof held>>["stand"], from: number) {
  const now = stand.find.calls.finds.length;
  for (let i = from; i < now; i++) await stand.release("find");
}

async function held() {
  const opened = await openList({ stand: createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await openFind(opened.app);
  await opened.app.waitUntil(() => findRows(opened.app).length > 0);
  const before = selected(opened.app, TREE);
  await opened.stand.script("find", { kind: "hold" });
  return { ...opened, before, base: opened.stand.find.calls.finds.length };
}

test("Enter before the answer waits, then opens the row that is highlighted for the NEW text, once", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  expect(rowNames(app)[0]).toContain("APP-100"); // the old rows are still there, and APP-100 is highlighted
  await app.keyboard.press("enter");
  await app.wait(50);
  expect(app.shows("id:find-command")).toBe(true); // it waits: the window stays
  expect(selected(app, TREE)).toBe(before); // nothing opened from the old rows
  await releaseAll(stand, base); // the stand-in's own answer for the held text
  await app.waitUntil(() => !app.shows("id:find-command"));
  await app.waitUntil(() => selected(app, TREE) === "151"); // the first row of "retry", not APP-100
  await app.wait(100);
  expect(selected(app, TREE)).toBe("151");
});

test("the old highlight is also a row of the new answer, but not the first: the row highlighted AFTER the new rows is opened", async () => {
  const { app, stand, before, base } = await held();
  await app.keyboard.press("down");
  await app.keyboard.press("down"); // APP-144 is highlighted in the old rows
  await typeFind(app, "re");
  await app.waitUntil(() => stand.find.calls.finds.includes("re"));
  await app.keyboard.press("enter");
  await releaseAll(stand, base);
  await app.waitUntil(() => !app.shows("id:find-command"));
  await app.wait(100);
  expect(before).not.toBe("120");
  expect(selected(app, TREE)).toBe("120"); // the first row for "re" (APP-120, "Store issues"), not the old highlight APP-144
});

test("a press on an old row that is not in the new rows opens nothing", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  const old = rowNames(app).find((name) => name.startsWith("APP-142"))!;
  await app.press(`label:${old}`);
  await releaseAll(stand, base);
  await app.wait(300);
  expect(selected(app, TREE)).toBe(before);
  expect(app.shows("id:find-command")).toBe(true);
});

test("typing again cancels the waiting Enter", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  await app.keyboard.press("enter");
  await typeFind(app, "retr");
  await app.waitUntil(() => stand.find.calls.finds.includes("retr"));
  await releaseAll(stand, base);
  await app.wait(300);
  expect(app.shows("id:find-command")).toBe(true);
  expect(selected(app, TREE)).toBe(before);
});

test("Esc, which clears the text, cancels the waiting Enter", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  await app.keyboard.press("enter");
  await app.keyboard.press("escape");
  await app.waitUntil(() => stand.find.calls.finds.length >= 3);
  await releaseAll(stand, base);
  await app.wait(300);
  expect(app.shows("id:find-command")).toBe(true);
  expect(selected(app, TREE)).toBe(before);
});

test("closing the window cancels the waiting Enter: nothing opens later", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  await app.keyboard.press("enter");
  await app.keyboard.press("mod+f"); // closes the window
  await app.waitUntil(() => !app.shows("id:find-command"));
  await releaseAll(stand, base);
  await app.wait(300);
  expect(selected(app, TREE)).toBe(before);
});

test("an answer with no saved issue never starts a Jira search for a waiting Enter", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "zzzz");
  await app.waitUntil(() => stand.find.calls.finds.includes("zzzz"));
  await app.keyboard.press("enter");
  await releaseAll(stand, base);
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith('Search Jira for "zzzz"')));
  await app.wait(300);
  expect(stand.find.calls.starts).toEqual([]); // the person did not choose the search
  expect(app.shows("id:find-command")).toBe(true);
  expect(selected(app, TREE)).toBe(before);
});

test("an error cancels the waiting Enter: a later good answer opens nothing", async () => {
  const { app, stand, before, base } = await held();
  await typeFind(app, "retry");
  await app.waitUntil(() => stand.find.calls.finds.includes("retry"));
  await app.keyboard.press("enter");
  await finds_fail(stand, base);
  await app.waitFor("id:find-error");
  await stand.script("find", null);
  await app.press("id:find-retry"); // a good answer for the same text
  await app.waitUntil(() => !app.shows("id:find-error") && rowNames(app).some((name) => name.startsWith("APP-151")));
  await app.wait(300);
  expect(app.shows("id:find-command")).toBe(true);
  expect(selected(app, TREE)).toBe(before);
});

/** Rejects the newest held "retry" and releases the older held asks (their answers are dropped: a newer text was typed). */
async function finds_fail(stand: Awaited<ReturnType<typeof held>>["stand"], from: number) {
  const now = stand.find.calls.finds.length;
  const last = stand.find.calls.finds.lastIndexOf("retry");
  for (let call = from; call < now; call++) {
    // The held calls are in call order; `release` and `fail` take the index among those still held.
    if (call === last) await stand.fail("find", "The saved issues cannot be read now.", 0);
    else await stand.release("find", undefined, 0);
  }
}
