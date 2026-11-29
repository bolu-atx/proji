// Shared by the end-to-end tests. Every test opens the real Rust code: nothing replaces `jira`.
// scripts/e2e/run.sh sets PROJI_CONFIG_DIR, PROJI_DATA_DIR, JIRA_API_BASE and JIRA_API_TOKEN for
// the scenario. These tests are not meant to be run by hand.

import { expect, open } from "nsh/test";

/** The fake token of scripts/e2e/fixtures/jira-multi.json. It protects nothing. */
export const FAKE_TOKEN = "FAKE-proji-e2e-token-4c1d9b=?>";

export type E2eApp = Awaited<ReturnType<typeof open>>;

/** Opens the test app and waits until Rust has answered. */
export async function openChecked(): Promise<E2eApp> {
  const app = await open("./App.tsx", { platform: "macos", width: 900, height: 700 });
  await app.waitUntil(() => !app.texts().includes("Checking..."), { timeout: 60000 });
  return app;
}

/** Emails whose Base64 form is checked: the fixture's and the one in a scenario's config.toml. */
const EMAILS = ["e2e@example.test", "other@example.test"];

/** Every form that a leak of the fake token could take, with a name. The Base64 forms are the
 * Basic auth value (`email:token`), standard and URL-safe, with and without padding. */
function leakForms(): [string, string][] {
  const forms: [string, string][] = [
    ["plain", FAKE_TOKEN],
    ["percent", encodeURIComponent(FAKE_TOKEN)],
  ];
  for (const email of EMAILS) {
    const std = btoa(`${email}:${FAKE_TOKEN}`);
    const url = std.replace(/\+/g, "-").replace(/\//g, "_");
    forms.push(
      [`b64-std-pad (${email})`, std],
      [`b64-std-nopad (${email})`, std.replace(/=+$/, "")],
      [`b64-url-pad (${email})`, url],
      [`b64-url-nopad (${email})`, url.replace(/=+$/, "")],
    );
  }
  return forms;
}

/** Fails if the fake token is anywhere the UI or NSH Storage can show it, in any form. A failure
 * names the forms. It never shows the text. */
export function expectNoToken(app: E2eApp) {
  const everything = `${app.texts().join("\n")}\n${JSON.stringify(app.storage())}`;
  const found = leakForms()
    .filter(([, form]) => everything.includes(form))
    .map(([name]) => name);
  expect(found).toEqual([]);
  expect(everything).not.toContain("FAKE-proji");
}

/** True if some text on screen contains `part`. */
export function showsText(app: E2eApp, part: string): boolean {
  return app.texts().some((text) => text.includes(part));
}

/** Stops the test unless scripts/e2e/run.sh started it. The tests that open the real App.tsx run its real
 * `Setup.check()`, which reads settings and calls a Jira site, so they must run only against the mock
 * server and the temporary folders that run.sh sets. run.sh sets PROJI_E2E=1 for the test only. A test
 * file can read it: `process.env` holds the real environment there (the app cannot see it). */
export function requireE2e() {
  let value: string | undefined;
  try {
    value = process.env["PROJI_E2E"];
  } catch {
    value = undefined;
  }
  if (value !== "1") {
    throw new Error("this test must run under scripts/e2e/run.sh (it opens the real App.tsx and runs the real setup check)");
  }
}

/** Opens the real App.tsx, runs its real setup check against the mock Jira, and waits for the result.
 * It refuses to start outside run.sh. */
export async function openRealApp(): Promise<E2eApp> {
  requireE2e();
  const app = await open("../../App.tsx", { platform: "macos", width: 1000, height: 640 });
  await app.waitUntil(() => app.enabled("id:setup-check") && !showsText(app, "Checking the Jira setup"), { timeout: 60000 });
  return app;
}
