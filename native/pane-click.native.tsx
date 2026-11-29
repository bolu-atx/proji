// NOT IN THE GATE, and not run by the author. It checks in a real macOS window that the pane takes
// the focus when a person clicks empty content in it, and that F6 moves the real focus. A headless
// `press` needs a view that hears presses, so it cannot do this. Run from the repository root:
//
//   nsh test --target macos native/pane-click.native.tsx
//
// Why a click should move the focus: `nsh-platform-macos` `input.rs:1891-1909` makes a press move the
// keyboard focus to the nearest `focusable` view above the pressed one, stopping at any view that takes
// presses (`explicitly_focusable`, `input.rs:1228-1238`). A click on text or an empty area of a pane
// reaches the pane body, which is `focusable`. A click on a button stays with the button.

import { expect, open, test } from "nsh/test";

test("a click on empty pane content moves the focus to the pane, and ends an open sequence", async () => {
  const app = await open("../src/layout/test-app.tsx");
  await app.setViewport(1280, 800);
  await app.waitFor("id:hint-bar");
  await app.keyboard.press("shift+f6"); // the sidebar
  await app.waitFor("id:hint:pane.wider"); // only a resizable pane offers it: real focus is in the sidebar
  await app.keyboard.press("g");
  await app.waitFor("id:sequence-hints");
  await app.press("id:pane:main:body", { position: { x: 20, y: 20 } }); // empty main area
  await app.waitUntil(() => !app.shows("id:sequence-hints"));
  expect(app.shows("id:hint:pane.wider")).toBe(false); // the focus left the sidebar
});

test("F6 moves the real focus to the details pane", async () => {
  const app = await open("../src/layout/test-app.tsx");
  await app.setViewport(1280, 800);
  await app.waitFor("id:hint-bar");
  await app.keyboard.press("mod+1");
  await app.waitFor("id:hint:list.next");
  await app.keyboard.press("f6");
  await app.waitFor("id:hint:details.next");
  expect(app.shows("id:hint:list.next")).toBe(false);
});
