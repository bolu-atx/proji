// The command palette (`Cmd+K`) in a headless macOS window of the real app layout. NONE OF THESE
// TESTS HAVE BEEN RUN. They cover the story's tests: every action in the palette, the shortcut
// text from the list, one run per choice in the pane that had the focus, the rows that cannot be
// chosen, the focus coming back, the order of Escape, typing, and the hint bar's `?`.

import { expect, test } from "nsh/test";

import { openStart, StartClient } from "../start/start-bridge-client";
import { focusView, focuses, frame, lastRun, openHelp, openPalette, ready, row, rows, runs, SEARCH, SMALL, where } from "./test-driver";

/** The labels the palette must show, with a query that finds each one alone. */
const LABELS = [
  "Go to Issues",
  "Go to My Issues",
  "Next in list",
  "Next in details",
  "Add a note", // no key at all
  "Pin the note", // disabled
  "Show keyboard shortcuts",
];

test("Cmd+K opens the palette, and Cmd+K with it open closes it", async () => {
  const app = await ready();
  await openPalette(app);
  expect(app.shows("id:palette-command")).toBe(true);
  await app.keyboard.press("mod+k");
  await app.waitUntil(() => !app.shows("id:palette-command"));
  // The keys of the pane work again.
  await focusView(app);
  await app.keyboard.press("j");
  await app.waitUntil(() => lastRun(app) === "list.next");
});

test("the palette lists every action that is not for a dialog alone, also one with no key", async () => {
  const app = await ready();
  await openPalette(app);
  for (const label of LABELS) {
    await app.clear(SEARCH.palette);
    await app.type(SEARCH.palette, label);
    await app.waitUntil(() => row(app, label) !== undefined);
    expect(app.texts()).toContain(label);
  }
  // A dialog's action belongs to its layer, and the palette does not list itself.
  for (const label of ["Accept the dialog", "Open command palette"]) {
    await app.clear(SEARCH.palette);
    await app.type(SEARCH.palette, label);
    await app.waitUntil(() => app.shows("id:palette-empty"));
    // The hint bar still shows "Open command palette" (the layer allows it) and the stand-in dialog's action: not rows of the palette.
    expect(row(app, label)).toBeUndefined();
  }
  // The search matches the group as well as the name.
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "Test");
  await app.waitUntil(() => row(app, "Go to My Issues") !== undefined);
});

test("a row shows the shortcut from the list, as its keys", async () => {
  const app = await ready();
  await openPalette(app);
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "Go to Issues");
  await app.waitUntil(() => row(app, "Go to Issues") !== undefined);
  expect(app.texts()).toContain("⌘1");
  expect(rows(app).map((r) => r.name)).toEqual(["Go to Issues"]);
});

test("changing a key in the list changes the palette, the help and the tooltips", async () => {
  const app = await ready({ keys: { "view.issues": ["mod+shift+1"] } });
  await openPalette(app);
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "Go to Issues");
  await app.waitUntil(() => app.texts().includes("⇧⌘1"));
  expect(app.texts()).not.toContain("⌘1");
  await app.keyboard.press("mod+k"); // closes it again
  await app.waitUntil(() => !app.shows("id:palette-command"));
  await openHelp(app);
  expect(app.texts()).toContain("⇧⌘1");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:help-command"));
  // The same key, from the action list, in a tooltip: the rail item's. NSH shows no keyboard tooltip after a dialog
  // closed until the mouse was used and then a key (docs/nsh.md, "Tooltips after a dialog"), so the mouse moves first.
  await app.hover("id:rail:issues");
  for (let i = 0; i < 8 && !app.shows("id:rail:issues:tooltip"); i++) await app.keyboard.press("tab");
  await app.waitFor("id:rail:issues:tooltip");
  expect(app.texts()).toContain("⇧⌘1");
});

test("a list action chosen from the palette runs once, in the list", async () => {
  const app = await ready();
  await focusView(app);
  const before = focuses(app);
  await openPalette(app);
  await app.type(SEARCH.palette, "Next in list");
  await app.waitUntil(() => row(app, "Next in list") !== undefined);
  await app.keyboard.press("enter");
  await app.waitUntil(() => lastRun(app) === "list.next");
  expect(lastRun(app)).toBe("list.next");
  expect(runs(app)).toBe(1); // once, not twice
  expect(app.shows("id:palette-command")).toBe(false);
  // The focus came back into the list, and its keys work.
  await app.waitUntil(() => focuses(app) > before);
  expect(where(app)).toBe("list");
  await app.keyboard.press("j");
  await app.waitUntil(() => runs(app) === 2);
});

test("an action for another pane, or a disabled one, is shown and cannot be chosen", async () => {
  const app = await ready();
  await focusView(app); // the list
  const before = lastRun(app);
  await openPalette(app);
  for (const label of ["Next in details", "Pin the note"]) {
    await app.clear(SEARCH.palette);
    await app.type(SEARCH.palette, label);
    await app.waitUntil(() => row(app, label) !== undefined);
    expect(row(app, label)?.disabled).toBe(true);
    await app.keyboard.press("enter");
    // Nothing runs and the palette stays open: there is no row to choose.
    expect(lastRun(app)).toBe(before);
    expect(app.shows("id:palette-command")).toBe(true);
  }
  // The list's own action is enabled here.
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "Next in list");
  await app.waitUntil(() => row(app, "Next in list") !== undefined);
  expect(row(app, "Next in list")?.disabled).toBe(false);
});

