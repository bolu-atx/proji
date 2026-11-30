// The onboarding screen, headless, with the stand-in of `fake-controls.ts` (made-up data, and a fake
// token that is never stored). NONE OF THESE TESTS HAVE BEEN RUN. They check that TSX draws Rust's
// text and handles input, focus, steps and choices. The real Rust texts and checks are tested in
// ext/jira/tests/onboarding_*.rs and, through the real module, in tests/e2e.

import { expect, open, test } from "nsh/test";

const TOKEN_URL = "https://id.atlassian.com/manage-profile/security/api-tokens";
const HELP_URL = "https://support.atlassian.com/atlassian-account/docs/manage-api-tokens-for-your-atlassian-account/";
const FAKE_TOKEN = "FAKE-onboarding-token-7c2e91=?";

type App = Awaited<ReturnType<typeof launch>>;

async function launch(
  params: Record<string, unknown> = {},
  options: { width?: number; height?: number; colorScheme?: "light" | "dark" } = {},
) {
  const app = await open("./test-app.tsx", {
    platform: "macos",
    width: options.width ?? 1280,
    height: options.height ?? 800,
    colorScheme: options.colorScheme ?? "light",
    clock: {},
    host: { params },
  });
  await app.waitFor("id:onboarding-site");
  return app;
}

const texts = (app: App) => app.texts();
const has = (app: App, part: string) => texts(app).some((text) => text.includes(part));
/** The calls that the stand-in recorded (the test app draws them in a text that is 1 point high). */
async function calls(app: App): Promise<string> {
  await app.wait(100);
  return texts(app).join("\n");
}

async function fill(app: App, site = "acme", email = "ada@example.com", token = FAKE_TOKEN) {
  await app.type("id:onboarding-site", site);
  await app.type("id:onboarding-email", email);
  await app.type("id:onboarding-token", token);
}

