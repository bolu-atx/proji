// The question before the window closes while changes wait or are being sent (story 8.10), in the same `AppWindow` as App.tsx. A real
// window sends its close button, the Close item and Cmd+W through the same check. A headless run has only the button.

import { expect, test } from "nsh/test";

import { DEFAULT_SCENARIO } from "../onboarding/fake-controls";
import { openStart, StartClient } from "./start-bridge-client";
import type { StandSpec, StatusStep } from "./start-bridge-protocol";

const QUESTION = {
  title: "Quit before your changes are sent?",
  text: "What waits is not sent.",
  closeTitle: "Close the window before your changes are sent?",
  closeText: "proji stays open, but what waits is not sent.",
};
const READY: StatusStep = { kind: "value", status: { needed: false, reason: "ready", title: "ready", message: "", localTest: false, canStartOver: false, site: null, email: null } };
const waits: StandSpec = { changes: { quit: QUESTION } };

async function launch(stands: StandSpec[], status: StatusStep = READY, wait = "id:list") {
  const client = new StartClient({ status: [status], stands, onboarding: { scenario: DEFAULT_SCENARIO, kind: "open" } });
  const app = await openStart(client, { wait });
  return { app, client, log: client.log };
}
const opens = (log: string[]) => log.filter((entry) => entry === "library.open").length;

test("with nothing to lose the window closes at once", async () => {
  const { app, log } = await launch([{}]);
  await app.window("main").pressClose();
  await app.waitUntil(() => log.includes("close#0"));
  expect(app.quit()).toBe(false);
});

test("with a change that waits it asks, and Keep the window open changes nothing", async () => {
  const { app, log } = await launch([waits]);
  await app.window("main").pressClose();
  await app.waitFor("id:quit-question");
  expect(app.texts()).toContain(QUESTION.closeTitle);
  expect(app.texts()).toContain(QUESTION.closeText);
  expect(app.texts()).toContain("Keep the window open");
  expect(app.texts()).not.toContain("Quit");
  // Asking again keeps the one question. A stray Return and Esc both stay.
  await app.window("main").pressClose();
  expect(app.count("id:quit-question-quit")).toBe(1);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:quit-question"));
  await app.window("main").pressClose();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("enter");
  await app.press("id:quit-question-keep").catch(() => undefined); // Return can have pressed it already
  await app.waitUntil(() => !app.shows("id:quit-question"));
  expect(app.shows("id:list")).toBe(true);
  expect(log).not.toContain("close#0");
  expect(app.quit()).toBe(false);
});

test("Close the window stops the queue, closes the session and does not quit, and a new window has a new session", async () => {
  const { app, client, log } = await launch([waits, {}]);
  await app.window("main").pressClose();
  await app.waitFor("id:quit-question");
  await app.press("id:quit-question-quit");
  await app.waitUntil(() => log.includes("close#0"));
  expect(client.stand(0).changes.calls.map((call) => call.name)).toContain("stopQueue");
  expect(app.quit()).toBe(false);
  await app.reopen();
  await app.waitFor("id:list");
  await app.waitUntil(() => opens(log) === 2);
  expect(app.shows("id:quit-question")).toBe(false);
  expect(client.stand(1).changes.calls.map((call) => call.name)).not.toContain("stopQueue");
  // The new window has its own guard, and it has nothing to lose.
  await app.window("main").pressClose();
  await app.waitUntil(() => log.includes("close#1"));
});

test("a quit takes the place of the question about the window, and a close never replaces a quit", async () => {
  const { app, log } = await launch([waits]);
  await app.window("main").pressClose();
  await app.waitFor("id:quit-question");
  await app.quitRequest();
  await app.waitUntil(() => app.texts().includes(QUESTION.title));
  expect(app.texts()).not.toContain(QUESTION.closeTitle);
  expect(app.count("id:quit-question-quit")).toBe(1);
  await app.window("main").pressClose();
  expect(app.texts()).toContain(QUESTION.title);
  expect(app.texts()).not.toContain(QUESTION.closeTitle);
  expect(log).not.toContain("close#0");
  await app.press("id:quit-question-quit");
  await app.waitUntil(() => app.quit());
});

test("in onboarding the window closes at once", async () => {
  const setUp: StatusStep = { kind: "value", status: { needed: true, reason: "notSetUp", title: "x", message: "", localTest: false, canStartOver: false, site: null, email: null } };
  const { app, log } = await launch([waits], setUp, "id:onboarding-screen");
  await app.window("main").pressClose();
  await app.waitUntil(() => log.includes("onboarding.close"));
  expect(app.shows("id:quit-question")).toBe(false);
});

test("after the issues go to onboarding, their guard is gone: the window closes at once", async () => {
  const broken: StatusStep = { kind: "value", status: { needed: false, reason: "brokenToken", title: "x", message: "", localTest: false, canStartOver: true, site: null, email: null } };
  const problem = { code: "noToken", title: "No token", fix: "Set the token.", setting: null, project: null } as const;
  const { app, client, log } = await launch([{ ...waits, attention: { problem, setup: true } }], broken);
  // First proof that the issues have a guard: it asks.
  await app.window("main").pressClose();
  await app.waitFor("id:quit-question");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:quit-question"));
  await app.press("id:banner:again");
  await app.waitFor("id:onboarding-screen");
  await app.window("main").pressClose();
  await app.waitUntil(() => log.includes("onboarding.close"));
  expect(app.shows("id:quit-question")).toBe(false);
  expect(client.stand(0).changes.calls.map((call) => call.name)).not.toContain("stopQueue");
});
