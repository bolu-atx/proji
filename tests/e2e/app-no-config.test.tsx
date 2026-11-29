// The real App.tsx and the real Rust core, with no config file (scripts/e2e/run.sh only).
import { expect, test } from "nsh/test";
import { expectNoToken, openRealApp, showsText } from "./common";

test("with no config file the app says so, and shows no projects", async () => {
  const app = await openRealApp();
  expect(showsText(app, "Setup is not complete. No config file")).toBe(true);
  expect(app.texts()).toContain("No config file");
  expect(showsText(app, "with the settings site, email and projects.")).toBe(true);
  expect(app.texts()).not.toContain("Projects");
  expect(app.texts()).toContain("Problems");
  expectNoToken(app);
});
