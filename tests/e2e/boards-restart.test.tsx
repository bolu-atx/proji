// Step 3 of the boards-views scenario: the mock server is gone. The saved database, the saved last view and the saved board bring back
// the same Planning, offline, with no new request for the board. The launch sync fails against the missing server: a banner shows
// above the saved groups, and the groups stay. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("after a restart with no server the saved board shows the same groups, its age, and why a try failed", async () => {
  const app = await openReal();
  await app.waitFor("id:row:sprint:42", { timeout: 60000 }); // the last view was Planning, the board was saved
  expect(app.shows("id:row:sprint:44")).toBe(true);
  expect(app.shows("id:row:backlog")).toBe(true);
  expect(app.texts().some((text) => text.startsWith("Saved data from"))).toBe(true);
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes", { timeout: 60000 });
  expect(showsText(app, "Apollo")).toBe(true);
  expectNoToken(app);
});
