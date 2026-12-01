// The scenarios of the screenshot app (`test-app.tsx`): each one is a stand-in session with made-up
// data that puts the list in one state. Test support: App.tsx never imports it.

import type { Report } from "jira";

import { badProjectReport, goodReport, noConfigReport } from "../setup/sample-reports";
import type { SessionLike } from "./issues-state";
import { SAMPLES, sampleStatus } from "./sample-data";
import { manyComments, note, sampleComment, sampleDetails, sampleProperties, text, unknownMark } from "./sample-details";
import { sampleWorld } from "../boards/stand-in";
import { jiraRead, jiraRow } from "../find/sample-find";
import { closedStandIn, createStandIn, NO_NETWORK } from "./stand-in";

/** The names of the scenarios. */
export const SCENARIOS = [
  "list",
  "list-filter",
  "full-tree",
  "full-timeline",
  "loading",
  "syncing",
  "empty-store",
  "empty-view",
  "setup",
  "setup-banner",
  "error-saved",
  "error-none",
  "stale",
  "sync-busy",
  "sync-queued",
  "sync-paused",
  "sync-waiting",
  "sync-failed",
  // Planning and Sprint (stories 7.2 and 7.3): the made-up board (`src/boards/stand-in.ts`), and no saved project.
  "boards",
  "boards-none",
  // The details pane (story 4.1). The selected issue is APP-100 (ID 100) in the views "mine" and "all".
  "details",
  "details-long",
  "details-loading",
  "details-refreshing",
  "details-offline",
  "details-failed",
  "details-not-available",
  "details-empty",
  "details-unsupported",
  "details-large",
  "details-unknown",
  // The find window (stories 6.1 and 6.2): the screenshot script presses Cmd+F, types, and for the Jira states presses Cmd+Enter.
  "find",
  "find-loading",
  "find-failed",
  "find-empty",
  "find-cut",
  "find-jira",
  "find-jira-more",
  "find-jira-offline",
  "find-jira-waiting",
] as const;
export type ScenarioName = (typeof SCENARIOS)[number];

const NO_TOKEN = { code: "noToken", title: "No token", fix: "Set JIRA_API_TOKEN, or run a token command in the settings.", setting: "JIRA_API_TOKEN", project: null } as const;
const RUNNING = sampleStatus({
  state: "running",
  summary: "Reading APP: 120 issues so far.",
  lastSuccess: null,
  progress: { phase: "issues", projectsDone: 0, projectsTotal: 2, issues: 120, contextIssues: 0, text: "Reading APP: 120 issues so far." },
});

/** The sidebar states of a sync, with saved issues on screen. The words are made up; in the app they are Rust's. */
const STATUS_TEXT = {
  busy: "Reading APP: 120 issues so far.",
  queued: "A full sync is queued. It starts when the running sync ends.",
  paused: "Automatic sync is paused: No token. Sync now to try again.",
  waiting: "Jira asked proji to slow down. proji tries again at 08:10.",
  failed: "The last sync failed: Jira could not be reached. proji tries again at 08:01.",
} as const;

function syncStatus(name: string) {
  switch (name) {
    case "sync-busy":
      return sampleStatus({ state: "running", kind: "full", busy: true, manual: true, progress: { phase: "issues", projectsDone: 0, projectsTotal: 2, issues: 120, contextIssues: 0, text: STATUS_TEXT.busy }, sidebarText: STATUS_TEXT.busy, summary: STATUS_TEXT.busy });
    case "sync-queued":
      return sampleStatus({ state: "running", kind: "delta", queued: true, sidebarText: STATUS_TEXT.queued });
    case "sync-paused":
      return sampleStatus({ paused: true, pausedText: STATUS_TEXT.paused, sidebarText: STATUS_TEXT.paused });
    case "sync-waiting":
      return sampleStatus({ nextTryText: "08:10", sidebarText: STATUS_TEXT.waiting });
    default: {
      const base = sampleStatus();
      return sampleStatus({
        lastSuccess: { ...base.lastSuccess!, removedText: "3 issues are no longer in scope." },
        lastFailure: { at: "2026-11-29T08:00:00Z", atText: "08:00", problem: NO_NETWORK },
        nextTryText: "08:01",
        sidebarText: STATUS_TEXT.failed,
      });
    }
  }
}

const NOT_ANSWERED = () => new Promise<never>(() => {});

/** The details scenarios: made-up details for issue 100, and what a refresh says. The words of the
 * notices are made up here; in the app they are Rust's (`ext/jira/src/detail_view.rs`). */
function detailsStandIn(name: string) {
  const saved = (extra = {}) => ({ "100": sampleDetails("100", extra) });
  const answer = (outcome: "offline" | "notAvailable" | "failed", sentence: string) => (issueId: string) => ({ issueId, outcome, text: sentence, details: null });
  switch (name) {
    case "details-long":
      return createStandIn({ details: saved({ comments: manyComments(60), description: text(["A long description.", "", "1. First step", "2. Second step", "3. Third step", "", "```", "const retry = true;", "```", "", "| Name | Value |", "| --- | --- |", "| One | 1 |"].join("\n")) }) });
    case "details-loading":
      return createStandIn({ refreshDetails: NOT_ANSWERED });
    case "details-refreshing":
      return createStandIn({ details: saved(), refreshDetails: NOT_ANSWERED });
    case "details-offline":
      return createStandIn({ details: saved(), refreshDetails: answer("offline", "Jira cannot be reached. Showing the details saved at 09:30.") });
    case "details-failed":
      return createStandIn({ refreshDetails: answer("failed", "Jira answered with the error 500. Nothing was saved. The details are not saved yet.") });
    case "details-not-available":
      return createStandIn({ details: saved(), refreshDetails: answer("notAvailable", "Jira does not show this issue to this account, or it no longer exists. Showing the details saved at 09:30.") });
    case "details-empty":
      return createStandIn({ details: saved({ description: note("empty", "No description."), comments: [] }) });
    case "details-unsupported":
      return createStandIn({
        details: saved({
          description: { state: "text", markdown: "The report has a table and an attachment.\n\n[Attachment: not shown in proji]", note: "Some content cannot be shown in proji. Open the issue in Jira to see all of it." },
          comments: [{ ...sampleComment("1", "Ada Example", ""), body: note("large", "The comment is too large to show here. Open the issue in Jira to read it.") }],
        }),
      });
    case "details-large":
      return createStandIn({ details: saved({ description: note("large", "The description is too large to show here. Open the issue in Jira to read it.") }) });
    case "details-unknown":
      return createStandIn({
        details: saved({
          properties: sampleProperties().map((p) => (["priority", "reporter", "due"].includes(p.id) ? { ...p, value: "Unknown", known: false, mark: unknownMark(p) } : p)),
          description: note("unknown", "The description is not known."),
        }),
      });
    default:
      return createStandIn({ details: saved() });
  }
}

