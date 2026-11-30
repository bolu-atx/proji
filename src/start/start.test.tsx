// The root of the app (`src/start/start-app.tsx`): onboarding or the issue list, and the way between them.
// Every test opens the SAME `StartApp` as App.tsx, in `src/start/test-start-app.tsx`: `Onboarding.status`,
// `Onboarding.open`, `Library.open` and `Setup.check` are answered inside the app, from plain data and commands
// (`start-bridge-client.ts`). The real App.tsx cannot give those answers headless: a stand-in session that a test
// passes to `open` loses its methods. `App.test.tsx` opens the real App.tsx and checks its wiring.
// The stand-in onboarding session is `src/onboarding/fake-controls.ts`: made-up data and a fake token.
// Every sentence is the stand-in's or Rust's `Onboarding.copy()`: these tests check order, mounting,
// shortcuts and what closes when.

import { expect, test } from "nsh/test";
import type { Status, StatusReason } from "jira";

import { closedData, CONFIG_MISSING } from "../issues/stand-in";
import { DEFAULT_SCENARIO, type Scenario } from "../onboarding/fake-controls";
import type { StandSpec, StatusStep } from "./start-bridge-protocol";
import { openStart, StartClient } from "./start-bridge-client";

const FAKE_TOKEN = "FAKE-start-token-5d8a02=?";

const status = (reason: StatusReason, extra: Partial<Status> = {}): Status => ({
  needed: reason === "notSetUp" || reason === "needsToken",
  reason,
  title: reason,
  message: "",
  localTest: false,
  canStartOver: reason === "brokenConfig" || reason === "brokenToken",
  site: null,
  email: null,
  ...extra,
});
const value = (reason: StatusReason, extra: Partial<Status> = {}): StatusStep => ({ kind: "value", status: status(reason, extra) });

const SETUP_PROBLEM = { code: "noToken", title: "No token", fix: "Set JIRA_API_TOKEN.", setting: null, project: null } as const;
/** Saved issues and a setup problem: the list with a banner. */
const withBanner = (): StandSpec => ({ attention: { problem: SETUP_PROBLEM, setup: true } });
const closed = (problem = CONFIG_MISSING): StandSpec => closedData(problem);

/** Opens the app. `log` holds every call, in order. `stands` are the sessions that `Library.open` gives, in order
 * (the last one again after that). `fake` tells about the onboarding sessions that were made. */
async function launch(
  options: {
    status?: StatusStep[];
    stands?: StandSpec[];
    scenario?: Partial<Scenario>;
    onboarding?: "open" | "hold" | "reject";
    wait?: string;
  } = {},
) {
  const client = new StartClient({
    status: options.status ?? [value("ready")],
    stands: options.stands ?? [{}],
    onboarding: { scenario: { ...DEFAULT_SCENARIO, ...options.scenario }, kind: options.onboarding ?? "open" },
  });
  const app = await openStart(client, { wait: options.wait });
  return { app, client, log: client.log, checks: client.checks };
}

type App = Awaited<ReturnType<typeof launch>>["app"];
const count = (log: string[], name: string) => log.filter((entry) => entry === name).length;
const everything = (app: App) => `${app.texts().join("\n")}\n${JSON.stringify(app.storage())}`;

/** The form, Continue, Connect, one project, Continue, and the save: to the last screen. */
async function saveThrough(app: App, options: { site?: string; email?: string } = {}) {
  if (options.site !== undefined) await app.type("id:onboarding-site", options.site);
  if (options.email !== undefined) await app.type("id:onboarding-email", options.email);
  await app.type("id:onboarding-token", FAKE_TOKEN);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-projects");
  await app.press("id:onboarding-project-P01");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
}

test("while the status is read, the window shows only its background", async () => {
  const { app, log, client } = await launch({ status: [{ kind: "hold" }] });
  await app.waitUntil(() => log.includes("status"));
  for (const id of ["id:onboarding-screen", "id:list", "id:state:loading", "id:setup-screen"]) expect(app.shows(id)).toBe(false);
  await client.settleStatus({ kind: "value", status: status("ready") });
  await app.waitFor("id:list");
});

