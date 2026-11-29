// Shortcut cases that headless NSH can press. Every case runs with the real
// `keymap.bind` code and the test clock. The cases that need a real window are
// listed on GitHub issue #3 (manual checks).

import { expect, test } from "nsh/test";
import { openFake } from "./open-probe";

async function ready(options: { clock?: boolean } = { clock: true }) {
  const { app } = await openFake(options);
  await app.waitFor("id:last-action");
  return app;
}

const last = (app: Awaited<ReturnType<typeof ready>>) => app.texts().find((t) => /^(none|single|sequence|go to|Cmd)/.test(t));

test("starts with no action and no sequence", async () => {
  const app = await ready();
  expect(app.texts()).toContain("none");
  expect(app.texts()).toContain("closed");
});

test("a single key runs its action", async () => {
  const app = await ready();
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

test("g i goes to issues and closes the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  expect(app.texts()).toContain("open");
  await app.keyboard.press("i");
  expect(last(app)).toBe("go to issues (g i)");
  expect(app.texts()).toContain("closed");
});

test("a wrong letter cancels the sequence and does not run its normal action", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("j");
  expect(last(app)).toBe("sequence cancelled: wrong key j");
  expect(app.texts()).toContain("closed");
});

test("a wrong non-letter cancels the sequence and does not run its normal action", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("shift+/");
  expect(last(app)).toBe("sequence cancelled: wrong key shift+/");
  await app.keyboard.press("g");
  await app.keyboard.press("5");
  expect(last(app)).toBe("sequence cancelled: wrong key 5");
  await app.keyboard.press("g");
  await app.keyboard.press("tab");
  expect(last(app)).toBe("sequence cancelled: wrong key tab");
});

test("the same key twice (g g) cancels", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("g");
  expect(last(app)).toBe("sequence cancelled: wrong key g");
});

test("the sequence times out after 1.5 seconds, not before", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.clock!.runFor(1400);
  expect(app.texts()).toContain("open");
  await app.clock!.runFor(200);
  expect(last(app)).toBe("sequence cancelled: timeout");
  expect(app.texts()).toContain("closed");
});

test("g i after a late second key does not run", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.clock!.runFor(1600);
  await app.keyboard.press("i");
  expect(last(app)).not.toBe("go to issues (g i)");
});

test("Esc cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("escape");
  expect(last(app)).toBe("sequence cancelled: Esc");
  expect(app.texts()).toContain("closed");
});

test("a Cmd shortcut cancels the sequence and still runs", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("mod+k");
  expect(last(app)).toBe("Cmd+K ran, sequence cancelled");
  expect(app.texts()).toContain("closed");
});

test("an unbound Cmd shortcut cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("mod+c");
  expect(last(app)).toBe("sequence cancelled: Cmd key mod+c");
});

test("single keys work again after every way a sequence ends", async () => {
  const app = await ready();
  for (const ending of ["j", "escape", "mod+k", "i"]) {
    await app.keyboard.press("g");
    await app.keyboard.press(ending);
    await app.keyboard.press("j");
    expect(last(app)).toBe("single key j");
  }
  await app.keyboard.press("g");
  await app.clock!.runFor(1600);
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

test("g starts a new sequence after a cancelled one", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("j");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(last(app)).toBe("go to issues (g i)");
});

test("single keys and sequences type text in an input", async () => {
  const app = await ready();
  await app.type("id:typing-input", "x");
  await app.keyboard.press("g");
  await app.keyboard.press("j");
  await app.keyboard.press("d");
  expect(app.texts()).toContain("closed");
  expect(app.value("id:typing-input")).toBe("xgjd");
  expect(last(app)).toBe("none");
});

test("Cmd+K still runs while an input has focus", async () => {
  const app = await ready();
  await app.type("id:typing-input", "x");
  await app.keyboard.press("mod+k");
  expect(last(app)).toBe("Cmd+K ran");
});

test("moving focus to the input cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.type("id:typing-input", "x");
  expect(last(app)).toBe("sequence cancelled: focus moved");
});

test("opening a dialog cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.press("id:open-dialog");
  expect(last(app)).toBe("sequence cancelled: dialog opened");
  expect(app.shows("id:probe-dialog")).toBe(true);
});

