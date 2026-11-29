// Step 3 of the list-tree scenario: the mock now fails every search. The saved issues show from the
// store. The launch sync (`startSyncing`: a delta, because a recent full sync was saved) fails, and the
// issues stay. "Sync now" then runs a full sync that fails too: a banner shows Rust's text for the
// failure. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("a failed sync keeps the saved issues and shows the failure beside them", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:103", { timeout: 60000 });
  await app.waitFor("id:sync-failure", { timeout: 120000 }); // the launch delta failed
  await app.waitUntil(() => app.enabled("id:sync-now"), { timeout: 60000 });
  await app.press("id:sync-now");
  await app.waitUntil(() => app.enabled("id:sync-now"), { timeout: 120000 });
  await app.waitFor("id:banner", { timeout: 60000 });
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.accessibility("id:row:103")?.level).toBe(3);
  expectNoToken(app);
});
