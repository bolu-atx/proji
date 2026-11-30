// Step 3 of the timeline scenario: the mock server is gone. The saved database brings back the same
// rows, offline. (Headless NSH Storage starts empty in every `nsh test` run, so the last view, the
// project and the epic filter are not restored: the test chooses them again. Choosing reads only
// the saved issues, never the network.) The launch sync fails against the missing server, and the
// rows stay. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("after a restart with no server the saved timeline shows the same rows", async () => {
  const app = await openReal();
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+4"); // the timeline
  await app.waitFor("id:choose:project:10001", { timeout: 120000 });
  await app.press("id:choose:project:10001"); // App Platform
  await app.waitFor("id:row:102", { timeout: 60000 });
  // The epic filter of step 1 again: the epic and everything below it.
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Epic");
  await app.waitFor("id:filter-choices");
  await app.waitFor("label:APP-1 Faster sync, 3 issues", { timeout: 30000 });
  await app.press("label:APP-1 Faster sync, 3 issues");
  await app.waitUntil(() => !app.shows("id:row:105"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.waitFor("id:filter-chips", { timeout: 60000 });
  expect(showsText(app, "Epic: APP-1 Faster sync")).toBe(true);
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.shows("id:row:105")).toBe(false);
  expect(app.shows("id:row:104")).toBe(false);
  await app.waitFor("id:banner", { timeout: 120000 }); // the launch delta failed: a banner above the rows, and the rows stay
  expect(app.shows("id:row:102")).toBe(true);
  expectNoToken(app);
});
