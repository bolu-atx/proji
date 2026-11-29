// The rows of the command palette and of the shortcut help, as plain data from the action list.
// NONE OF THESE TESTS HAVE BEEN RUN. The headless tests in `palette.test.tsx` and `help.test.tsx`
// show the same rows in a window.

import { expect, test } from "nsh/test";

import type { Action } from "../shortcuts/action";
import { HELP_ACTION_ID, PALETTE_ACTION_ID, paletteActions } from "./palette-actions";
import { allKeys, firstKey, groupOrder, helpItems, inGroupOrder, keyKeywords, paletteItems } from "./commands";

const action = (id: string, extra: Partial<Action> = {}): Action => ({
  id,
  label: `Do ${id}`,
  group: "Test",
  keys: [],
  contexts: ["global"],
  run: () => {},
  ...extra,
});

const LIST: readonly Action[] = [
  action("view.issues", { label: "Go to Issues", group: "View", keys: ["mod+1"] }),
  action("list.next", { label: "Next issue", group: "Issues", keys: ["j"], contexts: ["list"], repeat: true }),
  action("list.copyKey", { label: "Copy issue key", group: "Issues", keys: ["mod+shift+c"], contexts: ["list", "details"] }),
  action("details.next", { label: "Next relationship", group: "Details", keys: ["k"], contexts: ["details"] }),
  action("sync.now", { label: "Sync now", group: "Sync" }),
  action("note.add", { label: "Add a note", group: "Notes" }),
  action("note.pin", { label: "Pin the note", group: "Notes", keys: ["p"], enabled: () => false }),
  action("dialog.accept", { label: "Accept", group: "Dialog", keys: ["y"], contexts: ["dialog"] }),
  ...paletteActions({ togglePalette() {}, toggleHelp() {} }),
];

const ids = (items: readonly { id: string }[]) => items.map((item) => item.id);
/** The one row of an action, or `undefined` when the list has none. */
function row<T extends { id: string }>(items: readonly T[], id: string): T | undefined {
  return items.find((item) => item.id === id);
}
/** Whether a row's searchable words contain `word`. */
function matches(item: { keywords?: string[] } | undefined, word: string): boolean {
  return item?.keywords?.includes(word) === true;
}

test("the palette lists every action that is not for a dialog alone, also one with no key", () => {
  const items = paletteItems(LIST, "list");
  for (const id of ["view.issues", "list.next", "details.next", "sync.now", "note.add", "note.pin", HELP_ACTION_ID]) {
    expect(ids(items)).toContain(id);
  }
  // A dialog's action belongs to its layer, and the palette's own action is the palette.
  expect(ids(items)).not.toContain("dialog.accept");
  expect(ids(items)).not.toContain(PALETTE_ACTION_ID);
  // Every row once: no action is listed twice.
  expect(new Set(ids(items)).size).toBe(items.length);
  // A row carries the action's name and group, and the group is searchable.
  expect(row(items, "sync.now")).toMatchObject({ label: "Sync now", group: "Sync", keywords: ["Sync"] });
});

test("the palette shows an action that cannot run here as disabled: another pane's, or a disabled one", () => {
  const items = paletteItems(LIST, "list");
  expect(row(items, "list.next")?.disabled).toBe(false); // the focused pane's
  expect(row(items, "view.issues")?.disabled).toBe(false); // global
  expect(row(items, "note.add")?.disabled).toBe(false); // global, no key, enabled
  expect(row(items, "details.next")?.disabled).toBe(true); // another pane
  expect(row(items, "note.pin")?.disabled).toBe(true); // disabled
  expect(row(items, "list.copyKey")?.disabled).toBe(false); // in both the list and the details
  // The same list from the details pane disables the list's own action.
  expect(row(paletteItems(LIST, "details"), "list.next")?.disabled).toBe(true);
  expect(row(paletteItems(LIST, "details"), "details.next")?.disabled).toBe(false);
});

test("the groups for the saved context come first, and the rest keep the list's order", () => {
  expect(groupOrder(LIST, "list")).toEqual(["Issues", "View", "Details", "Sync", "Notes", "Dialog"]);
  expect(groupOrder(LIST, "details")).toEqual(["Issues", "Details", "View", "Sync", "Notes", "Dialog"]);
  // Also with the focus in no pane, every group is in the list's order.
  expect(groupOrder(LIST, "global")).toEqual(["View", "Issues", "Details", "Sync", "Notes", "Dialog"]);
});

test("the rows are grouped together, so each group has one header", () => {
  const ordered = inGroupOrder(LIST, "list").map((a) => a.group);
  // A group's rows are all next to each other.
  const seen: string[] = [];
  for (const group of ordered) if (seen[seen.length - 1] !== group) seen.push(group);
  expect(new Set(seen).size).toBe(seen.length);
  expect(seen[0]).toBe("Issues");
});

test("the help shows every action with a shortcut, and none without one", () => {
  const items = helpItems(LIST, "list");
  for (const id of ["view.issues", "list.next", "list.copyKey", "details.next", "note.pin", HELP_ACTION_ID, PALETTE_ACTION_ID]) {
    expect(ids(items)).toContain(id);
  }
  for (const id of ["sync.now", "note.add", "dialog.accept"]) expect(ids(items)).not.toContain(id);
  // Nothing runs from the help, so no row is disabled, also not an action that is disabled now.
  expect(items.every((item) => item.disabled === false)).toBe(true);
});

test("the help can be searched by the key text, as shown and as spoken", () => {
  expect(keyKeywords("mod+shift+c")).toEqual(["⇧⌘C", "⇧⌘C"]);
  expect(keyKeywords("shift+/")).toEqual(["?", "?"]);
  expect(keyKeywords("g i")).toEqual(["G I", "G then I"]);
  // A key that the list check rejects adds nothing, so an open palette cannot throw.
  expect(keyKeywords("mod+nope")).toEqual([]);
  const items = helpItems(LIST, "list");
  expect(matches(row(items, "list.next"), "Issues")).toBe(true);
  expect(matches(row(items, "list.next"), "J")).toBe(true);
  expect(matches(row(items, HELP_ACTION_ID), "?")).toBe(true);
  expect(matches(row(items, "list.copyKey"), "⇧⌘C")).toBe(true);
  expect(matches(row(items, PALETTE_ACTION_ID), "⌘K")).toBe(true);
});

test("a row shows only the first key in the palette, and every key in the help", () => {
  const two = action("go.timeline", { keys: ["mod+4", "g t"] });
  expect(firstKey(two)).toEqual(["mod+4"]);
  expect(allKeys(two)).toEqual(["mod+4", "g t"]);
});

test("a palette row draws its own keys: it sets no Command shortcut, which would log a warning for a sequence", () => {
  for (const item of paletteItems(LIST, "list")) expect(item.shortcut ?? null).toBeNull();
});
