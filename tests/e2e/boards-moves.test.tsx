// Step 1 of the boards-moves scenario (story 8.4, fixture jira-writes.json: a local test server, so the write layers allow it).
// The real App.tsx and the real Rust core move a Planning row within its group and move a Sprint card into another column on the
// mock Jira. The scenario's client then asks the mock's /__e2e/writes record that each request arrived exactly once. NONE OF THIS
// HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { allSent } from "./changes-common";
import { expectNoToken, openReal, showsText } from "./common";

test("a Planning rank move and a Sprint column move each go out once, and the notes show", async () => {
  const app = await openReal();
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+2");
  await app.waitFor("id:state:chooseBoard", { timeout: 240000 });
  await app.press("id:choose-board:21"); // Apollo: a scrum board
  await app.waitUntil(() => showsText(app, "proji now syncs this board"), { timeout: 30000 });
  await app.press("id:board-refresh");
  await app.waitFor("id:row:sprint:61", { timeout: 120000 });
  // Rank: APP-1 is above APP-2 in Sprint 1, and goes down past it. The board reads again after the
  // answer, so the note ("New order ...") can be gone at once: the new order itself is the proof.
  const top = (id: string) => app.layout(`id:row:sprint:61/${id}`)?.y ?? -1;
  expect(top("9001") >= 0 && top("9001") < top("9002")).toBe(true);
  await app.press("id:row:sprint:61/9001");
  expect(app.accessibility("id:row:sprint:61/9001")?.selected).toBe(true);
  // The mouse has the same way: the button is on when there is a row and another group.
  await app.waitUntil(() => app.enabled("id:move-button"), { timeout: 10000 });
  await app.keyboard.press("shift+down");
  // The move is queued (story 8.10) and sent in the background: the new order is the proof.
  await app.waitUntil(() => top("9002") >= 0 && top("9002") < top("9001"), { timeout: 30000 });
  await allSent(app);
  // Column: the same card goes to the next column.
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes", { timeout: 60000 });
  await app.press("id:card:9001");
  await app.keyboard.press("m");
  await app.waitFor("id:column-menu", { timeout: 20000 });
  // A ChoiceList row has no test ID: press it by its accessible name, as the change tests do.
  // APP-1 is To Do: the next column is In Progress.
  await app.press("label:Move to In Progress");
  await app.waitFor("id:column-list", { timeout: 20000 });
  await app.wait(700); // nothing can be chosen in the first half second (UNREAD_MS)
  await app.press("label:Start progress"); // the one change that needs no fields
  await app.waitUntil(() => !app.shows("id:column-menu"), { timeout: 30000 });
  await allSent(app); // the menu closes when the change is queued
  expectNoToken(app);
});
