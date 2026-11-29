// Every key binding of the probe, in one file. The app will get one action list in story 2.1;
// until then this is the only place that calls `keymap.bind`, inside the probe only.
//
// Every binding is `overFocused`: the keys must win over the keys of a focused `Tree`, which
// moves with wraparound and selects rows by letter and digit (typeahead). Only movement repeats
// while a key is held.

import { signal, keymap } from "nsh";

import { left, move, reorder, right, setTreeImpl, switchLayout, toggleSelected, update100 } from "./actions";
import { toggleBackground } from "./background";

export const paletteOpen = signal(false);

import { lastGo, treeImpl } from "./state";

/** One action: what it does, and the keystrokes that run it. The toolbar shows its first key. */
export interface Action {
  readonly id: string;
  readonly label: string;
  readonly keys: readonly string[];
  /** Whether holding the key repeats the action. Only movement does. */
  readonly repeat: boolean;
  /** The key also presses a focused control (Space and Return do), so the binding must take it first. */
  readonly forFocus?: boolean;
  readonly run: () => void;
}

export const ACTIONS: readonly Action[] = [
  { id: "background.toggle", label: "Background updates", keys: ["alt+b"], repeat: false, run: toggleBackground },
  { id: "palette.open", label: "Open command palette", keys: ["mod+k"], repeat: false, run: () => paletteOpen.set(true) },
  { id: "issues.update", label: "Update 100", keys: [], repeat: false, run: update100 },
  { id: "row.next", label: "Next row", keys: ["j", "down"], repeat: true, run: () => move(1) },
  { id: "row.previous", label: "Previous row", keys: ["k", "up"], repeat: true, run: () => move(-1) },
  { id: "row.open", label: "Open row, or go to first child", keys: ["right"], repeat: false, run: right },
  { id: "row.close", label: "Close row, or go to parent", keys: ["left"], repeat: false, run: left },
  { id: "row.toggle", label: "Open or close row", keys: ["space"], repeat: false, forFocus: true, run: toggleSelected },
  { id: "layout.toggle", label: "Switch layout", keys: ["t"], repeat: false, run: switchLayout },
  { id: "order.cycle", label: "Reorder rows", keys: ["alt+r"], repeat: false, run: reorder },
  {
    id: "tree.impl",
    label: "Switch tree component",
    keys: ["alt+i"],
    repeat: false,
    run: () => setTreeImpl(treeImpl() === "flat-list" ? "nsh-tree" : treeImpl() === "nsh-tree" ? "rust-list" : "flat-list"),
  },
];

/** The keys of a `g` sequence, and what each one does. */
const GO: Record<string, string> = { i: "My issues", a: "All issues" };

/** How long the next key of a sequence may take, in milliseconds. */
const SEQUENCE_MS = 1500;

/** The letters and digits that a `Tree` takes for typeahead when it has the keyboard focus. */
const TYPEAHEAD = [..."abcdefghijklmnopqrstuvwxyz0123456789"];

const BOUND = new Set(ACTIONS.flatMap((a) => a.keys));

/** The shortcut of an action as the app shows it, such as `T`. */
export function hint(id: string): string {
  const key = ACTIONS.find((a) => a.id === id)?.keys[0];
  return key === undefined ? "" : keymap.label(key);
}

/** Binds the actions, and the `g` sequence. Call it while the app renders: the bindings go with it. */
export function bindKeys() {
  for (const action of ACTIONS) {
    for (const key of action.keys) {
      keymap.bind(key, () => action.run(), { overFocused: true, forFocus: action.forFocus === true, repeat: action.repeat, when: "notEditing" });
    }
  }
  keymap.bind("g", startSequence, { overFocused: true, when: "notEditing" });
}

/** Makes the keys that a focused `Tree` would use for typeahead do nothing, except the keys that
 * are ours. Without it, `a` would select the first row that starts with A. A binding made later
 * wins over an earlier one, so call this when the tree shows, and give it up when the tree goes.
 * Returns the function that removes the bindings. */
export function swallowTypeahead(): () => void {
  const stops = TYPEAHEAD.filter((k) => k !== "g" && !BOUND.has(k)).map((key) =>
    keymap.bind(key, () => {}, { overFocused: true, when: "notEditing" }),
  );
  return () => stops.forEach((stop) => stop());
}

// `g` starts a sequence. For 1.5 seconds the next key is read by temporary bindings, which are the
// newest and so win: a listed key runs its action, and any other letter or digit cancels the
// sequence and does nothing else. Escape cancels it too.
function startSequence() {
  const stops: (() => void)[] = [];
  let timer: number | undefined;
  const end = () => {
    clearTimeout(timer);
    stops.splice(0).forEach((stop) => stop());
  };
  for (const key of TYPEAHEAD) {
    const action = GO[key];
    stops.push(
      keymap.bind(
        key,
        () => {
          end();
          if (action !== undefined) lastGo.set(action);
        },
        { overFocused: true, when: "notEditing" },
      ),
    );
  }
  stops.push(keymap.bind("escape", end, { overFocused: true, when: "notEditing" }));
  timer = setTimeout(end, SEQUENCE_MS);
}
