// Sequences (`g i`), driven with real key presses in a headless macOS window. The test clock
// runs the timeout. See docs/shortcuts.md, "Sequences".

import { expect, test } from "nsh/test";

import { last, ready, sequenceOpen } from "./test-driver";

test("starts with no sequence and no action", async () => {
  const app = await ready();
  expect(sequenceOpen(app)).toBe(false);
  expect(last(app)).toBe("none");
});

test("g opens the sequence at once and shows the next keys, which g does not run", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  expect(sequenceOpen(app)).toBe(true);
  expect(last(app)).toBe("none");
  for (const text of ["Go to My Issues", "Go to All Issues", "Go to the project timeline", "G", "I", "A", "T"]) {
    expect(app.texts()).toContain(text);
  }
  expect(app.texts()).not.toContain("Search issues");
});

test("g i goes to My Issues and closes the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(last(app)).toBe("go.mine");
  expect(sequenceOpen(app)).toBe(false);
});

test("an action with two keys runs from both", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("t");
  expect(last(app)).toBe("go.timeline");
  await app.keyboard.press("mod+1");
  expect(last(app)).toBe("view.issues");
  await app.keyboard.press("mod+4");
  expect(last(app)).toBe("go.timeline");
});

test("a wrong letter cancels the sequence and does not run its normal action", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("d"); // `d` opens the dialog when it is pressed alone
  expect(sequenceOpen(app)).toBe(false);
  expect(app.shows("id:close-dialog")).toBe(false);
  expect(last(app)).toBe("none");
});

test("a wrong key that is not a letter cancels the sequence and does not run its normal action", async () => {
  const app = await ready();
  for (const key of ["shift+/", "/", "5", "tab", "down", "backspace", "space", "enter", "shift+tab", "home", "pagedown", "["]) {
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(sequenceOpen(app)).toBe(false);
    expect(last(app)).toBe("none");
  }
});

test("g g cancels", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("g");
  expect(sequenceOpen(app)).toBe(false);
});

test("the sequence times out after 1.5 seconds, not before, and a late key does not run", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.clock!.runFor(1400);
  expect(sequenceOpen(app)).toBe(true);
  await app.clock!.runFor(200);
  expect(sequenceOpen(app)).toBe(false);
  await app.keyboard.press("i");
  expect(last(app)).toBe("none");
});

test("Esc cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("escape");
  expect(sequenceOpen(app)).toBe(false);
  expect(last(app)).toBe("none");
});

// `passThrough` hands a key to macOS, not to an older binding. So the app's own Cmd actions must
// end the sequence and then run.
for (const [key, id] of [["mod+1", "view.issues"], ["mod+\\", "sidebar.toggle"], ["mod+k", "palette.open"], ["mod+4", "go.timeline"]] as const) {
  test(`${key} during a sequence ends it and runs its action`, async () => {
    const app = await ready();
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(sequenceOpen(app)).toBe(false);
    expect(last(app)).toBe(id);
  });
}

test("Cmd+/ during a sequence ends it and hides the hint bar", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("mod+/");
  expect(sequenceOpen(app)).toBe(false);
  await app.waitUntil(() => !app.shows("id:hint-bar"));
});

for (const key of ["f1", "f24", "insert", "shift+f5"]) {
  test(`${key} during a sequence cancels it and runs nothing`, async () => {
    const app = await ready();
    await app.keyboard.press("g");
    expect(sequenceOpen(app)).toBe(true);
    await app.keyboard.press(key);
    expect(sequenceOpen(app)).toBe(false);
    expect(last(app)).toBe("none");
  });
}

for (const key of ["mod+c", "mod+shift+c", "mod+alt+x", "mod+enter", "mod+shift+tab", "mod+up"]) {
  test(`${key} during a sequence ends it and runs nothing, if it is not an action here`, async () => {
    const app = await ready();
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(sequenceOpen(app)).toBe(false);
    expect(last(app)).toBe("none");
  });
}

test("single keys work again after every way a sequence ends", async () => {
  const app = await ready();
  for (const ending of ["x", "escape", "mod+k", "i", "mod+c"]) {
    await app.keyboard.press("g");
    await app.keyboard.press(ending);
    await app.keyboard.press("/");
    expect(last(app)).toBe("search.open");
    await app.keyboard.press("mod+1"); // reset the last action
  }
  await app.keyboard.press("g");
  await app.clock!.runFor(1600);
  await app.keyboard.press("/");
  expect(last(app)).toBe("search.open");
});

test("a new sequence can start after a cancelled one, and the bindings do not pile up", async () => {
  const app = await ready();
  for (let i = 0; i < 3; i++) {
    await app.keyboard.press("g");
    await app.keyboard.press("x");
    await app.keyboard.press("g");
    await app.keyboard.press("i");
    expect(last(app)).toBe("go.mine");
    await app.keyboard.press("mod+1");
  }
});

