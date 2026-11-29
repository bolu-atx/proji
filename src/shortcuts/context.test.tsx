// Which action runs: the focused pane, the global list, a dialog (a layer), disabled actions, and
// the same result from the keyboard and the mouse. See docs/shortcuts.md, "Which action runs".

import { expect, test } from "nsh/test";

import { count, last, ready, sequenceOpen, type TestApp } from "./test-driver";

/** Moves the focus to the pane with real Tab presses: list pane, sprint pane, then the rest. */
async function focusPane(app: TestApp, pane: "list" | "sprint") {
  for (let i = 0; i < 12 && !app.texts().includes(pane); i++) await app.keyboard.press("tab");
  expect(app.texts()).toContain(pane);
}

test("Cmd+1 and Cmd+\\ run from every pane and while typing", async () => {
  const app = await ready();
  for (const setup of [async () => {}, () => focusPane(app, "list"), () => focusPane(app, "sprint"), () => app.type("id:typing-input", "x")]) {
    await setup();
    await app.keyboard.press("mod+1");
    expect(last(app)).toBe("view.issues");
    await app.keyboard.press("mod+\\");
    expect(last(app)).toBe("sidebar.toggle");
  }
});

test("a pane key runs only in its pane", async () => {
  const app = await ready();
  await app.keyboard.press("j");
  expect(count(app)).toBe(0);
  await focusPane(app, "list");
  await app.keyboard.press("j");
  expect(last(app)).toBe("row.next");
  await focusPane(app, "sprint");
  await app.keyboard.press("j");
  expect(last(app)).toBe("card.next");
  await app.keyboard.press("enter"); // a list key
  expect(last(app)).toBe("card.next");
});

test("one action with several keys runs from each of them", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("j");
  expect(count(app)).toBe(1);
  await app.keyboard.press("down");
  expect(count(app)).toBe(2);
  expect(last(app)).toBe("row.next");
});

test("global keys keep working in a pane", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("/");
  expect(last(app)).toBe("search.open");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(last(app)).toBe("go.mine");
});

test("a pane key replaces a global key, because the list says so", async () => {
  const app = await ready();
  await app.keyboard.press("t");
  expect(last(app)).toBe("theme.toggle");
  await focusPane(app, "list");
  await app.keyboard.press("t");
  expect(last(app)).toBe("layout.switch");
  await focusPane(app, "sprint");
  await app.keyboard.press("t");
  expect(last(app)).toBe("theme.toggle");
});

test("a pane's sequence keys join the global ones", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  expect(app.shows("id:next:x")).toBe(false); // no pane yet
  await app.keyboard.press("x");
  expect(last(app)).toBe("none");
  await focusPane(app, "list");
  await app.keyboard.press("g");
  expect(app.shows("id:next:x")).toBe(true);
  expect(app.shows("id:next:i")).toBe(true);
  await app.keyboard.press("x");
  expect(last(app)).toBe("pane.jump");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(last(app)).toBe("go.mine");
});

test("a disabled action does nothing, is not a hint, and runs after it is enabled", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("e");
  await app.keyboard.press("mod+shift+c");
  expect(count(app)).toBe(0);
  expect(app.shows("id:hint:issue.archive")).toBe(false);
  await app.press("id:toggle-selected");
  await app.waitFor("id:hint:issue.archive");
  await app.keyboard.press("e");
  expect(last(app)).toBe("issue.archive");
  await app.keyboard.press("mod+shift+c");
  expect(last(app)).toBe("issue.copyKey");
  await app.press("id:toggle-selected");
  await app.keyboard.press("e");
  expect(count(app)).toBe(2);
});

test("Esc does one thing at a time: the sequence first, then the pane action", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("g");
  await app.keyboard.press("escape");
  expect(sequenceOpen(app)).toBe(false);
  expect(last(app)).toBe("none");
  await app.keyboard.press("escape");
  expect(last(app)).toBe("pane.back");
  expect(count(app)).toBe(1);
});

test("the keyboard and the mouse run the same action", async () => {
  const app = await ready();
  await app.keyboard.press("shift+/");
  expect(last(app)).toBe("help.show");
  await app.keyboard.press("mod+1");
  await app.press("id:hint:help.show");
  expect(last(app)).toBe("help.show");
  await app.keyboard.press("mod+1");
  await app.press("id:click-dialog");
  expect(app.shows("id:close-dialog")).toBe(true);
  expect(last(app)).toBe("dialog.open");
});

// NSH's `Dialog` does not stop `keymap.bind` bindings, so the shortcut code removes them while a
// layer is open, except the actions that the layer allows.
for (const opener of ["d key", "button"] as const) {
  for (const closer of ["escape", "button", "backdrop"] as const) {
    test(`dialog opened by ${opener} blocks the shortcuts, then ${closer} closes it and they work again`, async () => {
      const app = await ready();
      await focusPane(app, "list");
      if (opener === "d key") await app.keyboard.press("d");
      else await app.press("id:click-dialog");
      await app.waitFor("id:close-dialog");
      const before = count(app);
      for (const key of ["j", "t", "/", "d", "g", "e", "i", "mod+1", "mod+\\", "mod+k", "mod+shift+c", "enter", "space", "down"]) {
        await app.keyboard.press(key);
        expect(count(app)).toBe(before);
        expect(sequenceOpen(app)).toBe(false);
      }
      expect(app.shows("id:close-dialog")).toBe(true);
      expect(last(app)).toBe("dialog.open");
      // The layer allows `help.show` and has its own `dialog.accept`.
      await app.keyboard.press("shift+/");
      expect(last(app)).toBe("help.show");
      await app.keyboard.press("y");
      expect(last(app)).toBe("dialog.accept");
      if (closer === "escape") await app.keyboard.press("escape");
      else if (closer === "button") await app.press("id:close-dialog");
      else await app.press("id:dialog-backdrop", { position: { x: 5, y: 5 } });
      await app.waitUntil(() => !app.shows("id:close-dialog"));
      expect(last(app)).toBe("dialog.accept"); // Esc closed the dialog and did nothing else
      await app.keyboard.press("j");
      expect(last(app)).toBe("row.next");
      await app.keyboard.press("mod+1");
      expect(last(app)).toBe("view.issues");
      await app.keyboard.press("y"); // a dialog key is blocked again
      expect(last(app)).toBe("view.issues");
      await app.keyboard.press("d");
      await app.waitFor("id:close-dialog");
    });
  }
}

