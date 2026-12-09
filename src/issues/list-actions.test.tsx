// "Open in Jira", "Copy issue key" and "Sync now", by keyboard and mouse, with stand-ins for the
// browser, the clipboard and the settings file. NONE OF THESE TESTS HAS BEEN RUN. The sentences about
// the result are Rust's real `Views.resultText`. No test opens a real browser: `openUrl` is replaced.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, type ListOptions } from "./test-driver";
import { SAMPLES, sampleStatus } from "./sample-data";
import { sampleDetails, samplePull } from "./sample-details";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };

test("o opens the selected issue in Jira with the address that Rust built, and says so", async () => {
  const { app, opened } = await openList({ storage: STORAGE });
  await app.press("id:row:143");
  await app.keyboard.press("o");
  await app.waitUntil(() => opened.length === 1);
  expect(opened).toEqual(["https://example.test/browse/APP-143"]);
  await app.waitUntil(() => app.texts().includes("Opened APP-143 in Jira."));
});

test("when nothing can open the address, the message says so", async () => {
  const { app, opened } = await openList({ storage: STORAGE, openOk: false });
  await app.press("id:row:143");
  await app.keyboard.press("o");
  await app.waitUntil(() => app.texts().includes("Could not open APP-143 in Jira."));
  expect(opened.length).toBe(1);
});

test("Cmd+Shift+C copies the key, and the buttons of the details pane run the same actions", async () => {
  const { app, opened, copied } = await openList({ storage: STORAGE });
  await app.press("id:row:142");
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length === 1);
  expect(copied).toEqual(["APP-142"]);
  await app.waitUntil(() => app.texts().includes("Copied APP-142."));
  await app.press("id:details:copy");
  await app.waitUntil(() => copied.length === 2);
  await app.press("id:details:copy-link");
  await app.waitUntil(() => copied.length === 3);
  expect(copied[2]).toBe("https://example.test/browse/APP-142");
  await app.press("id:details:open");
  await app.waitUntil(() => opened.length === 1);
  expect(opened).toEqual(["https://example.test/browse/APP-142"]);
});

test("a copy that fails says so", async () => {
  const { app, copied } = await openList({ storage: STORAGE, copyOk: false });
  await app.press("id:row:142");
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => app.texts().includes("Could not copy APP-142."));
  expect(copied).toEqual(["APP-142"]);
});

test("y copies the key and Shift+Y copies the Jira link that Rust built, and each says so", async () => {
  const { app, copied } = await openList({ storage: STORAGE });
  await app.press("id:row:142");
  await app.keyboard.press("y");
  await app.waitUntil(() => copied.length === 1);
  expect(copied).toEqual(["APP-142"]);
  await app.waitUntil(() => app.texts().includes("Copied APP-142."));
  await app.keyboard.press("shift+y");
  await app.waitUntil(() => copied.length === 2);
  expect(copied[1]).toBe("https://example.test/browse/APP-142");
  await app.waitUntil(() => app.texts().includes("Copied the link to APP-142."));
});

test("a link copy that fails says so", async () => {
  const { app, copied } = await openList({ storage: STORAGE, copyOk: false });
  await app.press("id:row:142");
  await app.keyboard.press("shift+y");
  await app.waitUntil(() => app.texts().includes("Could not copy the link to APP-142."));
  expect(copied).toEqual(["https://example.test/browse/APP-142"]);
});

test("Shift+O opens the first pull request that Rust listed, and says so", async () => {
  const stand = createStandIn({ details: { "142": sampleDetails("142", { pullRequestsTitle: "2 pull requests", pullRequests: [samplePull(7, "Fix it"), samplePull(5, "Old", "merged")] }) } });
  const { app, opened } = await openList({ stand, storage: STORAGE });
  await app.press("id:row:142");
  await app.keyboard.press("shift+o");
  await app.waitUntil(() => opened.length === 1);
  expect(opened).toEqual(["https://github.com/example/app/pull/7"]);
  await app.waitUntil(() => app.texts().includes("Opened the pull request of APP-142."));
});

test("Shift+O with no pull request says so and opens nothing", async () => {
  const { app, opened } = await openList({ storage: STORAGE });
  await app.press("id:row:142");
  await app.keyboard.press("shift+o");
  await app.waitUntil(() => app.texts().includes("APP-142 has no pull request."));
  expect(opened).toEqual([]);
});