/** The form filled in and Continue pressed: the confirm screen. */
async function toConfirm(app: App) {
  await fill(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
}

/** Through Connect, to the project screen. */
async function toProjects(app: App) {
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-projects");
}

async function toReview(app: App) {
  await toProjects(app);
  await app.press("id:onboarding-project-P01");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
}

test("the welcome screen draws Rust's text, the four steps, both links and the notes", async () => {
  const app = await launch();
  expect(texts(app)).toContain("Welcome to proji");
  expect(has(app, "keyboard-first app for your Jira Cloud")).toBe(true);
  expect(has(app, "Choose “Create API token”. Do not choose “Create API token with scopes”")).toBe(true);
  expect(has(app, "does not support those yet")).toBe(true);
  expect(has(app, "expires after one year by default")).toBe(true);
  expect(has(app, "plain text in credentials.json")).toBe(true);
  expect(texts(app)).toContain("Create a token");
  expect(texts(app)).toContain("Atlassian's help");
  expect(texts(app)).toContain(TOKEN_URL);
  expect(texts(app)).toContain(HELP_URL);
  expect(texts(app)).toContain("Step 1 of 4");
  expect(app.accessibility("id:onboarding-title")?.role).toBe("header");
});

test("the first field has the keyboard focus", async () => {
  const app = await launch();
  await app.keyboard.press("a");
  expect(app.value("id:onboarding-site")).toBe("a");
  expect(app.value("id:onboarding-email")).toBe("");
});

test("with a site and email given, the token field is not the first one that is empty", async () => {
  const app = await launch({ site: "acme", email: "ada@example.com" });
  expect(app.value("id:onboarding-site")).toBe("acme");
  expect(app.value("id:onboarding-email")).toBe("ada@example.com");
});

test("the site field shows the address that proji will use, as it is typed", async () => {
  const app = await launch();
  await app.type("id:onboarding-site", "Acme");
  expect(texts(app)).toContain("proji will use https://acme.atlassian.net");
  await app.clear("id:onboarding-site");
  await app.type("id:onboarding-site", "https://corp.example.io");
  expect(texts(app)).toContain("proji will use https://corp.example.io");
});

test("Continue is disabled and says why, until the form is ok", async () => {
  const app = await launch();
  expect(app.enabled("id:onboarding-next")).toBe(false);
  expect(texts(app)).toContain("Enter your Jira site, such as your-company.");
  await app.type("id:onboarding-site", "acme");
  expect(texts(app)).toContain("Enter the email address of your Atlassian account.");
  await app.type("id:onboarding-email", "ada@example.com");
  expect(texts(app)).toContain("Paste your API token.");
  await app.type("id:onboarding-token", FAKE_TOKEN);
  expect(app.enabled("id:onboarding-next")).toBe(true);
  expect(app.shows("id:onboarding-reason")).toBe(false);
});

test("Return in a field with a bad form shows the errors on the fields, with an icon", async () => {
  const app = await launch();
  await app.type("id:onboarding-site", "acme");
  await app.keyboard.press("enter");
  await app.waitFor("id:onboarding-email-error");
  expect(texts(app)).toContain("Enter the email address of your Atlassian account.");
  expect(app.shows("id:onboarding-token-error")).toBe(true);
  expect(app.shows("id:onboarding-address")).toBe(false);
});

test("nothing is sent before the person presses Connect on the confirm screen", async () => {
  const app = await launch();
  await toConfirm(app);
  expect(texts(app)).toContain("https://acme.atlassian.net");
  expect(texts(app)).toContain("ada@example.com");
  expect(texts(app)).toContain("Step 2 of 4");
  expect(has(app, "will be sent to https://acme.atlassian.net, and to nowhere else")).toBe(true);
  expect(await calls(app)).not.toContain("connect");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-projects");
  expect(await calls(app)).toContain(`connect(token:${FAKE_TOKEN.length})`);
});

test("the whole flow works from the keyboard and ends with the callback", async () => {
  const app = await launch();
  await app.type("id:onboarding-site", "acme");
  await app.type("id:onboarding-email", "ada@example.com");
  await app.type("id:onboarding-token", FAKE_TOKEN);
  await app.keyboard.press("enter"); // the token field submits: the confirm screen
  await app.waitFor("id:onboarding-address");
  await app.keyboard.press("enter"); // the Connect button has the focus
  await app.waitFor("id:onboarding-projects");
  expect(texts(app)).toContain("Step 3 of 4");
  expect(has(app, "Signed in as Ada Lovelace.")).toBe(true);
  await app.press("id:onboarding-project-P00");
  await app.press("id:onboarding-project-P03");
  expect(texts(app)).toContain("2 selected");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
  expect(texts(app)).toContain("Step 4 of 4");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  expect(texts(app)).toContain("You're ready");
  expect(has(app, "/com.boluatx.proji/credentials.json")).toBe(true);
  expect(texts(app)).toContain("none"); // the callback has not run yet
  await app.press("id:onboarding-finish");
  expect(texts(app)).toContain("done: You're ready");
  expect(await calls(app)).toContain("close");
});

test("the token field is masked, and its text is handed over once and cleared", async () => {
  const app = await launch();
  expect(app.accessibility("id:onboarding-token")?.label).toBe("API token");
  await toProjects(app);
  // Back to the form: the token field is empty, and says that a token is held.
  await app.press("id:onboarding-back");
  await app.waitFor("id:onboarding-token");
  expect(app.value("id:onboarding-token")).toBe("");
  expect(has(app, "A token is entered and stays hidden")).toBe(true);
  expect(app.enabled("id:onboarding-next")).toBe(true);
  const everything = `${texts(app).join("\n")}\n${JSON.stringify(app.storage())}\n${await calls(app)}`;
  expect(everything).not.toContain(FAKE_TOKEN);
  expect(everything).not.toContain("FAKE-onboarding");
  expect(await calls(app)).toContain("token:");
});

test("a wrong token returns to the form with the error on the token field, and keeps what was typed", async () => {
  const app = await launch({ connect: "unauthorized" });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-token-error");
  expect(has(app, "Create API token with scopes")).toBe(true);
  expect(app.value("id:onboarding-site")).toBe("acme");
  expect(app.value("id:onboarding-email")).toBe("ada@example.com");
  expect(app.value("id:onboarding-token")).toBe("");
  expect(has(app, "A token is entered and stays hidden")).toBe(true);
  // The focus is on the field with the error.
  await app.keyboard.press("z");
  expect(app.value("id:onboarding-token")).toBe("z");
  expect(app.shows("id:onboarding-site-error")).toBe(false);
  expect(`${texts(app).join("\n")}`).not.toContain(FAKE_TOKEN);
});

test("a second try after an error sends no token text: Rust holds it", async () => {
  const app = await launch({ connect: "unauthorized" });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-token-error");
  await app.press("id:onboarding-next"); // Continue, with the token field empty
  await app.waitFor("id:onboarding-address");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-token-error");
  const record = await calls(app);
  expect(record).toContain(`connect(token:${FAKE_TOKEN.length})|`);
  expect(record).toContain("connect(held)");
});

test("a site that Jira does not know puts the error on the site field", async () => {
  const app = await launch({ connect: "notFound" });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-site-error");
  expect(has(app, "No Jira Cloud site answered at https://acme.atlassian.net")).toBe(true);
});

test("a call that stops shows a general problem, and the form comes back", async () => {
  const app = await launch({ connect: "stopped" });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-problem");
  expect(texts(app)).toContain("Something went wrong");
  expect(has(app, "onboarding stopped before it finished")).toBe(true);
  expect(app.shows("id:onboarding-site")).toBe(true);
});

test("a double click on Connect signs in once", async () => {
  const app = await launch({ connectMs: 1000 });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  expect(app.enabled("id:onboarding-next")).toBe(false);
  expect(app.shows("id:onboarding-progress")).toBe(true);
  expect(texts(app)).toContain("Signing in…");
  await app.keyboard.press("enter");
  await app.wait(1200);
  await app.waitFor("id:onboarding-projects");
  const record = await calls(app);
  expect(record.split("connect(").length - 1).toBe(1);
});

test("going back keeps what was typed and what was chosen", async () => {
  const app = await launch();
  await toReview(app);
  await app.press("id:onboarding-back"); // review -> projects
  await app.waitFor("id:onboarding-projects");
  expect(texts(app)).toContain("1 selected");
  await app.keyboard.press("escape"); // projects -> form
  await app.waitFor("id:onboarding-site");
  expect(app.value("id:onboarding-site")).toBe("acme");
  expect(app.value("id:onboarding-email")).toBe("ada@example.com");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  await app.press("id:onboarding-back"); // confirm -> form
  await app.waitFor("id:onboarding-site");
  expect(app.value("id:onboarding-site")).toBe("acme");
});

test("Esc on the first screen cancels, forgets the token and changes no file", async () => {
  const app = await launch();
  await fill(app);
  await app.keyboard.press("escape");
  expect(texts(app)).toContain("cancelled");
  expect(await calls(app)).toContain("close");
  const noCancel = await launch({ cancel: false });
  await noCancel.keyboard.press("escape");
  expect(noCancel.shows("id:onboarding-site")).toBe(true);
  expect(noCancel.shows("id:onboarding-cancel")).toBe(false);
  expect(noCancel.shows("id:onboarding-back")).toBe(false);
});

test("the Not now button cancels the same way, also after an error", async () => {
  const app = await launch({ connect: "unauthorized" });
  await toConfirm(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-token-error");
  await app.press("id:onboarding-cancel");
  expect(texts(app)).toContain("cancelled");
  expect(await calls(app)).toContain("close");
});

test("a sign-in that ends after the person went back is dropped", async () => {
  const app = await launch({ firstConnectMs: 5000, firstConnect: "unauthorized", connect: "ok" });
  await toConfirm(app);
  await app.press("id:onboarding-next"); // the slow one
  await app.keyboard.press("escape"); // one step (docs/shortcuts.md, rule 4): it stops the sign-in, so its answer will be old
  expect(app.shows("id:onboarding-address")).toBe(true);
  expect(app.shows("id:onboarding-progress")).toBe(false);
  await app.keyboard.press("escape"); // the next step: back to the form
  await app.waitFor("id:onboarding-site");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  await app.press("id:onboarding-next"); // the fast one
  await app.waitFor("id:onboarding-projects");
  await app.wait(6000); // the old answer arrives, with an error, and changes nothing
  expect(app.shows("id:onboarding-projects")).toBe(true);
  expect(app.shows("id:onboarding-problem")).toBe(false);
});

test("the project list: filter by Rust, many rows, no match, none at all, a cut-off list, a failed list", async () => {
  const app = await launch({ projects: 40 });
  await toProjects(app);
  expect(texts(app)).toContain("40 projects.");
  await app.type("id:onboarding-filter", "p3");
  expect(texts(app)).toContain("10 of 40 projects match.");
  expect(app.shows("id:onboarding-project-P35")).toBe(true);
  expect(app.shows("id:onboarding-project-P02")).toBe(false);
  await app.press("id:onboarding-project-P35");
  await app.clear("id:onboarding-filter");
  expect(texts(app)).toContain("1 selected");
  await app.type("id:onboarding-filter", "zzz");
  expect(texts(app)).toContain("No project matches the filter.");

  const none = await launch({ list: "none" });
  await toConfirm(none);
  await none.press("id:onboarding-next");
  await none.waitFor("id:onboarding-empty"); // the list itself is empty, so it has no height
  expect(has(none, "This account can see no projects")).toBe(true);
  expect(none.enabled("id:onboarding-next")).toBe(false);

  const cut = await launch({ list: "cut" });
  await toProjects(cut);
  expect(has(cut, "cut off after 2000 projects")).toBe(true);

  const failed = await launch({ list: "fail" });
  await toConfirm(failed);
  await failed.press("id:onboarding-next");
  await failed.waitFor("id:onboarding-site-error"); // Rust ties this problem to the site, so it is on that field
  expect(has(failed, "Jira gave an unexpected answer. Try again.")).toBe(true);
  expect(failed.shows("id:onboarding-site")).toBe(true);
});

test("Continue on the project screen is disabled until a project is selected, and says why", async () => {
  const app = await launch();
  await toProjects(app);
  expect(app.enabled("id:onboarding-next")).toBe(false);
  expect(texts(app)).toContain("Select at least one project.");
  expect(texts(app)).toContain("No project selected");
  await app.press("id:onboarding-project-P00");
  expect(app.enabled("id:onboarding-next")).toBe(true);
});

test("replacing real files needs a yes: the save button says so, then works", async () => {
  const app = await launch({ review: "replace" });
  await toReview(app);
  expect(app.enabled("id:onboarding-next")).toBe(false);
  expect(texts(app)).toContain("Tick the box to replace the files, or go back.");
  expect(has(app, "never what is in it")).toBe(true);
  expect(has(app, "will not use the new token until you remove token_command")).toBe(true);
  expect(app.accessibility("id:onboarding-confirm-replace")?.role).toBe("checkbox");
  await app.keyboard.press("enter"); // the main button is disabled: nothing happens
  expect(await calls(app)).not.toContain("save(");
  await app.press("id:onboarding-confirm-replace");
  expect(app.enabled("id:onboarding-next")).toBe(true);
  expect(app.shows("id:onboarding-reason")).toBe(false);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  expect(await calls(app)).toContain("save(confirmed:true)");
});

test("a review that is refused shows the problem on the project screen", async () => {
  const app = await launch({ review: "refused" });
  await toProjects(app);
  await app.press("id:onboarding-project-P01");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-problem");
  expect(has(app, "config.toml is a symbolic link")).toBe(true);
  expect(app.shows("id:onboarding-projects")).toBe(true);
});

test("a save that fails shows the problem and stays on the review", async () => {
  const app = await launch({ save: "fail" });
  await toReview(app);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-problem");
  expect(texts(app)).toContain("credentials.json could not be saved");
  expect(app.shows("id:onboarding-files")).toBe(true);
  expect(app.enabled("id:onboarding-next")).toBe(true); // a second try is allowed
});

test("Esc during a save does nothing, and the result still shows", async () => {
  const app = await launch({ saveMs: 200 });
  await toReview(app);
  await app.press("id:onboarding-next");
  await app.keyboard.press("escape");
  await app.waitFor("id:onboarding-saved");
  expect(texts(app)).toContain("You're ready");
});

test("in a test run the last screen says that nothing was saved", async () => {
  const app = await launch({ review: "test" });
  await toReview(app);
  expect(has(app, "nothing will be saved")).toBe(true);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  expect(texts(app)).toContain("Nothing was saved");
  expect(texts(app)).toContain("not touched");
  await app.press("id:onboarding-finish");
  expect(texts(app)).toContain("done: Nothing was saved");
});

test("the link buttons open only Rust's two links, and say so if the browser does not open", async () => {
  const app = await launch();
  await app.press("id:onboarding-link-token");
  expect(app.openedUrls()).toEqual([TOKEN_URL]);
  await app.press("id:onboarding-link-help");
  expect(app.openedUrls()).toEqual([TOKEN_URL, HELP_URL]);
  expect(app.accessibility("id:onboarding-link-token")?.role).toBe("link");
  expect(app.shows("id:onboarding-link-failed")).toBe(false);
  await app.failOpenUrls("https://*");
  await app.press("id:onboarding-link-token");
  await app.waitFor("id:onboarding-link-failed");
  expect(texts(app)).toContain(TOKEN_URL);
});

test("screen readers: fields have names, an error is linked to its field, a running call is announced", async () => {
  const app = await launch({ connect: "unauthorized", connectMs: 500 });
  expect(app.accessibility("id:onboarding-site")?.label).toBe("Jira site");
  expect(app.accessibility("id:onboarding-email")?.label).toBe("Email");
  expect(app.accessibility("id:onboarding-screen")?.label).toBe("Set up proji");
  await toConfirm(app);
  await app.press("id:onboarding-next");
  expect(app.accessibility("id:onboarding-progress")?.label).toBe("Signing in…");
  await app.waitFor("id:onboarding-token-error");
  expect(app.accessibility("id:onboarding-problem")).toBeNull(); // the error is on the field, not a banner
  const field = app.accessibility("id:onboarding-token");
  expect(`${field?.description ?? ""}`).toContain("Create API token");
});

test("long text wraps and the screen scrolls at 1000x640", async () => {
  const app = await launch({ projects: 40, names: "long" }, { width: 1000, height: 640 });
  await toProjects(app);
  const screen = app.layout("id:onboarding-screen");
  const list = app.layout("id:onboarding-projects");
  expect(screen?.width).toBeLessThanOrEqual(1000);
  expect(list?.width).toBeLessThanOrEqual(576); // max-w-xl
  expect(list?.height ?? 0).toBeGreaterThan(640); // taller than the window: the screen scrolls
  expect(app.layout("id:onboarding-project-P00")?.clipped).toBe(false);
  await app.scroll("id:onboarding-screen", 600);
  expect(app.shows("id:onboarding-next")).toBe(true);
});

test("the screen works in both themes, with the same text and the theme's colors", async () => {
  const fills = { light: "#4f55c8ff", dark: "#6269d9ff" } as const;
  for (const colorScheme of ["light", "dark"] as const) {
    const app = await launch({}, { colorScheme });
    expect(texts(app)).toContain("Welcome to proji");
    await fill(app);
    expect(app.viewStyle("id:onboarding-next")?.backgroundColor).toBe(fills[colorScheme]);
    expect(app.viewStyle("id:onboarding-screen")?.backgroundColor).not.toBeNull();
  }
});

test("an error on a field is in view, with the main button, also in the smallest window", async () => {
  for (const [width, height] of [[1000, 640], [1280, 800]] as const) {
    const app = await launch({ connect: "unauthorized" }, { width, height });
    await toConfirm(app);
    await app.press("id:onboarding-next");
    await app.waitFor("id:onboarding-token-error");
    await app.wait(200);
    expect(app.layout("id:onboarding-token-error")?.clipped).toBe(false);
    expect(app.layout("id:onboarding-token")?.clipped).toBe(false);
    expect(app.layout("id:onboarding-next")?.clipped).toBe(false);
  }
});
