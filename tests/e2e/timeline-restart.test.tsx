// Step 3 of the timeline scenario: the mock server is gone. The saved database, the saved last view, the saved
// project and the saved epic filter bring back the same timeline, offline. The launch sync fails against the
// missing server, and the rows stay. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("after a restart with no server the saved timeline shows the same rows", async () => {
  const app = await openReal();
  await app.waitFor("id:gantt-body", { timeout: 60000 }); // the last view was the timeline
  await app.waitFor("id:filter-chips", { timeout: 60000 });
  expect(showsText(app, "Epic: APP-1 Faster sync")).toBe(true);
  expect(app.shows("id:row:101") && app.shows("id:row:102") && app.shows("id:row:103")).toBe(true);
  expect(app.shows("id:row:105")).toBe(false);
  expect(app.shows("id:row:104")).toBe(false);
  await app.waitFor("id:banner", { timeout: 120000 }); // the launch delta failed: a banner above the rows, and the rows stay
  expect(app.shows("id:row:102")).toBe(true);
  expectNoToken(app);
});
