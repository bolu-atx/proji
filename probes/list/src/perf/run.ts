// The scripted measurement run. `PROJI_PROBE_RUN=all PROJI_PROBE_OUT=/path/results.json` starts it
// in the packaged app (see `Probe.config` in `ext/list-native/src/run.rs`). It takes every sample,
// writes them with the median and the slowest one as JSON, and quits.
//
// A run CANNOT show that a target is met: no time here reaches the pixels. It can show that a
// target is missed, from the one time that is never longer than the real time. The results file
// says which time that is, and gives `over target` or `not proven`, never a pass.

import { windowSize } from "nsh";
import { Application } from "nsh/desktop";
import { Probe, type RunConfig } from "list-native";

import { backgroundRun } from "./background-run";
import { rustSnapshot } from "../rust-list";
import { rustMeasured } from "./rust-scenarios";
import { issues, runStatus, SEED } from "../state";
import { nextFrame } from "./frames";
import {
  KEY_REPEAT_MIN,
  dataChange,
  keyRepeat,
  modelWork,
  openCloseLargest,
  openCloseLargestGroup,
  scrollByOffset,
  scrollBySelection,
  selectBetweenTwoRows,
  selectScrollingDown,
  switchLayouts,
  type Series,
} from "./scenarios";
import { overall, round, summarize, verdict, type Summary, type Verdict } from "./stats";

/** The targets that the user agreed on, in milliseconds. */
const TARGET = { select: 50, openClose: 100, switchLayout: 150 } as const;

const TIMING = {
  rustCommands: "QUEUED: nsh-js-0.7.2/src/components.rs:1369-1403 calls classes.rs:669-708, which pushes Op::Rust. For Rust list, handler leaves out command execution, model work, row building and reveal tasks. Do not use handler to compare versions.",
  start: "just before the app calls the handler that a key or a click calls (performance.now())",
  times: {
    handler:
      "from the start to the end of the handler's own synchronous work. NEVER longer than the real time from key press to pixels, so it is the only time that can decide `over target`. It leaves out layout, the native work, the display and the key delivery.",
    firstCallback:
      "to the first requestAnimationFrame callback after the handler. NOT a bound in either direction: it can come before the batch of the change is applied (batches queued ahead of it, nsh-platform-macos surface.rs:1446-1466) and after the pixels (a batch applied on arrival, drawn before the display tick, surface.rs:781-812). Information only.",
    secondCallback:
      "to the second frame callback. Same limits. Not the visible change either. Information only.",
    afterReveal:
      "to the second frame callback after both the handler and the scroll that it asked for have settled (`reveal` promise, src/reveal.ts). It waits extra frames, so it can be LONGER than the real time. Information only.",
  },
  verdict:
    "`over target` when the slowest `handler` sample is at or over the target: then the real time is over it too. Otherwise `not proven`. A time under the target proves nothing, because no time here includes key delivery, native drawing or the display. There is no `pass`.",
  includes: ["the handler and every binding that it runs in QuickJS, up to the end of the handler"],
  excludes: [
    "key event delivery: the run calls the handlers directly, with no key event from the keyboard, AppKit or the keymap",
    "the engine's commit, layout and the native apply of the batch, the GPU and the display",
    "rows that a scroll brings into view: the platform reports the new viewport, and the engine binds the rows a frame after the report at best (nsh-core core/list.rs:88-93)",
  ],
  revealCoverage: {
    "flat-list": "afterReveal waits for the List's scroll to be requested (measureScrollPosition, then scrollToIndex, RowList.tsx), not for it to finish",
    status: "same as flat-list",
    "nsh-tree":
      "NSH's Tree.revealItem returns nothing and gives no event; the Tree scrolls once its list reports which rows are in view (nsh-base tree.rs:746-766, 1000-1046). The app cannot tell when. afterReveal for nsh-tree does not end at the same point as for the List views, so the Tree and List times must not decide which one to use.",
    layoutSwitch:
      "a layout switch mounts a new view. The old view's pending reveal settles when it goes away. The new view scrolls to the selected row with initialScrollIndex (List) as part of its mount, inside the first batch; there is no reveal to wait for. The Tree has only revealItem, with the limit above.",
  },
  note: "To include key delivery use bench/ with `nsh test --target macos` (real keys in a real window; it ends when the app is quiet, still not at the pixels). The full time needs an outside measure of the screen: see the report of story 1.1.",
};