/** The stand-in of a find scenario. The words of Rust's answers are made up. */
function findStandIn(name: string) {
  switch (name) {
    case "find-loading":
      return createStandIn({ find: { hold: () => new Promise<void>(() => {}) } });
    case "find-failed":
      return createStandIn({ find: { fail: () => true } });
    case "find-empty":
      return createStandIn({ samples: [] });
    case "find-cut":
      return createStandIn({ find: { limit: 5 } });
    default: {
      const stand = createStandIn();
      const found = [jiraRow("1", { key: "ZED-1", title: "Retry the export after a timeout" }), jiraRow("2", { key: "APP-142", title: "Keep the selected issue", saved: true, projectKey: "APP", meta: "In Progress · APP" })];
      stand.find.jira.start = () =>
        Promise.resolve(
          name === "find-jira-offline"
            ? jiraRead(1, [], { outcome: "offline", text: "Jira cannot be reached. Check your network connection and `site`, then search again." })
            : name === "find-jira-waiting"
              ? jiraRead(1, [], { outcome: "waiting", text: "Jira asked proji to slow down. proji tries again at 08:10." })
              : jiraRead(1, found, name === "find-jira-more" ? { more: true, moreText: "Load more from Jira" } : {}),
        );
      return stand;
    }
  }
}

/** What opens the window's session in a scenario. */
export function scenarioOpen(name: string): () => Promise<SessionLike> {
  switch (name) {
    case "full-timeline": {
      const base = SAMPLES.find((sample) => sample.id === "142")!;
      const stand = createStandIn({ samples: [
        { ...SAMPLES[0]!, labels: ["lj-time"] },
        { ...base, id: "20025", key: "APP-25", category: "done", parent: "100", start: "2026-11-10", due: "2026-11-14", labels: [] },
        { ...base, id: "20026", key: "APP-26", parent: "100", start: undefined, due: "2026-11-20", labels: ["lj-time"] },
        { ...base, id: "20034", key: "APP-34", parent: "100", start: "2026-12-03", due: "2026-12-03", labels: [] },
      ] });
      return () => Promise.resolve(stand.session);
    }
    case "loading":
      return () => new Promise(() => {}); // never answers: the screen shows "Loading"
    case "syncing":
      return () => Promise.resolve(createStandIn({ samples: [], status: RUNNING }).session);
    case "empty-store":
      return () => Promise.resolve(createStandIn({ samples: [] }).session);
    case "empty-view":
      return () => Promise.resolve(createStandIn({ samples: SAMPLES.filter((s) => s.mine !== true) }).session);
    case "setup":
      return () => Promise.resolve(closedStandIn().session);
    case "setup-banner":
      return () => Promise.resolve(createStandIn({ attention: { problem: NO_TOKEN, setup: true }, staleText: "Showing the issues saved at 2026-11-28T09:30:00Z." }).session);
    case "error-saved":
      return () => Promise.resolve(createStandIn({ attention: { problem: NO_NETWORK, setup: false }, staleText: "Showing the issues saved at 2026-11-28T09:30:00Z." }).session);
    case "error-none":
      return () => Promise.resolve(createStandIn({ samples: [], attention: { problem: NO_NETWORK, setup: false } }).session);
    case "stale":
      return () =>
        Promise.resolve(
          createStandIn({
            status: sampleStatus({
              summary: "Synced 26 issues and 1 context issue at 2026-11-20T09:30:00Z. The last sync failed at 2026-11-29T08:00:00Z: Jira could not be reached.",
              lastFailure: { at: "2026-11-29T08:00:00Z", atText: "08:00", problem: NO_NETWORK },
            }),
            attention: { problem: NO_NETWORK, setup: false },
            staleText: "Showing the issues saved at 2026-11-20T09:30:00Z.",
          }).session,
        );
    case "sync-busy":
    case "sync-queued":
    case "sync-paused":
    case "sync-waiting":
    case "sync-failed":
      return () => Promise.resolve(createStandIn({ status: syncStatus(name) }).session);
    case "boards-none":
      return () => Promise.resolve(createStandIn({ boards: { world: { ...sampleWorld(), projects: [] } } }).session);
    default:
      if (name.startsWith("find")) return () => Promise.resolve(findStandIn(name).session);
      if (name.startsWith("details")) return () => Promise.resolve(detailsStandIn(name).session);
      return () => Promise.resolve(createStandIn().session);
  }
}

/** What the setup check answers in a scenario. */
export function scenarioCheck(name: string): () => Promise<Report> {
  return () => Promise.resolve(name === "setup" ? noConfigReport() : name === "setup-banner" ? badProjectReport() : goodReport());
}
