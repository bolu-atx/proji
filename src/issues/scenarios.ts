// The scenarios of the screenshot app (`test-app.tsx`): each one is a stand-in session with made-up
// data that puts the list in one state. Test support: App.tsx never imports it.

import type { Report } from "jira";

import { badProjectReport, goodReport, noConfigReport } from "../setup/sample-reports";
import type { SessionLike } from "./issues-state";
import { SAMPLES, sampleStatus } from "./sample-data";
import { closedStandIn, createStandIn, NO_NETWORK } from "./stand-in";

/** The names of the scenarios. */
export const SCENARIOS = [
  "list",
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

/** What opens the window's session in a scenario. */
export function scenarioOpen(name: string): () => Promise<SessionLike> {
  switch (name) {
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
    default:
      return () => Promise.resolve(createStandIn().session);
  }
}

/** What the setup check answers in a scenario. */
export function scenarioCheck(name: string): () => Promise<Report> {
  return () => Promise.resolve(name === "setup" ? noConfigReport() : name === "setup-banner" ? badProjectReport() : goodReport());
}
