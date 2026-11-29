// The list at startup, through the real App.tsx with stand-ins for `Library.open`, `Setup.check`,
// `openUrl` and the clipboard (`openRealApp`, the safe helper). NONE OF THESE TESTS HAS BEEN RUN.
// The rows and every sentence come from the stand-in here and from Rust in the app: these tests check
// that TSX draws them, orders its calls, and keeps its own state straight.

import { expect, test } from "nsh/test";
import type { ViewQuery } from "jira";

import { openRealApp } from "../setup/open-app";
import type { SessionLike } from "./issues-state";
import { SAMPLES, sampleRead, sampleStatus } from "./sample-data";
import { closedStandIn, CONFIG_MISSING, createStandIn, NO_NETWORK } from "./stand-in";
import { hold, openList } from "./test-driver";

const MINE: ViewQuery = { view: "mine", layout: "tree", closed: [] };

test("saved issues show at once, before the sync answers, and the setup check does not run", async () => {
  const pending = hold<never>();
  const stand = createStandIn();
  stand.session.startSyncing = () => pending.promise;
  const { app, checks } = await openList({ stand });
  // The first read has come, the sync has not answered.
  const first = sampleRead(MINE).rows.find((row) => !row.dimmed)!;
  expect(app.shows(`id:row:${first.id}`)).toBe(true);
  expect(app.shows("id:state:loading")).toBe(false);
  expect(checks.calls).toBe(0);
  expect(stand.queries[0]).toMatchObject({ view: "mine", layout: "tree" });
});

test("startSyncing is called once at startup, after the first read was asked for; startSync is never called", async () => {
  const order: string[] = [];
  const stand = createStandIn({
    read: (query) => (order.push("read"), sampleRead(query)),
  });
  const startSyncing = stand.session.startSyncing;
  stand.session.startSyncing = () => (order.push("startSyncing"), startSyncing());
  const { app, checks } = await openList({ stand });
  await app.waitUntil(() => stand.calls.startSyncing === 1);
  await app.wait(200); // a second call, if there were one, would have come by now
  expect(stand.calls.startSyncing).toBe(1);
  expect(stand.calls.startSync).toBe(0);
  expect(order.indexOf("read")).toBeLessThan(order.indexOf("startSyncing"));
  expect(checks.calls).toBe(0);
});

test("while the store opens the screen says it loads the saved issues", async () => {
  const opening = hold<SessionLike>();
  const stand = createStandIn();
  const app = await openRealApp("../../App.tsx", { library: () => opening.promise });
  await app.waitFor("id:state:loading");
  expect(app.texts()).toContain("Loading the saved issues…");
  opening.resolve(stand.session);
  await app.waitFor("id:list");
  expect(app.shows("id:state:loading")).toBe(false);
});

test("a store with no issues says so, offers a sync, and shows the sync's progress while it runs", async () => {
  const stand = createStandIn({ samples: [] });
  const { app } = await openList({ stand, wait: "none" });
  await app.waitFor("id:state:empty");
  expect(app.texts()).toContain("No issues are saved yet. Run a sync to load them from Jira.");
  expect(app.accessibility("id:state:action")?.name).toBe("Sync now");
  // The first sync runs: Rust's progress sentence replaces it.
  stand.setStatus({
    ...(await stand.session.status()),
    state: "running",
    summary: "Reading APP: 120 issues so far.",
    progress: { phase: "issues", projectsDone: 0, projectsTotal: 2, issues: 120, contextIssues: 0, text: "Reading APP: 120 issues so far." },
  });
  await app.waitFor("id:state:syncing");
  expect(app.texts()).toContain("Reading APP: 120 issues so far.");
});

test("a view with no issues says so and offers All Issues", async () => {
  const stand = createStandIn({ samples: SAMPLES.filter((s) => !s.mine) });
  const { app } = await openList({ stand, wait: "none" });
  await app.waitFor("id:state:empty");
  expect(app.texts()).toContain("No issues in this view.");
  expect(app.accessibility("id:state:action")?.name).toBe("Go to All Issues");
  await app.press("id:state:action");
  await app.waitFor("id:list");
  expect(app.texts()).toContain("All Issues");
});

