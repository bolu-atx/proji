// "Changes on this Jira site" in Settings (story 8.6), with the stand-in of `sample-settings.ts`. What may be allowed and every sentence
// about it are Rust's and have Rust tests (`settings/real/tests.rs`). These tests check what TSX does: a yes is only ever sent for the
// review on screen, a changed choice makes the review old, and the buttons are off when they cannot run.

import { expect, open, test } from "nsh/test";

async function launch(params: Record<string, unknown> = {}) {
  const app = await open("./test-app.tsx", { platform: "macos", width: 1000, height: 2400, colorScheme: "light", clock: {}, host: { params } });
  await app.waitFor("id:settings-real");
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("Off.") || text.startsWith("On for") || text.startsWith("A test server")));
  return app;
}
type App = Awaited<ReturnType<typeof launch>>;

async function calls(app: App): Promise<string[]> {
  await app.wait(120);
  return (app.accessibility("id:record")?.name ?? "").split("\n").filter((line) => line.startsWith("realChanges"));
}

test("it opens by only looking, and nothing can be allowed before a review", async () => {
  const app = await launch();
  expect(app.texts()).toContain("Off. proji changes nothing on this Jira site.");
  expect(app.enabled("id:settings-real-review")).toBe(false);
  expect(app.enabled("id:settings-real-allow")).toBe(false);
  expect(await calls(app)).toEqual(["realChanges view -  -"]);
});

test("a choice is reviewed, and the yes carries what the review said", async () => {
  const app = await launch();
  await app.press("id:settings-real-project-11");
  expect(app.enabled("id:settings-real-review")).toBe(false); // no change chosen yet
  await app.press("id:settings-real-project-10"); // one project: the other is not chosen any more
  await app.press("id:settings-real-action-comment");
  expect(app.accessibility("id:settings-real-project-10")?.checked).toBe("true");
  expect(app.accessibility("id:settings-real-project-11")?.checked).not.toBe("true");
  await app.press("id:settings-real-review");
  await app.waitFor("id:settings-real-reviewed");
  expect(app.texts()).toContain("Allowed: comment");
  expect(app.enabled("id:settings-real-allow")).toBe(true);
  await app.press("id:settings-real-allow");
  await app.waitUntil(() => app.texts().includes("On for project APP."));
  expect((await calls(app)).slice(1)).toEqual(["realChanges review 10 comment -", "realChanges allow 10 comment seen-10-comment"]);
  expect(app.shows("id:settings-real-reviewed")).toBe(false);
});

test("a changed choice makes the review old: nothing can be allowed until it is reviewed again", async () => {
  const app = await launch();
  await app.press("id:settings-real-project-10");
  await app.press("id:settings-real-action-comment");
  await app.press("id:settings-real-review");
  await app.waitFor("id:settings-real-reviewed");
  await app.press("id:settings-real-action-status");
  expect(app.shows("id:settings-real-reviewed")).toBe(false);
  expect(app.enabled("id:settings-real-allow")).toBe(false);
  expect((await calls(app)).some((line) => line.includes(" allow "))).toBe(false);
});

test("what is allowed shows with its lines, and Turn off asks Rust at once", async () => {
  const app = await launch({ real: "on" });
  expect(app.texts()).toContain("Project: APP, App Platform");
  await app.press("id:settings-real-off");
  await app.waitUntil(() => app.texts().includes("Off. proji changes nothing on this Jira site."));
  expect((await calls(app)).at(-1)).toBe("realChanges off -  -");
});

test("with a test server there is nothing to choose", async () => {
  const app = await launch({ real: "local" });
  expect(app.shows("id:settings-real-projects")).toBe(false);
  expect(app.shows("id:settings-real-allow")).toBe(false);
});