test("single keys and sequences type text in an input, and do not start a sequence", async () => {
  const app = await ready();
  await app.type("id:typing-input", "x");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  await app.keyboard.press("d");
  await app.keyboard.press("/");
  expect(app.value("id:typing-input")).toBe("xgid/");
  expect(sequenceOpen(app)).toBe(false);
  expect(last(app)).toBe("none");
});

test("Cmd+K still runs while an input has the focus", async () => {
  const app = await ready();
  await app.type("id:typing-input", "x");
  await app.keyboard.press("mod+k");
  expect(last(app)).toBe("palette.open");
});

test("moving the focus to an input cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.type("id:typing-input", "x");
  expect(sequenceOpen(app)).toBe(false);
});

test("moving the focus to another pane cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.press("id:set-sprint"); // the focused pane becomes Sprint
  expect(app.texts()).toContain("sprint");
  expect(sequenceOpen(app)).toBe(false);
});

test("opening a dialog cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.press("id:click-dialog");
  expect(sequenceOpen(app)).toBe(false);
  expect(app.shows("id:close-dialog")).toBe(true);
});

test("leaving the app cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.setLifecycle("inactive");
  expect(sequenceOpen(app)).toBe(false);
  await app.setLifecycle("active");
  await app.keyboard.press("/");
  expect(last(app)).toBe("search.open");
});

// With a button focused, a plain Space or Return presses it, and other bindings of those keys
// give way to it (`forFocus` in `KeyBindingOptions`). The sequence must still take them.
for (const key of ["space", "enter", "shift+space", "shift+enter"]) {
  test(`${key} with a button focused cancels the sequence and does not press the button`, async () => {
    // The test list's own Shift+Enter action (forFocus) would take the key: move it away.
    const app = await ready({ keys: { "press.shiftEnter": ["f2"] } });
    for (let i = 0; i < 5; i++) await app.keyboard.press("tab"); // the "set-sprint" button
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(sequenceOpen(app)).toBe(false);
    expect(app.texts()).not.toContain("sprint");
    await app.keyboard.press(key); // after the sequence, the key presses the button again
    await app.waitUntil(() => app.texts().includes("sprint"));
  });
}

test("clicking a next key runs the same action as the key and ends the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.press("id:next:a");
  expect(last(app)).toBe("go.all");
  expect(sequenceOpen(app)).toBe(false);
});

// `passThrough` handles only keys that have `mod`. Every set of modifiers that includes `mod`
// must end the sequence, except the keys that NSH rejects (keystroke.test.ts proves which).
for (const set of ["mod", "mod+ctrl", "mod+alt", "mod+shift", "mod+ctrl+alt", "mod+ctrl+shift", "mod+alt+shift", "mod+ctrl+alt+shift"]) {
  test(`${set} keys end a sequence`, async () => {
    const app = await ready();
    for (const key of ["x", "7", "f5", "escape", "up", "minus", "space"]) {
      await app.keyboard.press("g");
      expect(sequenceOpen(app)).toBe(true);
      await app.keyboard.press(`${set}+${key}`);
      expect(sequenceOpen(app)).toBe(false);
      expect(last(app)).toBe("none");
    }
  });
}

test("a sequence whose targets are all disabled does not open, and the next key works normally", async () => {
  const app = await ready();
  await app.keyboard.press("z"); // `z i` and `z o` need a selected issue
  expect(sequenceOpen(app)).toBe(false);
  expect(app.shows("id:hint-bar")).toBe(true);
  await app.keyboard.press("/");
  expect(last(app)).toBe("search.open");
  await app.press("id:toggle-selected");
  await app.keyboard.press("z");
  expect(sequenceOpen(app)).toBe(true);
  expect(app.texts()).toContain("Zoom in");
  await app.keyboard.press("o");
  expect(last(app)).toBe("zoom.out");
});

test("a sequence with some disabled targets opens; a disabled target's key ends it and runs nothing", async () => {
  const app = await ready();
  await app.keyboard.press("w"); // `w a` is disabled, `w b` is not
  expect(sequenceOpen(app)).toBe(true);
  expect(app.shows("id:next:b")).toBe(true);
  expect(app.shows("id:next:a")).toBe(false);
  await app.keyboard.press("a");
  expect(sequenceOpen(app)).toBe(false);
  expect(last(app)).toBe("none");
  await app.keyboard.press("w");
  await app.keyboard.press("b");
  expect(last(app)).toBe("win.b");
});

test("the disabled check happens when the key is pressed", async () => {
  const app = await ready();
  await app.press("id:toggle-selected"); // enabled
  await app.keyboard.press("w");
  expect(app.shows("id:next:a")).toBe(true);
  await app.press("id:toggle-selected"); // disabled while the sequence waits
  await app.keyboard.press("a");
  expect(last(app)).toBe("none");
  expect(sequenceOpen(app)).toBe(false);
});
