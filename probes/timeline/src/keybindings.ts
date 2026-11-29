// Every key binding of the probe, in one action list. The toolbar reads the same list for its
// labels, and every action is also a button. Copied from probes/list's pattern.
//
// Every binding is `overFocused`: a focused row's own bindings must not swallow the probe's keys.
// Only movement repeats while a key is held.

import { keymap } from "nsh";

import {
  left,
  move,
  pan,
  right,
  toggleApproach,
  toggleBlockers,
  toggleSelected,
  zoomBy,
  goToday,
} from "./actions";

/** One action: what it does, and the keystrokes that run it. */
export interface Action {
  /** The action's name, used by tests and the toolbar. */
  readonly id: string;
  /** What the toolbar button says. */
  readonly label: string;
  /** The keystrokes that run it. The toolbar shows the first as a hint. */
  readonly keys: readonly string[];
  /** Whether holding the key repeats the action. Only movement and panning do. */
  readonly repeat: boolean;
  /** The key also presses a focused control (Space does), so the binding must take it first. */
  readonly forFocus?: boolean;
  /** What it does. */
  readonly run: () => void;
}

/** Every action, in the order the hint bar lists them. */
export const ACTIONS: readonly Action[] = [
  { id: "row.next", label: "Next row", keys: ["j", "down"], repeat: true, run: () => move(1) },
  { id: "row.previous", label: "Previous row", keys: ["k", "up"], repeat: true, run: () => move(-1) },
  { id: "row.open", label: "Open row, or go to first child", keys: ["right"], repeat: false, run: right },
  { id: "row.close", label: "Close row, or go to parent", keys: ["left"], repeat: false, run: left },
  { id: "row.toggle", label: "Open or close row", keys: ["space"], repeat: false, run: toggleSelected },
  { id: "view.earlier", label: "Scroll to earlier dates", keys: ["shift+left"], repeat: true, run: () => pan(false) },
  { id: "view.later", label: "Scroll to later dates", keys: ["shift+right"], repeat: true, run: () => pan(true) },
  { id: "view.zoomOut", label: "Zoom out", keys: ["minus"], repeat: false, run: () => zoomBy(false) },
  { id: "view.zoomIn", label: "Zoom in", keys: ["plus"], repeat: false, run: () => zoomBy(true) },
  { id: "view.today", label: "Go to today", keys: ["."], repeat: false, run: goToday },
  { id: "blockers.toggle", label: "Show or hide all blocker lines", keys: ["b"], repeat: false, run: toggleBlockers },
  { id: "view.switch", label: "Switch drawing approach", keys: ["v"], repeat: false, run: toggleApproach },
];

/** The shortcut of an action as the toolbar shows it, such as `⇧←`. */
export function hint(id: string): string {
  const key = ACTIONS.find((action) => action.id === id)?.keys[0];
  return key === undefined ? "" : keymap.label(key);
}

/** Binds every action. Call it while the screen renders: the bindings go when the screen goes. */
export function bindKeys() {
  for (const action of ACTIONS) {
    for (const key of action.keys) {
      keymap.bind(key, () => action.run(), {
        overFocused: true,
        forFocus: action.forFocus === true,
        repeat: action.repeat,
        when: "notEditing",
      });
    }
  }
}
