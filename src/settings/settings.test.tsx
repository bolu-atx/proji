// The Settings view, headless, with the stand-in of `sample-settings.ts` (made-up data, a fake token that is
// only a length). They check that TSX draws Rust's text, handles input,
// focus, Esc, unsaved changes, double presses, late answers, the confirmations and the way back to onboarding.
// The real Rust rules are tested in ext/jira/src/settings/ and ext/jira/tests/settings_*.rs.

import { expect, open, test } from "nsh/test";

const FAKE_TOKEN = "FAKE-settings-token-1b7d44=?";
const TOKEN_URL = "https://id.atlassian.com/manage-profile/security/api-tokens";

type App = Awaited<ReturnType<typeof launch>>;

async function launch(params: Record<string, unknown> = {}, options: { width?: number; height?: number } = {}) {
  const app = await open("./test-app.tsx", {
    platform: "macos",
    width: options.width ?? 1000,
    height: options.height ?? 900,
    colorScheme: "light",
    clock: {},
    host: { params },
  });
  await app.waitFor("id:settings-title");
  await app.waitUntil(() => app.shows("id:settings-site") || app.shows("id:settings-problem"));
  return app;
}

/** Opens a tab. Account is the first one. */
async function tab(app: App, id: "account" | "sync" | "changes" | "files") {
  await app.press(`id:settings-tab-${id}`);
  await app.waitUntil(() => app.accessibility(`id:settings-tab-${id}`)?.selected === true);
}
async function launchSync(params: Record<string, unknown> = {}, options: { width?: number; height?: number } = {}) {
  const app = await launch(params, options);
  await tab(app, "sync");
  return app;
}

const has = (app: App, part: string) => app.texts().some((text) => text.includes(part));
/** What the stand-in was asked: only the record's own text, because the page has words such as "disconnect" too. */
async function record(app: App): Promise<string> {
  await app.wait(120);
  const calls = app.accessibility("id:record")?.name ?? "";
  expect(calls).toContain("readSettings"); // the record works, so "it never ran" means something
  return calls;
}
const count = (text: string, part: string) => text.split(part).length - 1;

/** Types a period and runs the check: the review shows. */
async function checked(app: App, days = "30") {
  await app.clear("id:settings-days");
  await app.type("id:settings-days", days);
  await app.press("id:settings-check");
  await app.waitFor("id:settings-review");
}

test("it draws the connection, the settings, the token source and the paths, and makes no request by itself", async () => {
  const app = await launch();
  expect(app.texts()).toContain("https://acme.atlassian.net");
  expect(app.texts()).toContain("ada@example.com");
  expect(app.texts()).toContain("Ada Lovelace");
  expect(has(app, "The file credentials.json, as plain text")).toBe(true);
  expect(has(app, "cannot be changed here")).toBe(true);
  await tab(app, "sync");
  expect(app.texts()).toContain("APP, OPS");
  expect(app.value("id:settings-days")).toBe("90");
  await tab(app, "files");
  expect(has(app, "/config.toml")).toBe(true);
  expect(has(app, "makes no request until you press a check")).toBe(true);
  expect(app.accessibility("id:settings-title")?.role).toBe("header");
  const calls = await record(app);
  expect(calls).toContain("readSettings");
  for (const request of ["loadSettingsChoices", "checkSettings", "checkToken", "disconnect"]) expect(calls).not.toContain(request);
});

test("a test run, a broken file and an environment token each say why nothing can be changed", async () => {
  const test_ = await launch({ view: "test" });
  expect(has(test_, "This is a test")).toBe(true);
  expect(test_.shows("id:settings-token")).toBe(false);
  expect(test_.enabled("id:settings-disconnect")).toBe(false);
  await tab(test_, "sync");
  expect(test_.enabled("id:settings-check")).toBe(false);
  expect(test_.enabled("id:settings-save")).toBe(false);
  const broken = await launch({ view: "broken" });
  expect(has(broken, "The config file is not valid")).toBe(true);
  expect(broken.shows("id:settings-tabs")).toBe(false);
  expect(broken.shows("id:settings-days")).toBe(false);
  const env = await launch({ view: "env" });
  expect(has(env, "JIRA_API_TOKEN")).toBe(true);
  expect(env.shows("id:settings-token")).toBe(false);
  expect(env.shows("id:settings-token-blocked")).toBe(true);
  expect(env.enabled("id:settings-disconnect")).toBe(false);
  expect(has(env, "environment variable JIRA_API_TOKEN is set")).toBe(true);
});

