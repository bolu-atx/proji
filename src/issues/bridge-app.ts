// The stand-in a test drives from inside the app (`bridge-client.ts` from the test, `test-app.tsx`
// as its window): plain commands come in, what the stand-in recorded goes out. Test support only:
// `App.tsx` never imports it.
//
// Commands arrive through host.on, which receives events without a host-call capability. Replies
// use Clipboard.write, replaced by open's modules in the test driver. No capability changes or
// pending module reads are needed. Only the test entry, with its bridge host parameter, starts it.

import { Clipboard, host } from "nsh";

import { buildAnswer, createBoardsGate, type BoardsOp } from "../boards/bridge-boards";
import type { BridgeCommand, BridgeData, BridgeMessage, BridgeScript, BridgeSnapshot, BridgeTarget } from "./bridge-protocol";
import { BRIDGE_DONE, BRIDGE_SNAPSHOT } from "./bridge-protocol";
import { createStandIn } from "./stand-in";

interface Held {
  /** What the unscripted call would answer, for a release with no value (only `find` uses it). */
  plain?: () => unknown;
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  promise: Promise<unknown>;
}

function held(): Held {
  let resolve!: (value: unknown) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<unknown>((ok, bad) => {
    resolve = ok;
    reject = bad;
  });
  return { resolve, reject, promise };
}

/** The session method each scripted target replaces, and the call that target records. */
const SCRIPTS: readonly { target: BridgeTarget; method: string; record: (stand: ReturnType<typeof createStandIn>, args: unknown[]) => void; unscripted?: (stand: ReturnType<typeof createStandIn>) => void }[] = [
  // `unscripted` undoes the record that the unscripted call makes again when a release with no value runs it.
  { target: "readDraft", method: "readDraft", record: (stand, args) => stand.changes.calls.push({ name: "readDraft", issueId: args[0] as string }) },
  { target: "closeUnclearChange", method: "closeUnclearChange", record: (stand, args) => stand.changes.calls.push({ name: "closeUnclearChange", localId: args[0] as string, warningAccepted: args[1] as boolean }) },
  { target: "find", method: "find", unscripted: (stand) => void stand.find.calls.finds.pop(), record: (stand, args) => stand.find.calls.finds.push((args[0] as { text: string }).text) },
  { target: "startJiraSearch", method: "startJiraSearch", record: (stand, args) => stand.find.calls.starts.push(args[0] as string) },
  { target: "moreJiraSearch", method: "moreJiraSearch", record: (stand, args) => stand.find.calls.mores.push(args[0] as number) },
  { target: "recheckJiraSearch", method: "recheckJiraSearch", record: (stand, args) => stand.find.calls.rechecks.push(args[0] as number) },
  { target: "readChoices", method: "readChoices", record: (stand, args) => stand.choiceQueries.push(args[0] as never) },
  { target: "startSync", method: "startSync", record: (stand) => { stand.calls.startSync++; } },
  { target: "read", method: "readView", unscripted: (stand) => void stand.queries.pop(), record: (stand, args) => stand.queries.push(args[0] as never) },
  { target: "readDetails", method: "readDetails", record: (stand, args) => stand.reads.push(args[0] as string) },
  { target: "refreshDetails", method: "refreshDetails", record: (stand, args) => stand.refreshes.push({ issueId: args[0] as string, explicit: args[1] as boolean }) },
  { target: "readRelations", method: "readRelations", record: (stand, args) => stand.relationReads.push(args[0] as string) },
  // The timeline's own counters stay as they are while a script holds or fails it: the call is the test's.
  { target: "moveIssues", method: "moveIssues", record: (stand, args) => stand.changes.calls.push({ name: "moveIssues", issues: (args[0] as { issues: string[] }).issues, toPlace: (args[0] as { toPlace: string }).toPlace }) },
  { target: "changeStatus", method: "changeStatus", record: (stand, args) => stand.changes.calls.push({ name: "changeStatus", issueId: args[0] as string, list: args[1] as number, changeId: args[2] as string }) },
  { target: "assignIssue", method: "assignIssue", record: (stand, args) => stand.changes.calls.push({ name: "assignIssue", issueId: args[0] as string, accountId: args[1] as string }) },
  { target: "changeLabel", method: "changeLabel", record: (stand, args) => stand.changes.calls.push({ name: "changeLabel", issueId: args[0] as string, label: args[1] as string, add: args[2] as boolean }) },
  { target: "changeParent", method: "changeParent", record: (stand, args) => stand.changes.calls.push({ name: "changeParent", issueId: args[0] as string, parentId: args[1] as string | null }) },
  { target: "columnMoves", method: "columnMoves", record: (stand, args) => stand.changes.calls.push({ name: "columnMoves", issueId: args[0] as string, statusIds: args[1] as string[] }) },
  { target: "prepareTimeline", method: "prepareTimeline", unscripted: () => {}, record: () => {} },
];

