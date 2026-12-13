// A stand-in for a `Session`, for tests and for the screenshot app. It answers from made-up samples
// (`sample-data.ts`), records what was asked, and lets a test send change and status events and
// hold or fail reads. It never touches the network, a file, a token or a database.

import type { Attention, ChoiceList, ChoicesQuery, DetailsRead, DetailsRefresh, DetailsView, Problem, RelationsRead, RequestUse, StartResult, SyncStatus, ViewQuery, ViewRead } from "jira";

import { createBoardsStandIn, type BoardsStandInOptions } from "../boards/stand-in";
import { type ChangesScript, createChangesStandIn } from "../changes/stand-in";
import { createFindStandIn, type FindStandInOptions } from "../find/sample-find";
import { createSettingsStandIn, type SettingsScript } from "../settings/sample-settings";
import { createMapStandIn } from "../map/sample-map";
import { createTimelineStandIn } from "../timeline/sample-timeline";
import type { SessionLike } from "./issues-state";
import { sampleChoices, sampleRead, sampleStatus, SAMPLES, type Sample } from "./sample-data";
import { sampleRelations } from "./sample-relations";

export const CONFIG_MISSING: Problem = {
  code: "configMissing",
  title: "No config file",
  fix: "Create config.toml with the settings site, email and projects.",
  setting: null,
  project: null,
};

export const NO_NETWORK: Problem = {
  code: "noNetwork",
  title: "Jira could not be reached",
  fix: "Check the network connection, then sync again.",
  setting: null,
  project: null,
};

export interface StandInOptions {
  samples?: readonly Sample[];
  status?: SyncStatus;
  /** Added to every read as `attention`. */
  attention?: Attention | null;
  /** Added to every read as `staleText`. */
  staleText?: string | null;
  /** Answers a read instead of the samples. It may return a promise that a test holds or rejects. */
  read?: (query: ViewQuery) => ViewRead | Promise<ViewRead>;
  /** Answers a choices read instead of the samples. */
  readChoices?: (query: ChoicesQuery) => ChoiceList | Promise<ChoiceList>;
  /** What `startSync` and `startSyncing` answer. */
  started?: StartResult;
  /** The saved details by issue ID. An issue that is not here has none saved. */
  details?: Record<string, DetailsView>;
  /** Answers `readDetails` instead of the saved details. It may return a promise that a test holds. */
  readDetails?: (issueId: string) => DetailsRead | Promise<DetailsRead>;
  /** Answers `refreshDetails`. The default says `fresh`: nothing to do. It may return a promise that a test holds. */
  refreshDetails?: (issueId: string, explicit: boolean) => DetailsRefresh | Promise<DetailsRefresh>;
  /** Called at the start of each `prepareTimeline`: a promise that a test holds, or `null`. */
  holdTimeline?: () => Promise<void> | null;
  /** Makes `prepareTimeline` reject while it returns true. */
  failTimeline?: () => boolean;
  /** Answers `readRelations` instead of the samples (story 4.2). It may return a promise that a test holds. */
  readRelations?: (issueId: string) => RelationsRead | Promise<RelationsRead>;
  /** The board calls of Planning and Sprint (stories 7.2 and 7.3): a made-up world, held or failed reads. */
  boards?: BoardsStandInOptions;
  /** The quick find stand-in (story 6.1): `hold`, `fail` and `limit` of `find`. */
  find?: Pick<FindStandInOptions, "hold" | "fail" | "limit">;
  /** What the Settings members answer (story 6.3). The default answers from made-up data and removes nothing. */
  settings?: SettingsScript;
  /** What the change members answer (stories 8.1 to 8.3). The default answers from made-up data and sends nothing. */
  changes?: ChangesScript;
  /** What `requestUse` answers at first (story 6.5). The default: no request yet. */
  requestUse?: RequestUse;
}

const NO_REQUESTS: RequestUse = { level: "noData", word: "No data", lines: ["No requests to Jira yet"], name: "Jira requests: No data. No requests to Jira yet." };

