// The root of the app (`src/start/start-app.tsx`): onboarding or the issue list, and the way between them.
// Every test opens the real App.tsx through `openRealApp` (the safe helper) with stand-ins for
// `Onboarding.status`, `Onboarding.open`, `Library.open` and `Setup.check`. NONE OF THESE TESTS HAS BEEN RUN.
// The stand-in onboarding session is `src/onboarding/fake-controls.ts`: made-up data and a fake token.
// Every sentence is the stand-in's or Rust's `Onboarding.copy()`: these tests check order, mounting,
// shortcuts and what closes when.

import { expect, test } from "nsh/test";
import type { Status, StatusReason } from "jira";

import { createStandIn, closedStandIn, CONFIG_MISSING } from "../issues/stand-in";
import { hold } from "../issues/test-driver";
import type { OnboardingControls } from "../onboarding/controls";
import { DEFAULT_SCENARIO, fakeControls, type Scenario } from "../onboarding/fake-controls";
import { goodReport } from "../setup/sample-reports";
import { openRealApp } from "../setup/open-app";

const FAKE_TOKEN = "FAKE-start-token-5d8a02=?";
type StandIn = ReturnType<typeof createStandIn>;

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

const SETUP_PROBLEM = { code: "noToken", title: "No token", fix: "Set JIRA_API_TOKEN.", setting: null, project: null } as const;
/** Saved issues and a setup problem: the list with a banner. */
const withBanner = () => createStandIn({ attention: { problem: SETUP_PROBLEM, setup: true } });

/** Opens the app. `log` holds every call, in order. `stands` are the sessions that `Library.open` gives, in order
 * (the last one again after that). `fakes` are the onboarding sessions that were made. */
async function launch(
  options: {
    status?: () => Promise<Status>;
    stands?: StandIn[];
    scenario?: Partial<Scenario>;
    openOnboarding?: () => Promise<OnboardingControls>;
    wait?: string;
  } = {},
) {
  const log: string[] = [];
  const stands = options.stands ?? [createStandIn()];
  const fakes: (OnboardingControls & { calls: () => string })[] = [];
  const checks = { calls: 0 };
  let opened = 0;
  for (const [at, stand] of stands.entries()) {
    const real = { ...stand.session };
    stand.session.startSync = () => (log.push(`startSync#${at}`), real.startSync());
    stand.session.startSyncing = () => (log.push(`startSyncing#${at}`), real.startSyncing());
    stand.session.close = () => (log.push(`close#${at}`), real.close());
  }
  const app = await openRealApp("../../App.tsx", {
    library: () => {
      log.push("library.open");
      return Promise.resolve(stands[Math.min(opened++, stands.length - 1)]!.session);
    },
    check: () => {
      checks.calls++;
      log.push("check");
      return Promise.resolve(goodReport());
    },
    onboardingStatus: () => {
      log.push("status");
      return (options.status ?? (() => Promise.resolve(status("ready"))))();
    },
    onboardingOpen:
      options.openOnboarding ??
      (() => {
        log.push("onboarding.open");
        const fake = fakeControls({ ...DEFAULT_SCENARIO, ...options.scenario });
        const close = fake.close;
        fake.close = () => (log.push("onboarding.close"), close());
        fakes.push(fake);
        return Promise.resolve(fake);
      }),
  });
  if (options.wait !== undefined) await app.waitFor(options.wait);
  return { app, log, stands, fakes, checks };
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
  const pending = hold<Status>();
  const { app, log } = await launch({ status: () => pending.promise });
  await app.waitUntil(() => log.includes("status"));
  for (const id of ["id:onboarding-screen", "id:list", "id:state:loading", "id:setup-screen"]) expect(app.shows(id)).toBe(false);
  pending.resolve(status("ready"));
  await app.waitFor("id:list");
});

test("not set up: onboarding shows. There is no database, so Library.open is never called", async () => {
  const { app, log, checks } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
  expect(log).toEqual(["status", "onboarding.open"]);
  expect(app.shows("id:list")).toBe(false);
  expect(app.shows("id:setup-screen")).toBe(false);
  expect(checks.calls).toBe(0);
  expect(app.texts()).toContain("Welcome to proji");
});

