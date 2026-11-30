// What a test's start window calls instead of Rust (`test-start-app.tsx`): `Onboarding.status`, `Library.open`,
// `Onboarding.open` and `Setup.check`, as plain data and named commands. Test support only: `App.tsx` never
// imports it. It imports no value from `jira` and calls nothing real. A call that no script covers gets a
// harmless default: a `ready` status, a good setup result, a `closed` session (what Rust's `Library.open` gives for
// a store problem, `ext/jira/src/library.rs`) and an onboarding stand-in that saves nothing.
//
// Commands come in through host.on, replies go out through Clipboard.write (replaced by the test's `open`).

import { Clipboard, host } from "nsh";
import type { Report, Status } from "jira";

import { createBridgeStandIn } from "../issues/bridge-app";
import { closedData } from "../issues/stand-in";
import type { SessionLike } from "../issues/issues-state";
import { goodReport } from "../setup/sample-reports";
import { DEFAULT_SCENARIO, fakeControls } from "../onboarding/fake-controls";
import type { OnboardingControls } from "../onboarding/controls";
import { START_COMMAND, START_DONE, START_SNAPSHOT } from "./start-bridge-protocol";
import type { CheckStep, StandSpec, StartCommand, StartData, StartMessage, StartSnapshot, StatusStep } from "./start-bridge-protocol";

const READY: Status = { needed: false, reason: "ready", title: "Jira is set up", message: "", localTest: true, canStartOver: false, site: null, email: null };

interface Held<T> {
  resolve: (value: T) => void;
  reject: (error: Error) => void;
  promise: Promise<T>;
}

function held<T>(): Held<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((ok, bad) => {
    resolve = ok;
    reject = bad;
  });
  return { resolve, reject, promise };
}

const next = <T>(steps: readonly T[], at: number): T | undefined => steps[Math.min(at, steps.length - 1)];

