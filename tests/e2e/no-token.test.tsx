import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("no token is reported, and the projects are not checked", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Problem noToken: No token");
  expect(app.texts()).toContain("About: JIRA_API_TOKEN / -");
  expect(app.texts()).toContain("Project APP: notChecked");
  expect(app.texts()).toContain("Token source: none");
  expectNoToken(app);
});
