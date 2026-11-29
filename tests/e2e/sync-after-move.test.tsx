import { expect, test } from "nsh/test";
import { ROWS, expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// Issue 90005 moved from APP to OPS in Jira: same ID, new key and project.
test("after a move one row has the same ID and the new key and project", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  expect(app.texts()).toContain("Start #1: notNeeded");
  await app.waitUntil(() => line(app, "Rows:") !== "Rows: 0 Links: 0", { timeout: 60000 });
  expect(line(app, "Issue 90005 ")).toContain("APP-9003 p=APP");
  const lastSuccess = line(app, "Last success:");

  await app.press("id:sync");
  await app.waitUntil(() => app.texts().includes("Change events: 1"), { timeout: 240000 });
  await app.waitUntil(() => line(app, "Issue 90005 ")?.includes("OPS-9002 p=OPS") === true, { timeout: 60000 });
  expect(app.texts()).toContain(`Rows: ${ROWS} Links: 1`);
  expect(app.texts().filter((t) => t.startsWith("Issue 90005 ")).length).toBe(1);
  expect(app.texts().some((t) => t.includes("APP-9003"))).toBe(false);
  expect(line(app, "Last success:")).not.toBe(lastSuccess);
  expect(app.texts()).toContain("Revision: 2");
  expectNoToken(app);
});
