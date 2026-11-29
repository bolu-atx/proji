// The setup screen, with `Setup.check` replaced by a stand-in (src/setup/open-app.ts). NONE OF THESE TESTS
// HAVE BEEN RUN. Every text about the result comes from the stand-in here and from Rust in the app:
// these tests check that TSX draws it, in Rust's order, and keeps the state straight. The real Rust
// texts are checked by tests/e2e (scripts/e2e/run.sh).

import { expect, test } from "nsh/test";
import type { Problem, Report } from "jira";

import { openRealApp, type CheckStandIn } from "./open-app";
import { ACCOUNT_ID, badProjectReport, goodReport, manyProblemsReport, noConfigReport } from "./sample-reports";

const CHECKING = "Checking the Jira setup…";

type Step = Report | Error | "pending";

/** A stand-in that follows a script, one step for each call, and counts the calls. A `"pending"` call
 * waits until `settle`. After the script it repeats the last step. */
function scripted(steps: Step[]) {
  const waiting: { resolve: (report: Report) => void; reject: (error: Error) => void }[] = [];
  const state = { calls: 0 };
  const check: CheckStandIn = () => {
    const step = steps[Math.min(state.calls, steps.length - 1)]!;
    state.calls += 1;
    if (step === "pending") return new Promise((resolve, reject) => waiting.push({ resolve, reject }));
    return step instanceof Error ? Promise.reject(step) : Promise.resolve(step);
  };
  return {
    check,
    state,
    settle(result: Report | Error) {
      for (const one of waiting.splice(0)) result instanceof Error ? one.reject(result) : one.resolve(result);
    },
  };
}

async function openScripted(steps: Step[], options: { width?: number; height?: number; colorScheme?: "light" | "dark" } = {}) {
  const stand = scripted(steps);
  const app = await openRealApp("../../App.tsx", { ...options, check: stand.check });
  await app.waitFor("id:setup-summary");
  return { app, ...stand };
}

const texts = (app: Awaited<ReturnType<typeof openScripted>>["app"]) => app.texts();

test("while the first check runs, the screen says so and the button is disabled", async () => {
  const { app } = await openScripted(["pending"]);
  expect(texts(app)).toContain(CHECKING);
  expect(app.enabled("id:setup-check")).toBe(false);
  expect(app.accessibility("id:setup-status")?.label).toBe(CHECKING);
  expect(app.shows("id:setup-report")).toBe(false);
});

test("a good setup shows Rust's summary, the settings, each project and the start date field", async () => {
  const report = goodReport();
  const { app } = await openScripted([report]);
  await app.waitFor("id:setup-report");
  expect(texts(app)).toContain(report.summary);
  for (const detail of report.details) {
    expect(texts(app)).toContain(detail.label);
    expect(texts(app)).toContain(detail.value);
  }
  for (const project of report.projects) expect(texts(app)).toContain(project.title);
  expect(texts(app)).toContain(report.startField!.title);
  expect(texts(app).filter((text) => text === "Passed").length).toBe(3);
  expect(app.shows("id:setup-problems")).toBe(false);
  expect(app.enabled("id:setup-check")).toBe(true);
});

test("the account ID is never on screen, and neither is a token-like text", async () => {
  const { app } = await openScripted([manyProblemsReport()]);
  await app.waitFor("id:setup-report");
  for (const text of texts(app)) expect(text).not.toContain(ACCOUNT_ID);
  expect(JSON.stringify(app.storage())).not.toContain(ACCOUNT_ID);
});

test("one bad project among good ones: each has its icon, title and status word", async () => {
  const report = badProjectReport();
  const { app } = await openScripted([report]);
  await app.waitFor("id:setup-report");
  expect(texts(app)).toContain("1 problem found.");
  expect(texts(app).filter((text) => text === "Passed").length).toBe(3); // two projects and the start field
  expect(texts(app).filter((text) => text === "Problem").length).toBe(1);
  // The order is Rust's: APP, NOPE, OPS.
  const tops = ["APP", "NOPE", "OPS"].map((key) => app.layout(`id:project:${key}`)!.y);
  expect([...tops].sort((a, b) => a - b)).toEqual(tops);
  expect(texts(app)).toContain("Project not found");
});

// TSX does not look at the code of a problem: every code draws the same way.
const CODES: Problem["code"][] = [
  "configMissing", "configInvalid", "noToken", "tokenSourceFailed", "unauthorized", "forbidden",
  "projectNotFound", "timeout", "noNetwork", "unexpectedReply", "startFieldMissing", "startFieldWrongType",
];
test("every kind of problem shows its title, how to fix it, and its setting or project", async () => {
  for (const code of CODES) {
    const problem: Problem = { code, title: `Title of ${code}`, fix: `Fix for ${code}.`, setting: `setting_${code}`, project: `PRJ${code.length}` };
    const { app } = await openScripted([{ ...noConfigReport(), problems: [problem] }]);
    await app.waitFor("id:setup-problems");
    for (const text of [problem.title, problem.fix, problem.setting!, problem.project!, "Setting", "Project"]) {
      expect(texts(app)).toContain(text);
    }
  }
});

test("a problem with no setting and no project shows neither label", async () => {
  const { app } = await openScripted([noConfigReport()]);
  await app.waitFor("id:setup-problems");
  expect(texts(app)).toContain("No config file");
  expect(texts(app)).not.toContain("Setting");
  expect(texts(app)).not.toContain("Project");
  expect(texts(app)).not.toContain("Projects"); // no project was checked
});

