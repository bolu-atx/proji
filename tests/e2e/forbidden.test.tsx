import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a 403 shows a forbidden problem for the account", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Problem forbidden: Jira refuses this account");
  expect(app.texts()).toContain("About: email / -");
  expect(app.texts()).toContain("Project APP: notChecked");
  expectNoToken(app);
});
