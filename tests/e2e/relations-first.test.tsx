// Step 1 of the relations scenario: the real App.tsx and the real Rust core read the relationships of APP-2
// from the saved issues that the first sync filled from the mock Jira (fixture jira-multi.json): its parent, its
// child, a blocker in another project and an issue that it blocks. The test follows a blocker link to the other
// project, then its parent and its link, and goes back. The next steps stop the server and start the app
// again. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { type E2eApp, expectNoToken, openAllIssues, showsText } from "./common";

const paneTitle = (app: E2eApp) => app.accessibility("id:details:title")?.name;

test("APP-2 shows its parent, child, blocker and blocked issue, and the links lead to another project and back", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.press("id:row:102");
  await app.waitFor("id:rel:parents:101", { timeout: 60000 });
  expect(app.shows("id:rel:children:103")).toBe(true);
  expect(app.shows("id:rel:blocked-by:202")).toBe(true); // OPS-2, in another project
  expect(app.shows("id:rel:blocks:104")).toBe(true);
  expect(app.accessibility("id:rel:blocked-by:202:state")?.name).toBe("Open");
  // Follow the blocker into the other project: its parent and its own link show.
  await app.press("id:rel:blocked-by:202");
  await app.waitUntil(() => paneTitle(app) === "Rotate keys", { timeout: 20000 });
  await app.waitFor("id:rel:parents:201");
  expect(app.shows("id:rel:link:30003")).toBe(true); // "is caused by", seen from its own side
  expect(app.shows("id:rel:group:links:is caused by")).toBe(true);
  // Its parent, then back twice.
  await app.press("id:rel:parents:201");
  await app.waitUntil(() => paneTitle(app) === "Renew certificates", { timeout: 20000 });
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Rotate keys", { timeout: 20000 });
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Store issues by ID", { timeout: 20000 });
  await app.waitFor("id:rel:children:103");
  // Follow the child with the keyboard: r, then j to the child, then Enter. The cursor stayed on
  // the pressed blocker link across the back steps, so first go to the top (k clamps there), then down
  // once: children:103 is below parents:101.
  await app.keyboard.press("r");
  await app.keyboard.press("k");
  await app.keyboard.press("k");
  await app.keyboard.press("k");
  await app.keyboard.press("k");
  await app.keyboard.press("j");
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows", { timeout: 20000 });
  await app.waitFor("id:rel:parents:102");
  expect(showsText(app, "APP-1 > APP-2")).toBe(true); // the whole path, the root first
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
