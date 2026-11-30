// Step 3 of the list-filter scenario: the mock server is gone. The saved database brings back the
// same issues, offline, and the filter chosen again shows the same rows. (Headless NSH Storage
// starts empty in every `nsh test` run, so the saved filter is not restored: the test chooses it
// again. Choosing reads only the saved issues, never the network.) The launch sync fails against
// the missing server, and the issues stay. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("after a restart with no server the saved filter shows the same rows", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:101", { timeout: 60000 });
  // Choose the filter of step 1 again: version 1.0 of APP, then the Blocked state.
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Version");
  await app.waitFor("id:filter-choices");
  await app.waitFor("label:1.0 (APP), 2 issues", { timeout: 30000 });
  await app.press("label:1.0 (APP), 2 issues");
  await app.waitUntil(() => !app.shows("id:row:103"), { timeout: 30000 });
  await app.press("id:filter-back");
  await app.press("label:Blocked");
  await app.waitFor("id:filter-choices");
  await app.waitFor("label:Blocked (Has an open blocker), 2 issues", { timeout: 30000 });
  await app.press("label:Blocked (Has an open blocker), 2 issues");
  await app.waitUntil(() => app.texts().includes("Blocked: Blocked"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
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
