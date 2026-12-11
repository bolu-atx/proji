// The checks for an action list. The first test is the gate on the app's real list. The others
// prove that each rule rejects a bad list.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import type { Action } from "./action";
import { checkActions } from "./check";

const action = (id: string, keys: string[], extra: Partial<Action> = {}): Action => ({
  id,
  label: `Do ${id}`,
  group: "Test",
  keys,
  contexts: ["global"],
  run: () => {},
  ...extra,
});

test("the app's real action list passes every check", () => {
  // The layout gives the functions its actions call. The checks read only keys, contexts and IDs.
  const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
  const setup = { isChecking: () => false, start() {} };
  const list = appActions(layout, setup);
  expect(list.map((a) => a.id)).toContain("setup.check");
  expect(checkActions(list)).toEqual([]);
});

test("a good list passes: sequences, several keys, pane keys that say so", () => {
  const list = [
    action("go.mine", ["g i"]),
    action("go.all", ["g a"]),
    action("go.timeline", ["mod+4", "g t"]),
    action("theme", ["t"]),
    action("layout", ["t"], { contexts: ["list"], replacesGlobal: true }),
    action("next", ["j", "down"], { contexts: ["list"] }),
    action("card", ["j", "down"], { contexts: ["sprint"] }),
    action("pane.go", ["g x"], { contexts: ["list"] }),
    action("dialog.ok", ["y"], { contexts: ["dialog"] }),
    action("dialog.theme", ["t"], { contexts: ["dialog"] }),
  ];
  expect(checkActions(list)).toEqual([]);
});

test("rejects a duplicate ID", () => {
  const problems = checkActions([action("a", ["x"]), action("a", ["y"])]);
  expect(problems).toEqual(['duplicate id "a"']);
});

test("rejects invalid keys", () => {
  for (const key of ["", "mod+", "Mod+K", "hyper+k", "k+k", "mod+mod+k", "-", "g i j", "mod+k i", "f25", "ctrl+x y"]) {
    const problems = checkActions([action("a", [key])]);
    expect(problems.length).toBe(1);
    expect(problems[0]).toMatch(/invalid key/);
  }
});

test("rejects the keys that macOS keeps", () => {
  for (const key of ["mod+q", "mod+h", "mod+m", "mod+ctrl+f", "ctrl+mod+f", "mod+alt+h"]) {
    const problems = checkActions([action("a", [key])]);
    expect(problems.length).toBe(1);
    expect(problems[0]).toMatch(/macOS keeps/);
  }
});

test("rejects two actions with the same key in one context", () => {
  const problems = checkActions([action("a", ["j"]), action("b", ["j"])]);
  expect(problems).toEqual(['in global, "a" and "b" both use "j" and "j"']);
});

test("rejects the same key written two ways", () => {
  // The order of modifiers does not matter: both are `mod+shift+c`.
  const problems = checkActions([action("a", ["mod+shift+c"]), action("b", ["shift+mod+c"])]);
  expect(problems.length).toBe(1);
});

test("rejects one action that lists a key twice", () => {
  expect(checkActions([action("a", ["j", "j"])]).length).toBe(1);
});

test("rejects a single key that also starts a sequence in the same context", () => {
  const problems = checkActions([action("a", ["g"]), action("b", ["g i"])]);
  expect(problems).toEqual(['in global, "a" and "b" collide: "g" and "g i"']);
});

test("rejects two sequences that are the same, but not two that share their first key", () => {
  expect(checkActions([action("a", ["g i"]), action("b", ["g i"])]).length).toBe(1);
  expect(checkActions([action("a", ["g i"]), action("b", ["g a"])])).toEqual([]);
});

test("rejects a pane key that replaces a global key without saying so", () => {
  const problems = checkActions([action("a", ["t"]), action("b", ["t"], { contexts: ["list"] })]);
  expect(problems).toEqual(['"b" replaces a global key ("t" in list) without replacesGlobal']);
});

test("rejects a pane key that replaces the start of a global sequence, and the other way round", () => {
  expect(checkActions([action("a", ["g i"]), action("b", ["g"], { contexts: ["list"] })]).length).toBe(1);
  expect(checkActions([action("a", ["g"]), action("b", ["g i"], { contexts: ["list"] })]).length).toBe(1);
});