interface Result {
  view: string;
  scenario: string;
  /** The target in milliseconds, or nothing when the number is information only. */
  targetMs: number | null;
  /** `over target` or `not proven`. Nothing when there is no target. */
  verdict: Verdict | null;
  /** How many measured samples the scenario was asked for (`runs`), and how many it took. */
  requestedSamples?: number;
  samples?: number;
  /** Which time the verdict used, and that it is only part of the real time. */
  verdictUses?: string;
  handler?: Summary;
  firstCallback?: Summary;
  secondCallback?: Summary;
  afterReveal?: Summary;
  note?: string;
  /** The gaps between frame callbacks, for the scroll scenarios. Information only. */
  frameGaps?: Summary;
  skipped?: string;
}

function timed(view: string, scenario: string, target: number | null, requested: number, series: Series, note?: string): Result {
  const handler = summarize(series.handler);
  return {
    view,
    scenario,
    targetMs: target,
    verdict: target === null ? null : verdict(series.handler, target),
    requestedSamples: requested,
    samples: handler.n,
    verdictUses: target === null ? undefined : "handler (a partial time, never longer than the real time)",
    handler,
    firstCallback: summarize(series.firstCallback),
    secondCallback: summarize(series.secondCallback),
    afterReveal: summarize(series.afterReveal),
    note,
  };
}

const REPEAT_NOTE = `calls move() on a timer every 33 ms, it does not hold a real key. It takes max(${KEY_REPEAT_MIN}, runs) samples. A sample's frame waits do not stop the next move, so the samples overlap, and a later move replaces an earlier scroll request.`;
const SCROLL_NOTE = "every measured move goes down to a row that was off screen, so the list scrolls one row each time";
const TWO_ROWS_NOTE = "moves between the same two rows in the middle of the list; both are on screen, so there is no scroll";

function matches(filter: string, name: string): boolean {
  return filter === "all" || filter.split(",").some((part) => name.includes(part.trim()));
}

async function plan(config: RunConfig): Promise<Result[]> {
  const filter = config.run ?? "all";
  const runs = config.runs;
  const out: Result[] = [];
  const run = async (view: string, scenario: string, body: () => Promise<Result[]>) => {
    if (!matches(filter, `${view}/${scenario}`)) return;
    runStatus.set(`running ${view}/${scenario}`);
    out.push(...(await body()));
  };
  const pair = (view: string, a: string, b: string, target: number, r: { [k: string]: Series }, keys: [string, string]) => [
    timed(view, a, target, runs, r[keys[0]]),
    timed(view, b, target, runs, r[keys[1]]),
  ];
  for (const view of ["flat-list", "nsh-tree"] as const) {
    for (const action of ["reload", "update"] as const) {
      await run(view, action === "reload" ? "reload-5000" : "update-100", async () => [timed(view, action === "reload" ? "reload-5000" : "update-100", null, runs, await dataChange(view, action, runs), "reload, not first load; see tools/compare.py for isolated first loads")]);
    }
    await run(view, "select-between-two-rows", async () => [timed(view, "select-between-two-rows", TARGET.select, runs, await selectBetweenTwoRows(view, runs), TWO_ROWS_NOTE)]);
    await run(view, "select-scrolling-down", async () => [timed(view, "select-scrolling-down", TARGET.select, runs, await selectScrollingDown(view, runs), SCROLL_NOTE)]);
    await run(view, "key-repeat", async () => [timed(view, "key-repeat", TARGET.select, runs, await keyRepeat(view, runs), REPEAT_NOTE)]);
    await run(view, "open-close-largest-parent", async () =>
      pair(view, "close-largest-parent", "open-largest-parent", TARGET.openClose, await openCloseLargest(view, runs), ["close", "open"]),
    );
    await run(view, "switch-layout", async () =>
      pair(view, "switch-tree-to-status", "switch-status-to-tree", TARGET.switchLayout, await switchLayouts(view, runs), ["toStatus", "toTree"]),
    );
  }
  await run("status", "select-between-two-rows", async () => [timed("status", "select-between-two-rows", TARGET.select, runs, await selectBetweenTwoRows("status", runs), TWO_ROWS_NOTE)]);
  await run("status", "select-scrolling-down", async () => [timed("status", "select-scrolling-down", TARGET.select, runs, await selectScrollingDown("status", runs), SCROLL_NOTE)]);
  await run("status", "key-repeat", async () => [timed("status", "key-repeat", TARGET.select, runs, await keyRepeat("status", runs), REPEAT_NOTE)]);
  await run("status", "open-close-largest-group", async () =>
    pair("status", "close-largest-group", "open-largest-group", TARGET.openClose, await openCloseLargestGroup(runs), ["close", "open"]),
  );
  for (const view of ["flat-list", "nsh-tree", "status"] as const) {
    await run(view, "scroll-by-selection", async () => [
      { view, scenario: "scroll-by-selection", targetMs: null, verdict: null, frameGaps: summarize(await scrollBySelection(view)) },
    ]);
    await run(view, "scroll-by-offset", async () => {
      const gaps = await scrollByOffset(view);
      return [
        gaps === null
          ? { view, scenario: "scroll-by-offset", targetMs: null, verdict: null, skipped: "this view has no scroll position that the app can set" }
          : { view, scenario: "scroll-by-offset", targetMs: null, verdict: null, frameGaps: summarize(gaps) },
      ];
    });
  }
  // No targets: `handler` leaves out the queued Rust work, so a verdict would mean nothing.
  for (const [command, scenario, arg] of [
    ["reload", "reload-5000", ""], ["update", "update-100", ""], ["scroll", "scroll-by-offset", ""],
    ["move", "select-between-two-rows", ""],
    ["close", "close-largest-parent", "10000"],
    ["open", "open-largest-parent", "10000"],
    ["layout", "switch-layout", ""],
  ] as const) {
    await run("rust-list", scenario, async () => [timed("rust-list", scenario, null, runs, await rustMeasured(command, runs, arg), "Rust command execution is queued and omitted by handler. afterReveal does not await Rust reveal tasks. Handler must not compare versions.")]);
  }
  return out;
}

