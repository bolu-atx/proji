// Step 1 of the list-tree scenario: the first sync (real Rust, mock Jira) shows the issues. Later steps
// check that a failed sync keeps them and that a restart with no server shows them again.
// NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("the first sync shows the saved epic, story and subtask in the tree", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  expect(app.accessibility("id:row:101")?.level).toBe(1);
  expect(app.accessibility("id:row:102")?.level).toBe(2);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  expect(app.accessibility("id:row:101")?.expanded).toBe(true);
  expectNoToken(app);
});
