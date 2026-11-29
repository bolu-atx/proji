import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a slow Jira ends in a timeout problem", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Problem timeout: Jira did not answer in time");
  expect(app.texts()).toContain("About: site / -");
  expect(app.texts()).toContain("Project APP: notChecked");
  expectNoToken(app);
});