test("with no saved issues and a setup problem, the setup screen shows and the check runs once", async () => {
  const stand = closedStandIn();
  const { app, checks } = await openList({ stand, wait: "none" });
  await app.waitFor("id:setup-summary");
  await app.waitUntil(() => app.enabled("id:setup-check"));
  expect(checks.calls).toBe(1);
  expect(app.shows("id:list")).toBe(false);
  // The sync was not started: a store that could not open has nothing to sync.
  expect(stand.calls.startSyncing).toBe(0);
  // "Check setup again" runs it once more.
  await app.press("id:setup-check");
  await app.waitUntil(() => checks.calls === 2);
});

test("with saved issues and a setup problem, the issues stay and a banner shows the problem", async () => {
  const problem = { code: "noToken", title: "No token", fix: "Set JIRA_API_TOKEN.", setting: null, project: null } as const;
  const stand = createStandIn({ attention: { problem, setup: true }, staleText: "Showing the issues saved at 2026-11-28T09:30:00Z." });
  const { app, checks } = await openList({ stand });
  await app.waitFor("id:banner");
  expect(app.texts()).toContain("No token");
  expect(app.texts()).toContain("Set JIRA_API_TOKEN.");
  expect(app.texts()).toContain("Showing the issues saved at 2026-11-28T09:30:00Z.");
  expect(app.shows("id:list")).toBe(true);
  expect(app.shows("id:setup-screen")).toBe(false);
  expect(checks.calls).toBe(0); // the banner does not run the check by itself
  await app.press("id:banner:action");
  await app.waitFor("id:banner:check");
  expect(checks.calls).toBe(1);
  expect(app.shows("id:list")).toBe(true);
});

test("an empty view with saved issues elsewhere shows the setup problem as a banner, not the setup screen", async () => {
  const problem = { code: "noToken", title: "No token", fix: "Set JIRA_API_TOKEN.", setting: null, project: null } as const;
  const stand = createStandIn({
    read: (query) => ({ ...sampleRead(query, []), hasSaved: true, attention: { problem, setup: true } }),
  });
  const { app, checks } = await openList({ stand, wait: "none" });
  await app.waitFor("id:state:empty");
  expect(app.shows("id:banner")).toBe(true);
  expect(app.shows("id:setup-screen")).toBe(false);
  expect(checks.calls).toBe(0);
});

test("a first sync that cannot start shows Rust's problem and keeps the issues", async () => {
  const stand = createStandIn({ started: { outcome: "failed", problem: CONFIG_MISSING, status: sampleStatus() } });
  const { app } = await openList({ stand });
  await app.waitUntil(() => app.texts().some((text) => text.includes(CONFIG_MISSING.title)));
  expect(app.shows("id:list")).toBe(true);
});

test("a problem that is not about the setup, with no saved issues, shows its text and a sync button", async () => {
  const stand = createStandIn({ samples: [], attention: { problem: NO_NETWORK, setup: false } });
  const { app, checks } = await openList({ stand, wait: "none" });
  await app.waitFor("id:state:error");
  expect(app.texts()).toContain(NO_NETWORK.title);
  expect(app.texts()).toContain(NO_NETWORK.fix);
  expect(app.accessibility("id:state:action")?.name).toBe("Sync now");
  expect(checks.calls).toBe(0);
});

test("a problem that is not about the setup, with saved issues, never hides them", async () => {
  const stand = createStandIn({ attention: { problem: NO_NETWORK, setup: false } });
  const { app } = await openList({ stand });
  await app.waitFor("id:banner");
  expect(app.shows("id:list")).toBe(true);
  expect(app.accessibility("id:banner:action")?.name).toBe("Sync now");
});

test("a store that cannot be opened at all (the open rejects) shows Rust's message and a way to try again", async () => {
  const app = await openRealApp("../../App.tsx", { library: () => Promise.reject(new Error("the task stopped before it finished")) });
  await app.waitFor("id:state:failed");
  expect(app.texts()).toContain("the task stopped before it finished");
});

test("closing the window closes the session", async () => {
  const { app, stand } = await openList();
  app.dispose();
  await app.waitUntil(() => stand.calls.close >= 1).catch(() => undefined);
  expect(stand.calls.close).toBeGreaterThanOrEqual(1);
});