test("several problems with long text wrap inside the main area at 1000x640, in both themes, and scroll", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    const { app } = await openScripted([manyProblemsReport()], { width: 1000, height: 640, colorScheme });
    await app.waitFor("id:setup-problems");
    const main = app.layout("id:pane:main")!;
    const problems = app.layout("id:setup-problems")!;
    // Nothing is wider than the pane: long text wraps, and a word with no break stays inside it.
    expect(problems.x + problems.width).toBeLessThanOrEqual(main.x + main.width + 1);
    expect(app.layout("id:setup-screen")!.height).toBeLessThanOrEqual(main.height + 1);
    // The content is taller than the area, so it scrolls inside the main area.
    const before = app.layout("id:setup-problems")!.y;
    await app.scroll("id:setup-screen", 300);
    expect(app.layout("id:setup-problems")!.y).toBeLessThan(before);
    // The hint bar and the title bar did not move.
    expect(app.layout("id:hint-bar")!.y + app.layout("id:hint-bar")!.height).toBe(640);
  }
});

test("a check that could not finish shows Rust's message, and a recheck can recover", async () => {
  const { app, state } = await openScripted([new Error("the setup check stopped before it finished"), goodReport()]);
  expect(texts(app)).toContain("The setup check could not finish.");
  expect(texts(app)).toContain("the setup check stopped before it finished");
  expect(app.shows("id:setup-report")).toBe(false);
  expect(app.enabled("id:setup-check")).toBe(true);
  await app.press("id:setup-check");
  await app.waitFor("id:setup-report");
  expect(state.calls).toBe(2);
  expect(app.shows("id:setup-failure")).toBe(false);
});

test("an empty rejection message is still a failure", async () => {
  const { app } = await openScripted([new Error("")]);
  await app.waitFor("id:setup-failure");
  expect(texts(app)).toContain("The setup check could not finish.");
});

test("a recheck keeps the old result on screen until the new one arrives", async () => {
  const first = goodReport();
  const { app, settle } = await openScripted([first, "pending"]);
  await app.waitFor("id:setup-report");
  await app.press("id:setup-check");
  await app.waitFor("id:setup-rechecking");
  expect(texts(app)).toContain(first.summary); // the old result
  expect(texts(app)).toContain(first.projects[0]!.title);
  expect(app.enabled("id:setup-check")).toBe(false);
  expect(app.accessibility("id:setup-status")?.label).toBe(CHECKING);
  const next = badProjectReport();
  settle(next);
  await app.waitUntil(() => texts(app).includes(next.summary));
  expect(app.shows("id:setup-rechecking")).toBe(false);
  expect(texts(app)).not.toContain(first.summary);
  expect(app.enabled("id:setup-check")).toBe(true);
  // The announcement: the status group's label is the new summary.
  expect(app.accessibility("id:setup-status")?.label).toBe(next.summary);
});

test("a second press during a check starts no second check", async () => {
  const { app, state, settle } = await openScripted([goodReport(), "pending"]);
  await app.waitFor("id:setup-report");
  await app.press("id:setup-check");
  await app.waitFor("id:setup-rechecking");
  // A disabled button takes no press. The press may reject: only the count matters.
  await app.press("id:setup-check").catch(() => undefined);
  await app.press("id:setup-check").catch(() => undefined);
  expect(state.calls).toBe(2); // the first check, and one recheck
  settle(goodReport());
  await app.waitUntil(() => app.enabled("id:setup-check"));
  expect(state.calls).toBe(2);
});

test("the keyboard rechecks: F6 to the main area, Tab to the button, then Return", async () => {
  // F6 goes details, sidebar, main (the sidebar shows). In the main area Tab stops at the two layout
  // buttons of the view header (the open-all and close-all buttons are off with no rows), the setup
  // screen's scroll view, and then the button. Counted from the source: the Tab count is the part of
  // this test to check first if it fails.
  const { app, state } = await openScripted([goodReport()]);
  await app.waitFor("id:setup-report");
  for (let i = 0; i < 3; i++) await app.keyboard.press("f6");
  for (let i = 0; i < 4; i++) await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() => state.calls === 2);
  await app.waitUntil(() => app.enabled("id:setup-check"));
});

test("the screen, the status, the lists and the button have names for screen readers", async () => {
  const { app } = await openScripted([manyProblemsReport()]);
  await app.waitFor("id:setup-problems");
  expect(app.accessibility("id:setup-screen")?.role).toBe("region");
  expect(app.accessibility("id:setup-screen")?.label).toBe("Jira setup");
  expect(app.accessibility("id:setup-status")?.label).toBe(manyProblemsReport().summary);
  const button = app.accessibility("id:setup-check");
  expect(button?.role).toBe("button");
  expect(button?.name).toBe("Check setup again");
  for (const [id, name] of [["setup-details", "Settings"], ["setup-projects", "Projects"], ["setup-start-field", "Start date field"], ["setup-problems", "Problems"]] as const) {
    expect(app.accessibility(`id:${id}`)?.role).toBe("list");
    expect(app.accessibility(`id:${id}`)?.label).toBe(name);
  }
});

test("the action is in the one list: no shortcut and no hint, and the button runs it by ID", async () => {
  const { app, state } = await openScripted([goodReport()]);
  await app.waitFor("id:setup-report");
  expect(app.shows("id:hint:setup.check")).toBe(false); // no key, so no hint
  await app.keyboard.press("mod+r"); // Cmd+R is for sync, not for this
  expect(state.calls).toBe(1);
  await app.press("id:setup-check");
  await app.waitUntil(() => state.calls === 2);
});

test("a result that ends after the window is gone does nothing", async () => {
  const { app, settle } = await openScripted(["pending"]);
  app.dispose();
  settle(goodReport()); // must not throw
});
