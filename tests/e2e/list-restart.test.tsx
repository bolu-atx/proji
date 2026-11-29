// Step 5 of the list-tree scenario: the mock server is gone. The same issues come back from the saved
// database, and no sync is needed. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("after a restart with no server the same tree shows", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  expect(app.accessibility("id:row:101")?.level).toBe(1);
  expect(app.accessibility("id:row:102")?.level).toBe(2);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  expect(app.shows("id:banner")).toBe(false); // nothing went wrong: no sync was due, so none was tried
  expectNoToken(app);
});
