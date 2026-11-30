// Which bindings exist for a focus and a layer, and with which options. NSH tests cannot hold a
// key, so the repeat setting is tested here, on the options that `bind.ts` passes to `keymap.bind`.

import { expect, test } from "nsh/test";

import type { Action, Layer } from "./action";
import { hints, planBindings } from "./plan";

const action = (id: string, keys: string[], extra: Partial<Action> = {}): Action => ({
  id,
  label: `Do ${id}`,
  group: "Test",
  keys,
  contexts: ["global"],
  run: () => {},
  ...extra,
});

const LIST: Action[] = [
  action("go.mine", ["g i"]),
  action("go.all", ["g a"]),
  action("palette", ["mod+k"]),
  action("search", ["/"]),
  action("help", ["shift+/"]),
  action("theme", ["t"]),
  action("sidebar", ["mod+\\"]),
  action("issues", ["mod+1"]),
  action("layout", ["t"], { contexts: ["list"], replacesGlobal: true }),
  action("next", ["j", "down"], { contexts: ["list"], repeat: true, overFocused: true }),
  action("open", ["enter"], { contexts: ["list"] }),
  action("toggle", ["space"], { contexts: ["list"] }),
  action("card", ["j"], { contexts: ["sprint"], repeat: true }),
  action("pane.go", ["g x"], { contexts: ["list"] }),
  action("jira", ["o"], { contexts: ["list", "details"] }),
  action("post", ["mod+enter"], { contexts: ["global"], overFocused: true, when: "always" }),
  action("noisy", ["n"], { contexts: ["list"], when: "always" }),
  action("pick", ["shift+enter"], { contexts: ["list"], forFocus: true }),
  action("ok", ["y"], { contexts: ["dialog"] }),
  action("leave", ["escape"], { when: "always", layerOnly: true }),
];

const keys = (context: Parameters<typeof planBindings>[1], layer: Layer | null = null) => planBindings(LIST, context, layer).map((b) => b.keystroke);
const at = (stroke: string, context: Parameters<typeof planBindings>[1], layer: Layer | null = null) => planBindings(LIST, context, layer).find((b) => b.keystroke === stroke);

test("global keys are bound everywhere, pane keys only in their pane", () => {
  expect(keys("global")).not.toContain("j");
  expect(keys("list")).toContain("j");
  expect(keys("sprint")).toContain("j");
  expect(keys("sprint")).not.toContain("enter");
  expect(keys("list")).toContain("enter");
  for (const context of ["global", "list", "sprint"] as const) {
    for (const key of ["mod+1", "mod+\\", "mod+k", "/", "shift+/", "g"]) expect(keys(context)).toContain(key);
  }
});

test("a pane key that says so replaces a global key", () => {
  expect(at("t", "global")?.entry.single?.id).toBe("theme");
  expect(at("t", "list")?.entry.single?.id).toBe("layout");
  expect(planBindings(LIST, "list", null).filter((b) => b.keystroke === "t").length).toBe(1);
});

test("sequences with the same first key are merged across the global and pane lists", () => {
  expect([...at("g", "global")!.entry.sequence.keys()]).toEqual(["i", "a"]);
  expect([...at("g", "list")!.entry.sequence.keys()]).toEqual(["i", "a", "x"]);
  expect(at("g", "list")!.entry.single).toBeNull();
});

test("only a movement action repeats, and only if it says so", () => {
  expect(at("j", "list")?.options.repeat).toBe(true);
  expect(at("down", "list")?.options.repeat).toBe(true);
  expect(at("j", "sprint")?.options.repeat).toBe(true);
  expect(at("t", "global")?.options.repeat).toBe(false);
  expect(at("mod+k", "global")?.options.repeat).toBe(false);
  expect(at("g", "global")?.options.repeat).toBe(false);
});

test("overFocused is passed on, and set for sequence starts", () => {
  expect(at("j", "list")?.options.overFocused).toBe(true);
  expect(at("j", "sprint")?.options.overFocused).toBe(false);
  expect(at("g", "global")?.options.overFocused).toBe(true);
});

test("plain keys do not run while typing, Cmd keys do", () => {
  expect(at("j", "list")?.options.when).toBe("notEditing");
  expect(at("shift+/", "global")?.options.when).toBe("notEditing");
  expect(at("g", "global")?.options.when).toBe("notEditing");
  expect(at("mod+k", "global")?.options.when).toBeUndefined();
  expect(at("mod+1", "global")?.options.when).toBeUndefined();
  expect(at("mod+\\", "global")?.options.when).toBeUndefined();
});

