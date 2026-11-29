// The real App.tsx and the real Rust core, against the mock Jira (scripts/e2e/run.sh only).
import { expect, test } from "nsh/test";
import { expectNoToken, openRealApp, showsText } from "./common";

test("one bad project is named, and the good ones still show", async () => {
  const app = await openRealApp();
  expect(app.texts()).toContain("1 problem found.");
  expect(app.texts()).toContain("App Platform (APP)");
  expect(app.texts()).toContain("NOPE"); // the project row: no name is known
  expect(app.texts()).toContain("Operations (OPS)");
  expect(app.texts().filter((text) => text === "Passed").length).toBe(2);
  expect(app.texts().filter((text) => text === "Problem").length).toBe(1);
  // The problem: its title, how to fix it, and the setting and project it is about.
  expect(app.texts()).toContain("Project not found");
  expect(showsText(app, "Check the key NOPE in `projects`")).toBe(true);
  expect(app.texts()).toContain("Setting");
  expect(app.texts()).toContain("projects");
  expect(app.texts()).toContain("Project");
  expect(showsText(app, "acc-e2e-0001")).toBe(false);
  expectNoToken(app);
});