test("not set up: onboarding shows. There is no database, so Library.open is never called", async () => {
  const { app, log, checks } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  expect(log).toEqual(["status", "onboarding.open"]);
  expect(app.shows("id:list")).toBe(false);
  expect(app.shows("id:setup-screen")).toBe(false);
  expect(checks.calls).toBe(0);
  expect(app.texts()).toContain("Welcome to proji");
});

for (const reason of ["ready", "brokenConfig", "brokenToken"] as const) {
  test(`${reason}: the saved issues show at once and onboarding does not start`, async () => {
    const stand = reason === "ready" ? {} : withBanner();
    const { app, log, checks } = await launch({ status: [value(reason)], stands: [stand], wait: "id:list" });
    await app.waitUntil(() => log.includes("startSyncing#0"));
    expect(log).toEqual(["status", "library.open", "startSyncing#0"]);
    expect(app.shows("id:onboarding-screen")).toBe(false);
    expect(checks.calls).toBe(0);
    // A setup problem above saved issues offers "Set up again", and only a setup problem.
    expect(app.shows("id:banner:again")).toBe(reason !== "ready");
    if (reason !== "ready") expect(app.accessibility("id:banner:again")?.name).toBe("Set up again");
  });
}

test("a status that rejects shows the saved issues, with no onboarding", async () => {
  const { app, log } = await launch({ status: [{ kind: "reject", message: "the task stopped before it finished" }], wait: "id:list" });
  expect(app.shows("id:onboarding-screen")).toBe(false);
  expect(count(log, "onboarding.open")).toBe(0);
  expect(count(log, "library.open")).toBe(1);
});

test("needs a token, with saved issues: the list and the banner stay, onboarding does not start by itself", async () => {
  const { app, log, checks } = await launch({
    status: [value("needsToken", { site: "https://acme.atlassian.net", email: "ada@example.com" })],
    stands: [withBanner()],
    wait: "id:banner",
  });
  await app.wait(150);
  expect(app.shows("id:list")).toBe(true);
  expect(app.shows("id:onboarding-screen")).toBe(false);
  expect(count(log, "onboarding.open")).toBe(0);
  expect(checks.calls).toBe(0);
  expect(app.shows("id:banner:again")).toBe(true);
});

test("needs a token, nothing saved: onboarding takes over once, with the site and email filled in, and no check runs", async () => {
  const { app, log, checks } = await launch({
    status: [value("needsToken", { site: "https://acme.atlassian.net", email: "ada@example.com" })],
    stands: [closed()],
    wait: "id:onboarding-screen",
  });
  expect(app.value("id:onboarding-site")).toBe("https://acme.atlassian.net");
  expect(app.value("id:onboarding-email")).toBe("ada@example.com");
  // The order: the status, the store, the takeover. The list's session closed.
  expect(log.slice(0, 2)).toEqual(["status", "library.open"]);
  expect(count(log, "onboarding.open")).toBe(1);
  await app.waitUntil(() => log.includes("close#0"));
  expect(checks.calls).toBe(0);
  expect(log.filter((entry) => entry.startsWith("startSync")).length).toBe(0); // a store that did not open has nothing to sync
});

test("Not now goes to the issues, which do not start onboarding again; Set up again opens it with fresh values", async () => {
  const { app, log, checks } = await launch({
    status: [
      value("needsToken", { site: "https://old.atlassian.net", email: "ada@example.com" }),
      value("needsToken", { site: "https://fresh.atlassian.net", email: "ada@example.com" }),
    ],
    stands: [closed()],
    wait: "id:onboarding-screen",
  });
  await app.press("id:onboarding-cancel");
  await app.waitFor("id:setup-again");
  expect(app.shows("id:onboarding-screen")).toBe(false);
  await app.waitUntil(() => checks.calls === 1); // the setup screen runs its check
  await app.wait(150);
  expect(count(log, "onboarding.open")).toBe(1); // nothing started it again
  expect(count(log, "onboarding.close")).toBeGreaterThanOrEqual(1);
  expect(app.accessibility("id:setup-again")?.name).toBe("Set up again");
  await app.press("id:setup-again");
  await app.waitFor("id:onboarding-screen");
  expect(count(log, "status")).toBe(2); // read again when the action ran
  expect(app.value("id:onboarding-site")).toBe("https://fresh.atlassian.net");
  expect(checks.calls).toBe(1); // no check for this
  expect(log.filter((entry) => entry.startsWith("startSync")).length).toBe(0);
});