test("when: always fires while typing, even for a keystroke the input uses, but never for a typing key", () => {
  // Cmd+Enter edits text in a focused input (NSH stays out of the way), so the default binding never
  // fires there: "always" is what posts a comment or searches Jira from the field.
  expect(at("mod+enter", "global")?.options.when).toBe("always");
  expect(at("mod+enter", "global")?.options.overFocused).toBe(true);
  // A plain key with "always" stays "notEditing": it must never run while the person types.
  expect(at("n", "list")?.options.when).toBe("notEditing");
});

test("a focused control keeps Space and Return, unless the action asks for them", async () => {
  expect(at("enter", "list")?.options.forFocus).toBeUndefined();
  expect(at("space", "list")?.options.forFocus).toBeUndefined();
  expect(at("j", "list")?.options.forFocus).toBeUndefined();
  expect(at("shift+enter", "list")?.options.forFocus).toBe(true);
});

test("an action in two contexts is bound in both, and is one hint", async () => {
  for (const context of ["list", "details"] as const) {
    expect(at("o", context)?.entry.single?.id).toBe("jira");
    expect(hints(LIST, context, null).filter((h) => h.action.id === "jira").length).toBe(1);
  }
  expect(keys("sprint")).not.toContain("o");
  expect(keys("global")).not.toContain("o");
});

test("an action that the layer allows wins over another dialog's action with the same key", () => {
  // The comment editor allows "post". Another dialog, which is not open, has the same key and is disabled.
  const post = action("post", ["mod+enter"], { contexts: ["global"] });
  const search = action("search.other", ["mod+enter"], { contexts: ["dialog"], enabled: () => false });
  for (const list of [[post, search], [search, post]]) {
    const layer = { id: "changes", allow: ["post"] };
    expect(planBindings(list, "list", layer).map((one) => one.entry.single?.id)).toEqual(["post"]);
    expect(hints(list, "list", layer).map((one) => one.action.id)).toEqual(["post"]);
    // A layer that does not allow it keeps the dialog's own action.
    expect(planBindings(list, "list", { id: "find" }).map((one) => one.entry.single?.id)).toEqual(["search.other"]);
  }
});

test("a layer removes every binding except its own actions and the ones it allows", () => {
  expect(keys("list", { id: "dialog" })).toEqual(["y"]);
  expect(keys("list", { id: "dialog", allow: ["help", "layout"] }).sort()).toEqual(["shift+/", "t", "y"]);
  expect(at("t", "list", { id: "dialog", allow: ["theme"] })?.entry.single?.id).toBe("theme");
});

test("the hints are the enabled actions with a key, the pane's first, and leave out replaced keys", () => {
  const ids = (context: Parameters<typeof hints>[1]) => hints(LIST, context, null).map((h) => h.action.id);
  expect(ids("global")).toEqual(["go.mine", "go.all", "palette", "search", "help", "theme", "sidebar", "issues", "post"]);
  expect(ids("list").slice(0, 5)).toEqual(["layout", "next", "open", "toggle", "pane.go"]);
  expect(ids("list")).toContain("jira");
  expect(ids("list")).not.toContain("theme"); // its only key is replaced
  expect(hints(LIST, "list", null).find((h) => h.action.id === "next")?.key).toBe("j");
  expect(hints(LIST, "list", { id: "dialog" }).map((h) => h.action.id)).toEqual(["ok"]);
});

test("a disabled action is not a hint", () => {
  let on = false;
  const list = [action("a", ["x"], { enabled: () => on }), action("b", ["y"])];
  expect(hints(list, "global", null).map((h) => h.action.id)).toEqual(["b"]);
  on = true;
  expect(hints(list, "global", null).map((h) => h.action.id)).toEqual(["a", "b"]);
});

test("an action without a key is not a hint and has no binding", () => {
  const list = [action("a", [])];
  expect(hints(list, "global", null)).toEqual([]);
  expect(planBindings(list, "global", null)).toEqual([]);
});

test("a layer-only action has its key only in a layer that allows it", () => {
  expect(at("escape", "global")).toBe(undefined);
  expect(at("escape", "list")).toBe(undefined);
  expect(at("escape", "list", { id: "other" })).toBe(undefined);
  expect(at("escape", "list", { id: "own", allow: ["leave"] })?.entry.single?.id).toBe("leave");
});

test("Esc with `always` works in a text field, and never beats a focused component", () => {
  const options = at("escape", "list", { id: "own", allow: ["leave"] })?.options;
  expect(options?.when).toBe("always");
  expect(options?.overFocused).toBe(false);
  expect(at("n", "list")?.options.when).toBe("notEditing"); // a letter never does
});
