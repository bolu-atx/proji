// The words between a test and the app-side stand-in (`bridge-app.ts`, `bridge-client.ts`): test
// support only. Plain JSON data both ways, so nothing in it is a function that would be lost when
// it crosses NSH's host channel. `App.tsx` never imports this file.

import type { Attention, ChoicesQuery, PlanningQuery, SprintQuery, DetailsView, FrameRequest, StartResult, SyncStatus, ViewQuery } from "jira";

import type { BoardsData, BoardsOp, AnswerName, ChangesData } from "../boards/bridge-boards";
import type { ChangesCall } from "../changes/stand-in";
import type { Sample } from "./sample-data";
import type { createFindStandIn } from "../find/sample-find";

/** The plain data a stand-in starts with. No functions: the scripts below take their place. */
export interface BridgeData {
  samples?: readonly Sample[];
  status?: SyncStatus;
  attention?: Attention | null;
  staleText?: string | null;
  started?: StartResult;
  details?: Record<string, DetailsView>;
  /** The board world of Planning and Sprint (`bridge-boards.ts`). */
  boards?: BoardsData;
  /** What `changesAvailable` answers. */
  changes?: ChangesData;
  /** Named method behaviour needed before the first render. */
  scripts?: Partial<Record<BridgeTarget, BridgeScript>>;
}

/** The option functions of `StandInOptions` that a test can script instead of sending code. */
export type BridgeTarget =
  | "read"
  | "readChoices"
  | "startSync"
  | "startJiraSearch"
  | "moreJiraSearch"
  | "recheckJiraSearch"
  | "readDetails"
  | "refreshDetails"
  | "readRelations"
  | "prepareTimeline"
  | "moveIssues"
  | "changeStatus"
  | "columnMoves"
  | "closeUnclearChange";

/** A named behaviour, with its data. The app side runs it; no code crosses. */
export type BridgeScript =
  /** The call waits: the test settles it with `release`. */
  | { kind: "hold" }
  /** The call rejects with `message`. */
  | { kind: "fail"; message?: string }
  /** The call answers `value` instead of the saved data. */
  | { kind: "answer"; value: unknown }
  /** The call answers what the named builder makes from its arguments (`bridge-boards.ts`). */
  | { kind: "build"; name: AnswerName };

/** What a test asks the app-side stand-in to do, after the first plain data. */
export type BridgeOp =
  | { op: "change"; samples: Sample[]; revision?: number }
  | { op: "status"; status: SyncStatus }
  | { op: "script"; target: BridgeTarget; script: BridgeScript | null }
  | { op: "release"; target: BridgeTarget; value?: unknown; index: number }
  | { op: "fireChanges" }
  | BoardsOp;

/** One command: its `seq` comes back in `stand.done`, so a test knows the app handled it. */
export type BridgeCommand = { seq: number } & BridgeOp;

/** What the stand-in has recorded, and what a test may read, exactly and in order. */
export interface BridgeSnapshot {
  queries: ViewQuery[];
  choiceQueries: ChoicesQuery[];
  calls: { startSyncing: number; startSync: number; close: number; cancelDetails: number };
  refreshes: { issueId: string; explicit: boolean }[];
  reads: string[];
  relationReads: string[];
  timeline: { calls: { prepare: number; frame: number; move: number; step: number }; frames: FrameRequest[] };
  find: { calls: ReturnType<typeof createFindStandIn>["calls"] };
  settings: { calls: string[]; connected: boolean };
  changes: { calls: ChangesCall[] };
  boards: { calls: { picker: number; setWanted: { board: number; wanted: boolean }[]; refresh: number[]; planning: PlanningQuery[]; sprint: SprintQuery[]; items: number; cards: number } };
}

/** The name the app posts a snapshot with. */
export const BRIDGE_SNAPSHOT = "stand.snapshot";
/** The name the app posts a handled command's `seq` with. */
export const BRIDGE_DONE = "stand.done";

/** One message the app posts to the test: a snapshot, or a handled command's `seq`. */
export interface BridgeMessage {
  name: typeof BRIDGE_SNAPSHOT | typeof BRIDGE_DONE;
  data: unknown;
}
