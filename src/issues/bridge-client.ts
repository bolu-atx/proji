// The test's end of the bridge: it gives the app-side stand-in (`bridge-app.ts`) its plain data,
// sends named commands, and reads what the app posted. Test support only: `App.tsx` never imports
// it.
//
// Commands use app.host.send → host.on (receiving events needs no host capability). Replies use
// open's Clipboard.write stand-in. Only JSON crosses; no session methods leave the app.

import type { ChangeInfo, ChangesAvailable, RequestUse } from "jira";
import type { App } from "nsh/test";

import type { BridgeCommand, BridgeData, BridgeMessage, BridgeOp, BridgeScript, BridgeSnapshot, BridgeTarget } from "./bridge-protocol";
import { BRIDGE_DONE, BRIDGE_SNAPSHOT } from "./bridge-protocol";

const EMPTY: BridgeSnapshot = {
  queries: [],
  choiceQueries: [],
  calls: { startSyncing: 0, startSync: 0, close: 0, cancelDetails: 0 },
  refreshes: [],
  reads: [],
  relationReads: [],
  timeline: { calls: { prepare: 0, frame: 0, move: 0, step: 0 }, frames: [] },
  find: { calls: { finds: [], starts: [], mores: [], rechecks: [], cancels: 0 } },
  settings: { calls: [], connected: true },
  changes: { calls: [], listeners: 0, drafts: {} },
  boards: { calls: { picker: 0, setWanted: [], refresh: [], planning: [], sprint: [], items: 0, cards: 0 } },
};

/** A stand-in that lives in the app, driven from the test. `openList` attaches it to the open app. */
export class StandInClient {
  /** Marks this as the test's end of the bridge (it has no `session`: the app's side holds that). */
  readonly bridge = true;
  /** What the app-side stand-in starts with: plain data, no functions. */
  readonly data: BridgeData;
  private app: App | null = null;
  private seq = 0;
  private messages: BridgeMessage[] = [];

  constructor(data: BridgeData = {}) {
    this.data = data;
  }

  /** Records app replies through open's module stand-in, without touching the system clipboard. */
  channel() {
    return {
      "Clipboard.write": (item: { text: string }) => this.record(item),
    };
  }

  /** Gives the client the app it drives. `openList` does that once the app is open. */
  attach(app: App) {
    this.app = app;
  }

  // The recorded calls, in order, from the app's last snapshot. Each read is current: a test can
  // check them right after a step, with no wait.
  get queries() {
    return this.snapshot().queries;
  }
  get choiceQueries() {
    return this.snapshot().choiceQueries;
  }
  get calls() {
    return this.snapshot().calls;
  }
  get refreshes() {
    return this.snapshot().refreshes;
  }
  get reads() {
    return this.snapshot().reads;
  }
  get relationReads() {
    return this.snapshot().relationReads;
  }
  get timeline() {
    return this.snapshot().timeline;
  }
  get find() {
    return this.snapshot().find;
  }
  get settings() {
    return this.snapshot().settings;
  }
  get changes() {
    return this.snapshot().changes;
  }
  get boards() {
    return this.snapshot().boards;
  }

  /** The saved issues changed: a new list, and a new revision. */
  change(samples: BridgeData["samples"], revision?: number) {
    return this.send({ op: "change", samples: [...(samples ?? [])], ...(revision === undefined ? {} : { revision }) });
  }

  /** The sync status changed. */
  setStatus(status: NonNullable<BridgeData["status"]>) {
    return this.send({ op: "status", status });
  }

  /** Replaces (or with `null` removes) a named script. */
  script(target: BridgeTarget, script: BridgeScript | null) {
    return this.send({ op: "script", target, script });
  }

  /** Answers a held call (oldest by default); an index can settle a newer answer first. */
  release(target: BridgeTarget, value?: unknown, index = 0) {
    return this.send({ op: "release", target, value, index });
  }

  /** Replaces the open changes that `readChanges` answers with. */
  openChanges(changes: ChangeInfo[]) {
    return this.send({ op: "openChanges", changes });
  }

  /** Rejects a held call (oldest by default) with `message`. */
  fail(target: BridgeTarget, message: string, index = 0) {
    return this.send({ op: "release", target, index, reject: message });
  }

  /** What `requestUse` answers from now on. */
  setRequestUse(use: RequestUse) {
    return this.send({ op: "requestUse", use });
  }

  /** The open changes changed: listeners hear a new revision. */
  fireChanges(available?: ChangesAvailable) {
    return this.send(available === undefined ? { op: "fireChanges" } : { op: "fireChanges", available });
  }

  /** The saved board data changed: a new revision, and a change event. */
  bump() {
    return this.send({ op: "boardsBump" });
  }

  /** While `hold` is true each board read waits for `releaseBoards`; while `fail` is true each rejects. */
  gate(gate: { hold?: boolean; fail?: boolean }) {
    return this.send({ op: "boardsGate", ...gate });
  }

  /** Lets the held board read at `index` (oldest first) go on, or every held read. */
  releaseBoards(index?: number, answering?: { target: "moveIssues" | "changeStatus" | "columnMoves"; value: unknown }) {
    return this.send({ op: "boardsRelease", ...(index === undefined ? {} : { index }), ...(answering === undefined ? {} : { answering }) });
  }

  /** A sprint (by ID) or the backlog now holds these issues; the next board read shows it. */
  setIssues(place: number | "backlog", issues: string[]) {
    return this.send({ op: "boardsIssues", place, issues });
  }

  /** Sends a command and resolves once the app has handled it. */
  async send(op: BridgeOp): Promise<void> {
    const app = this.app;
    if (app === null) throw new Error("The stand-in is not attached to an open app.");
    const seq = ++this.seq;
    const command: BridgeCommand = { seq, ...op };
    await app.host.send("stand.command", command);
    // host.send lets the app run. If a reply is still queued on the module channel, service it
    // with bounded app steps; the sequence acknowledgement, rather than elapsed time, is the gate.
    for (let round = 0; round < 200 && !this.handled(seq); round++) await app.wait(1);
    if (!this.handled(seq)) throw new Error(`The app did not handle the stand-in command ${seq}.`);
  }

  private handled(seq: number): boolean {
    return this.messages.some((message) => message.name === BRIDGE_DONE && (message.data as { seq: number }).seq === seq);
  }

  private record(item: { text: string }): Promise<string> {
    this.messages.push(JSON.parse(item.text) as BridgeMessage);
    return Promise.resolve("written");
  }

  private snapshot(): BridgeSnapshot {
    for (let index = this.messages.length - 1; index >= 0; index--) {
      const message = this.messages[index]!;
      if (message.name === BRIDGE_SNAPSHOT) return message.data as BridgeSnapshot;
    }
    return EMPTY;
  }
}

/** A stand-in for a test that drives it from the app's side (the bridge). */
export function createStandInClient(data: BridgeData = {}): StandInClient {
  return new StandInClient(data);
}
