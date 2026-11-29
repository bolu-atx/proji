// Step 3 of the relations scenario: the mock server is gone. The app starts again and the saved relationships of
// APP-2 show the same sections, with no network. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues } from "./common";

test("after a restart with no server APP-2 shows the same parent, child, blocker and blocked issue", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:102", { timeout: 60000 });
  await app.press("id:row:102");
  await app.waitFor("id:rel:parents:101", { timeout: 60000 });
  for (const id of ["children:103", "blocked-by:202", "blocks:104"]) expect(app.shows(`id:rel:${id}`)).toBe(true);
  expect(app.accessibility("id:rel:blocked-by:202:state")?.name).toBe("Open");
  // The link into the other project still opens, with no network.
  await app.press("id:rel:blocked-by:202");
  await app.waitFor("id:rel:parents:201", { timeout: 20000 });
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