test("rejects replacesGlobal when nothing is replaced, and on a global action", () => {
  expect(checkActions([action("a", ["x"], { contexts: ["list"], replacesGlobal: true })]).length).toBe(1);
  expect(checkActions([action("a", ["x"], { replacesGlobal: true })]).length).toBe(1);
});

test("rejects an unknown context", () => {
  const problems = checkActions([action("a", ["x"], { contexts: ["nowhere"] as never })]);
  expect(problems).toEqual(['"a" has an unknown context "nowhere"']);
});

test("rejects an action with no context, or the same context twice", () => {
  expect(checkActions([action("a", ["x"], { contexts: [] })])).toEqual(['"a" has no context']);
  expect(checkActions([action("a", ["x"], { contexts: ["list", "list"] })])).toEqual(['"a" lists a context twice']);
});

test("rejects an action that is global (or a dialog action) and also in a pane", () => {
  expect(checkActions([action("a", [], { contexts: ["global", "list"] })])).toEqual(['"a" is global or a dialog action and also in a pane: use one or the other']);
  expect(checkActions([action("a", [], { contexts: ["dialog", "list"] })]).length).toBe(1);
});

test("an action in two panes passes, and each rule runs for each of its panes", () => {
  const jira = action("jira", ["o"], { contexts: ["list", "details"] });
  expect(checkActions([jira, action("x", ["j"], { contexts: ["sprint"] })])).toEqual([]);
  // A conflict in one of the two panes only.
  expect(checkActions([jira, action("other", ["o"], { contexts: ["details"] })])).toEqual(['in details, "jira" and "other" both use "o" and "o"']);
  // A single key that starts a sequence in one pane only.
  expect(checkActions([jira, action("seq", ["o i"], { contexts: ["list"] })])).toEqual(['in list, "jira" and "seq" collide: "o" and "o i"']);
  // A global key replaced in one pane only: the flag is required, and is enough.
  const global = action("g1", ["o"]);
  const problems = checkActions([global, jira]);
  expect(problems.length).toBe(1);
  expect(problems[0]).toMatch(/"jira" replaces a global key \("o" in list, "o" in details\)/);
  expect(checkActions([global, { ...jira, replacesGlobal: true }])).toEqual([]);
  const mixed = action("only.list", ["o"], { contexts: ["list", "sprint"] });
  expect(checkActions([action("g2", ["p"]), mixed, action("g3", ["o"], { contexts: ["global"] })]).length).toBe(1);
});

test("rejects Esc anywhere in a sequence, because Esc cancels a sequence", () => {
  for (const key of ["escape x", "g escape", "g shift+escape", "shift+escape g"]) {
    const problems = checkActions([action("a", [key])]);
    expect(problems.length).toBe(1);
    expect(problems[0]).toMatch(/Esc cannot be part of a sequence/);
  }
  expect(checkActions([action("a", ["escape"], { contexts: ["list"] })])).toEqual([]);
});

test("a system-wide action is global only, with at most one keystroke that holds mod, ctrl or alt (story 6.9)", () => {
  expect(checkActions([action("any", ["ctrl+alt+j"], { systemWide: true })])).toEqual([]);
  expect(checkActions([action("any", [], { systemWide: true })])).toEqual([]);
  expect(checkActions([action("any", ["ctrl+alt+j"], { systemWide: true, contexts: ["list"] })])).toEqual([`"any" is system-wide, so it must be global only`]);
  expect(checkActions([action("any", ["ctrl+alt+j", "ctrl+alt+k"], { systemWide: true })])).toEqual([`"any" is system-wide, so it has at most one key`]);
  expect(checkActions([action("any", ["j"], { systemWide: true })])).toEqual([`"any" is system-wide, so its key "j" must be one keystroke with mod, ctrl or alt`]);
  expect(checkActions([action("any", ["g i"], { systemWide: true })])).toEqual([`"any" is system-wide, so its key "g i" must be one keystroke with mod, ctrl or alt`]);
});
