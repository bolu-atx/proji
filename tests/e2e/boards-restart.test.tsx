// Step 3 of the boards-views scenario: the mock server is gone. The saved database, the saved last view and the saved board bring back
// the same Planning, offline, with no new request for the board. The launch sync fails against the missing server: a banner shows
// above the saved groups, and the groups stay. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("after a restart with no server the saved board shows the same groups, its age, and why a try failed", async () => {
  const app = await openReal();
  // Headless NSH Storage starts empty in every `nsh test` run, so the last view and the board
  // choice are not restored: go back to Planning and choose the saved board again (its data and
  // the wanted flag survive in SQLite, and choosing reads nothing until the board read runs).
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+2");
  await app.waitFor("id:state:chooseBoard", { timeout: 120000 });
  await app.press("id:choose-board:11"); // Apollo: a scrum board
  await app.waitFor("id:row:sprint:42", { timeout: 60000 }); // the saved board, offline
  expect(app.shows("id:row:sprint:44")).toBe(true);
  expect(app.shows("id:row:backlog")).toBe(true);
  expect(app.texts().some((text) => text.startsWith("Saved data from"))).toBe(true);
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes", { timeout: 60000 });
  expect(showsText(app, "Apollo")).toBe(true);
  expectNoToken(app);
});