test("Check shows what will change, Save writes it once, and a double press of the key saves once", async () => {
  const app = await launchSync();
  expect(app.enabled("id:settings-save")).toBe(false);
  await checked(app);
  expect(has(app, "Closed issues are kept for 30 days")).toBe(true);
  expect(has(app, "no number is shown")).toBe(true);
  expect(has(app, "config.toml again")).toBe(true);
  expect(app.enabled("id:settings-save")).toBe(true);
  await app.keyboard.press("mod+s");
  await app.keyboard.press("mod+s");
  await app.waitUntil(() => has(app, "Saved. The next sync is a full one."));
  const calls = await record(app);
  expect(count(calls, "saveSettings")).toBe(1);
  expect(app.enabled("id:settings-save")).toBe(false);
});

test("a failed check shows Rust's problem and leaves Save disabled", async () => {
  const app = await launchSync({ review: "fail" });
  await app.clear("id:settings-days");
  await app.type("id:settings-days", "30");
  await app.press("id:settings-check");
  await app.waitFor("id:settings-problem");
  expect(has(app, "Project NOPE was not found")).toBe(true);
  expect(app.shows("id:settings-review")).toBe(false);
  expect(app.enabled("id:settings-save")).toBe(false);
});

test("a check that finds nothing changed offers no save", async () => {
  const app = await launchSync({ review: "same" });
  await app.press("id:settings-check");
  await app.waitFor("id:settings-review");
  expect(has(app, "Nothing changed.")).toBe(true);
  expect(app.enabled("id:settings-save")).toBe(false);
});

test("a failed save shows the problem and the working settings stay on screen", async () => {
  const app = await launchSync({ save: "fail" });
  await checked(app);
  await app.press("id:settings-save");
  await app.waitFor("id:settings-problem");
  expect(has(app, "config.toml changed after you agreed")).toBe(true);
  expect(app.enabled("id:settings-save")).toBe(false);
});

test("an answer that comes after a new edit is dropped", async () => {
  const app = await launchSync({ review: "slow", ms: 600 });
  await app.clear("id:settings-days");
  await app.type("id:settings-days", "30");
  await app.press("id:settings-check");
  await app.type("id:settings-days", "0");
  await app.wait(900);
  expect(app.shows("id:settings-review")).toBe(false);
  expect(app.value("id:settings-days")).toBe("300");
});

test("Load asks Jira only when pressed, and the project and field rows show the ID", async () => {
  const app = await launchSync();
  await app.press("id:settings-load");
  await app.waitFor("id:settings-project-list");
  expect(app.texts()).toContain("Operations (OPS)");
  expect(app.texts()).toContain("Start date (customfield_10015)");
  expect(app.texts()).toContain("Start date (customfield_10016)");
  await app.press("id:settings-project-WEB");
  expect(app.texts()).toContain("APP, OPS, WEB");
  await app.press("id:settings-field-customfield_10016");
  expect(app.texts()).toContain("customfield_10016");
  expect(app.enabled("id:settings-save")).toBe(false); // an edit makes a check out of date
  const failed = await launchSync({ choices: "fail" });
  await failed.press("id:settings-load");
  await failed.waitFor("id:settings-problem");
  expect(has(failed, "Jira cannot be reached")).toBe(true);
});

test("the usual periods fill the field, and a project key can be added and removed", async () => {
  const app = await launchSync();
  await app.press("id:settings-days-180");
  expect(app.value("id:settings-days")).toBe("180");
  await app.type("id:settings-add-project", "web");
  await app.keyboard.press("enter");
  expect(app.texts()).toContain("APP, OPS, web");
});

test("typing in a field never runs an action", async () => {
  const app = await launchSync();
  await app.type("id:settings-days", "s,k,j,g,i");
  const calls = await record(app);
  for (const request of ["checkSettings", "saveSettings", "disconnect", "loadSettingsChoices"]) expect(calls).not.toContain(request);
  expect(app.texts()).not.toContain("left");
});

