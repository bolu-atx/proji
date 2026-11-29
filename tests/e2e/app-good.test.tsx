// The real App.tsx and the real Rust core, against the mock Jira (scripts/e2e/run.sh only).
import { expect, test } from "nsh/test";
import { expectNoToken, openRealApp, showsText } from "./common";

test("the app shows a good setup: summary, settings and each project", async () => {
  const app = await openRealApp();
  expect(app.texts()).toContain("Connected to mock.example.test as E2E Tester. 2 projects checked.");
  for (const text of ["Site", "mock.example.test", "Email", "e2e@example.test", "Token from", "the JIRA_API_TOKEN setting"]) {
    expect(app.texts()).toContain(text);
  }
  expect(app.texts()).toContain("App Platform (APP)");
  expect(app.texts()).toContain("Operations (OPS)");
  expect(app.texts().filter((text) => text === "Passed").length).toBe(2);
  expect(showsText(app, "Problems")).toBe(false);
  // The account ID and the token are never on screen.
  expect(showsText(app, "acc-e2e-0001")).toBe(false);
  expectNoToken(app);
});

test("checking again with the button gives the same answer", async () => {
  const app = await openRealApp();
  await app.press("id:setup-check");
  await app.waitUntil(() => app.enabled("id:setup-check"));
  expect(app.texts()).toContain("Connected to mock.example.test as E2E Tester. 2 projects checked.");
  expectNoToken(app);
});
