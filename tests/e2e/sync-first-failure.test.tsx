import { expect, test } from "nsh/test";
import { expectNoToken, line, openSync, waitForStart } from "./syncCommon";

// The very first sync fails on page 2 of the first project. Page 1 was read, but nothing may be
// saved: no issue, no sync time. A sync stays due.
test("a first sync that fails on a later page saves nothing", async () => {
  const app = await openSync();
  await waitForStart(app, 1);
  await app.waitUntil(
    () => line(app, "Last failure:") !== "Last failure: none" && app.texts().includes("State: idle"),
    { timeout: 240000 },
  );
  expect(line(app, "Last failure:")).toBe("Last failure: unexpectedReply");
  expect(app.texts()).toContain("Last success: none");
  expect(app.texts()).toContain("Rows: 0 Links: 0");
  expect(app.texts()).toContain("Needs sync: true");
  expect(app.texts()).toContain("Revision: 0");
  expect(app.texts()).toContain("Change events: 0");
  expect(app.texts().some((t) => t.startsWith("Issue "))).toBe(false);
  await app.press("id:reload");
  expect(app.texts()).toContain("Rows: 0 Links: 0");
  expectNoToken(app);
});