/** The props of `StartApp`, answered from plain data, and the handler of the test's commands. */
export function createStartBridge(data: StartData) {
  const log: string[] = [];
  const fakes: ReturnType<typeof fakeControls>[] = [];
  const stands: ReturnType<typeof createBridgeStandIn>[] = [];
  const counts = { status: 0, check: 0, open: 0, onboarding: 0, checks: 0 };
  const waiting = {
    status: [] as Held<Status>[],
    check: [] as Held<Report>[],
    open: [] as Held<SessionLike>[],
    onboarding: [] as Held<OnboardingControls>[],
    close: [] as Held<void>[],
  };

  const post = (message: StartMessage) => {
    void Clipboard.write({ text: JSON.stringify(message) });
  };
  const snapshot = (): StartSnapshot => ({
    log: [...log],
    checks: counts.checks,
    fakes: fakes.map((fake) => fake.calls()),
    stands: stands.map((stand) => stand.snapshot()),
  });
  const notify = () => post({ name: START_SNAPSHOT, data: snapshot() });
  const record = (entry: string) => {
    log.push(entry);
    notify();
  };

  const specs = data.stands !== undefined && data.stands.length > 0 ? data.stands : [closedData() as StandSpec];
  /** The stand-ins are made one by one, when `Library.open` asks for the next. */
  function standAt(at: number) {
    while (stands.length <= at) {
      const spec = specs[Math.min(stands.length, specs.length - 1)]!;
      const index = stands.length;
      const stand = createBridgeStandIn(spec, notify);
      const session = stand.session as unknown as Record<string, (...args: never[]) => Promise<unknown>>;
      const startSync = session["startSync"]!;
      const startSyncing = session["startSyncing"]!;
      const close = session["close"]!;
      const readView = session["readView"]!;
      session["startSync"] = (...args) => (record(`startSync#${index}`), startSync(...args));
      session["startSyncing"] = (...args) => (record(`startSyncing#${index}`), spec.holdStartSyncing === true ? new Promise(() => {}) : startSyncing(...args));
      session["close"] = (...args) => {
        record(`close#${index}`);
        const done = close(...args);
        if (spec.holdClose !== true) return done;
        const wait = held<void>();
        waiting.close.push(wait);
        return done.then(() => wait.promise).then(() => void record(`close#${index}:end`));
      };
      if (data.logReads === true) session["readView"] = (...args) => (record(`readView#${index}`), readView(...args));
      stands.push(stand);
    }
    return stands[at]!;
  }

  const status = (): Promise<Status> => {
    record("status");
    const step: StatusStep = next(data.status ?? [], counts.status++) ?? { kind: "value", status: READY };
    if (step.kind === "value") return Promise.resolve(step.status);
    if (step.kind === "reject") return Promise.reject(new Error(step.message));
    const wait = held<Status>();
    waiting.status.push(wait);
    return wait.promise;
  };

  const openLibrary = (): Promise<SessionLike> => {
    record("library.open");
    const at = counts.open++;
    const spec = specs[Math.min(at, specs.length - 1)]!;
    if (spec.openFails !== undefined) return Promise.reject(new Error(spec.openFails));
    const stand = standAt(at);
    if (spec.holdOpen !== true) return Promise.resolve(stand.session);
    const wait = held<SessionLike>();
    waiting.open.push(wait);
    return wait.promise.then(() => stand.session);
  };

  const makeFake = (): OnboardingControls => {
    const fake = fakeControls({ ...DEFAULT_SCENARIO, ...data.onboarding?.scenario });
    const close = fake.close;
    fake.close = () => (record("onboarding.close"), close());
    // The test reads `calls()` from the snapshot: every call posts a new one.
    for (const [key, member] of Object.entries(fake)) {
      if (key === "calls" || typeof member !== "function") continue;
      (fake as unknown as Record<string, unknown>)[key] = (...args: unknown[]) => {
        const out = (member as (...rest: unknown[]) => unknown)(...args);
        notify();
        return out;
      };
    }
    fakes.push(fake);
    return fake;
  };
  const openOnboarding = (): Promise<OnboardingControls> => {
    record("onboarding.open");
    counts.onboarding++;
    const kind = data.onboarding?.kind ?? "open";
    if (kind === "reject") return Promise.reject(new Error("The onboarding session could not start."));
    if (kind === "open") return Promise.resolve(makeFake());
    const wait = held<OnboardingControls>();
    waiting.onboarding.push(wait);
    return wait.promise;
  };

  const check = (): Promise<Report> => {
    counts.checks++;
    record("check");
    const step: CheckStep = next(data.check ?? [], counts.check++) ?? { kind: "report", report: goodReport() };
    if (step.kind === "report") return Promise.resolve(step.report);
    if (step.kind === "error") return Promise.reject(new Error(step.message));
    const wait = held<Report>();
    waiting.check.push(wait);
    return wait.promise;
  };

  function apply(command: StartCommand) {
    if (command.op === "stand") {
      standAt(command.index).apply({ seq: 0, ...command.command });
      return;
    }
    if (command.op !== "settle") return;
    if (command.what === "status") {
      const wait = waiting.status.shift();
      const step = command.step;
      if (wait === undefined || step.kind === "hold") return;
      if (step.kind === "value") wait.resolve(step.status);
      else wait.reject(new Error(step.message));
    } else if (command.what === "check") {
      const wait = waiting.check.shift();
      const step = command.step;
      if (wait === undefined || step.kind === "hold") return;
      if (step.kind === "report") wait.resolve(step.report);
      else wait.reject(new Error(step.message));
    } else if (command.what === "open") waiting.open.shift()?.resolve(undefined as never);
    else if (command.what === "onboarding") waiting.onboarding.shift()?.resolve(makeFake());
    else waiting.close.shift()?.resolve();
  }

  return {
    props: { status, openOnboarding, openLibrary, check },
    handle(command: StartCommand) {
      apply(command);
      notify();
      post({ name: START_DONE, data: { seq: command.seq } });
    },
    post: notify,
  };
}

/** Starts the bridge and listens for the test's commands. Only `test-start-app.tsx` calls it. */
export function installStartBridge(data: StartData) {
  const bridge = createStartBridge(data);
  bridge.post();
  host.on(START_COMMAND, (command) => bridge.handle(command as StartCommand));
  return bridge;
}