test("the d key opens the dialog and Esc closes it", async () => {
  const app = await ready();
  await app.keyboard.press("d");
  await app.waitFor("id:close-dialog");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:close-dialog"));
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

test("leaving the app cancels the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.setLifecycle("inactive");
  expect(last(app)).toBe("sequence cancelled: left the app");
  await app.setLifecycle("active");
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

// NSH's `Dialog` does not stop `keymap.bind` bindings, so shortcuts.ts removes
// its own bindings while the dialog is open (docs/shortcuts.md: "A dialog blocks
// list, details and global shortcuts"). Esc is the dialog's own.
type Probe = Awaited<ReturnType<typeof ready>>;

async function closedWith(app: Probe, how: "escape" | "button" | "backdrop") {
  if (how === "escape") await app.keyboard.press("escape");
  else if (how === "button") await app.press("id:close-dialog");
  else await app.press("id:dialog-backdrop", { position: { x: 5, y: 5 } });
  await app.waitUntil(() => !app.shows("id:close-dialog"));
}

for (const opener of ["d key", "button"] as const) {
  for (const closer of ["escape", "button", "backdrop"] as const) {
    test(`dialog opened by ${opener} blocks every shortcut, then ${closer} closes it and they work again`, async () => {
      const app = await ready();
      if (opener === "d key") await app.keyboard.press("d");
      else await app.press("id:open-dialog");
      await app.waitFor("id:close-dialog");
      const before = last(app);
      for (const key of ["j", "shift+/", "d", "g", "i", "mod+k"]) {
        await app.keyboard.press(key);
        expect(last(app)).toBe(before);
        expect(app.texts()).toContain("closed");
      }
      expect(app.shows("id:close-dialog")).toBe(true);
      await closedWith(app, closer);
      await app.keyboard.press("j");
      expect(last(app)).toBe("single key j");
      await app.keyboard.press("shift+/");
      expect(last(app)).toBe("single key ?");
      await app.keyboard.press("mod+k");
      expect(last(app)).toBe("Cmd+K ran");
      await app.keyboard.press("g");
      await app.keyboard.press("i");
      expect(last(app)).toBe("go to issues (g i)");
      await app.keyboard.press("d");
      await app.waitFor("id:close-dialog");
    });
  }
}

test("g then d cancels and does not open the dialog", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.keyboard.press("d");
  expect(last(app)).toBe("sequence cancelled: wrong key d");
  expect(app.shows("id:close-dialog")).toBe(false);
});

test("? runs by itself", async () => {
  const app = await ready();
  await app.keyboard.press("shift+/");
  expect(last(app)).toBe("single key ?");
});

test("single keys work again after a focus change cancelled the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.type("id:typing-input", "x");
  expect(last(app)).toBe("sequence cancelled: focus moved");
  await app.keyboard.press("tab"); // focus leaves the input
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

test("single keys work again after a dialog cancelled the sequence", async () => {
  const app = await ready();
  await app.keyboard.press("g");
  await app.press("id:open-dialog");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:close-dialog"));
  await app.keyboard.press("j");
  expect(last(app)).toBe("single key j");
});

// With a button focused, a plain Space or Return presses it, and other
// bindings of those keys give way (KeyBindingOptions.forFocus in the types).
for (const key of ["space", "enter", "shift+space", "shift+enter"]) {
  test(`${key} with a button focused cancels the sequence and does not press the button`, async () => {
    const app = await ready();
    await app.keyboard.press("tab"); // the value input
    await app.keyboard.press("tab"); // "Save value"
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(last(app)).toBe(`sequence cancelled: wrong key ${key}`);
    expect(app.texts()).not.toContain("saved");
    expect(app.texts()).not.toContain("working...");
    // After the sequence, the key presses the button again.
    await app.keyboard.press(key);
    await app.waitFor("text:saved");
  });
}

test("scroll keys during a sequence cancel it and do not scroll", async () => {
  const app = await ready();
  await app.setViewport(1000, 300);
  const y = app.layout("id:last-action")!.y;
  for (const key of ["down", "pagedown", "end", "space"]) {
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(last(app)).toBe(`sequence cancelled: wrong key ${key}`);
    expect(app.layout("id:last-action")!.y).toBe(y);
  }
});

// A binding with passThrough hands the key to the platform, not to an older
// binding of the app. So the real action list must end the sequence inside its
// own Cmd handlers, as the probe's Cmd+K does.
for (const key of ["mod+shift+c", "mod+\\", "mod+/", "mod+enter", "mod+alt+x", "mod+shift+tab", "mod+up"]) {
  test(`${key} during a sequence cancels it`, async () => {
    const app = await ready();
    await app.keyboard.press("g");
    await app.keyboard.press(key);
    expect(last(app)).toBe(`sequence cancelled: Cmd key ${key}`);
  });
}

test("a sequence adds a fixed number of bindings and removes them all", async () => {
  const app = await ready();
  for (let i = 0; i < 3; i++) {
    await app.keyboard.press("g");
    await app.keyboard.press("i");
    await app.keyboard.press("j");
    expect(last(app)).toBe("single key j");
  }
});

test("typing works after a sequence ended in every way", async () => {
  const app = await ready();
  let expected = "";
  for (const ending of ["escape", "j", "i", "mod+shift+c"]) {
    await app.keyboard.press("g");
    await app.keyboard.press(ending);
    await app.type("id:typing-input", "ab g");
    expected += "ab g";
    expect(app.value("id:typing-input")).toBe(expected);
    await app.keyboard.press("tab");
  }
});