/** A stand-in made from plain data, with named scripts a test replaces and releases by command. */
export function createBridgeStandIn(data: BridgeData = {}, notify?: () => void) {
  const gate = createBoardsGate();
  const stand = createStandIn({
    boards: { ...data.boards, ...gate.options },
    changes: data.changes,
    requestUse: data.requestUse,
    samples: data.samples,
    status: data.status,
    attention: data.attention,
    staleText: data.staleText,
    started: data.started,
    details: data.details,
  });
  const scripts = new Map<BridgeTarget, BridgeScript>(Object.entries(data.scripts ?? {}) as [BridgeTarget, BridgeScript][]);
  const holds = new Map<BridgeTarget, Held[]>();

  const snapshot = (): BridgeSnapshot => ({
    queries: stand.queries,
    choiceQueries: stand.choiceQueries,
    calls: stand.calls,
    refreshes: stand.refreshes,
    reads: stand.reads,
    relationReads: stand.relationReads,
    timeline: { calls: stand.timeline.calls, frames: stand.timeline.frames },
    find: { calls: stand.find.calls },
    settings: { calls: stand.settings.calls, connected: stand.settings.connected() },
    changes: {
      calls: stand.changes.calls,
      listeners: stand.changes.listeners(),
      drafts: stand.changes.allDrafts(),
    },
    boards: { calls: stand.boards.calls },
  });
  const post = (message: BridgeMessage) => {
    void Clipboard.write({ text: JSON.stringify(message) });
  };

  // SAFETY: every session member but the listeners is a function; the listeners are wrapped too, and
  // the wrapper keeps what each returns (a listener's unsubscribe, or a promise).
  const session = stand.session as unknown as Record<string, (...args: never[]) => unknown>;
  for (const { target, method, record, unscripted } of SCRIPTS) {
    const plain = session[method]!;
    session[method] = (...args: never[]) => {
      const script = scripts.get(target);
      if (script === undefined) return plain(...args);
      if (script.kind === "hold" && script.match !== undefined) {
        const first = (args[0] ?? {}) as Record<string, unknown>;
        if (!Object.entries(script.match).every(([key, value]) => first[key] === value)) return plain(...args);
      }
      if (script.kind === "without") {
        const ids = script.ids; // the unscripted call records itself
        return Promise.resolve(plain(...args)).then((read) => ({ ...(read as { rows: { id: string }[] }), rows: (read as { rows: { id: string }[] }).rows.filter((row) => !ids.includes(row.id)) }));
      }
      record(stand, args);
      if (script.kind === "answer") return Promise.resolve(script.value);
      if (script.kind === "build") return Promise.resolve(buildAnswer(script.name, args));
      if (script.kind === "fail") return Promise.reject(new Error(script.message ?? "A scripted stand-in call failed."));
      const wait = held();
      if (unscripted !== undefined) {
        wait.plain = () => {
          const out = plain(...args);
          unscripted(stand); // the unscripted call recorded itself again
          return out;
        };
      }
      holds.set(target, [...(holds.get(target) ?? []), wait]);
      return wait.promise;
    };
  }
  // Every call posts what was recorded, so a test that has let the app run reads the calls in
  // order, with no extra round trip.
  for (const [key, value] of Object.entries(session)) {
    if (typeof value !== "function") continue;
    session[key] = (...args: never[]) => {
      const out = value(...args);
      // A window that holds several stand-ins (`src/start/start-bridge-app.ts`) posts one snapshot for all of them.
      if (notify === undefined) post({ name: BRIDGE_SNAPSHOT, data: snapshot() });
      else notify();
      return out;
    };
  }

  const apply = (command: BridgeCommand) => {
    switch (command.op) {
      case "change":
        stand.change(command.samples, command.revision);
        break;
      case "status":
        stand.setStatus(command.status);
        break;
      case "script":
        if (command.script === null) scripts.delete(command.target);
        else scripts.set(command.target, command.script);
        break;
      case "release":
        const wait = holds.get(command.target)?.splice(command.index, 1)[0];
        if (wait === undefined) throw new Error(`No held ${command.target} call to answer.`);
        if (command.reject !== undefined) wait.reject(new Error(command.reject));
        // A release with no value of a held `find` or `read` answers what the stand-in answers for it (with the data it has now).
        else wait.resolve(command.value === undefined && wait.plain !== undefined ? wait.plain() : command.value);
        break;
      case "requestUse":
        stand.setRequestUse(command.use);
        break;
      case "fireChanges":
        stand.changes.fire(command.available);
        break;
      default:
        applyBoards(command);
    }
  };

  const applyBoards = (command: BoardsOp) => {
    switch (command.op) {
      case "boardsBump":
        stand.change([], stand.boards.bump());
        break;
      case "boardsGate":
        gate.set(command);
        break;
      case "boardsRelease":
        gate.release(command.index);
        if (command.answering !== undefined) {
          const wait = holds.get(command.answering.target)?.splice(0, 1)[0];
          if (wait === undefined) throw new Error(`No held ${command.answering.target} call to answer.`);
          wait.resolve(command.answering.value);
        }
        break;
      case "boardsIssues": {
        const sprint = typeof command.place === "number" ? stand.boards.world.sprints.find((one) => one.id === command.place) : undefined;
        if (command.place === "backlog") stand.boards.world.backlog = command.issues;
        else if (sprint === undefined) throw new Error(`No sprint ${command.place} in the made-up board.`);
        else sprint.issues = command.issues;
        break;
      }
      case "openChanges":
        stand.changes.open.splice(0, stand.changes.open.length, ...command.changes);
        break;
    }
  };

  const handle = (command: BridgeCommand) => {
    apply(command);
    post({ name: BRIDGE_SNAPSHOT, data: snapshot() });
    post({ name: BRIDGE_DONE, data: { seq: command.seq } });
  };

  return { session: stand.session, apply, handle, post: () => post({ name: BRIDGE_SNAPSHOT, data: snapshot() }), snapshot, scripts, holds };
}

/** Starts the stand-in a test drives: it posts its first snapshot, then answers commands. Only
 * `test-app.tsx` calls it, and only when the test asked for the bridge. */
export function installBridge(data: BridgeData = {}) {
  const bridge = createBridgeStandIn(data);
  bridge.post();
  host.on("stand.command", (data) => bridge.handle(data as BridgeCommand));
  return bridge;
}
