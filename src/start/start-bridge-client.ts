// The test's end of the start bridge: it opens `test-start-app.tsx` with plain data, sends named commands and reads
// what the app recorded. Test support only: `App.tsx` never imports it. The ONLY opener of the entry, so that
// `openUrl`, `Views.issueUrl` and both clipboard calls are always replaced (as `openRealApp` does).

import { open, type App } from "nsh/test";
import type { Report } from "jira";

import type { BridgeData, BridgeSnapshot } from "../issues/bridge-protocol";
import { START_COMMAND, START_DONE, START_SNAPSHOT } from "./start-bridge-protocol";
import type { CheckStep, StartCommand, StartData, StartMessage, StartSnapshot, StatusStep } from "./start-bridge-protocol";

const EMPTY_STAND: BridgeSnapshot = {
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

type StartOp = StartCommand extends infer C ? (C extends { seq: number } ? Omit<C, "seq"> : never) : never;

export interface StartOptions {
  width?: number;
  height?: number;
  colorScheme?: "light" | "dark";
  storage?: Record<string, string>;
  openOk?: boolean;
  copyOk?: boolean;
}

/** The start window's stand-ins, as the test sees them. `log`, `checks` and `stands` update as the app records. */
export class StartClient {
  /** Every call, in order. The same array object always: it is refilled from each snapshot. */
  readonly log: string[] = [];
  readonly checks = { calls: 0 };
  /** The addresses that the window asked to open, and the texts it copied. */
  readonly opened: string[] = [];
  readonly copied: string[] = [];
  readonly data: StartData;
  private app: App | null = null;
  private seq = 0;
  private last: StartSnapshot = { log: [], checks: 0, fakes: [], stands: [] };
  private handled = new Set<number>();

  constructor(data: StartData = {}) {
    this.data = data;
  }

  /** What `open` replaces besides `Clipboard.write` (the replies): nothing here opens a browser or writes the clipboard. */
  modules(options: StartOptions) {
    return {
      jira: { "Views.issueUrl": (key: string) => Promise.resolve(`https://example.test/browse/${key}`) },
      nsh: {
        "Clipboard.write": (item: { text: string }) => this.record(item),
        openUrl: (url: string) => (this.opened.push(url), Promise.resolve({ opened: options.openOk !== false })),
        "Clipboard.writeText": (text: string) => (this.copied.push(text), Promise.resolve(options.copyOk === false ? "failed" : "written")),
      },
    };
  }

  attach(app: App) {
    this.app = app;
  }

  /** The recorded session stand-in `index` (an empty one before it was made). */
  stand(index = 0): BridgeSnapshot {
    return this.last.stands[index] ?? EMPTY_STAND;
  }

  /** The recorded calls of onboarding session `index`, as the stand-in's `calls()` text. */
  fake(index = 0) {
    return { calls: () => this.last.fakes[index] ?? "" };
  }

  /** How many onboarding sessions were made. */
  get fakeCount() {
    return this.last.fakes.length;
  }

  /** Answers the oldest held `Onboarding.status`. */
  settleStatus(step: StatusStep) {
    return this.send({ op: "settle", what: "status", step });
  }

  /** Answers the oldest held `Setup.check`. */
  settleCheck(step: CheckStep | Report | Error) {
    const real: CheckStep = "kind" in step ? step : step instanceof Error ? { kind: "error", message: step.message } : { kind: "report", report: step };
    return this.send({ op: "settle", what: "check", step: real });
  }

  /** The sync status of session stand-in `index` changed. */
  setStatus(status: NonNullable<BridgeData["status"]>, index = 0) {
    return this.send({ op: "stand", index, command: { op: "status", status } });
  }

  /** Lets a held `Library.open`, a held `Onboarding.open` or a held `close` end. */
  settle(what: "open" | "onboarding" | "close") {
    return this.send({ op: "settle", what });
  }

  private async send(op: StartOp) {
    const app = this.app;
    if (app === null) throw new Error("The start bridge is not attached to an open app.");
    const seq = ++this.seq;
    await app.host.send(START_COMMAND, { seq, ...op });
    for (let round = 0; round < 200 && !this.handled.has(seq); round++) await app.wait(1);
    if (!this.handled.has(seq)) throw new Error(`The app did not handle the start command ${seq}.`);
  }

  private record(item: { text: string }): Promise<string> {
    const message = JSON.parse(item.text) as StartMessage;
    if (message.name === START_DONE) this.handled.add((message.data as { seq: number }).seq);
    else if (message.name === START_SNAPSHOT) {
      this.last = message.data as StartSnapshot;
      this.log.splice(0, this.log.length, ...this.last.log);
      this.checks.calls = this.last.checks;
    }
    return Promise.resolve("written");
  }
}

/** Opens the start window (`src/start/test-start-app.tsx`) in a macOS window, with the stand-ins of `client`. */
export async function openStart(client: StartClient, options: StartOptions & { wait?: string } = {}) {
  const app = await open("../../src/start/test-start-app.tsx", {
    platform: "macos",
    width: options.width ?? 1280,
    height: options.height ?? 800,
    ...(options.colorScheme ? { colorScheme: options.colorScheme } : {}),
    ...(options.storage ? { storage: options.storage } : {}),
    host: { params: { start: client.data } },
    modules: client.modules(options) as never,
  });
  client.attach(app);
  if (options.wait !== undefined) await app.waitFor(options.wait);
  return app;
}
