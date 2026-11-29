// Step 5 of the list-tree scenario: the mock server is gone. The same issues come back from the saved
// database. The launch sync (`startSyncing`, a delta) cannot reach the server and fails: the failure shows
// beside the issues and never hides them. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("after a restart with no server the same tree shows", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  expect(app.accessibility("id:row:101")?.level).toBe(1);
  expect(app.accessibility("id:row:102")?.level).toBe(2);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  // The launch sync fails against the missing server. The issues stay, and Rust's failure shows.
  await app.waitFor("id:sync-failure", { timeout: 120000 });
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  expectNoToken(app);
});
