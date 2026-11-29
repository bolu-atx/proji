// A wrong token with the real Rust module: the mock answers 401 (scripts/e2e/run.sh only).
import { expect, test } from "nsh/test";
import { FAKE_TOKEN, expectNoToken, showsText } from "./common";
import { fillForm, openOnboarding } from "./onboarding-common";

test("a 401 puts a clear error on the token field and keeps the site and the email", async () => {
  const app = await openOnboarding();
  await fillForm(app, FAKE_TOKEN);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-token-error", { timeout: 60000 });
  expect(showsText(app, "Check the email and the token")).toBe(true);
  expect(showsText(app, "Create API token with scopes")).toBe(true);
  expect(showsText(app, "expires")).toBe(true);
  expect(app.value("id:onboarding-site")).toBe("e2e-company");
  expect(app.value("id:onboarding-email")).toBe("e2e@example.test");
  expect(app.value("id:onboarding-token")).toBe("");
  expect(showsText(app, "A token is entered and stays hidden")).toBe(true);
  expectNoToken(app);
});