test("a group header has no issue to open or copy: the keys do nothing and the buttons are gone", async () => {
  const { app, opened, copied } = await openList({ storage: { "issues.view": "all", "issues.layout.all": "status" } });
  await app.press("id:row:status:new:To Do");
  await app.keyboard.press("o");
  await app.keyboard.press("mod+shift+c");
  expect(opened).toEqual([]);
  expect(copied).toEqual([]);
  expect(app.shows("id:details:open")).toBe(false);
  expect(app.shows("id:hint:issue.openInJira")).toBe(false);
});

test("the hints show the keys from the action list", async () => {
  const { app } = await openList({ storage: STORAGE });
  await app.press("id:row:143");
  await app.waitFor("id:hint-bar");
  // The hint for the next issue shows with the key of the action list: J, from `j`.
  expect(app.shows("id:hint:list.next")).toBe(true);
  expect(app.texts()).toContain("Go to the next issue");
  expect(app.texts()).toContain("J");
});

test("Sync now starts a sync and is off while one runs", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => app.enabled("id:sync-now"));
  await app.press("id:sync-now");
  await app.waitUntil(() => stand.calls.startSync === 1);
  await stand.setStatus(sampleStatus({ state: "running", kind: "full", manual: true, busy: true, sidebarText: "Reading APP: 10 issues so far.", summary: "Reading APP: 10 issues so far.", progress: { phase: "issues", projectsDone: 0, projectsTotal: 2, issues: 10, contextIssues: 0, text: "Reading APP: 10 issues so far." } }));
  await app.waitUntil(() => app.texts().includes("Reading APP: 10 issues so far."));
  expect(app.enabled("id:sync-now")).toBe(false);
  await stand.setStatus(sampleStatus());
  await app.waitUntil(() => app.enabled("id:sync-now"));
});

test("a sync that cannot start shows Rust's sentence, and the issues stay", async () => {
  const stand = createStandIn({
    started: {
      outcome: "alreadyRunning",
      problem: { code: "syncRunning", title: "A sync is already running", fix: "Wait for it to finish.", setting: null, project: null },
      status: sampleStatus(),
    },
  });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.press("id:sync-now");
  await app.waitUntil(() => app.texts().includes("A sync is already running. Wait for it to finish."));
  expect(app.shows("id:row:100")).toBe(true);
});

test("a new failure shows beside the issues, and the end of a sync reads again", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  const reads = stand.queries.length;
  const failure = { at: "2026-11-29T10:00:00Z", atText: "10:00", problem: { code: "noNetwork", title: "Jira could not be reached", fix: "Check the network connection.", setting: null, project: null } } as const;
  await stand.setStatus(sampleStatus({ lastFailure: failure }));
  await app.waitFor("id:sync-failure");
  expect(app.texts()).toContain("Failed at 10:00. Check the network connection."); // Rust's time and fix; the icon and the words show the failure
  expect(app.shows("id:row:100")).toBe(true);
  await app.waitUntil(() => stand.queries.length > reads); // the failure changes `attention`: a new read
});

test("a change from the sync keeps the selection on the same issue", async () => {
  const stand = createStandIn();
  const { app } = await openList({ stand, storage: STORAGE });
  await app.press("id:row:143");
  await stand.change(SAMPLES.filter((s) => s.id !== "120"));
  await app.waitUntil(() => !app.shows("id:row:120"));
  expect(app.accessibility("id:row:143")?.selected).toBe(true);
});

test("the toast has a width and its text shows in a 1000-point window with the sidebar and the details open", async () => {
  const { app } = await openList({ storage: STORAGE, openOk: false, width: 1000, height: 640 });
  expect(app.shows("id:sidebar:all")).toBe(true); // the sidebar is open
  await app.press("id:row:143");
  await app.waitFor("id:details:title"); // the details are open
  await app.keyboard.press("o");
  await app.waitUntil(() => app.texts().includes("Could not open APP-143 in Jira."));
  // The old header row squeezed the message to nothing at this width (its layout was null). The
  // toast floats over the views, so it always has room, draws and reads.
  const box = app.layout("id:toasts");
  expect((box?.width ?? 0) > 0).toBe(true);
  expect(app.texts()).toContain("Could not open APP-143 in Jira.");
});
