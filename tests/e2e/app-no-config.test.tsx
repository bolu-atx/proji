// The real App.tsx and the real Rust core, with no config file (scripts/e2e/run.sh only). run.sh sets
// JIRA_API_BASE, so onboarding is in test mode: it saves nothing. NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";

test("with no config file the app starts onboarding, not the setup screen or a list", async () => {
  const app = await openReal();
  await app.waitFor("id:onboarding-screen", { timeout: 60000 });
  expect(app.texts()).toContain("Welcome to proji");
  expect(app.shows("id:setup-screen")).toBe(false);
  expect(app.shows("id:list")).toBe(false);
  expect(app.texts()).not.toContain("Problems");
  expectNoToken(app);
});

test("Not now shows the setup screen with the real check, and Set up again opens onboarding", async () => {
  const app = await openReal();
  await app.waitFor("id:onboarding-screen", { timeout: 60000 });
  await app.press("id:onboarding-cancel");
  await app.waitFor("id:setup-check", { timeout: 60000 });
  await app.waitUntil(() => app.enabled("id:setup-check") && !showsText(app, "Checking the Jira setup"), { timeout: 60000 });
  expect(app.shows("id:onboarding-screen")).toBe(false);
  expect(showsText(app, "Setup is not complete. No config file")).toBe(true);
  expect(app.texts()).toContain("No config file");
  expect(showsText(app, "with the settings site, email and projects.")).toBe(true);
  expect(app.texts()).not.toContain("Projects");
  expect(app.texts()).toContain("Problems");
  expect(app.texts()).toContain("Set up again");
  expectNoToken(app);
  await app.press("id:setup-again");
  await app.waitFor("id:onboarding-screen", { timeout: 60000 });
  expect(app.shows("id:setup-screen")).toBe(false);
  expectNoToken(app);
});