test("focus goes back to the pane after Escape, and the pane's keys work again", async () => {
  const app = await ready();
  await focusView(app);
  const before = focuses(app);
  await openPalette(app);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:palette-command"));
  await app.waitUntil(() => focuses(app) > before);
  await app.keyboard.press("j");
  await app.waitUntil(() => lastRun(app) === "list.next");
});

test("Escape clears the search first, and only the next one closes the palette", async () => {
  const app = await ready();
  await openPalette(app);
  await app.type(SEARCH.palette, "next");
  await app.waitUntil(() => app.value(SEARCH.palette) === "next");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.value(SEARCH.palette) === "");
  expect(app.shows("id:palette-command")).toBe(true); // one thing at a time
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:palette-command"));
});

test("j, g and ? type text in the search field and run no action", async () => {
  const app = await ready();
  await focusView(app);
  const before = lastRun(app);
  await openPalette(app);
  await app.keyboard.press("j");
  await app.keyboard.press("g");
  await app.keyboard.press("shift+/");
  await app.waitUntil(() => app.value(SEARCH.palette) === "jg?");
  expect(lastRun(app)).toBe(before);
  expect(app.shows("id:sequence-hints")).toBe(false); // no sequence opened either
});

test("a disabled row's own key types text in the search field, and runs nothing", async () => {
  const app = await ready();
  await focusView(app);
  const before = lastRun(app);
  await openPalette(app);
  await app.keyboard.press("p"); // "Pin the note"'s key
  await app.waitUntil(() => app.value(SEARCH.palette) === "p");
  expect(lastRun(app)).toBe(before);
});

test("an action that moves the focus keeps it: the palette's focus return does not undo it", async () => {
  const app = await ready();
  await focusView(app);
  expect(where(app)).toBe("list");
  await openPalette(app);
  await app.type(SEARCH.palette, "Go to the next pane");
  await app.waitUntil(() => row(app, "Go to the next pane") !== undefined);
  await app.keyboard.press("enter");
  await app.waitUntil(() => where(app) === "details");
  await app.wait(500); // a late focus return would show by now
  expect(where(app)).toBe("details");
});

test("the help opens from the palette, and the palette's own action appears there", async () => {
  const app = await ready();
  await openPalette(app);
  await app.type(SEARCH.palette, "Show keyboard shortcuts");
  await app.waitUntil(() => row(app, "Show keyboard shortcuts") !== undefined);
  await app.keyboard.press("enter");
  await app.waitFor("id:help-command");
  expect(app.shows("id:palette-command")).toBe(false);
  await app.wait(500); // a late close event of the palette must not close the help
  expect(app.shows("id:help-command")).toBe(true);
  await app.clear(SEARCH.help);
  await app.type(SEARCH.help, "Open command palette");
  await app.waitUntil(() => row(app, "Open command palette") !== undefined);
});

test("the palette and its search field have names for screen readers, and a row is named after its action", async () => {
  const app = await ready();
  await openPalette(app);
  const dialog = app.accessibility("id:palette");
  expect(dialog?.role).toBe("dialog");
  expect(dialog?.name).toBe("Command palette");
  expect(app.shows(SEARCH.palette)).toBe(true);
  const list = app.accessibility("label:Actions");
  expect(list?.role).toBe("listbox");
  await app.type(SEARCH.palette, "Go to Issues");
  await app.waitUntil(() => row(app, "Go to Issues") !== undefined);
  // The name is the action's, not the key text.
  expect(rows(app).map((r) => r.name)).toEqual(["Go to Issues"]);
});

test("the palette fits in the window at 1000x640", async () => {
  const app = await ready({ size: SMALL });
  await openPalette(app);
  const box = frame(app, "palette-command");
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(SMALL.width);
  expect(box.y + box.height).toBeLessThanOrEqual(SMALL.height);
});

test("the hint bar has a ? at its right end that opens the help", async () => {
  const app = await ready();
  expect(app.shows("id:hint:help")).toBe(true);
  expect(app.shows("id:hint:help.open")).toBe(false); // not one of the five hints as well
  const node = app.accessibility("id:hint:help");
  expect(node?.role).toBe("button");
  expect(node?.name).toBe("Show keyboard shortcuts");
  expect(app.texts()).toContain("?"); // the key from the list, as `labels.ts` shows it
  await app.press("id:hint:help");
  await app.waitFor("id:help-command");
});

test("the real app's window has the palette and the help, with its own actions", async () => {
  // The same `StartApp` and layout as App.tsx, with a stand-in session that holds saved issues (`test-start-app.tsx`).
  const app = await openStart(new StartClient({ stands: [{}] }), { wait: "id:hint-bar" });
  await openPalette(app);
  // A keyless action of the real list, and one from the issues list.
  await app.type(SEARCH.palette, "Sync now");
  await app.waitUntil(() => row(app, "Sync now") !== undefined);
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "in Jira"); // "Open in Jira": the label holds the query
  await app.waitUntil(() => row(app, "Open in Jira") !== undefined);
  // The real palette does not list itself, and the help does not run anything.
  await app.clear(SEARCH.palette);
  await app.type(SEARCH.palette, "Open command palette");
  await app.waitUntil(() => app.shows("id:palette-empty"));
  await app.keyboard.press("escape"); // clears the search
  await app.waitUntil(() => app.value(SEARCH.palette) === "");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:palette-command"));
  await openHelp(app);
  await app.clear(SEARCH.help);
  // "Sync now" has Cmd+R (`issue-actions.ts`, `sync.now`), so the help lists it: a keyless action of the real list is used.
  await app.type(SEARCH.help, "Sort by updated");
  // No key: the help leaves it out, and says so.
  await app.waitUntil(() => app.shows("id:help-empty"));
  expect(app.texts()).toContain("No shortcuts match.");
});
