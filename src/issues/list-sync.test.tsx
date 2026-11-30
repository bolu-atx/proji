// The sync status and "Sync now" (Cmd+R), through the real App.tsx with a stand-in session. NONE OF
// THESE TESTS HAS BEEN RUN. Every sentence here is made up in the test: in the app it is Rust's
// (`ext/jira/src/sync/status.rs`). These tests check that TSX draws what Rust says, adds nothing of
// its own, stays quiet during a delta, and reads again only when it must.

import { expect, test } from "nsh/test";
import type { SyncStatus } from "jira";

import { SAMPLES, sampleStatus } from "./sample-data";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const progress = (text: string) => ({ phase: "issues" as const, projectsDone: 0, projectsTotal: 2, issues: 10, contextIssues: 0, text });

/** A quiet delta: `running` but not `busy`. Rust keeps every text as it was. */
const quiet = () => sampleStatus({ state: "running", kind: "delta", progress: progress("Checking for changes.") });
/** A full sync: busy, with its progress as the sidebar text. */
const full = (text = "Reading APP: 10 issues so far.") =>
  sampleStatus({ state: "running", kind: "full", busy: true, manual: true, progress: progress(text), summary: text, sidebarText: text });
/** A delta that a person asked for, or that shows (busy). */
const busyDelta = () => sampleStatus({ state: "running", kind: "delta", busy: true, manual: true, progress: progress("Reading changed issues: 3 so far."), sidebarText: "Reading changed issues: 3 so far." });
const queued = () => sampleStatus({ state: "running", kind: "delta", queued: true, sidebarText: "A full sync is queued. It starts when the running sync ends." });

const live = (app: Awaited<ReturnType<typeof openList>>["app"]) => app.accessibility("id:sync-live")?.name;

test("Cmd+R and the button each start one full sync, and the button is named Sync now", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => app.enabled("id:sync-now"));
  expect(app.accessibility("id:sync-now")?.name).toBe("Sync now");
  await app.keyboard.press("mod+r");
  await app.waitUntil(() => stand.calls.startSync === 1);
  await app.press("id:sync-now");
  await app.waitUntil(() => stand.calls.startSync === 2);
  expect(stand.calls.startSyncing).toBe(1); // the launch start, once
});

test("Sync now works during a quiet delta, a busy delta and a wait: Rust queues one full sync", async () => {
  for (const status of [quiet(), busyDelta(), sampleStatus({ nextTryText: "08:10", sidebarText: "Jira asked proji to slow down. proji tries again at 08:10." })]) {
    const stand = createStandIn();
    const { app } = await openList({ stand, storage: STORAGE });
    await stand.setStatus(status);
    await app.wait(50);
    expect(app.enabled("id:sync-now")).toBe(true);
    await app.keyboard.press("mod+r");
    await app.waitUntil(() => stand.calls.startSync === 1);
    app.dispose();
  }
});

test("Sync now is off while a full sync runs and while one is queued, and Cmd+R then does nothing", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await stand.setStatus(full());
  await app.waitUntil(() => !app.enabled("id:sync-now"));
  await app.keyboard.press("mod+r");
  await stand.setStatus(queued());
  await app.waitUntil(() => app.texts().includes("A full sync is queued. It starts when the running sync ends."));
  expect(app.enabled("id:sync-now")).toBe(false);
  await app.keyboard.press("mod+r");
  await app.wait(150);
  expect(stand.calls.startSync).toBe(0);
  await stand.setStatus(sampleStatus());
  await app.waitUntil(() => app.enabled("id:sync-now"));
});

test("a store that could not open cannot sync", async () => {
  const stand = createStandIn({ status: sampleStatus({ state: "closed", sidebarText: "The saved issues cannot be used. No config file" }) });
  const { app } = await openList({ stand, storage: STORAGE, wait: "none" });
  await app.waitFor("id:sync-panel");
  expect(app.enabled("id:sync-now")).toBe(false);
});

