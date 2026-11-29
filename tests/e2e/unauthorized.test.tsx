import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a 401 shows one clear problem and leaves the projects unchecked", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Jira check failed. Jira does not accept the token");
  expect(app.texts()).toContain("Problem unauthorized: Jira does not accept the token");
  expect(app.texts()).toContain("About: token / -");
  expect(app.texts()).toContain("Project APP: notChecked");
  expect(app.texts()).toContain("Project OPS: notChecked");
  expect(app.texts()).toContain("Token source: env");
  expectNoToken(app);
});
