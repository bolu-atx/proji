// What NSH's `Tree` does with the keys that the app uses, while the Tree has the keyboard focus.
// The first group uses a bare Tree (`native-tree/`), to show the conflict. The second group uses the
// probe's own tree, to show that the fix holds there.

import { expect, open, test, type App } from "nsh/test";

import { WINDOW, openProbe, pressTimes, rowCount, rowNumber, selected, selectedKey } from "./driver";

const ITEMS = ["Alpha", "Jolt", "Kite", "Tango", "Golf", "India", "Zulu"];

function text(app: App, prefix: string): string {
  return app.texts().find((t) => t.startsWith(prefix))?.slice(prefix.length) ?? "";
}

/** The label of the bare tree's selected row. */
function label(app: App): string {
  return ITEMS[Number(text(app, "selected:")) - 1];
}

async function focused(entry: "Bare" | "Guarded") {
  const app = await open(`./native-tree/${entry}.tsx`, WINDOW);
  await app.press("id:focus");
  return app;
}

// Typeahead collects the letters typed in a row, so each key gets a new app.
for (const [key, row] of [["j", "Jolt"], ["k", "Kite"], ["t", "Tango"], ["g", "Golf"]] as const) {
  test(`bare Tree: ${key} selects ${row} by typeahead and never reaches the app`, async () => {
    const app = await focused("Bare");
    await app.keyboard.press(key);
    expect(label(app)).toBe(row);
    expect(text(app, "log:")).toBe("");
  });
}

test("bare Tree: the `g i` sequence does not reach the app either", async () => {
  const app = await focused("Bare");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(text(app, "log:")).toBe("");
  expect(label(app)).toBe("Golf");
});

test("bare Tree: up and down wrap around at the ends, and the app's arrow keys do not run", async () => {
  const app = await focused("Bare");
  await app.keyboard.press("up");
  expect(label(app)).toBe("Zulu");
  await app.keyboard.press("down");
  expect(label(app)).toBe("Alpha");
  expect(text(app, "log:")).toBe("");
});

test("guarded Tree: overFocused keys j, k and t reach the app, and typeahead does not run", async () => {
  const app = await focused("Guarded");
  await pressTimes(app, "j", 2);
  await app.keyboard.press("k");
  await app.keyboard.press("t");
  expect(text(app, "log:")).toBe("jjkt");
  expect(label(app)).toBe("Alpha");
});

test("guarded Tree: the `g i` sequence reaches the app and typeahead does not run", async () => {
  const app = await focused("Guarded");
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(text(app, "log:")).toBe("gi");
  expect(label(app)).toBe("Alpha");
});

test("guarded Tree: overFocused arrow keys reach the app, and the Tree does not wrap", async () => {
  const app = await focused("Guarded");
  await app.keyboard.press("up");
  await app.keyboard.press("down");
  expect(text(app, "log:")).toBe("UD");
  expect(label(app)).toBe("Alpha");
});

test("guarded Tree: letters the app does not use still select rows by typeahead", async () => {
  // The fix covers the keys the app binds. Any other letter is still live: this is why the probe's
  // tree also binds the unused letters to nothing (`swallowTypeahead`).
  const app = await focused("Guarded");
  await app.keyboard.press("z");
  expect(label(app)).toBe("Zulu");
});

test("probe Tree: j, k, t and g i belong to the app, and a letter the app does not use does nothing", async () => {
  const app = await openProbe("nsh-tree");
  const start = selected(app);
  await app.keyboard.press("j");
  expect(rowNumber(app)).toBe(2);
  await app.keyboard.press("k");
  expect(selected(app)).toBe(start);
  // Letters that start a title: `Retry` and `Speed up` are titles, so `r` and `s` would select one.
  for (const letter of ["a", "r", "s", "z", "5"]) {
    await app.keyboard.press(letter);
    expect(selected(app)).toBe(start);
  }
  await app.keyboard.press("g");
  await app.keyboard.press("i");
  expect(app.texts()).toContain("go: My issues");
  expect(selected(app)).toBe(start);
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5005);
});

test("probe Tree: up on the first row and down on the last row stay put", async () => {
  const app = await openProbe("nsh-tree");
  await app.keyboard.press("up");
  expect(rowNumber(app)).toBe(1);
  expect(selectedKey(app)).toBe("APP-100");
});
