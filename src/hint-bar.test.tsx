// The hint bar: what it shows, that its keys come from the list, narrow widths, the click that
// hides it and the saved choice. It runs in the test app, with the app's real hint bar action.

import { expect, test } from "nsh/test";

import { count, last, ready as readyAt, sequenceOpen } from "./shortcuts/test-driver";

const ready = (options: Parameters<typeof readyAt>[0] = {}) => readyAt({ path: "./shortcuts/test-app.tsx", ...options });

const HINT_IDS = ["hintBar.toggle", "view.issues", "sidebar.toggle", "palette.open", "help.show"];

test("shows at most five hints for the focused context, with keys from the list", async () => {
  const app = await ready();
  for (const id of HINT_IDS) expect(app.shows(`id:hint:${id}`)).toBe(true);
  expect(app.shows("id:hint:search.open")).toBe(false); // the sixth
  for (const text of ["⌘/", "⌘1", "⌘\\", "⌘K", "?", "Show or hide the hint bar", "Go to Issues", "Show keyboard shortcuts"]) {
    expect(app.texts()).toContain(text);
  }
  expect(app.texts()).not.toContain("⇧/");
});

test("a hint is a button named after its action", async () => {
  const app = await ready();
  const node = app.accessibility("id:hint:view.issues")!;
  expect(node.role).toBe("button");
  expect(node.name).toBe("Go to Issues");
});

test("changing a key in the list changes the shortcut and the hint", async () => {
  const app = await ready({ keys: { "view.issues": ["mod+2"], "go.mine": ["g m"] } });
  expect(app.texts()).toContain("⌘2");
  expect(app.texts()).not.toContain("⌘1");
  await app.keyboard.press("mod+1");
  expect(last(app)).toBe("none");
  await app.keyboard.press("mod+2");
  expect(last(app)).toBe("view.issues");
  await app.keyboard.press("g");
  expect(app.texts()).toContain("M");
  expect(app.shows("id:next:i")).toBe(false);
  await app.keyboard.press("i");
  expect(last(app)).toBe("view.issues");
  await app.keyboard.press("g");
  await app.keyboard.press("m");
  expect(last(app)).toBe("go.mine");
});

test("a key written with a different layout in the list shows as its label", async () => {
  const app = await ready({ keys: { "help.show": ["mod+shift+h"] } });
  expect(app.texts()).toContain("⇧⌘H");
  expect(app.texts()).not.toContain("?");
});

test("a click on a hint runs the same action as its key", async () => {
  const app = await ready();
  await app.press("id:hint:palette.open");
  expect(last(app)).toBe("palette.open");
  expect(count(app)).toBe(1);
  await app.keyboard.press("mod+k");
  expect(count(app)).toBe(2);
});

test("a narrow window shows fewer hints and never cuts their text short", async () => {
  const app = await ready();
  const shownIds = () => HINT_IDS.filter((id) => app.shows(`id:hint:${id}`));
  expect(shownIds()).toEqual(HINT_IDS);
  await app.setViewport(520, 800);
  await app.waitUntil(() => shownIds().length < 5);
  const shown = shownIds();
  expect(shown.length).toBeGreaterThan(0);
  // The hints that stay are the first ones, whole and inside the bar.
  expect(shown).toEqual(HINT_IDS.slice(0, shown.length));
  const bar = app.layout("id:hints")!;
  for (const id of shown) {
    const box = app.layout(`id:hint:${id}`)!;
    expect(box.x + box.width).toBeLessThanOrEqual(bar.x + bar.width + 0.5);
    expect(box.clipped).toBe(false);
    expect(app.texts()).toContain(app.accessibility(`id:hint:${id}`)!.name); // the whole name
  }
  // A hint that does not show is not in the tree, so Tab cannot reach it.
  for (const id of HINT_IDS.slice(shown.length)) expect(app.accessibility(`id:hint:${id}`)).toBeNull();
  await app.setViewport(1280, 800);
  await app.waitUntil(() => shownIds().length === 5);
});

test("Cmd+/ hides the bar and brings it back, and the choice is saved", async () => {
  const app = await ready();
  expect(app.storage()).toEqual({});
  await app.keyboard.press("mod+/");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  expect(app.storage()).toEqual({ hintBar: "hidden" });
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
  expect(app.storage()).toEqual({ hintBar: "shown" });
});

test("a click on the hint hides the bar, by running the same action", async () => {
  const app = await ready();
  await app.press("id:hint:hintBar.toggle");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  expect(last(app)).toBe("none"); // the app's own action, not one of the test list
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
});

test("a bad or missing saved value shows the bar", async () => {
  for (const storage of [{}, { hintBar: "garbage" }, { hintBar: "" }, { other: "hidden" }] as Record<string, string>[]) {
    const app = await ready({ storage });
    expect(app.shows("id:hint-bar")).toBe(true);
  }
});

test("a saved hidden choice hides the bar, and Cmd+/ brings it back", async () => {
  const app = await ready({ storage: { hintBar: "hidden" }, bar: false });
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
  expect(app.storage()).toEqual({ hintBar: "shown" });
});

test("the next keys show while a sequence is open, even when the bar is hidden", async () => {
  const app = await ready();
  await app.keyboard.press("mod+/");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  await app.keyboard.press("g");
  expect(sequenceOpen(app)).toBe(true);
  expect(app.shows("id:hint-bar")).toBe(true);
  await app.keyboard.press("x");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
});

test("a sequence that is too wide shows fewer next keys, whole, and drops the others from Tab and the tree", async () => {
  // The real clock: a test clock that `waitUntil` moves would run out the sequence's timeout.
  const app = await ready({ clock: false });
  const ids = ["i", "a", "t"];
  const shownIds = () => ids.filter((id) => app.shows(`id:next:${id}`));
  await app.setViewport(420, 800);
  await app.keyboard.press("g");
  await app.waitUntil(() => shownIds().length < 3);
  expect(sequenceOpen(app)).toBe(true);
  const shown = shownIds();
  expect(shown).toEqual(ids.slice(0, shown.length));
  const bar = app.layout("id:next-keys")!;
  for (const id of shown) {
    const box = app.layout(`id:next:${id}`)!;
    expect(box.x + box.width).toBeLessThanOrEqual(bar.x + bar.width + 0.5);
    expect(box.clipped).toBe(false);
    expect(app.texts()).toContain(app.accessibility(`id:next:${id}`)!.name);
  }
  for (const id of ids.slice(shown.length)) expect(app.accessibility(`id:next:${id}`)).toBeNull();
  await app.keyboard.press("escape");
  await app.setViewport(1280, 800);
  await app.keyboard.press("g");
  await app.waitUntil(() => shownIds().length === 3);
  expect(sequenceOpen(app)).toBe(true);
});

// Saving fails: the choice still applies until the app closes. The app also logs a message with
// `console.error`; a test cannot read an app's console, so that is checked by hand.
test("the bar still changes when saving the choice fails", async () => {
  const app = await ready({
    modules: { nsh: { "Storage.setItem": async () => { throw new Error("storage is full"); } } },
  });
  await app.keyboard.press("mod+/");
  await app.waitUntil(() => !app.shows("id:hint-bar"));
  expect(app.storage()).toEqual({});
  await app.keyboard.press("mod+/");
  await app.waitFor("id:hint-bar");
});
