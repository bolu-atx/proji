// The shortcut help (`?`) in a headless macOS window of the real app layout. NONE OF THESE TESTS
// HAVE BEEN RUN. It shows every action that has a shortcut, grouped with the saved context's groups
// first, searches by label and by key text, never runs anything, and scrolls with the keyboard.

import { expect, test } from "nsh/test";

import { focusView, lastRun, openHelp, openPalette, ready, row, rows, runs, SEARCH, viewName, where, type TestApp } from "./test-driver";

const HEADINGS = ["View", "Test"];

/** The order the group headings show in, as the screen text has them. */
function headingOrder(app: TestApp): string[] {
  const texts = app.texts();
  return HEADINGS.filter((heading) => texts.includes(heading)).sort((a, b) => texts.indexOf(a) - texts.indexOf(b));
}

test("? opens the help, and Escape closes it", async () => {
  const app = await ready();
  await openHelp(app);
  expect(app.shows("id:help-command")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
});

test("the help lists an action with a shortcut, leaves out one without, and never runs one", async () => {
  const app = await ready();
  await openHelp(app);
  await app.type(SEARCH.help, "Go to Issues");
  await app.waitUntil(() => row(app, "Go to Issues") !== undefined);
  expect(row(app, "Go to Issues")?.name).toBe("Go to Issues");
  // "Add a note" has no key: the help has no row for it, and says that nothing matches.
  await app.clear(SEARCH.help);
  await app.type(SEARCH.help, "Add a note");
  await app.waitUntil(() => app.shows("id:help-empty"));
  expect(app.texts()).toContain("No shortcuts match.");
  // A disabled action still has a shortcut, so the help lists it, and no row of the help is disabled.
  await app.clear(SEARCH.help);
  await app.type(SEARCH.help, "Pin the note");
  await app.waitUntil(() => row(app, "Pin the note") !== undefined);
  expect(row(app, "Pin the note")?.disabled).toBe(false);
  await app.keyboard.press("enter");
  await app.waitFor("id:help-command"); // nothing ran, and nothing closed
  expect(lastRun(app)).toBe("none");
});

test("the groups of the saved context come first: the list's, then the global ones", async () => {
  const app = await ready();
  await focusView(app); // the issues view: the list's context
  await openHelp(app);
  expect(headingOrder(app)).toEqual(["Test", "View"]);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
  // The focus in the sidebar is no pane's context, so the list's own order stands: the views first.
  await app.keyboard.press("shift+f6");
  await app.waitUntil(() => where(app) === "sidebar");
  await openHelp(app);
  expect(headingOrder(app)).toEqual(["View", "Test"]);
});

test("the help is searchable by an action's name, and by the key text as shown and as spoken", async () => {
  const app = await ready();
  await openHelp(app);
  for (const query of ["My Issues", "G I", "G then I"]) {
    await app.clear(SEARCH.help);
    await app.type(SEARCH.help, query);
    await app.waitUntil(() => row(app, "Go to My Issues") !== undefined);
    expect(rows(app).map((r) => r.name)).toEqual(["Go to My Issues"]);
  }
  // A modifier's label has no key to type: a paste puts it in the field, as a copy would.
  await app.clear(SEARCH.help);
  await app.paste(SEARCH.help, { text: "⌘K" });
  await app.waitUntil(() => row(app, "Open command palette") !== undefined);
});

test("a search that matches nothing says so", async () => {
  const app = await ready();
  await openHelp(app);
  await app.type(SEARCH.help, "zzz");
  await app.waitUntil(() => app.shows("id:help-empty"));
  expect(app.texts()).toContain("No shortcuts match.");
});

test("the help scrolls with the keyboard: a row past the visible ones comes into view", async () => {
  const app = await ready();
  await openHelp(app);
  // The list is shorter than its rows. The row is not in view yet: clipped, or not made at all (a list
  // makes only some rows past the visible ones, and that number changes with the rows above it).
  expect(app.layout("text:Pin the note")?.clipped !== false).toBe(true);
  for (let i = 0; i < 2; i++) await app.keyboard.press("pagedown");
  await app.waitUntil(() => app.layout("text:Pin the note")?.clipped === false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
});

test("the help and its search field have names for screen readers", async () => {
  const app = await ready();
  await openHelp(app);
  const dialog = app.accessibility("id:help");
  expect(dialog?.role).toBe("dialog");
  expect(dialog?.name).toBe("Keyboard shortcuts");
  expect(app.shows(SEARCH.help)).toBe(true);
  expect(app.accessibility("label:Shortcuts")?.role).toBe("listbox");
});

test("the help never runs an action: a row pressed or chosen with Return does nothing", async () => {
  const app = await ready();
  await focusView(app);
  // The view's own action ran as the focus came into it; nothing else ran since.
  const before = lastRun(app);
  const ran = runs(app);
  await openHelp(app);
  await app.type(SEARCH.help, "Next in list");
  await app.waitUntil(() => row(app, "Next in list") !== undefined);
  await app.press("text:Next in list");
  await app.waitFor("id:help-command");
  expect(lastRun(app)).toBe(before);
  expect(runs(app)).toBe(ran);
  await app.keyboard.press("enter");
  await app.waitFor("id:help-command");
  expect(lastRun(app)).toBe(before);
});

test("Cmd+K does nothing while the help is open, and ? goes into its search field", async () => {
  const app = await ready();
  await openHelp(app);
  await app.keyboard.press("mod+k");
  await app.wait(50);
  expect(app.shows("id:palette-command")).toBe(false);
  expect(app.shows("id:help-command")).toBe(true);
  // `?` is a text key: the field keeps it (docs/shortcuts.md, "Which action runs", rule 3).
  await app.keyboard.press("shift+/");
  await app.waitUntil(() => app.value(SEARCH.help) === "?");
  expect(app.shows("id:help-command")).toBe(true);
});

test("the palette and the help are never open together", async () => {
  const app = await ready();
  await openPalette(app);
  await app.type(SEARCH.palette, "Show keyboard shortcuts");
  await app.waitUntil(() => row(app, "Show keyboard shortcuts") !== undefined);
  await app.keyboard.press("enter");
  await app.waitFor("id:help-command");
  expect(app.shows("id:palette-command")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
  await openPalette(app);
  expect(app.shows("id:help-command")).toBe(false);
});

test("the views are still there after the help opened from a view", async () => {
  const app = await ready();
  await focusView(app);
  await openHelp(app);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
  expect(viewName(app)).toBe("issues");
});
