// The words between a test and the start window's stand-ins (`start-bridge-app.ts`,
// `start-bridge-client.ts`): test support only. Plain JSON both ways. `App.tsx` never imports this file.

import type { Report, Status } from "jira";

import type { Scenario } from "../onboarding/fake-controls";
import type { BridgeData, BridgeOp, BridgeSnapshot } from "../issues/bridge-protocol";

/** One answer of `Onboarding.status`. The last step repeats. */
export type StatusStep = { kind: "value"; status: Status } | { kind: "reject"; message: string } | { kind: "hold" };
/** One answer of `Setup.check`. The last step repeats. */
export type CheckStep = { kind: "report"; report: Report } | { kind: "error"; message: string } | { kind: "hold" };

/** One session that `Library.open` gives, in order (the last one again after that). */
export interface StandSpec extends BridgeData {
  /** `startSyncing` never answers. */
  holdStartSyncing?: boolean;
  /** `close` ends only after `settle` of `close`. */
  holdClose?: boolean;
  /** `Library.open` waits for `settle` of `open` before it gives this session. */
  holdOpen?: boolean;
  /** `Library.open` rejects with this message instead of giving a session. */
  openFails?: string;
}

/** Everything the app side starts with. */
export interface StartData {
  status?: StatusStep[];
  check?: CheckStep[];
  stands?: StandSpec[];
  /** What `Onboarding.open` does: give a session (default), wait for `settle`, or reject. */
  onboarding?: { scenario?: Partial<Scenario>; kind?: "open" | "hold" | "reject" };
  /** Also log every `readView` (for tests of the order of calls). */
  logReads?: boolean;
}

/** What a test settles. */
export type StartCommand = { seq: number } & (
  | { op: "settle"; what: "status"; step: StatusStep }
  | { op: "settle"; what: "check"; step: CheckStep }
  | { op: "settle"; what: "open" | "onboarding" | "close" }
  /** A command for session stand-in `index` (a new status, new issues, a script). */
  | { op: "stand"; index: number; command: BridgeOp }
);

/** What the app records: the calls in order, and each stand-in's snapshot. */
export interface StartSnapshot {
  log: string[];
  checks: number;
  /** The `calls()` text of each onboarding session that was made. */
  fakes: string[];
  stands: BridgeSnapshot[];
}

/** The names of the messages the app posts. */
export const START_SNAPSHOT = "start.snapshot";
export const START_DONE = "start.done";
/** The name of the command channel (`app.host.send`). */
export const START_COMMAND = "start.command";

/** One message the app posts to the test. */
export interface StartMessage {
  name: typeof START_SNAPSHOT | typeof START_DONE;
  data: unknown;
}