test("a broken config with nothing saved: the setup screen and its check show, and Set up again opens onboarding", async () => {
  const { app, log, checks } = await launch({ status: [value("brokenConfig")], stands: [closed(CONFIG_MISSING)], wait: "id:setup-again" });
  await app.waitUntil(() => checks.calls === 1);
  expect(count(log, "onboarding.open")).toBe(0);
  await app.press("id:setup-again");
  await app.waitFor("id:onboarding-screen");
  expect(count(log, "status")).toBe(2);
  expect(count(log, "onboarding.open")).toBe(1);
});

test("Set up again is an action: the banner button runs it, and it works after Not now from a banner too", async () => {
  const { app, log } = await launch({ status: [value("brokenToken")], stands: [withBanner()], wait: "id:banner:again" });
  await app.press("id:banner:again");
  await app.waitFor("id:onboarding-screen");
  await app.keyboard.press("escape"); // Not now
  await app.waitFor("id:list");
  await app.waitFor("id:banner:again");
  expect(count(log, "onboarding.open")).toBe(1);
});

// One start path: Rust runs a full sync at once if the projects or the start field changed (`kind::needs_full`),
// and a new session has no pause, so a save needs no special start.
test("a save opens a NEW list: one Library.open, then one startSyncing and never startSync, and no setup check", async () => {
  const { app, log, checks } = await launch({ status: [value("notSetUp")], stands: [{}], wait: "id:onboarding-screen" });
  await saveThrough(app, { site: "acme", email: "ada@example.com" });
  await app.press("id:onboarding-finish");
  await app.waitFor("id:list");
  await app.waitUntil(() => log.includes("startSyncing#0"));
  await app.wait(150); // a second start, if there were one, would have come by now
  expect(count(log, "library.open")).toBe(1);
  expect(log.filter((entry) => entry.startsWith("startSync"))).toEqual(["startSyncing#0"]);
  expect(checks.calls).toBe(0);
  expect(log.indexOf("onboarding.close")).toBeLessThan(log.indexOf("library.open"));
});

test("a local test save (nothing saved) goes to the list as normal: startSyncing, not startSync", async () => {
  const { app, log, checks } = await launch({ status: [value("notSetUp", { localTest: true })], scenario: { review: "test" }, wait: "id:onboarding-screen" });
  await saveThrough(app, { site: "acme", email: "ada@example.com" });
  expect(app.texts()).toContain("Nothing was saved");
  expect(app.accessibility("id:onboarding-finish")?.name).toBe("Close");
  await app.press("id:onboarding-finish");
  await app.waitFor("id:list");
  await app.waitUntil(() => log.includes("startSyncing#0"));
  expect(count(log, "library.open")).toBe(1);
  expect(log.filter((entry) => entry.startsWith("startSync#")).length).toBe(0);
  expect(checks.calls).toBe(0);
});

test("the old session is closed before the new one opens", async () => {
  const { app, log, client } = await launch({
    status: [value("brokenToken")],
    stands: [{ ...withBanner(), holdClose: true }, {}],
    wait: "id:banner:again",
  });
  await app.press("id:banner:again");
  await app.waitFor("id:onboarding-screen");
  await saveThrough(app, { site: "acme", email: "ada@example.com" }); // the form needs both (`fake-controls.ts` `checkForm`)
  await app.press("id:onboarding-finish");
  await app.wait(200);
  expect(count(log, "library.open")).toBe(1); // held: the old close has not ended
  expect(app.shows("id:list")).toBe(false);
  await client.settle("close");
  await app.waitFor("id:list");
  expect(count(log, "library.open")).toBe(2);
  expect(log.indexOf("close#0:end")).toBeLessThan(log.lastIndexOf("library.open"));
  expect(log).toContain("startSyncing#1");
  expect(log.filter((entry) => entry.startsWith("startSync#")).length).toBe(0);
});

test("while onboarding shows, g a and j do nothing, and the keys go to the field", async () => {
  const { app, log } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  await app.keyboard.press("g");
  await app.keyboard.press("a");
  await app.keyboard.press("j");
  expect(app.value("id:onboarding-site")).toBe("gaj");
  expect(app.shows("id:onboarding-screen")).toBe(true);
  expect(app.shows("id:list")).toBe(false);
  expect(count(log, "library.open")).toBe(0);
});

