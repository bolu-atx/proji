// The scripted measurement run, headless: it starts from the settings that Rust reads from the
// environment (here stood in for), takes its samples, hands the JSON to `Probe.write` (here a
// stand-in that keeps it) and quits. Headless frames are not real display frames, so no number
// from this run means anything: it tests the machinery. `Probe.write` itself is tested in Rust.

import { expect, open, test } from "nsh/test";

import { TINY, WINDOW, withIssues } from "./driver";

test("a scripted run writes its results as JSON and quits", async () => {
  const written: { path: string; text: string }[] = [];
  const app = await open("../App.tsx", {
    ...WINDOW,
    modules: {
      "list-native": {
        "Probe.config": { run: "flat-list/select-between-two-rows", out: "/results/run.json", runs: 3 } as {},
        "Probe.write": (path: string, text: string) => {
          written.push({ path, text });
        },
      },
    },
  });
  for (let waited = 0; waited < 60_000 && written.length === 0; waited += 200) await app.wait(200);
  expect(written.length).toBe(1);
  expect(written[0].path).toBe("/results/run.json");
  const report = JSON.parse(written[0].text);
  expect(report.schema).toBe(2);
  expect(report.issueCount).toBe(5000);
  expect(report.runs).toBe(3);
  expect(report.timing.excludes.join(" ")).toContain("key event delivery");
  expect(report.machine.model).not.toBe("unknown");
  expect(typeof report.machine.rustRelease).toBe("boolean");
  const row = report.results.find((r: { scenario: string }) => r.scenario === "select-between-two-rows");
  expect(report.results.length).toBe(1);
  expect(row.view).toBe("flat-list");
  expect(row.requestedSamples).toBe(3);
  expect(row.samples).toBe(3);
  for (const time of ["handler", "firstCallback", "secondCallback", "afterReveal"]) {
    expect(row[time].n).toBe(3);
    expect(row[time].samples.length).toBe(3);
    expect(row[time].slowestMs).toBeGreaterThanOrEqual(row[time].medianMs);
    expect(row[time].medianMs).toBeGreaterThanOrEqual(row[time].fastestMs);
  }
  expect(row.targetMs).toBe(50);
  // A partial time gives a failure or nothing, never a pass.
  expect(["over target", "not proven"]).toContain(row.verdict);
  expect(["over target", "not proven"]).toContain(report.overall);
  expect(written[0].text).not.toContain("meetsTarget");
  expect(written[0].text).not.toContain("allTargetsMet");
  expect(report.timing.times.handler).toContain("NEVER longer than the real time");
  await app.wait(300);
  expect(app.quit()).toBe(true);
});

test("without a path the run prints the report and keeps the app open", async () => {
  const app = await open("../App.tsx", {
    ...WINDOW,
    modules: { "list-native": { "Probe.config": { run: "none/matches", out: null, runs: 3 } as {} } },
  });
  await app.waitFor("text:measuring: done", { timeout: 60_000 });
  expect(app.quit()).toBe(false);
});

async function runWith(run: string, runs: number, issues?: unknown) {
  const written: { path: string; text: string }[] = [];
  const list = {
    "Probe.config": { run, out: "/results/run.json", runs } as {},
    "Probe.write": (path: string, text: string) => {
      written.push({ path, text });
    },
    ...(issues === undefined ? {} : { "Fixture.issues": issues as {} }),
  };
  const app = await open("../App.tsx", { ...WINDOW, modules: { "list-native": list } });
  for (let waited = 0; waited < 90_000 && written.length === 0; waited += 200) await app.wait(200);
  expect(written.length).toBe(1);
  return { app, written: written[0] };
}

test("key-repeat takes at least 60 samples, and the file says how many were asked for and taken", async () => {
  const { written } = await runWith("flat-list/key-repeat", 3);
  const report = JSON.parse(written.text);
  const row = report.results[0];
  expect(row.requestedSamples).toBe(3);
  expect(row.samples).toBe(60);
  expect(row.handler.n).toBe(60);
  expect(row.note).toContain("does not hold a real key");
  expect(row.note).toContain("overlap");
}, 120_000);

test("select-scrolling-down takes the requested samples and says that the list scrolls", async () => {
  const { written } = await runWith("status/select-scrolling-down", 3);
  const row = JSON.parse(written.text).results[0];
  expect(row.samples).toBe(3);
  expect(row.note).toContain("scrolls");
}, 120_000);

test("a scenario that does not do what its name says stops the run with a clear error", async () => {
  // With 5 tiny issues there is no parent with 500 children to close.
  const { written } = await runWith("flat-list/open-close-largest-parent", 3, TINY);
  expect(written.path).toBe("/results/run.json.error");
  expect(written.text).toContain("scenario flat-list/open-close-largest-parent");
  expect(written.text).toContain("not 500");
}, 120_000);

test("layout switches mount new views, and their reveal promises settle: the run finishes", async () => {
  const { written } = await runWith("switch-layout", 2);
  const report = JSON.parse(written.text);
  expect(report.results.map((r: { view: string; scenario: string }) => `${r.view}/${r.scenario}`)).toEqual([
    "flat-list/switch-tree-to-status",
    "flat-list/switch-status-to-tree",
    "nsh-tree/switch-tree-to-status",
    "nsh-tree/switch-status-to-tree",
    "rust-list/switch-layout",
  ]);
  for (const row of report.results) expect(row.samples).toBe(2);
  const rust = report.results.find((r: { view: string }) => r.view === "rust-list");
  expect(rust).toMatchObject({ targetMs: null, verdict: null });
  expect(report.timing.revealCoverage.layoutSwitch).toContain("initialScrollIndex");
  expect(report.timing.revealCoverage["nsh-tree"]).toContain("must not decide");
}, 150_000);
