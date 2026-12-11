// The keys that work from any app (story 6.9), with a stand-in for macOS (`test-app.tsx`): the key goes to macOS and not to the
// window, a press runs the action whatever pane or layer is open, a refused key is reported, and a chosen key replaces the default.

import { expect, test } from "nsh/test";

import { count, last, ready } from "./test-driver";

test("a system-wide key goes to macOS, not to the window", async () => {
  const app = await ready();
  await app.waitFor("text:held ctrl+alt+j");
  await app.keyboard.press("ctrl+alt+j");
  expect(count(app)).toBe(0);
  await app.press("id:press-system:ctrl+alt+j");
  expect(last(app)).toBe("find.anywhere");
});

test("a press from another app runs the action while a dialog is open", async () => {
  const app = await ready();
  await app.press("id:click-dialog");
  await app.waitFor("id:test-dialog");
  await app.press("id:dlg-press-system:ctrl+alt+j");
  expect(last(app)).toBe("find.anywhere");
});

test("a key that macOS refuses is reported, and the rest still works", async () => {
  const app = await ready({ refuse: ["ctrl+alt+j"] });
  await app.waitFor("text:refused find.anywhere");
  expect(app.texts()).toContain("held ");
  await app.keyboard.press("mod+1");
  expect(last(app)).toBe("view.issues");
});

test("a key chosen in Settings replaces the default one with macOS", async () => {
  const app = await ready({ storage: { "shortcuts.overrides": JSON.stringify({ "find.anywhere": ["ctrl+alt+k"] }) } });
  await app.waitFor("text:held ctrl+alt+k");
  await app.press("id:press-system:ctrl+alt+k");
  expect(last(app)).toBe("find.anywhere");
});