for (const reason of ["ready", "brokenConfig", "brokenToken"] as const) {
  test(`${reason}: the saved issues show at once and onboarding does not start`, async () => {
    const stand = reason === "ready" ? createStandIn() : withBanner();
    const { app, log, checks } = await launch({ status: () => Promise.resolve(status(reason)), stands: [stand], wait: "id:list" });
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
  const { app, log } = await launch({ status: () => Promise.reject(new Error("the task stopped before it finished")), wait: "id:list" });
  expect(app.shows("id:onboarding-screen")).toBe(false);
  expect(count(log, "onboarding.open")).toBe(0);
  expect(count(log, "library.open")).toBe(1);
});

test("needs a token, with saved issues: the list and the banner stay, onboarding does not start by itself", async () => {
  const { app, log, checks } = await launch({
    status: () => Promise.resolve(status("needsToken", { site: "https://acme.atlassian.net", email: "ada@example.com" })),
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
    status: () => Promise.resolve(status("needsToken", { site: "https://acme.atlassian.net", email: "ada@example.com" })),
    stands: [closedStandIn()],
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
  let reads = 0;
  const { app, log, checks } = await launch({
    status: () => Promise.resolve(status("needsToken", { site: reads++ === 0 ? "https://old.atlassian.net" : "https://fresh.atlassian.net", email: "ada@example.com" })),
    stands: [closedStandIn()],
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
  const { app, log, checks } = await launch({ status: () => Promise.resolve(status("brokenConfig")), stands: [closedStandIn(CONFIG_MISSING)], wait: "id:setup-again" });
  await app.waitUntil(() => checks.calls === 1);
  expect(count(log, "onboarding.open")).toBe(0);
  await app.press("id:setup-again");
  await app.waitFor("id:onboarding-screen");
  expect(count(log, "status")).toBe(2);
  expect(count(log, "onboarding.open")).toBe(1);
});

test("Set up again is an action: the banner button runs it, and it works after Not now from a banner too", async () => {
  const { app, log } = await launch({ status: () => Promise.resolve(status("brokenToken")), stands: [withBanner()], wait: "id:banner:again" });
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
  const { app, log, checks } = await launch({ status: () => Promise.resolve(status("notSetUp")), stands: [createStandIn()], wait: "id:onboarding-screen" });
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
  const { app, log, checks } = await launch({ status: () => Promise.resolve(status("notSetUp", { localTest: true })), scenario: { review: "test" }, wait: "id:onboarding-screen" });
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
  const closing = hold<void>();
  const old = withBanner();
  const fresh = createStandIn();
  const { app, log } = await launch({ status: () => Promise.resolve(status("brokenToken")), stands: [old, fresh], wait: "id:banner:again" });
  const close = old.session.close;
  old.session.close = () => close().then(() => closing.promise).then(() => void log.push("close#0:end"));
  await app.press("id:banner:again");
  await app.waitFor("id:onboarding-screen");
  await saveThrough(app);
  await app.press("id:onboarding-finish");
  await app.wait(200);
  expect(count(log, "library.open")).toBe(1); // held: the old close has not ended
  expect(app.shows("id:list")).toBe(false);
  closing.resolve();
  await app.waitFor("id:list");
  expect(count(log, "library.open")).toBe(2);
  expect(log.indexOf("close#0:end")).toBeLessThan(log.lastIndexOf("library.open"));
  expect(log).toContain("startSyncing#1");
  expect(log.filter((entry) => entry.startsWith("startSync#")).length).toBe(0);
});

test("while onboarding shows, g a and j do nothing, and the keys go to the field", async () => {
  const { app, log } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
  await app.keyboard.press("g");
  await app.keyboard.press("a");
  await app.keyboard.press("j");
  expect(app.value("id:onboarding-site")).toBe("gaj");
  expect(app.shows("id:onboarding-screen")).toBe(true);
  expect(app.shows("id:list")).toBe(false);
  expect(count(log, "library.open")).toBe(0);
});

test("Esc does what onboarding says: back from the confirm screen, then Not now from the first one", async () => {
  const { app, log } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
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
  const { app, log } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
  await app.press("id:onboarding-cancel");
  await app.waitFor("id:list");
  const before = count(log, "onboarding.open");
  await app.keyboard.press("escape"); // no onboarding binding is left
  await app.wait(100);
  expect(app.shows("id:list")).toBe(true);
  expect(count(log, "onboarding.open")).toBe(before);
});

test("closing the window in onboarding closes its session", async () => {
  const { app, log, fakes } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
  app.dispose();
  await app.waitUntil(() => log.includes("onboarding.close")).catch(() => undefined);
  expect(log).toContain("onboarding.close");
  expect(fakes[0]!.calls()).toContain("close");
});

test("a session that opens after the window is gone is closed at once", async () => {
  const late = hold<OnboardingControls>();
  const log: string[] = [];
  const fake = fakeControls();
  const close = fake.close;
  fake.close = () => (log.push("late.close"), close());
  const { app, log: calls } = await launch({ status: () => Promise.resolve(status("notSetUp")), openOnboarding: () => late.promise });
  await app.waitUntil(() => calls.includes("status"));
  app.dispose();
  late.resolve(fake);
  await app.waitUntil(() => log.includes("late.close")).catch(() => undefined);
  expect(log).toEqual(["late.close"]);
});

test("the token is never on screen or in storage, and it goes only to the onboarding session", async () => {
  const { app, fakes } = await launch({ status: () => Promise.resolve(status("notSetUp")), wait: "id:onboarding-screen" });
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
  expect(fakes[0]!.calls()).toContain(`connect(token:${FAKE_TOKEN.length})`); // as a length, never as text
  expect(fakes[0]!.calls()).not.toContain(FAKE_TOKEN);
  await app.press("id:onboarding-project-P01");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-files");
  await app.press("id:onboarding-next");
  await app.waitFor("id:onboarding-saved");
  await app.press("id:onboarding-finish");
  await app.waitFor("id:list");
  expect(everything(app)).not.toContain(FAKE_TOKEN);
});