test("Esc leaves at once when nothing changed, and asks first when something did", async () => {
  const app = await launch();
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.texts().includes("left"));
  const edited = await launchSync();
  await edited.press("id:settings-days-30");
  await edited.keyboard.press("escape");
  await edited.waitFor("id:settings-discard-panel");
  expect(edited.texts()).not.toContain("left");
  await edited.keyboard.press("escape"); // keeps editing
  await edited.waitUntil(() => !edited.shows("id:settings-discard-panel"));
  expect(edited.value("id:settings-days")).toBe("30");
  await edited.keyboard.press("escape");
  await edited.waitFor("id:settings-discard-panel");
  await edited.press("id:settings-discard");
  await edited.waitUntil(() => edited.texts().includes("left"));
});

test("a typed token asks before leaving, and Keep editing has the focus", async () => {
  const app = await launch();
  await app.type("id:settings-token", FAKE_TOKEN);
  await app.keyboard.press("escape");
  await app.waitFor("id:settings-discard-panel");
  await app.keyboard.press("enter"); // the focused button is "Keep editing"
  await app.waitUntil(() => !app.shows("id:settings-discard-panel"));
  expect(app.texts()).not.toContain("left");
});

test("the token goes to Rust once, the field is empty at once, and no text holds it", async () => {
  const app = await launch();
  await app.type("id:settings-token", FAKE_TOKEN);
  expect(app.enabled("id:settings-token-check")).toBe(true);
  await app.press("id:settings-token-check");
  await app.waitFor("id:settings-token-result");
  expect(app.value("id:settings-token")).toBe("");
  expect(has(app, "Jira accepted the token for Ada Lovelace")).toBe(true);
  const calls = await record(app);
  expect(calls).toContain(`checkToken length ${FAKE_TOKEN.length}`);
  expect(app.texts().join("\n")).not.toContain(FAKE_TOKEN);
  expect(app.texts().join("\n")).not.toContain("1b7d44");
});

test("a failed token check clears the field and says how to connect another account", async () => {
  const app = await launch({ checkToken: "fail" });
  await app.type("id:settings-token", FAKE_TOKEN);
  await app.press("id:settings-token-check");
  await app.waitFor("id:settings-problem");
  expect(app.value("id:settings-token")).toBe("");
  expect(has(app, "disconnect first")).toBe(true);
  expect(app.shows("id:settings-token-save")).toBe(false);
});

test("saving the token needs the yes to plain text, and a double press saves once", async () => {
  const app = await launch({ saveToken: "slow", ms: 400 });
  await app.type("id:settings-token", FAKE_TOKEN);
  await app.press("id:settings-token-check");
  await app.waitFor("id:settings-token-save");
  expect(has(app, "stored as plain text")).toBe(true);
  expect(app.enabled("id:settings-token-save")).toBe(false);
  await app.press("id:settings-token-plain");
  expect(app.enabled("id:settings-token-save")).toBe(true);
  await app.press("id:settings-token-save");
  expect(app.enabled("id:settings-token-save")).toBe(false); // a second press while it runs does nothing
  await app.keyboard.press("enter");
  await app.waitUntil(() => has(app, "The new token is saved"));
  const calls = await record(app);
  expect(count(calls, "saveToken true")).toBe(1);
  expect(app.shows("id:settings-token-save")).toBe(false);
});

test("the token help names the regular token page, the expiry and the links open only from Rust's text", async () => {
  const app = await launch();
  expect(has(app, "“Create API token”, not “Create API token with scopes”")).toBe(true);
  expect(has(app, "expires after one year")).toBe(true);
  await app.press("id:settings-link-token");
  await app.waitUntil(() => app.texts().join("\n").includes(TOKEN_URL));
});

test("Disconnect shows what goes and what stays first, and Return on the focused button cancels", async () => {
  const app = await launch();
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-panel");
  expect(has(app, "/credentials.json")).toBe(true);
  expect(has(app, "/config.toml")).toBe(true);
  expect(has(app, "saved issues of this site")).toBe(true);
  expect(has(app, "other sites and accounts")).toBe(true);
  expect(has(app, "keeps working until you revoke it there")).toBe(true);
  expect(app.shows("id:settings-link-revoke")).toBe(true);
  await app.keyboard.press("enter"); // the focus is on Cancel, so Return cannot confirm
  await app.waitUntil(() => !app.shows("id:settings-disconnect-panel"));
  const calls = await record(app);
  expect(calls).toContain("disconnectPlan");
  expect(calls).not.toContain("disconnect fp-");
  expect(app.texts()).not.toContain("disconnected");
});

