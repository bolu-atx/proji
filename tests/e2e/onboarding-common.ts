// Shared by the onboarding end-to-end tests. They open the onboarding test app with the REAL Rust
// module (`Onboarding.open()`), against the mock Jira. A test refuses to start outside
// scripts/e2e/run.sh, because the real module could otherwise read the user's settings: run.sh sets
// JIRA_API_BASE, which makes the save a test (it reads and writes no file).

import { open } from "nsh/test";

import { requireE2e, type E2eApp } from "./common";

/** Opens the onboarding screen with the real Rust code, and waits for the first field. */
export async function openOnboarding(): Promise<E2eApp> {
  requireE2e();
  const app = await open("../../src/onboarding/test-app.tsx", {
    platform: "macos",
    width: 1000,
    height: 640,
    host: { params: { real: true } },
  });
  await app.waitFor("id:onboarding-site", { timeout: 60000 });
  return app;
}

/** The mock's email and token, typed into the form. */
export async function fillForm(app: E2eApp, token: string, site = "e2e-company") {
  await app.type("id:onboarding-site", site);
  await app.type("id:onboarding-email", "e2e@example.test");
  await app.type("id:onboarding-token", token);
}
