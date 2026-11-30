// The onboarding flow with the real Rust module, against the mock Jira (scripts/e2e/run.sh only).
// A test server is in use, so the save is a test: no file is read or written. The runner checks
// that no config.toml or credentials.json appeared, and scans every output for the token.
import { expect, test } from "nsh/test";
import { FAKE_TOKEN, expectNoToken, showsText } from "./common";
import { fillForm, openOnboarding } from "./onboarding-common";

test("a short name becomes the address, and the whole flow ends at the test's 'not saved' step", async () => {
  const app = await openOnboarding();
  expect(app.texts()).toContain("Welcome to proji");
  await fillForm(app, FAKE_TOKEN);
  expect(app.texts()).toContain("proji will use https://e2e-company.atlassian.net");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  expect(app.texts()).toContain("https://e2e-company.atlassian.net");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-projects", { timeout: 60000 });
  expect(showsText(app, "Signed in as E2E Tester.")).toBe(true);
  expect(app.texts()).toContain("App Platform (APP)");
  expect(app.texts()).toContain("Operations (OPS)");
  expect(app.texts()).toContain("2 projects.");
  expect(app.enabled("id:onboarding-next")).toBe(false);
  await app.type("id:onboarding-filter", "oper");
  expect(app.texts()).toContain("1 of 2 projects match.");
  expect(app.shows("id:onboarding-project-APP")).toBe(false);
  await app.press("id:onboarding-project-OPS");
  await app.clear("id:onboarding-filter");
  await app.press("id:onboarding-project-APP");
  expect(app.texts()).toContain("2 selected");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
  expect(showsText(app, "This is a test: JIRA_API_BASE is set")).toBe(true);
  expect(app.texts().filter((text) => text === "not touched").length).toBe(2);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  expect(app.texts()).toContain("Nothing was saved");
  await app.press("id:onboarding-finish");
  // The outcome shows as a line of its own in the test app (a hidden view has no accessibility
  // entry and is not in the texts).
  expect(app.accessibility("id:outcome")?.name).toContain("done: Nothing was saved");
  expect(app.texts()).toContain("done: Nothing was saved");
  expectNoToken(app);
});

test("an example address is refused before anything is sent", async () => {
  const app = await openOnboarding();
  await fillForm(app, FAKE_TOKEN, "https://your-company.invalid");
  await app.keyboard.press("enter");
  await app.waitFor("id:onboarding-site-error");
  expect(showsText(app, "That is an example address")).toBe(true);
  expect(app.shows("id:onboarding-address")).toBe(false);
  expectNoToken(app);
});

test("an http address and a name with a path are refused", async () => {
  const app = await openOnboarding();
  await app.type("id:onboarding-email", "e2e@example.test");
  await app.type("id:onboarding-token", FAKE_TOKEN);
  for (const bad of ["http://e2e-company.atlassian.net", "e2e-company.atlassian.net/jira", "https://user@e2e-company.atlassian.net"]) {
    await app.clear("id:onboarding-site");
    await app.type("id:onboarding-site", bad);
    expect(app.enabled("id:onboarding-next")).toBe(false);
    expect(app.texts().some((text) => text.startsWith("proji will use"))).toBe(false);
  }
});
