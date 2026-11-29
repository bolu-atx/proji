import { expect, test } from "nsh/test";
import { expectNoToken, openChecked, showsText } from "./common";

test("a good setup with several projects and a start field", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Connected to mock.example.test as E2E Tester. 2 projects checked.");
  expect(app.texts()).toContain("Site: mock.example.test");
  expect(app.texts()).toContain("Email: e2e@example.test");
  expect(app.texts()).toContain("Token source: env");
  expect(app.texts()).toContain("Account: acc-e2e-0001 E2E Tester");
  expect(app.texts()).toContain("Project APP: passed (App Platform)");
  expect(app.texts()).toContain("Project OPS: passed (Operations)");
  expect(app.texts()).toContain("Start field customfield_10015: passed (Start date)");
  expect(showsText(app, "Problem ")).toBe(false);
  expectNoToken(app);
});

test("checking again gives the same answer", async () => {
  const app = await openChecked();
  await app.press("id:check");
  await app.waitUntil(() => app.enabled("id:check"));
  expect(app.texts()).toContain("Connected to mock.example.test as E2E Tester. 2 projects checked.");
  expectNoToken(app);
});