test("the outcomes queued and alreadyRunning say nothing when the status already shows it", async () => {
  const problem = { code: "syncRunning", title: "A sync is already running", fix: "Wait for it to finish.", setting: null, project: null } as const;
  for (const started of [
    { outcome: "queued", problem: null, status: queued() },
    { outcome: "alreadyRunning", problem, status: full() },
  ] as const) {
    const stand = createStandIn();
    const { app } = await openList({ stand, storage: STORAGE });
    await stand.script("startSync", { kind: "answer", value: started });
    await app.waitUntil(() => app.enabled("id:sync-now"));
    await app.press("id:sync-now");
    await app.waitUntil(() => stand.calls.startSync === 1);
    await app.wait(150);
    expect(app.accessibility("id:notice")?.name).toBe("");
    app.dispose();
  }
});

test("a quiet delta changes no text, adds no read, and announces nothing", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => app.texts().includes("Synced at 09:30."));
  await app.wait(100);
  const reads = stand.queries.length;
  const before = app.texts().join("\n");
  const said = live(app);
  await stand.setStatus(quiet());
  await stand.setStatus({ ...quiet(), progress: progress("Reading changed issues: 3 so far.") });
  await stand.setStatus(sampleStatus());
  await app.wait(200);
  expect(stand.queries.length).toBe(reads);
  expect(app.texts().join("\n")).toBe(before);
  expect(live(app)).toBe(said);
  expect(app.shows("id:row:100")).toBe(true);
});

test("the live region speaks when the kind of state changes, not on each progress step", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await stand.setStatus(full("Reading APP: 10 issues so far."));
  await app.waitUntil(() => live(app) === "Reading APP: 10 issues so far.");
  await stand.setStatus(full("Reading APP: 90 issues so far."));
  await app.waitUntil(() => app.texts().includes("Reading APP: 90 issues so far."));
  expect(live(app)).toBe("Reading APP: 10 issues so far."); // progress does not announce
  await stand.setStatus(sampleStatus({ sidebarText: "Synced at 10:05." }));
  await app.waitUntil(() => live(app) === "Synced at 10:05.");
  await stand.setStatus(queued());
  await app.waitUntil(() => live(app) === queued().sidebarText);
  const paused = sampleStatus({ paused: true, pausedText: "Automatic sync is paused: No token. Sync now to try again.", sidebarText: "Automatic sync is paused: No token. Sync now to try again." });
  await stand.setStatus(paused);
  await app.waitUntil(() => live(app) === paused.sidebarText);
});

test("a full sync or a pause or a failure changes what the list reads; the same status twice does not", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.wait(100);
  let reads = stand.queries.length;
  await stand.setStatus(full());
  await app.waitUntil(() => stand.queries.length > reads); // busy changed
  await app.wait(100);
  reads = stand.queries.length;
  await stand.setStatus(full("Reading APP: 90 issues so far."));
  await app.wait(150);
  expect(stand.queries.length).toBe(reads); // progress is not a reason to read
  await stand.setStatus(sampleStatus()); // busy ended
  await app.waitUntil(() => stand.queries.length > reads);
  await app.wait(100);
  reads = stand.queries.length;
  await stand.setStatus(sampleStatus({ paused: true, pausedText: "Automatic sync is paused: No token. Sync now to try again.", sidebarText: "Automatic sync is paused: No token. Sync now to try again." }));
  await app.waitUntil(() => stand.queries.length > reads); // paused changed
});

