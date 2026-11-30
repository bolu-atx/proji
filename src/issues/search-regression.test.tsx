import { expect, open, test } from "nsh/test";

test("find clears on the first Escape, closes on the second, and reopens empty", async () => {
  const app = await open("./test-app.tsx", { platform: "macos", width: 1000, height: 640, host: { params: { scenario: "find-jira" } } });
  await app.waitFor("id:list");
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.type("label:Find an issue", "Rotate");
  await app.keyboard.press("mod+enter");
  await app.waitFor("Retry the export after a timeout");
  await app.keyboard.press("escape");
  expect(app.value("label:Find an issue")).toBe("");
  await app.keyboard.press("escape");
  expect(app.shows("id:find-command")).toBe(false);
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  expect(app.value("label:Find an issue")).toBe("");
  await app.type("label:Find an issue", "Rotate");
  expect(app.value("label:Find an issue")).toBe("Rotate");
  await app.waitFor("Rotate the staging keys");
});

test("the shared command dialog also closes the palette after clearing its query", async () => {
  const app = await open("./test-app.tsx", { platform: "macos", width: 1000, height: 640, host: { params: { scenario: "list" } } });
  await app.waitFor("id:list");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:palette-command");
  await app.type("label:Search actions", "next");
  await app.keyboard.press("escape");
  expect(app.value("label:Search actions")).toBe("");
  expect(app.shows("id:palette-command")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:palette-command")).toBe(false);
});
