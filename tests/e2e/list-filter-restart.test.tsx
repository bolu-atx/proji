// Step 3 of the list-filter scenario: the mock server is gone. The saved database and the saved filter
// bring back the same filtered list, offline. The launch sync fails against the missing server, and the issues stay.
// NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("after a restart with no server the saved filter shows the same rows", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:filter-chips", { timeout: 60000 });
  expect(app.texts()).toContain("Version: 1.0 (APP)");
  expect(app.texts()).toContain("Blocked: Blocked"); // story 4.5: the saved Blocked filter
  expect(app.shows("id:blocked:102") && app.shows("id:blocking:102")).toBe(true); // the markers come from the saved links
  expect(app.shows("id:row:101") && app.shows("id:row:102")).toBe(true);
  expect(app.shows("id:row:103")).toBe(false);
  expect(app.shows("id:row:105")).toBe(false);
  await app.waitFor("id:sync-failure", { timeout: 120000 }); // the launch delta failed: the rows stay
  expect(app.shows("id:row:101") && app.shows("id:row:102")).toBe(true);
  expect(app.shows("id:row:103")).toBe(false);
  expectNoToken(app);
});
