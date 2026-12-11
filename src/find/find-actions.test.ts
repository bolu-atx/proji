// The actions of the find window as plain data. NONE OF THESE TESTS HAS BEEN RUN. The list check covers the
// new keys together with the old ones, `paletteItems` shows which rows the palette gets, and `layerFor` the layer.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { paletteItems } from "../palette/commands";
import { layerFor } from "../palette/layers";
import { paletteActions } from "../palette/palette-actions";
import { checkActions } from "../shortcuts/check";
import { canRunNow, planBindings } from "../shortcuts/plan";
import { FIND_ACTION_ID, FIND_ANYWHERE_ID, findActions, type FindControls } from "./find-actions";

const calls: string[] = [];
let open = false;
const controls: FindControls = {
  toggle: () => calls.push("toggle"),
  bringForward: () => calls.push("forward"),
  isOpen: () => open,
  move: (step) => calls.push(`move ${step}`),
  searchJira: () => calls.push("search"),
  canSearchJira: () => true,
  openInJira: () => calls.push("open"),
  copyKey: () => calls.push("copy"),
  hasResult: () => true,
};
const noop = () => {};
const issues = new Proxy({}, { get: (_, name) => (name.toString().startsWith("has") || name.toString().startsWith("can") ? () => true : noop) }) as IssueControls;
const layout = { toggleSidebar: noop, toggleDetails: noop, movePane: noop, canResize: () => true, resize: noop, resetSidebar: noop };
const all = () => [...appActions(layout), ...paletteActions({ togglePalette: noop, toggleHelp: noop }), ...findActions(controls), ...issueActions(issues)];

test("Cmd+F is a global action named Find an issue, and the rest are dialog actions with a modifier", () => {
  const list = findActions(controls);
  const [find, , ...rest] = list;
  expect(find).toMatchObject({ id: FIND_ACTION_ID, label: "Find an issue", keys: ["mod+f"], contexts: ["global"] });
  expect(rest.map((action) => action.contexts)).toEqual(rest.map(() => ["dialog"]));
  // Typing letters never runs one of them: none is a plain key.
  for (const action of rest) expect(action.keys[0]).toMatch(/^(mod|ctrl)\+/);
  expect(rest.map((action) => action.keys[0])).toEqual(["ctrl+n", "ctrl+p", "mod+enter", "mod+o", "mod+shift+c"]);
  // "Search Jira" (Cmd+Enter) and "Copy the key" (Shift+Cmd+C) run while the search field has the focus, which is always: the field takes both keys
  // itself otherwise (found by jira-search.test.tsx: without `when: "always"` Shift+Cmd+C copied nothing). Neither types text.
  const always = ["find.searchJira", "find.copyKey"];
  for (const id of always) expect(rest.find((action) => action.id === id)?.when).toBe("always");
  for (const action of rest.filter((action) => !always.includes(action.id))) expect(action.when).toBeUndefined();
});

test("the list has no key problem with the app's other actions", () => {
  expect(checkActions(all())).toEqual([]);
});

test("the palette has Find an issue, and not the window's own actions", () => {
  const ids = paletteItems(all(), "list").map((item) => item.id);
  expect(ids).toContain(FIND_ACTION_ID);
  for (const id of ["find.next", "find.previous", "find.searchJira", "find.openInJira", "find.copyKey"]) expect(ids).not.toContain(id);
});

test("the window's actions run only while it is open, and Cmd+F still runs in its layer", () => {
  const layer = layerFor("find");
  expect(layer.allow).toEqual([FIND_ACTION_ID]);
  const next = findActions(controls).find((action) => action.id === "find.next")!;
  open = false;
  expect(canRunNow(next, "list", layer)).toBe(false);
  open = true;
  expect(canRunNow(next, "list", layer)).toBe(true);
  const find = findActions(controls)[0]!;
  expect(canRunNow(find, "list", layer)).toBe(true);
  expect(canRunNow(find, "list", { id: "palette", allow: [] })).toBe(false); // the palette blocks it
});

test("Find an issue from any app is system-wide, with Ctrl+Option+J, and never bound in the window", () => {
  const anywhere = findActions(controls).find((action) => action.id === FIND_ANYWHERE_ID)!;
  expect(anywhere).toMatchObject({ label: "Find an issue from any app", keys: ["ctrl+alt+j"], contexts: ["global"], systemWide: true, noHint: true });
  // macOS has the key (`system-wide.ts`): the window binds no key for it.
  expect(planBindings(all(), "list", null).some((binding) => binding.keystroke === "ctrl+alt+j")).toBe(false);
  // It is in the palette like any global action.
  expect(paletteItems(all(), "list").map((item) => item.id)).toContain(FIND_ANYWHERE_ID);
});

test("Find an issue from any app brings proji forward and opens find, and never closes it", () => {
  const anywhere = findActions(controls).find((action) => action.id === FIND_ANYWHERE_ID)!;
  calls.length = 0;
  open = false;
  anywhere.run();
  expect(calls).toEqual(["forward", "toggle"]);
  calls.length = 0;
  open = true;
  anywhere.run();
  expect(calls).toEqual(["forward"]);
});
