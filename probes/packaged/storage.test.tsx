// The real Rust code, with temporary folders and a real SQLite file. The folders
// come from PROJI_DATA_DIR and PROJI_CONFIG_DIR, which ./scripts/verify.sh sets to
// temporary folders for this file. Only the keychain is replaced (open-probe.ts).

import { expect, test } from "nsh/test";
import { FAKE_ENTRY_VALUE, openReal } from "./open-probe";

function expectNoToken(app: Awaited<ReturnType<typeof openReal>>["app"]) {
  const everything = `${app.texts().join("\n")}\n${JSON.stringify(app.storage())}`;
  expect(everything).not.toContain(FAKE_ENTRY_VALUE);
  expect(everything).not.toContain("FAKE-proji-probe-token");
  expect(everything).not.toContain("FAKE");
}

test("the folders from the environment are used and reported", async () => {
  const { app } = await openReal();
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("data /")));
  const status = app.texts().find((t) => t.startsWith("data /"))!;
  expect(status).toContain("proji-probe-data");
  expect(status).toContain("proji-probe-config");
  expect(status).not.toContain("Application Support");
});

test("a saved value is read back, also by a new app", async () => {
  const first = (await openReal()).app;
  await first.waitUntil(() => first.enabled("id:save-value"));
  expect(first.texts()).toContain("not run");
  await first.type("id:value-input", " 42");
  await first.press("id:save-value");
  await first.waitFor("text:saved");
  await first.press("id:read-value");
  await first.waitFor("text:read: hello 42");

  // A second app on a new engine reads the same file, as after a restart.
  const second = (await openReal()).app;
  await second.waitUntil(() => second.enabled("id:read-value"));
  await second.press("id:read-value");
  await second.waitFor("text:read: hello 42");
});

test("the fake keychain buttons show only states, never the token", async () => {
  const { app, keychain } = await openReal();
  await app.waitUntil(() => app.enabled("id:check-token"));
  await app.press("id:check-token");
  await app.waitFor("text:missing");
  await app.press("id:save-token");
  await app.waitFor("text:saved");
  expect(keychain.state.value).toBe(FAKE_ENTRY_VALUE); // the entry exists
  expectNoToken(app);
  await app.press("id:check-token");
  await app.waitFor("text:found and matches");
  expectNoToken(app);
  await app.press("id:clean-token");
  await app.waitFor("text:cleaned up");
  await app.press("id:clean-token");
  await app.waitFor("text:nothing to clean up");
  expect(keychain.state.calls).toEqual(["check", "save", "check", "clean", "clean"]);
  expect(keychain.state.value).toBe(null);
  expectNoToken(app);
});

test("a failing keychain call shows a redacted error", async () => {
  const { app } = await openReal({ failToken: true });
  await app.waitUntil(() => app.enabled("id:check-token"));
  await app.press("id:check-token");
  await app.waitFor("text:error: keychain access denied");
});
