// The question before proji quits and "Cancel the change" (story 8.10), in the real app with a stand-in session.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn, type StandInClient } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import { change } from "./stand-in";

const QUESTION = { title: "Quit before your changes are sent?", text: "Changes that still wait will not be sent.", closeTitle: "Close the window?", closeText: "proji stays open." };
const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const inAll = (stand: StandInClient) => openList({ stand, storage: STORAGE });

test("with no change that waits, a request to quit quits", async () => {
  const { app } = await inAll(createStandIn());
  await app.quitRequest();
  expect(app.quit()).toBe(true);
});

test("with a change that waits it asks: Keep proji open stays, and Quit quits", async () => {
  const { app } = await inAll(createStandIn({ changes: { quit: QUESTION } }));
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  expect(app.quit()).toBe(false);
  expect(app.texts()).toContain(QUESTION.title);
  expect(app.texts()).toContain(QUESTION.text);
  await app.press("id:quit-question-keep");
  await app.waitUntil(() => !app.shows("id:quit-question"));
  expect(app.quit()).toBe(false);
  // Asking again works, and asking twice keeps one question.
  await app.quitRequest();
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  expect(app.count("id:quit-question-quit")).toBe(1);
  expect(app.quit()).toBe(false);
  await app.press("id:quit-question-quit");
  await app.waitUntil(() => app.quit());
});

test("Escape keeps proji open, and a Return on the new question never quits", async () => {
  const { app } = await inAll(createStandIn({ changes: { quit: QUESTION } }));
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:quit-question"));
  expect(app.quit()).toBe(false);
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("enter");
  expect(app.quit()).toBe(false);
});

test("over an open menu, Escape answers only the question, and no key reaches what is below", async () => {
  const { app } = await inAll(createStandIn({ changes: { quit: QUESTION } }));
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("id:status-menu");
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("a");
  expect(app.shows("id:assignee-menu")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:quit-question"));
  expect(app.shows("id:status-menu")).toBe(true);
  expect(app.quit()).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
});

test("Cancel works with the mouse and from the palette, only for a queued change, and says what happened", async () => {
  const { app, stand } = await inAll(createStandIn());
  const cancels = () => stand.changes.calls.filter((call) => call.name === "cancelChange");
  await stand.openChanges([change("sent", "143", "labels", "sending"), change("waits", "143", "status", "queued")]);
  await app.press("id:row:143");
  await app.waitFor("id:change:waits:cancel");
  expect(app.shows("id:change:sent:cancel")).toBe(false);
  await app.press("id:change:waits:cancel");
  await app.waitUntil(() => cancels().length === 1);
  await app.waitUntil(() => app.texts().some((text) => text.includes("Cancelled")));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "Cancel the change before");
  await app.keyboard.press("enter");
  await app.waitUntil(() => cancels().length === 2);
  expect(cancels()).toEqual([
    { name: "cancelChange", localId: "waits" },
    { name: "cancelChange", localId: "waits" },
  ]);
});

test("over the palette, the help and the find window, Escape answers only the question and their keys do nothing", async () => {
  for (const [keys, screen] of [["mod+k", "label:Search actions"], ["mod+f", "id:find"], ["shift+/", "id:help"]] as const) {
    const { app, stand, opened } = await inAll(createStandIn({ changes: { quit: QUESTION } }));
    await app.press("id:row:143");
    await app.keyboard.press(keys);
    await app.waitFor(screen);
    await app.quitRequest();
    await app.waitFor("id:quit-question");
    // Each of these does something in one of the screens below.
    for (const below of ["mod+k", "mod+f", "mod+enter", "mod+o"]) await app.keyboard.press(below);
    expect(app.shows("id:quit-question")).toBe(true);
    expect(app.shows(screen)).toBe(true);
    expect(stand.find.calls.starts).toEqual([]);
    expect(opened).toEqual([]);
    await app.keyboard.press("escape");
    await app.waitUntil(() => !app.shows("id:quit-question"));
    expect(app.shows(screen)).toBe(true);
    expect(app.quit()).toBe(false);
  }
});

test("the keys of the find window work without the question, and do nothing under it", async () => {
  const { app, stand, opened } = await inAll(createStandIn({ changes: { quit: QUESTION } }));
  const searches = () => stand.find.calls.starts.length;
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find");
  await app.type("label:Find an issue", "sync");
  await app.keyboard.press("mod+enter");
  await app.waitUntil(() => searches() === 1); // the key works here
  await app.keyboard.press("mod+o");
  await app.waitUntil(() => opened.length === 1); // and so does this one
  expect(app.shows("id:find")).toBe(true);
  await app.quitRequest();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("mod+enter");
  await app.keyboard.press("mod+o");
  await app.wait(300);
  expect(searches()).toBe(1);
  expect(opened).toHaveLength(1);
  expect(app.shows("id:quit-question")).toBe(true);
});