test("hints follow the focused pane and the layer", async () => {
  const app = await ready();
  expect(app.shows("id:hint:row.next")).toBe(false);
  await focusPane(app, "list");
  await app.waitFor("id:hint:row.next");
  expect(app.shows("id:hint:layout.switch")).toBe(true);
  expect(app.shows("id:hint:theme.toggle")).toBe(false); // its only key is replaced here
  await focusPane(app, "sprint");
  await app.waitFor("id:hint:card.next");
  expect(app.shows("id:hint:row.next")).toBe(false);
  await app.keyboard.press("d");
  await app.waitFor("id:hint:dialog.accept");
  expect(app.shows("id:hint:card.next")).toBe(false);
  expect(app.shows("id:hint:help.show")).toBe(true);
});

// A focused `Tree` binds the arrow keys and every letter (typeahead). App bindings win only with
// `overFocused` (docs/nsh.md, story 1.1). In the test list, `row.next` has it and `row.previous`
// does not.
test("an overFocused action beats a focused Tree's arrows and letters, and one without it does not", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("j");
  expect(last(app)).toBe("row.next");
  await app.keyboard.press("down");
  expect(count(app)).toBe(2);
  expect(app.texts()).toContain("row none"); // the Tree did not move
  await app.keyboard.press("t"); // `layout.switch`, overFocused
  expect(last(app)).toBe("layout.switch");
  await app.keyboard.press("k"); // `row.previous`: the Tree takes the letter
  await app.keyboard.press("up");
  expect(count(app)).toBe(3);
});

test("a wrong key during a sequence beats a focused Tree too", async () => {
  const app = await ready();
  await focusPane(app, "list");
  await app.keyboard.press("g");
  await app.keyboard.press("c"); // the Tree would select "Charlie"
  expect(sequenceOpen(app)).toBe(false);
  expect(app.texts()).toContain("row none");
  await app.keyboard.press("g");
  await app.keyboard.press("down");
  expect(app.texts()).toContain("row none");
  expect(count(app)).toBe(0);
});

// A focused button is pressed by a plain Space or Return (Shift allowed), unless a binding says
// `forFocus`. An action takes them only if it asks.
test("a focused button keeps Shift+Space, and an action with forFocus takes Shift+Enter", async () => {
  const app = await ready();
  await app.keyboard.press("shift+space"); // nothing focused: the action runs
  expect(last(app)).toBe("press.shiftSpace");
  await app.keyboard.press("mod+1");
  for (let i = 0; i < 4; i++) await app.keyboard.press("tab"); // the "tail" button
  expect(app.texts()).toContain("tail 0");
  await app.keyboard.press("shift+space");
  expect(app.texts()).toContain("tail 1"); // the button was pressed
  expect(last(app)).toBe("view.issues"); // and the action did not run
  await app.keyboard.press("shift+enter");
  expect(last(app)).toBe("press.shiftEnter"); // forFocus: the action took the key
  expect(app.texts()).toContain("tail 1");
});

// `run(id)` is what the mouse and the palette call. It runs only what could run now.
test("run(id) runs only an action of the focused pane, the open layer or its allow list", async () => {
  const app = await ready();
  await app.press("id:run:row.next"); // a list action, but no pane has the focus
  expect(count(app)).toBe(0);
  await app.press("id:run:dialog.accept"); // a dialog action, no dialog
  expect(count(app)).toBe(0);
  await app.press("id:run:note.add"); // an action without keys
  expect(last(app)).toBe("note.add");
  await focusPane(app, "list");
  await app.press("id:run:row.next");
  expect(last(app)).toBe("row.next");
  await app.press("id:run:theme.toggle"); // its only key is replaced in the list, so run(id) still works
  expect(last(app)).toBe("theme.toggle");
  const before = count(app);
  await app.keyboard.press("d");
  await app.waitFor("id:close-dialog");
  const open = count(app);
  expect(open).toBe(before + 1);
  await app.press("id:dlg:row.next"); // blocked by the dialog
  await app.press("id:dlg:note.add"); // global, not allowed
  await app.press("id:dlg:theme.toggle");
  expect(count(app)).toBe(open);
  await app.press("id:dlg:help.show"); // allowed
  expect(last(app)).toBe("help.show");
  await app.press("id:dlg:dialog.accept"); // the layer's own
  expect(last(app)).toBe("dialog.accept");
});

test("one action works in two panes, and is one hint", async () => {
  const app = await ready();
  await app.keyboard.press("o");
  expect(count(app)).toBe(0);
  for (const pane of ["list", "sprint"] as const) {
    await focusPane(app, pane);
    await app.keyboard.press("o");
    expect(last(app)).toBe("issue.openJira");
    expect(app.count("id:hint:issue.openJira")).toBeLessThanOrEqual(1);
    await app.keyboard.press("mod+1");
  }
});
