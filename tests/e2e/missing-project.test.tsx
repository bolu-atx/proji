import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("one missing project does not hide the good ones", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("1 problem found.");
  expect(app.texts()).toContain("Project APP: passed (App Platform)");
  expect(app.texts()).toContain("Project NOPE: failed");
  expect(app.texts()).toContain("Project OPS: passed (Operations)");
  expect(app.texts()).toContain("Problem projectNotFound: Project not found");
  expect(app.texts()).toContain("About: projects / NOPE");
  expectNoToken(app);
});
