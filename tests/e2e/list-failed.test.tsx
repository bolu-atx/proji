// Step 3 of the list-tree scenario: the mock now fails every search. The saved issues show from the
// store (no sync is due, so none starts). "Sync now" fails, and the issues stay: a banner shows Rust's
// text for the failure. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("a failed sync keeps the saved issues and shows the failure beside them", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  await app.press("id:sync-now");
  await app.waitFor("id:sync-failure", { timeout: 120000 });
  await app.waitFor("id:banner", { timeout: 60000 });
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  expectNoToken(app);
});