test("queued, paused, waiting, failed and removed each show with Rust's words, and a text that sidebarText holds shows once", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await stand.setStatus(queued());
  await app.waitUntil(() => app.texts().includes(queued().sidebarText));
  const pausedText = "Automatic sync is paused: No token. Sync now to try again.";
  await stand.setStatus(sampleStatus({ paused: true, pausedText, sidebarText: pausedText }));
  await app.waitUntil(() => app.texts().includes(pausedText));
  expect(app.texts().filter((text) => text === pausedText).length).toBe(1);
  // A pause under a queue: the queue is the sidebar text, so the pause shows on its own line.
  await stand.setStatus(sampleStatus({ paused: true, queued: true, pausedText, sidebarText: queued().sidebarText }));
  await app.waitUntil(() => app.shows("id:sync-paused"));
  expect(app.texts()).toContain(pausedText);
  // A wait: Rust's sentence has the time. A time that it lacks shows by itself.
  const slow = "Jira asked proji to slow down. proji tries again at 08:10.";
  await stand.setStatus(sampleStatus({ nextTryText: "08:10", sidebarText: slow }));
  await app.waitUntil(() => app.texts().includes(slow));
  // The time of the next try shows only inside Rust's sentence, never alone.
  await stand.setStatus(sampleStatus({ nextTryText: "08:10", sidebarText: "Reading issues…", busy: true, state: "running" }));
  await app.waitUntil(() => app.texts().includes("Reading issues…"));
  expect(app.texts()).not.toContain("08:10");
  // Removed issues.
  const base = sampleStatus();
  await stand.setStatus({ ...base, lastSuccess: { ...base.lastSuccess!, removedText: "3 issues are no longer in scope." } });
  await app.waitUntil(() => app.texts().includes("3 issues are no longer in scope."));
  // A failure: an icon, the time and Rust's fix. Not color alone.
  const problem = { code: "noNetwork", title: "Jira could not be reached", fix: "Check the network connection.", setting: null, project: null } as const;
  await stand.setStatus(sampleStatus({ lastFailure: { at: "2026-11-29T10:00:00Z", atText: "10:00", problem }, sidebarText: "The last sync failed: Jira could not be reached." }));
  await app.waitFor("id:sync-failure");
  expect(app.texts()).toContain("Failed at 10:00. Check the network connection.");
  expect(app.texts()).toContain("The last sync failed: Jira could not be reached.");
  expect(app.shows("id:row:100")).toBe(true);
});

test("a first sync shows the syncing screen, and a quiet delta over an empty view does not", async () => {
  const empty = createStandIn({ samples: [] });
  const first = await openList({ stand: empty, wait: "none" });
  await first.app.waitFor("id:state:empty");
  await empty.setStatus(full("Reading APP: 120 issues so far."));
  await first.app.waitFor("id:state:syncing");
  expect(first.app.texts()).toContain("Reading APP: 120 issues so far.");
  await empty.setStatus(sampleStatus({ state: "idle" }));
  await first.app.waitFor("id:state:empty");
  first.app.dispose();

  const delta = createStandIn({ samples: [] });
  const second = await openList({ stand: delta, wait: "none" });
  await second.app.waitFor("id:state:empty");
  await delta.setStatus(quiet());
  await second.app.wait(200);
  expect(second.app.shows("id:state:syncing")).toBe(false);
  expect(second.app.shows("id:state:empty")).toBe(true);
});

test("while a full sync runs and commits, the rows stay, the selection stays on the same issue", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.press("id:row:143");
  await stand.setStatus(full());
  await app.waitUntil(() => app.texts().includes("Reading APP: 10 issues so far."));
  expect(app.shows("id:row:100")).toBe(true);
  expect(app.shows("id:state:syncing")).toBe(false);
  await stand.change(SAMPLES.filter((s) => s.id !== "120"));
  await app.waitUntil(() => !app.shows("id:row:120"));
  expect(app.shows("id:row:143")).toBe(true);
  expect(app.accessibility("id:row:143")?.selected).toBe(true);
});

test("a status whose fields are all the same as before does not read again", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.wait(100);
  const reads = stand.queries.length;
  const same: SyncStatus = sampleStatus();
  await stand.setStatus(same);
  await stand.setStatus({ ...same });
  await app.wait(150);
  expect(stand.queries.length).toBe(reads);
});