test("Esc does what onboarding says: back from the confirm screen, then Not now from the first one", async () => {
  const { app, log } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  await app.type("id:onboarding-site", "acme");
  await app.type("id:onboarding-email", "ada@example.com");
  await app.type("id:onboarding-token", FAKE_TOKEN);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  await app.keyboard.press("escape");
  await app.waitFor("id:onboarding-form");
  expect(app.shows("id:onboarding-screen")).toBe(true);
  expect(count(log, "library.open")).toBe(0);
  await app.keyboard.press("escape");
  await app.waitFor("id:list");
  expect(app.shows("id:onboarding-screen")).toBe(false);
  expect(count(log, "onboarding.close")).toBeGreaterThanOrEqual(1);
});

test("after Not now no onboarding binding is left: Esc does nothing in the list", async () => {
  const { app, log } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  await app.press("id:onboarding-cancel");
  await app.waitFor("id:list");
  const before = count(log, "onboarding.open");
  await app.keyboard.press("escape"); // no onboarding binding is left
  await app.wait(100);
  expect(app.shows("id:list")).toBe(true);
  expect(count(log, "onboarding.open")).toBe(before);
});

test("closing the window in onboarding closes its session", async () => {
  const { app, log, client } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  await app.window("main").pressClose(); // the person closes the window
  await app.waitUntil(() => log.includes("onboarding.close")).catch(() => undefined);
  expect(log).toContain("onboarding.close");
  expect(client.fake(0).calls()).toContain("close");
});

test("a session that opens after the window is gone is closed at once", async () => {
  const { app, log, client } = await launch({ status: [value("notSetUp")], onboarding: "hold" });
  await app.waitUntil(() => log.includes("onboarding.open"));
  await app.window("main").pressClose(); // the person closes the window
  await client.settle("onboarding"); // the late session opens
  await app.waitUntil(() => log.includes("onboarding.close")).catch(() => undefined);
  expect(log.filter((entry) => entry === "onboarding.close")).toHaveLength(1);
});

test("the token is never on screen or in storage, and it goes only to the onboarding session", async () => {
  const { app, client } = await launch({ status: [value("notSetUp")], wait: "id:onboarding-screen" });
  await app.type("id:onboarding-site", "acme");
  await app.type("id:onboarding-email", "ada@example.com");
  await app.type("id:onboarding-token", FAKE_TOKEN);
  expect(everything(app)).not.toContain(FAKE_TOKEN);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-address");
  expect(everything(app)).not.toContain(FAKE_TOKEN);
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-projects");
  expect(everything(app)).not.toContain(FAKE_TOKEN);
  expect(client.fake(0).calls()).toContain(`connect(token:${FAKE_TOKEN.length})`); // as a length, never as text
  expect(client.fake(0).calls()).not.toContain(FAKE_TOKEN);
  await app.press("id:onboarding-project-P01");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  await app.press("id:onboarding-finish");
  await app.waitFor("id:list");
  expect(everything(app)).not.toContain(FAKE_TOKEN);
});

test("closing the window closes its session, and the Dock icon opens one new window that waits for that close", async () => {
  const { app, log, client } = await launch({ stands: [{ holdClose: true }, {}, {}], wait: "id:list" } as never);
  await app.waitFor("id:list");
  for (let round = 0; round < 2; round++) {
    const opens = count(log, "library.open");
    await app.window("main").pressClose();
    await app.waitUntil(() => log.includes(`close#${round}`));
    await app.reopen();
    if (round === 0) {
      await app.wait(300);
      expect(count(log, "library.open")).toBe(opens); // the first session has not finished closing
      await client.settle("close");
    }
    await app.waitFor("id:list");
    await app.wait(300);
    expect(count(log, "library.open")).toBe(opens + 1); // one new session for each opening, never one for each old window
  }
  const before = count(log, "library.open");
  await app.reopen(); // the window is open: nothing new opens
  await app.wait(300);
  expect(count(log, "library.open")).toBe(before);
  expect(log.filter((entry) => entry.startsWith("startSyncing#"))).toEqual(["startSyncing#0", "startSyncing#1", "startSyncing#2"]);
});
