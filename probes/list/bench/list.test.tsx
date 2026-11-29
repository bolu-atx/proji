// Timing tests with loose limits. They are not part of the gate (`scripts/verify.sh` runs only
// `tests/`). Run them one of two ways:
//
//   nsh test --release probes/list/bench/list.test.tsx
//       headless: the real app and engine, no window. Times include the driver and exclude drawing.
//   nsh test --release --target macos probes/list/bench/list.test.tsx
//       a real window and real key events. Times run from the press to when the app is quiet.
//       Run it alone on the Mac: other builds change the numbers.
//
// A time here starts just before `keyboard.press` or `press` and ends when that call resolves,
// which is when the app has handled the input and has nothing more to do. It does not include
// the pixels reaching the display. The limits catch a change that makes a step many times
// slower; they are NOT the agreed targets (50, 100 and 150 ms). The packaged app's results
// (`PROJI_PROBE_RUN`) and a person scrolling decide the story. Each test prints its samples as one
// `BENCH` line of JSON.

import { expect, open, test, type App } from "nsh/test";

import { median } from "../src/perf/stats";
import { VARIANTS, WINDOW, selected, type Variant } from "../tests/driver";

/** Loose limits in milliseconds: about ten times the agreed targets, for a slow machine. */
const LIMIT = { key: 500, toggle: 1000, switch: 1500 } as const;
const RUNS = 20;

async function timeIt(app: App, run: () => Promise<void>): Promise<number> {
  const start = performance.now();
  await run();
  return performance.now() - start;
}

function report(name: string, variant: Variant, samples: number[], limit: number) {
  const worst = Math.max(...samples);
  console.log(`BENCH ${JSON.stringify({ name, variant, n: samples.length, medianMs: median(samples), slowestMs: worst, limitMs: limit, samples })}`);
  expect(worst).toBeLessThan(limit);
}

async function openAt(variant: Variant): Promise<App> {
  const app = await open("../App.tsx", WINDOW);
  if (variant === "nsh-tree") await app.press("id:impl-tree");
  if (variant === "status") await app.press("id:layout-status");
  return app;
}

for (const variant of VARIANTS) {
  test(`bench ${variant}: j and k`, async () => {
    const app = await openAt(variant);
    const samples: number[] = [];
    for (let i = 0; i < RUNS; i++) samples.push(await timeIt(app, () => app.keyboard.press(i % 2 === 0 ? "j" : "k")));
    report("j-k", variant, samples, LIMIT.key);
  }, 120_000);

  test(`bench ${variant}: a held key, 100 presses down the list`, async () => {
    const app = await openAt(variant);
    const samples: number[] = [];
    for (let i = 0; i < 100; i++) samples.push(await timeIt(app, () => app.keyboard.press("down")));
    report("down-100", variant, samples, LIMIT.key);
  }, 120_000);
}

for (const variant of ["flat-list", "nsh-tree"] as const) {
  test(`bench ${variant}: open and close the largest parent (500 children)`, async () => {
    const app = await openAt(variant);
    // The first row is the largest parent.
    expect(selected(app)).toBe("10000");
    const closing: number[] = [];
    const opening: number[] = [];
    for (let i = 0; i < RUNS; i++) {
      closing.push(await timeIt(app, () => app.keyboard.press("left")));
      opening.push(await timeIt(app, () => app.keyboard.press("right")));
    }
    report("close-largest-parent", variant, closing, LIMIT.toggle);
    report("open-largest-parent", variant, opening, LIMIT.toggle);
  }, 120_000);

  test(`bench ${variant}: switch layouts`, async () => {
    const app = await openAt(variant);
    const toStatus: number[] = [];
    const toTree: number[] = [];
    for (let i = 0; i < RUNS; i++) {
      toStatus.push(await timeIt(app, () => app.keyboard.press("t")));
      toTree.push(await timeIt(app, () => app.keyboard.press("t")));
    }
    report("switch-tree-to-status", variant, toStatus, LIMIT.switch);
    report("switch-status-to-tree", variant, toTree, LIMIT.switch);
  }, 120_000);
}

test("bench status: close and open the largest group", async () => {
  const app = await openAt("status");
  await app.keyboard.press("left");
  const closing: number[] = [];
  const opening: number[] = [];
  for (let i = 0; i < RUNS; i++) {
    closing.push(await timeIt(app, () => app.keyboard.press("left")));
    opening.push(await timeIt(app, () => app.keyboard.press("right")));
  }
  report("close-group", "status", closing, LIMIT.toggle);
  report("open-group", "status", opening, LIMIT.toggle);
}, 120_000);
