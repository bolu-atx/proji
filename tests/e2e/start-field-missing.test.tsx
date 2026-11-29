import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a start field that Jira does not list is a problem", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Start field customfield_10099: failed");
  expect(app.texts()).toContain("Problem startFieldMissing: Start date field not found");
  expect(app.texts()).toContain("Project APP: passed (App Platform)");
  expectNoToken(app);
});