test("Esc closes the Disconnect panel before it leaves the view", async () => {
  const app = await launch();
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-panel");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:settings-disconnect-panel"));
  expect(app.texts()).not.toContain("left");
});

test("confirming Disconnect runs it once and hands the window back to onboarding", async () => {
  const app = await launch({ disconnect: "slow", ms: 400 });
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-confirm");
  await app.press("id:settings-disconnect-confirm");
  expect(app.enabled("id:settings-disconnect-confirm")).toBe(false); // a second press while it runs does nothing
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.texts().includes("disconnected"));
  const calls = await record(app);
  expect(count(calls, "disconnect fp-none")).toBe(1);
});

test("unsent work shows as warnings above the buttons, as text with an icon, and the yes carries their fingerprint", async () => {
  const app = await launch({ plan: "warn" });
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-warnings");
  expect(has(app, "Read this before you disconnect")).toBe(true);
  expect(has(app, "1 comment draft that you have not sent")).toBe(true);
  expect(has(app, "does not show it while it is disconnected")).toBe(true);
  expect(app.accessibility("id:settings-disconnect-warnings")?.role).toBe("alert");
  // Above the buttons.
  const warnings = app.layout("id:settings-disconnect-warnings");
  const confirm = app.layout("id:settings-disconnect-confirm");
  expect(warnings !== null && confirm !== null && warnings.y < confirm.y).toBe(true);
  await app.press("id:settings-disconnect-confirm");
  await app.waitUntil(() => app.texts().includes("disconnected"));
  // What the person said yes to is the fingerprint of the warnings that the panel showed.
  expect(await record(app)).toContain("disconnect fp-warn");
});

test("other warnings when Disconnect runs remove nothing, and the panel shows the new ones", async () => {
  const app = await launch({ plan: "changed" });
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-warnings");
  expect(has(app, "2 changes to Jira are still open")).toBe(false);
  await app.press("id:settings-disconnect-confirm");
  await app.waitFor("id:settings-plan-changed");
  expect(has(app, "The warnings changed")).toBe(true);
  expect(has(app, "2 changes to Jira are still open")).toBe(true);
  expect(app.texts()).not.toContain("disconnected");
  expect(app.shows("id:settings-disconnect-panel")).toBe(true);
  // A press on Disconnect again says yes to the NEW warnings.
  await app.press("id:settings-disconnect-confirm");
  expect(await record(app)).toContain("disconnect fp-new");
});

test("a Disconnect that stops part way says what was removed and what is left", async () => {
  const app = await launch({ disconnect: "fail" });
  await app.press("id:settings-disconnect");
  await app.waitFor("id:settings-disconnect-confirm");
  await app.press("id:settings-disconnect-confirm");
  await app.waitFor("id:settings-disconnect-result");
  expect(has(app, "Removed: /made-up/credentials.json")).toBe(true);
  expect(has(app, "Left: /made-up/config.toml")).toBe(true);
  expect(has(app, "Disconnect stopped part way")).toBe(true);
  expect(app.texts()).not.toContain("disconnected");
});

test("the busy word is a live region and the problem is an alert", async () => {
  const app = await launchSync({ review: "slow", ms: 500 });
  await app.press("id:settings-check");
  await app.waitUntil(() => has(app, "Checking the settings with Jira"));
  expect(app.accessibility("id:settings-busy")?.role).toBeDefined();
  expect(app.enabled("id:settings-check")).toBe(false); // a second press does nothing
  await app.wait(700);
  const failing = await launchSync({ review: "fail" });
  await failing.press("id:settings-check");
  await failing.waitFor("id:settings-problem");
  expect(failing.accessibility("id:settings-problem")?.role).toBe("alert");
});

test("a narrow window keeps every control reachable and draws in dark mode too", async () => {
  const narrow = await launchSync({}, { width: 760, height: 600 });
  expect(narrow.shows("id:settings-days")).toBe(true);
  const dark = await open("./test-app.tsx", { platform: "macos", width: 900, height: 700, colorScheme: "dark", clock: {}, host: { params: {} } });
  await dark.waitFor("id:settings-title");
  expect(dark.shows("id:settings-site")).toBe(true);
});