/** A stand-in session and what a test can do with it. */
export function createStandIn(options: StandInOptions = {}) {
  let samples = options.samples ?? SAMPLES;
  let status = options.status ?? sampleStatus();
  let revision = status.revision;
  const queries: ViewQuery[] = [];
  const choiceQueries: ChoicesQuery[] = [];
  const calls = { startSyncing: 0, startSync: 0, close: 0, cancelDetails: 0 };
  /** Every call of `refreshDetails`, in order. */
  const refreshes: { issueId: string; explicit: boolean }[] = [];
  /** Every call of `readDetails`, in order. */
  const reads: string[] = [];
  /** Every call of `readRelations`, in order. */
  const relationReads: string[] = [];
  const onChange = new Set<(value: { revision: number }) => void>();
  const onStatus = new Set<(value: SyncStatus) => void>();

  const boards = createBoardsStandIn(options.boards);
  const timeline = createTimelineStandIn({ samples: () => samples, revision: () => revision, hold: options.holdTimeline, fail: options.failTimeline });
  const settings = createSettingsStandIn(options.settings);
  /** The relation map's stand-in, made when the map first asks for it. */
  let relationMap: ReturnType<typeof createMapStandIn> | null = null;
  const changes = createChangesStandIn(options.changes);
  const finder = createFindStandIn({ samples: () => samples, revision: () => revision, ...options.find });
  const answer = (query: ViewQuery): ViewRead | Promise<ViewRead> => {
    queries.push(query);
    if (options.read !== undefined) return options.read(query);
    const read = sampleRead(query, samples, revision);
    return { ...read, attention: options.attention ?? null, staleText: options.staleText ?? null };
  };
  const started = (): StartResult => options.started ?? { outcome: "started", problem: null, status };

  let requestUse = options.requestUse ?? NO_REQUESTS;

  const session: SessionLike = {
    requestUse: () => requestUse,
    onChange(listener) {
      onChange.add(listener);
      return () => onChange.delete(listener);
    },
    onStatus(listener) {
      onStatus.add(listener);
      return () => onStatus.delete(listener);
    },
    status: () => Promise.resolve(status),
    readView: (query) => Promise.resolve(answer(query)),
    readChoices: (query) => {
      choiceQueries.push(query);
      return Promise.resolve(options.readChoices === undefined ? sampleChoices(query, samples, revision) : options.readChoices(query));
    },
    startSyncing() {
      calls.startSyncing++;
      return Promise.resolve(started());
    },
    startSync() {
      calls.startSync++;
      return Promise.resolve(started());
    },
    close() {
      calls.close++;
      return Promise.resolve();
    },
    readDetails(issueId) {
      reads.push(issueId);
      if (options.readDetails !== undefined) return Promise.resolve(options.readDetails(issueId));
      const saved = options.details?.[issueId] ?? null;
      return Promise.resolve({ issueId, details: saved, text: saved === null ? "The details of this issue are not saved yet." : null });
    },
    refreshDetails(issueId, explicit) {
      refreshes.push({ issueId, explicit });
      if (options.refreshDetails !== undefined) return Promise.resolve(options.refreshDetails(issueId, explicit));
      return Promise.resolve({ issueId, outcome: "fresh", text: null, details: null });
    },
    readRelations(issueId) {
      relationReads.push(issueId);
      return Promise.resolve(options.readRelations === undefined ? sampleRelations(issueId, samples, revision) : options.readRelations(issueId));
    },
    cancelDetails() {
      calls.cancelDetails++;
      return Promise.resolve();
    },
    prepareTimeline: (query) => timeline.prepare(query),
    timelineFrame: (request) => timeline.frame(request),
    timelineMove: (request) => timeline.move(request),
    timelineStep: (request) => timeline.step(request),
    timelineDetails: (request) => timeline.details(request),
    relationMap: () => (relationMap ??= createMapStandIn()).map,
    ...boards.session,
    ...finder.session,
    ...settings.session,
    ...changes.session,
  };

  return {
    session,
    /** What `requestUse` answers from now on. */
    setRequestUse: (next: RequestUse) => void (requestUse = next),
    /** The board calls: what was asked, and the made-up world. */
    boards,
    queries,
    /** Every `readChoices` request, in order. */
    choiceQueries,
    calls,
    /** How many timeline calls were made, and every frame request. */
    timeline: { calls: timeline.calls, frames: timeline.frames },
    /** The calls of `find` and of the Jira search (story 6.1 and 6.2), and the script of the Jira calls. */
    find: { calls: finder.calls, jira: finder.script },
    /** The calls of the Settings members, in order (a token is only its length), and whether it is still connected. */
    settings: { calls: settings.calls, set: settings.set, connected: settings.connected },
    /** The change members (stories 8.1 to 8.3): every call in order, the drafts, the open changes, and `fire` for an `onChanges` event. */
    changes,
    refreshes,
    reads,
    relationReads,
    /** The saved data changed: a new revision, and listeners hear a change. */
    change(next: readonly Sample[], newRevision = revision + 1) {
      samples = next;
      revision = newRevision;
      onChange.forEach((listener) => listener({ revision }));
    },
    /** The status changed. */
    setStatus(next: SyncStatus) {
      status = next;
      onStatus.forEach((listener) => listener(next));
    },
  };
}

/** The plain data of a session whose store could not open (what Rust's `Library.open` gives, `ext/jira/src/library.rs`): status `closed`, no issues. */
export function closedData(problem: Problem = CONFIG_MISSING) {
  const status = sampleStatus({
    state: "closed",
    summary: `The saved issues cannot be used. ${problem.title}`,
    lastSuccess: null,
    accountId: null,
    accountName: null,
    revision: 0,
    problem,
  });
  return { status, samples: [] as Sample[], attention: { problem, setup: problem.code === "configMissing" } };
}

/** A session whose store could not open: the status is `closed` and every read has the problem. */
export function closedStandIn(problem: Problem = CONFIG_MISSING) {
  return createStandIn(closedData(problem));
}
