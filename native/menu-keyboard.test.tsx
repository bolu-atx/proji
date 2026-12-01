// NOT IN THE GATE (`scripts/verify.sh` skips `native/`): in a real macOS window, the menus take the keyboard focus, so Down and Return choose. Headless
// tests pass without the frame that `ui/choice-list.tsx` waits for; a real window does not. Run it alone, in the background:
//
//   scripts/safe-env.sh nsh test --target macos native/menu-keyboard.test.tsx
//
// It uses stand-in sessions with made-up data.

import { expect, open, test } from "nsh/test";

const start = async () => {
  const window = await open("../src/issues/test-app.tsx", { host: { params: { scenario: "list" } }, storage: { "issues.view": "all", "issues.layout.all": "tree", "boards.project": "APP", "boards.board.APP": "7" } });
  await window.setViewport(1280, 800);
  await window.waitFor("id:row:143", { timeout: 10000 });
  await window.press("id:row:143");
  return window;
};
type Window = Awaited<ReturnType<typeof start>>;
const gone = (window: Window, id: string) => window.waitUntil(() => !window.shows(`id:${id}`), { timeout: 10000 });

test("s opens the status menu: Down and Return choose", async () => {
  const window = await start();
  await window.keyboard.press("s");
  await window.waitFor("label:Start progress", { timeout: 10000 });
  await window.keyboard.press("down");
  await window.keyboard.press("enter");
  await gone(window, "status-menu");
});

test("f opens the filter menu: Down and Return choose a type", async () => {
  const window = await start();
  await window.keyboard.press("f");
  await window.waitFor("id:filter-types", { timeout: 10000 });
  await window.keyboard.press("down");
  await window.keyboard.press("enter");
  await window.waitFor("id:filter-choices", { timeout: 10000 });
});

test("b opens the board menu in Sprint, and m the column menu: Return chooses", async () => {
  const window = await start();
  await window.keyboard.press("mod+3");
  await window.waitFor("id:lanes", { timeout: 10000 });
  await window.keyboard.press("b");
  await window.waitFor("id:board-menu", { timeout: 10000 });
  await window.keyboard.press("enter");
  await gone(window, "board-menu");
  await window.waitFor("id:lanes", { timeout: 10000 });
  await window.keyboard.press("j");
  await window.keyboard.press("m");
  await window.waitFor("id:column-columns", { timeout: 10000 });
  await window.keyboard.press("enter");
  await window.waitFor("id:column-list", { timeout: 10000 });
  await window.wait(700); // nothing can be chosen in the first half second (UNREAD_MS)
  await window.keyboard.press("enter");
  await gone(window, "column-menu");
});

test("m opens the move menu in Planning: Return chooses", async () => {
  const window = await start();
  await window.keyboard.press("mod+2");
  await window.waitFor("id:row:sprint:1/1", { timeout: 10000 });
  await window.keyboard.press("j");
  await window.keyboard.press("m");
  await window.waitFor("id:move-menu", { timeout: 10000 });
  await window.keyboard.press("down");
  await window.keyboard.press("enter");
  await gone(window, "move-menu");
  expect(window.shows("id:move-menu")).toBe(false);
});

test("d opens the Display menu: Return chooses, and the focus comes back to the list after Escape", async () => {
  const window = await start();
  await window.setViewport(1600, 900); // room for both added columns beside the labels
  await window.keyboard.press("d");
  await window.waitFor("id:display-menu", { timeout: 10000 });
  await window.keyboard.press("enter"); // the first field, the assignee
  await window.waitFor("id:assignee:143", { timeout: 10000 });
  await window.keyboard.press("down");
  await window.keyboard.press("enter"); // the due date
  await window.waitFor("id:due:143", { timeout: 10000 });
  await window.keyboard.press("escape");
  await gone(window, "display-menu");
  await window.keyboard.press("d"); // the list has the keys again
  await window.waitFor("id:display-menu", { timeout: 10000 });
});

test("the sort menu of the grouped list takes the arrows: a choice far down groups by label", async () => {
  const window = await start();
  await window.keyboard.press("t");
  await window.waitUntil(() => window.shows("id:sort-button") && (window.accessibility("id:sort-button")?.name ?? "").includes("Grouped by status"), { timeout: 10000 });
  await window.press("id:sort-button");
  await window.waitFor("id:sort-menu", { timeout: 10000 });
  // The six sorts, "Reverse the sort order" and the six groupings: the last one is twelve steps down.
  for (let step = 0; step < 12; step++) await window.keyboard.press("down");
  await window.keyboard.press("enter");
  await gone(window, "sort-menu");
  await window.waitFor("id:row:group:label:none", { timeout: 10000 });
});
