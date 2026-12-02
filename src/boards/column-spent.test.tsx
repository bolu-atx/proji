// Sprint's column menu after a send that did not end `done`: nothing more is sent until the menu is opened again, also when the answer comes late.
// In the real app with a stand-in session.

import { expect, test } from "nsh/test";

import { UNREAD_MS } from "../ui/menu-numbers";
import { createStandIn, openSprint } from "./bridge-driver";

type App = Awaited<ReturnType<typeof openSprint>>["app"];
const start = () => createStandIn({ scripts: { columnMoves: { kind: "build", name: "columnChanges" }, changeStatus: { kind: "hold" } } });
const sends = (stand: { changes: { calls: readonly { name: string }[] } }) => stand.changes.calls.filter((call) => call.name === "changeStatus").length;
const refused = { kind: "rejected", issueId: "1", title: "Jira said no", whatToDo: "Nothing changed.", screenName: "Jira said no", unavailable: false };

async function toList(app: App) {
  await app.press("label:Move to Doing");
  await app.waitFor("id:column-list");
  await app.wait(UNREAD_MS + 200); // before that, nothing can be chosen
}
async function openAndSend(app: App) {
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await toList(app);
  await app.press("label:Start progress");
}

test("after a refused answer a second choice sends nothing, and says why", async () => {
  const { app, stand } = await openSprint({ stand: start() });
  await openAndSend(app);
  await app.waitUntil(() => sends(stand) === 1);
  await stand.release("changeStatus", refused);
  await app.waitFor("id:column-result");
  await app.waitFor("id:column-open-again");
  await app.press("label:Start progress");
  await app.keyboard.press("enter");
  await app.keyboard.press("escape"); // back to the columns
  await app.waitFor("id:column-columns");
  expect(sends(stand)).toBe(1);
  await toList(app);
  await app.press("label:Start progress");
  await app.keyboard.press("escape");
  await app.waitFor("id:column-columns");
  expect(sends(stand)).toBe(1);
});

test("a queued answer closes the menu, says so, and does not lock it", async () => {
  const { app, stand } = await openSprint({ stand: start() });
  await openAndSend(app);
  await app.waitUntil(() => sends(stand) === 1);
  await stand.release("changeStatus", { ...refused, kind: "queued", title: "Saved. It will be sent soon", whatToDo: "You can keep working.", screenName: "Saved" });
  await app.waitUntil(() => !app.shows("id:column-menu"));
  await app.waitUntil(() => app.texts().some((text) => text.includes("It will be sent soon")));
  await openAndSend(app);
  await app.waitUntil(() => sends(stand) === 2);
});

test("a refused answer that comes after going back also locks the menu", async () => {
  const { app, stand } = await openSprint({ stand: start() });
  await openAndSend(app);
  await app.waitUntil(() => sends(stand) === 1);
  await app.keyboard.press("escape"); // back to the columns while the choice is still being sent
  await app.waitFor("id:column-columns");
  await stand.release("changeStatus", refused);
  await app.waitFor("id:column-open-again");
  await toList(app);
  await app.press("label:Start progress");
  await app.keyboard.press("escape");
  await app.waitFor("id:column-columns");
  expect(sends(stand)).toBe(1);
});

test("a late failure of an earlier opening does not lock the menu that is opened again", async () => {
  const { app, stand } = await openSprint({ stand: start() });
  await openAndSend(app);
  await app.waitUntil(() => sends(stand) === 1);
  await app.keyboard.press("escape"); // back
  await app.waitFor("id:column-columns");
  await app.keyboard.press("escape"); // closed
  await app.waitUntil(() => !app.shows("id:column-menu"));
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await stand.fail("changeStatus", "the test server broke");
  await app.waitUntil(() => app.texts().some((text) => text.includes("the test server broke")));
  expect(app.shows("id:column-open-again")).toBe(false);
  await toList(app);
  await app.press("label:Start progress");
  await app.waitUntil(() => sends(stand) === 2);
});
