// Step 1 of the boards-views scenario (fixture jira-boards.json, the mock of story 7.1): the first sync (real Rust, mock Jira)
// saves the issues and the board list of APP. The test opens Planning, chooses the board Apollo (which syncs it), asks for its
// first read with "Refresh this board", looks at the groups, goes to Sprint, and leaves the choice saved for the next step (a restart
// with no server). The app shows the one project, so no project is chosen by hand. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("sync, choose a board in Planning, read it, and see the same board in Sprint", async () => {
  const app = await openReal();
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+2");
  await app.waitFor("id:state:chooseBoard", { timeout: 240000 });
  await app.press("id:choose-board:11"); // Apollo: a scrum board
  await app.waitUntil(() => showsText(app, "proji now syncs this board"), { timeout: 30000 });
  // One read of the board: the same action as the palette's.
  await app.press("id:board-refresh");
  await app.waitFor("id:row:sprint:42", { timeout: 120000 });
  expect(app.shows("id:row:sprint:44")).toBe(true); // a future sprint
  expect(app.shows("id:row:backlog")).toBe(true);
  // Older done work (story 7.9): the fixture has three issues and a subtask that the issue sync leaves out. Nothing read them
  // yet, and the epic says so. A full sync reads them, with more than one page (`mock_older.py`).
  expect(showsText(app, "0/4")).toBe(true);
  expect(showsText(app, "Older done work not counted")).toBe(true);
  await app.keyboard.press("mod+r");
  await app.waitUntil(() => showsText(app, "4/8"), { timeout: 120000 });
  expect(showsText(app, "Older done work not counted")).toBe(false);
  expect(app.shows("id:row:backlog/8010")).toBe(false); // only the progress has them
  await app.keyboard.press("mod+3");
  await app.waitFor("id:lanes", { timeout: 60000 });
  expect(showsText(app, "Apollo")).toBe(true);
  await app.keyboard.press("mod+2"); // the last view and the board are saved
  await app.waitFor("id:row:sprint:42");
  expectNoToken(app);
});