/** Runs the scenarios that `config.run` names, writes the results, and quits. A scenario that does
 * not do what its name says stops the run with a message, written to `<out>.error`. */
export async function runScripted(config: RunConfig) {
  runStatus.set("starting");
  await nextFrame();
  const started = new Date().toISOString();
  try {
    const machine = await Probe.machine();
    if (config.run === "background" || config.run === "soak") {
      const report = {started, machine, ...(await backgroundRun(config)), finished: new Date().toISOString()};
      const text = JSON.stringify(report, null, 2);
      if (config.out) await Probe.write(config.out, text); else console.log(text);
      runStatus.set("done");
      if (config.out) Application.quit();
      return;
    }
    const frameClock = await new Promise<{ now: number; frame: number }>((resolve) =>
      requestAnimationFrame((frame) => resolve({ now: performance.now(), frame })),
    );
    const results = await plan(config);
    const work = issues().length === 5000 ? modelWork(10) : {};
    const verdicts = results.flatMap((r) => (r.verdict === null ? [] : [r.verdict]));
    const report = {
      schema: 2,
      started,
      finished: new Date().toISOString(),
      machine,
      window: windowSize(),
      seed: SEED,
      issueCount: rustSnapshot()?.issueCount ?? issues().length,
      runs: config.runs,
      warmupSamplesDropped: 3,
      run: config.run,
      timing: TIMING,
      frameCallbackClock: { performanceNowInCallback: round(frameClock.now), callbackArgument: round(frameClock.frame) },
      tsxModelWorkMs: Object.fromEntries(Object.entries(work).map(([name, v]) => [name, summarize(v)])),
      results,
      /** `over target` if any scenario is, else `not proven`. There is no pass. */
      overall: verdicts.length === 0 ? null : overall(verdicts),
      overallNote: "`not proven` is not a pass: see timing.verdict.",
    };
    const text = JSON.stringify(report, null, 2);
    if (config.out) await Probe.write(config.out, text);
    else console.log(text);
    runStatus.set("done");
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    runStatus.set(`failed: ${message}`);
    if (config.out) await Probe.write(`${config.out}.error`, message).catch(() => {});
    else console.error(message);
  }
  if (config.out) Application.quit();
}
